//! Menu bar Show Desktop toggle and its multi-window restore wave.
//!
//! `ShowWindowAsync(SW_RESTORE)` on windows whose DWM transitions are off only
//! switches them back on: ten windows popping on within a third of a second
//! reads as a single flash, not windows coming back. Instead every saved
//! window gets a live DWM thumbnail in a click-through, non-activating host
//! window on its own display. All of them fly out of their Dock slots at once
//! (with a slight bottom-to-top stagger), while the real windows stay minimized.
//!
//! A thumbnail lands on `thumbnail_rect(to_whole, source_size)` — the exact
//! visible frame DWM renders, with the invisible resize borders left out, the
//! same mapping `Flight`'s stand-in uses. Handover is two-stage: nothing is
//! restored until every thumbnail has landed. Then one screen read per display
//! is sliced per window into a full-resolution static cover (`UpdateLayeredWindow`)
//! over each landing rectangle, and only then do the real windows restore
//! underneath. A live thumbnail cannot cover a restore's blank frames: once the
//! source window un-minimizes and paints its blank frame (~50–150 ms after
//! restore for Explorer, issue #120; `flight.rs` `SETTLE`), a live thumbnail
//! mirrors that blank too. A static image does not: it stays up for `SETTLE`
//! (plus margin), while Z order and focus are set once underneath it, and only
//! then are covers removed to reveal windows that are already painted.

use std::{
    ffi::c_void,
    ptr,
    sync::OnceLock,
    time::{Duration, Instant},
};

use anyhow::Result;
use muelle_shell::{icons::IconImage, launcher, power, screen, system, tracker};
use windows::{
    Win32::{
        Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM},
        Graphics::{
            Dwm::{
                DWM_THUMBNAIL_PROPERTIES, DWM_TNP_OPACITY, DWM_TNP_RECTDESTINATION,
                DWM_TNP_SOURCECLIENTAREAONLY, DWM_TNP_VISIBLE, DwmFlush,
                DwmQueryThumbnailSourceSize, DwmRegisterThumbnail, DwmUnregisterThumbnail,
                DwmUpdateThumbnailProperties,
            },
            Gdi::{
                AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
                CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject,
                SelectObject,
            },
        },
        System::{LibraryLoader::GetModuleHandleW, Threading::GetCurrentProcessId},
        UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DestroyWindow, GetClassNameW,
            GetWindowThreadProcessId, HWND_TOP, HWND_TOPMOST, IsIconic, IsWindow, IsWindowVisible,
            KillTimer, LWA_ALPHA, RegisterClassW, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE,
            SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_SHOWWINDOW, SetLayeredWindowAttributes,
            SetWindowPos, ShowWindowAsync, ULW_ALPHA, UpdateLayeredWindow, WNDCLASSW,
            WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW,
            WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
        },
    },
    core::w,
};

/// DWM drops frames when too many live thumbnails move at once (`flight.rs`).
const MAX_ITEMS: usize = 16;
/// Timer period for moving thumbnails; DWM composites them on its own vsync.
const TICK_MS: u32 = 8;
/// Cascading start delay step, bottom layer first, front window last.
const STAGGER_STEP: f32 = 0.03;
const MAX_STAGGER: f32 = 0.15;
/// How long static covers stay up after restore so apps get past their blank
/// first frames (`flight.rs` uses 250 ms for a 50–150 ms blank window, #120).
const SETTLE_DURATION: Duration = Duration::from_millis(280);
const SETTLE_HARD_LIMIT: Duration = Duration::from_millis(900);

/// Where a window was right before the Show Desktop minimize. Unlike
/// `rcNormalPosition` (which is pre-snap for snapped windows), `whole` is the
/// exact rectangle the window occupied on screen.
#[derive(Clone, Copy, Debug)]
pub(super) struct SavedWindowSpot {
    pub(super) hwnd: isize,
    pub(super) whole: RECT,
    pub(super) work: RECT,
    pub(super) maximized: bool,
}

struct HostWindow {
    window: HWND,
    screen: RECT,
    origin: (i32, i32),
    behind: Option<HWND>,
}

impl Drop for HostWindow {
    fn drop(&mut self) {
        // SAFETY: Host window we created, destroyed once after thumbnails.
        unsafe {
            let _ = DestroyWindow(self.window);
        }
    }
}

struct WaveItem {
    hwnd: isize,
    thumbnail: Option<isize>,
    host_index: usize,
    screen: RECT,
    to_whole: RECT,
    from: RECT,
    to: RECT,
    delay: f32,
    refined_target: bool,
}

impl Drop for WaveItem {
    fn drop(&mut self) {
        if let Some(thumbnail) = self.thumbnail.take() {
            // SAFETY: Thumbnail we registered, released once before its host.
            unsafe {
                let _ = DwmUnregisterThumbnail(thumbnail);
            }
        }
    }
}

/// A frozen, full-resolution copy of a landed window, drawn via
/// `UpdateLayeredWindow` so DWM never re-renders it from the restoring source.
struct CoverWindow {
    window: HWND,
}

impl Drop for CoverWindow {
    fn drop(&mut self) {
        // SAFETY: Cover window we created, destroyed once.
        unsafe {
            let _ = DestroyWindow(self.window);
        }
    }
}

/// Owns the thumbnails, hosts and covers of one restore wave. Field drop order
/// matters: `items` (thumbnails) first, `hosts` next, `covers` last so static
/// covers stay on screen until everything underneath them is gone.
pub(super) struct ShowDesktopWave {
    items: Vec<WaveItem>,
    hosts: Vec<HostWindow>,
    covers: Vec<CoverWindow>,
    saved_front_to_back: Vec<isize>,
    started: Instant,
    duration: f32,
    arc: f32,
    settle_started: Option<Instant>,
    focused_front: bool,
    retried_iconic: bool,
    stacked: bool,
}

unsafe extern "system" fn wave_host_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: Standard forwarding; click-through comes from WS_EX_TRANSPARENT.
    unsafe { DefWindowProcW(hwnd, msg, w, l) }
}

fn host_rect(screen: RECT) -> RECT {
    // Leave the top row out so Windows never reads our overlay as a full-screen
    // app and holds back notifications (same trick as `stand_in`).
    RECT {
        top: screen.top + 1,
        ..screen
    }
}

fn create_host(screen: RECT) -> Option<HWND> {
    static CLASS: OnceLock<bool> = OnceLock::new();
    let class = w!("MuelleShowDesktopWave");
    // SAFETY: Registered once on the UI thread; caller destroys the window.
    unsafe {
        let instance = GetModuleHandleW(None).ok()?;
        CLASS.get_or_init(|| {
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(wave_host_proc),
                hInstance: instance.into(),
                lpszClassName: class,
                ..Default::default()
            }) != 0
        });
        let bounds = host_rect(screen);
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED
                | WS_EX_TRANSPARENT
                | WS_EX_NOREDIRECTIONBITMAP
                | WS_EX_TOPMOST
                | WS_EX_TOOLWINDOW
                | WS_EX_NOACTIVATE,
            class,
            w!(""),
            WS_POPUP,
            bounds.left,
            bounds.top,
            bounds.right - bounds.left,
            bounds.bottom - bounds.top,
            None,
            None,
            Some(instance.into()),
            None,
        )
        .ok()?;
        system::set_window_transitions(hwnd.0 as isize, false);
        // Presents DWM thumbnails immediately on a window with no redirection bitmap.
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
        // Kept hidden until thumbnails have their first destination rectangle.
        Some(hwnd)
    }
}

fn show_host(hwnd: HWND, behind: Option<HWND>) {
    // SAFETY: Our own overlay; showing and stacking in one call.
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            Some(behind.unwrap_or(HWND_TOPMOST)),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
    }
}

fn is_window(hwnd: isize) -> bool {
    // SAFETY: Read-only handle validity check.
    unsafe { IsWindow(Some(HWND(hwnd as *mut _))).as_bool() }
}

fn is_iconic(hwnd: isize) -> bool {
    // SAFETY: Read-only window state check.
    unsafe { IsIconic(HWND(hwnd as *mut _)).as_bool() }
}

fn restore_async(hwnd: isize) {
    if !is_window(hwnd) {
        return;
    }
    // SAFETY: Async restore cannot block on a hung application.
    // `SW_SHOWNOACTIVATE` restores exact normal/maximized bounds without each
    // window stealing foreground in turn (probe-verified).
    unsafe {
        if is_iconic(hwnd) {
            let _ = ShowWindowAsync(HWND(hwnd as *mut _), SW_SHOWNOACTIVATE);
        }
    }
}

pub(super) fn all_saved_minimized(saved: &[isize], is_minimized: impl Fn(isize) -> bool) -> bool {
    !saved.is_empty() && saved.iter().all(|&hwnd| is_minimized(hwnd))
}

fn rect_center_point(rect: RECT) -> POINT {
    POINT {
        x: rect.left + (rect.right - rect.left) / 2,
        y: rect.top + (rect.bottom - rect.top) / 2,
    }
}

fn ease_out_cubic(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t) * (1.0 - t) * (1.0 - t)
}

/// Largest rectangle with `aspect` inside `bounds`, centered in it.
fn fit_aspect(bounds: RECT, aspect: f32) -> RECT {
    let aspect = if aspect.is_finite() && aspect > 0.0 {
        aspect
    } else {
        1.0
    };
    let max_w = (bounds.right - bounds.left).max(1) as f32;
    let max_h = (bounds.bottom - bounds.top).max(1) as f32;
    let (w, h) = if aspect >= max_w / max_h {
        (max_w, max_w / aspect)
    } else {
        (max_h * aspect, max_h)
    };
    let left = bounds.left as f32 + (max_w - w) / 2.0;
    let top = bounds.top as f32 + (max_h - h) / 2.0;
    RECT {
        left: left.round() as i32,
        top: top.round() as i32,
        right: (left + w).round() as i32,
        bottom: (top + h).round() as i32,
    }
}

/// Screen rectangle (in `whole`'s coordinates) that a DWM thumbnail of source
/// size `source` actually draws: the visible frame, without invisible borders.
/// Same mapping as `Flight`'s stand-in.
fn thumbnail_rect(whole: RECT, source: (i32, i32)) -> RECT {
    let (width, height) = (whole.right - whole.left, whole.bottom - whole.top);
    let (shown_width, shown_height) = source;
    if shown_width <= 0 || shown_height <= 0 || shown_width > width || shown_height > height {
        return whole;
    }
    let side = (width - shown_width) / 2;
    let top = (height - shown_height - side).max(0);
    RECT {
        left: whole.left + side,
        top: whole.top + top,
        right: whole.left + side + shown_width,
        bottom: whole.top + top + shown_height,
    }
}

/// Interpolated window rectangle at eased progress `e` (0..1), with a gentle
/// sideways curve that peaks at mid-flight and vanishes on landing.
fn wave_rect(from: RECT, to: RECT, e: f32, arc: f32) -> RECT {
    let e = e.clamp(0.0, 1.0);
    let fw = (from.right - from.left) as f32;
    let fh = (from.bottom - from.top) as f32;
    let tw = (to.right - to.left) as f32;
    let th = (to.bottom - to.top) as f32;
    let w = fw + (tw - fw) * e;
    let h = fh + (th - fh) * e;
    let fcx = (from.left + from.right) as f32 / 2.0;
    let fcy = (from.top + from.bottom) as f32 / 2.0;
    let tcx = (to.left + to.right) as f32 / 2.0;
    let tcy = (to.top + to.bottom) as f32 / 2.0;
    let arc_now = (std::f32::consts::PI * e).sin() * arc;
    let cx = fcx + (tcx - fcx) * e + arc_now;
    let cy = fcy + (tcy - fcy) * e - arc_now * 0.35;
    let left = (cx - w / 2.0).round() as i32;
    let top = (cy - h / 2.0).round() as i32;
    RECT {
        left,
        top,
        right: left + w.round().max(1.0) as i32,
        bottom: top + h.round().max(1.0) as i32,
    }
}

fn monitor_work(screen: RECT) -> RECT {
    RECT {
        left: screen.left,
        top: screen.top,
        right: screen.right,
        bottom: screen.bottom,
    }
}

/// Where a window's outer `GetWindowRect` rectangle lands on restore.
fn target_whole(spot: &SavedWindowSpot) -> RECT {
    let center = rect_center_point(spot.whole);
    let monitor = system::monitor_at(center);
    if spot.maximized
        && let Some(m) = monitor
    {
        let new_work = RECT {
            left: m.work_left,
            top: m.work_top,
            right: m.work_right,
            bottom: m.work_bottom,
        };
        let il = (spot.work.left - spot.whole.left).clamp(0, 32);
        let it = (spot.work.top - spot.whole.top).clamp(0, 32);
        let ir = (spot.whole.right - spot.work.right).clamp(0, 32);
        let ib = (spot.whole.bottom - spot.work.bottom).clamp(0, 32);
        return RECT {
            left: new_work.left - il,
            top: new_work.top - it,
            right: new_work.right + ir,
            bottom: new_work.bottom + ib,
        };
    }
    if monitor.is_some() {
        spot.whole
    } else {
        tracker::normal_rect(spot.hwnd).unwrap_or(spot.whole)
    }
}

fn place_thumbnail(thumbnail: isize, origin: (i32, i32), rect: RECT, visible: bool) {
    let properties = DWM_THUMBNAIL_PROPERTIES {
        dwFlags: DWM_TNP_RECTDESTINATION
            | DWM_TNP_VISIBLE
            | DWM_TNP_OPACITY
            | DWM_TNP_SOURCECLIENTAREAONLY,
        rcDestination: RECT {
            left: rect.left - origin.0,
            top: rect.top - origin.1,
            right: rect.right - origin.0,
            bottom: rect.bottom - origin.1,
        },
        opacity: if visible { 255 } else { 0 },
        fVisible: visible.into(),
        fSourceClientAreaOnly: false.into(),
        ..Default::default()
    };
    // SAFETY: Our own live thumbnail handle.
    unsafe {
        let _ = DwmUpdateThumbnailProperties(thumbnail, &properties);
    }
}

fn foreground_allows_focus(saved: &[isize]) -> bool {
    let foreground = tracker::foreground_window();
    if foreground == 0 {
        return true;
    }
    if saved.contains(&foreground) {
        // The user already focused one of the restored windows; leave it alone.
        return false;
    }
    let hwnd = HWND(foreground as *mut _);
    // SAFETY: Read-only queries on the foreground window.
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == GetCurrentProcessId() {
            return true;
        }
        let mut class = [0u16; 64];
        let len = (GetClassNameW(hwnd, &mut class) as usize).min(class.len());
        let name = String::from_utf16_lossy(&class[..len]);
        matches!(
            name.as_str(),
            "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
        )
    }
}

/// Crops `rect` out of `image` (whose top-left is `origin` in screen coords)
/// and forces opaque alpha. Pure so it can be unit-tested.
fn slice_sub_rect(image: &IconImage, origin: (i32, i32), rect: RECT) -> Option<(RECT, Vec<u8>)> {
    let (img_w, img_h) = (image.width as i32, image.height as i32);
    if img_w <= 0 || img_h <= 0 {
        return None;
    }
    let clipped = RECT {
        left: rect.left.max(origin.0),
        top: rect.top.max(origin.1),
        right: rect.right.min(origin.0 + img_w),
        bottom: rect.bottom.min(origin.1 + img_h),
    };
    let (w, h) = (clipped.right - clipped.left, clipped.bottom - clipped.top);
    if w <= 0 || h <= 0 || image.bgra.len() < (img_w * img_h * 4) as usize {
        return None;
    }
    let (w, h) = (w as usize, h as usize);
    let (x0, y0) = (
        (clipped.left - origin.0) as usize,
        (clipped.top - origin.1) as usize,
    );
    let mut out = vec![0u8; w * h * 4];
    for row in 0..h {
        let src = ((y0 + row) * img_w as usize + x0) * 4;
        out[row * w * 4..(row + 1) * w * 4].copy_from_slice(&image.bgra[src..src + w * 4]);
    }
    out.as_chunks_mut::<4>()
        .0
        .iter_mut()
        .for_each(|pixel| pixel[3] = 255);
    Some((clipped, out))
}

/// Creates a click-through layered window presenting `bgra` once at `clipped`
/// and stacks it right under `behind` (Dock / menu bar). Its pixels are pushed
/// to DWM before it becomes visible, so it never shows an unpainted frame.
fn create_cover(clipped: RECT, bgra: &[u8], behind: Option<HWND>) -> Option<CoverWindow> {
    static CLASS: OnceLock<bool> = OnceLock::new();
    let class = w!("MuelleShowDesktopCover");
    let w_px = clipped.right - clipped.left;
    let h_px = clipped.bottom - clipped.top;
    if w_px <= 0 || h_px <= 0 || bgra.len() != (w_px as usize) * (h_px as usize) * 4 {
        return None;
    }
    // SAFETY: Window registered and created on UI thread; destroyed on error
    // or by CoverWindow::drop.
    let hwnd = unsafe {
        let instance = GetModuleHandleW(None).ok()?;
        CLASS.get_or_init(|| {
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(wave_host_proc),
                hInstance: instance.into(),
                lpszClassName: class,
                ..Default::default()
            }) != 0
        });
        // Unlike thumbnail hosts, UpdateLayeredWindow windows do not set
        // WS_EX_NOREDIRECTIONBITMAP or SetLayeredWindowAttributes.
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class,
            w!(""),
            WS_POPUP,
            clipped.left,
            clipped.top,
            w_px,
            h_px,
            None,
            None,
            Some(instance.into()),
            None,
        )
        .ok()?;
        system::set_window_transitions(hwnd.0 as isize, false);
        hwnd
    };

    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w_px,
            biHeight: -h_px,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits: *mut c_void = ptr::null_mut();
    // SAFETY: DIB section owns w*h*4 bytes at `bits` until DeleteObject below.
    let presented = unsafe {
        let Ok(bitmap) = CreateDIBSection(
            None,
            &raw const info,
            DIB_RGB_COLORS,
            &raw mut bits,
            None,
            0,
        ) else {
            let _ = DestroyWindow(hwnd);
            return None;
        };
        let mut ok = false;
        if !bits.is_null() {
            ptr::copy_nonoverlapping(bgra.as_ptr(), bits.cast::<u8>(), bgra.len());
            let memory = CreateCompatibleDC(None);
            if !memory.is_invalid() {
                let previous = SelectObject(memory, bitmap.into());
                let pt_dst = POINT {
                    x: clipped.left,
                    y: clipped.top,
                };
                let size = SIZE { cx: w_px, cy: h_px };
                let pt_src = POINT { x: 0, y: 0 };
                let blend = BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: 255,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                };
                ok = UpdateLayeredWindow(
                    hwnd,
                    None,
                    Some(&raw const pt_dst),
                    Some(&raw const size),
                    Some(memory),
                    Some(&raw const pt_src),
                    COLORREF(0),
                    Some(&raw const blend),
                    ULW_ALPHA,
                )
                .is_ok();
                SelectObject(memory, previous);
                let _ = DeleteDC(memory);
            }
        }
        let _ = DeleteObject(bitmap.into());
        ok
    };
    if !presented {
        // SAFETY: Window we just created above.
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
        return None;
    }
    // SAFETY: Our own hidden window with pixels already assigned; showing and
    // stacking in one operation cannot expose an unpositioned frame.
    unsafe {
        if SetWindowPos(
            hwnd,
            Some(behind.unwrap_or(HWND_TOPMOST)),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
        )
        .is_err()
        {
            let _ = DestroyWindow(hwnd);
            return None;
        }
    }
    Some(CoverWindow { window: hwnd })
}

/// Restores original front-to-back Z order among the restored windows without
/// changing focus (`saved` is front-to-back).
fn stack_saved_order(saved: &[isize]) {
    // SAFETY: Window placement on live handles; closed ones skipped.
    unsafe {
        let mut previous = HWND_TOP;
        for &raw in saved {
            let hwnd = HWND(raw as *mut _);
            if !IsWindow(Some(hwnd)).as_bool() || is_iconic(raw) {
                continue;
            }
            if SetWindowPos(
                hwnd,
                Some(previous),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            )
            .is_ok()
            {
                previous = hwnd;
            }
        }
    }
}

fn focus_front_if_needed(saved: &[isize]) {
    if let Some(&front) = saved.first()
        && tracker::foreground_window() != front
    {
        launcher::activate(&[front]);
    }
}

impl ShowDesktopWave {
    /// Builds a wave for `saved_front_to_back` (topmost first). Windows that
    /// cannot animate (closed, fullscreen display, thumbnail failure) or fall
    /// beyond `MAX_ITEMS` are restored right away so none are ever stranded.
    fn new(
        app: &super::App,
        saved_front_to_back: &[isize],
        spots: &[SavedWindowSpot],
        duration: f32,
    ) -> Self {
        let mut hosts: Vec<HostWindow> = Vec::new();
        let mut items: Vec<WaveItem> = Vec::new();

        // Restore bottom-to-top: original Z order is rebuilt as windows come
        // back, and the front window lands last on top of the stack.
        let ordered: Vec<isize> = saved_front_to_back.iter().rev().copied().collect();
        for (index, hwnd) in ordered.iter().copied().enumerate() {
            if index >= MAX_ITEMS || !is_window(hwnd) {
                restore_async(hwnd);
                continue;
            }
            let fallback_whole = tracker::normal_rect(hwnd).unwrap_or(RECT {
                left: 100,
                top: 100,
                right: 900,
                bottom: 700,
            });
            let spot = spots
                .iter()
                .find(|spot| spot.hwnd == hwnd)
                .copied()
                .unwrap_or(SavedWindowSpot {
                    hwnd,
                    whole: fallback_whole,
                    work: monitor_work(fallback_whole),
                    maximized: false,
                });
            let to_whole = target_whole(&spot);
            let estimate_aspect = (to_whole.right - to_whole.left).max(1) as f32
                / (to_whole.bottom - to_whole.top).max(1) as f32;
            let Some((slot, behind, screen)) = app.wave_target_for(hwnd, to_whole, estimate_aspect)
            else {
                // Fullscreen app on that display (e.g. a game): never cover it.
                restore_async(hwnd);
                continue;
            };

            let host_index = match hosts.iter().position(|h| h.screen == screen) {
                Some(index) => index,
                None => {
                    let Some(window) = create_host(screen) else {
                        restore_async(hwnd);
                        continue;
                    };
                    hosts.push(HostWindow {
                        window,
                        screen,
                        origin: (screen.left, screen.top + 1),
                        behind,
                    });
                    hosts.len() - 1
                }
            };
            let host = &hosts[host_index];
            // SAFETY: Both handles live; failures handled by restoring directly.
            let Ok(thumbnail) =
                (unsafe { DwmRegisterThumbnail(host.window, HWND(hwnd as *mut _)) })
            else {
                restore_async(hwnd);
                continue;
            };
            // SAFETY: Registered just above.
            let source = unsafe { DwmQueryThumbnailSourceSize(thumbnail) }.unwrap_or(SIZE {
                cx: to_whole.right - to_whole.left,
                cy: to_whole.bottom - to_whole.top,
            });
            let aspect = if source.cx > 0 && source.cy > 0 {
                source.cx as f32 / source.cy as f32
            } else {
                estimate_aspect
            };
            let slot = app
                .wave_target_for(hwnd, to_whole, aspect)
                .map_or(slot, |(slot, _, _)| slot);
            let to_visual = thumbnail_rect(to_whole, (source.cx, source.cy));

            items.push(WaveItem {
                hwnd,
                thumbnail: Some(thumbnail),
                host_index,
                screen,
                to_whole,
                from: fit_aspect(slot, aspect),
                to: fit_aspect(to_visual, aspect),
                delay: (index as f32 * STAGGER_STEP).min(MAX_STAGGER),
                refined_target: false,
            });
        }

        let wave = Self {
            items,
            hosts,
            covers: Vec::new(),
            saved_front_to_back: saved_front_to_back.to_vec(),
            started: Instant::now(),
            duration: duration.max(0.45),
            arc: 28.0,
            settle_started: None,
            focused_front: false,
            retried_iconic: false,
            stacked: false,
        };
        // Set initial thumbnail destinations before any host becomes visible.
        for item in &wave.items {
            if let (Some(thumbnail), Some(host)) = (item.thumbnail, wave.hosts.get(item.host_index))
            {
                place_thumbnail(thumbnail, host.origin, item.from, true);
            }
        }
        for host in &wave.hosts {
            show_host(host.window, host.behind);
        }
        wave
    }

    fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Lands every window's static cover first, then restores the real windows
    /// underneath. Called once when all thumbnails reach their targets.
    fn begin_settle(&mut self) {
        for item in &mut self.items {
            if let (Some(thumbnail), Some(host)) = (item.thumbnail, self.hosts.get(item.host_index))
            {
                // SAFETY: Live thumbnail we registered; exact source size.
                if let Ok(size) = unsafe { DwmQueryThumbnailSourceSize(thumbnail) }
                    && size.cx > 0
                    && size.cy > 0
                {
                    item.to = thumbnail_rect(item.to_whole, (size.cx, size.cy));
                }
                place_thumbnail(thumbnail, host.origin, item.to, true);
            }
        }
        // Wait one DWM composition so every thumbnail is on screen at `item.to`
        // before reading those pixels from the screen.
        // SAFETY: DwmFlush is thread-safe and returns on error.
        unsafe {
            let _ = DwmFlush();
        }

        // One screen capture per involved monitor (not one per window), sliced
        // per window in memory so all covers share one coherent frame.
        let mut shots: Vec<(RECT, IconImage)> = Vec::new();
        for item in &self.items {
            if !shots.iter().any(|(s, _)| *s == item.screen)
                && let Some(image) = screen::capture(item.screen)
            {
                shots.push((item.screen, image));
            }
        }

        for item in &mut self.items {
            let mut covered = false;
            if let Some((_, image)) = shots.iter().find(|(s, _)| *s == item.screen)
                && let Some((clipped, bgra)) =
                    slice_sub_rect(image, (item.screen.left, item.screen.top), item.to)
            {
                let behind = self.hosts.get(item.host_index).and_then(|h| h.behind);
                if let Some(cover) = create_cover(clipped, &bgra, behind) {
                    self.covers.push(cover);
                    covered = true;
                }
            }
            if covered {
                // Static cover is already on screen; drop the live thumbnail so
                // the source's blank restore frames are never mirrored.
                if let Some(thumbnail) = item.thumbnail.take() {
                    // SAFETY: Released once, just removed from `item`.
                    unsafe {
                        let _ = DwmUnregisterThumbnail(thumbnail);
                    }
                }
            } else if let (Some(thumbnail), Some(host)) =
                (item.thumbnail, self.hosts.get(item.host_index))
            {
                // Fallback only if screen capture failed for this item.
                place_thumbnail(thumbnail, host.origin, item.to, true);
            }
            system::set_window_transitions(item.hwnd, false);
            restore_async(item.hwnd);
        }
        self.settle_started = Some(Instant::now());
    }

    /// Advances the flight and handover by one tick; `true` when done.
    fn step(&mut self) -> bool {
        let Some(settle_start) = self.settle_started else {
            let elapsed = self.started.elapsed().as_secs_f32();
            let mut all_landed = !self.items.is_empty();
            for item in &mut self.items {
                let Some(host) = self.hosts.get(item.host_index) else {
                    continue;
                };
                let Some(thumbnail) = item.thumbnail else {
                    continue;
                };
                let local = ((elapsed - item.delay) / self.duration).clamp(0.0, 1.0);
                if local < 1.0 {
                    all_landed = false;
                }
                if local >= 0.35 && !item.refined_target {
                    item.refined_target = true;
                    // SAFETY: Live thumbnail we registered.
                    if let Ok(size) = unsafe { DwmQueryThumbnailSourceSize(thumbnail) }
                        && size.cx > 0
                        && size.cy > 0
                    {
                        item.to = thumbnail_rect(item.to_whole, (size.cx, size.cy));
                    }
                }
                let rect = if local >= 1.0 {
                    item.to
                } else {
                    wave_rect(item.from, item.to, ease_out_cubic(local), self.arc)
                };
                place_thumbnail(thumbnail, host.origin, rect, true);
            }
            if all_landed {
                self.begin_settle();
            }
            return false;
        };

        // Settling: static covers hold the frozen image while real windows
        // restore and paint underneath.
        let e = settle_start.elapsed();
        for item in &self.items {
            if let (Some(thumbnail), Some(host)) = (item.thumbnail, self.hosts.get(item.host_index))
            {
                place_thumbnail(thumbnail, host.origin, item.to, true);
            }
        }
        if !self.focused_front && e >= Duration::from_millis(60) {
            self.focused_front = true;
            if foreground_allows_focus(&self.saved_front_to_back) {
                focus_front_if_needed(&self.saved_front_to_back);
            }
        }
        if !self.retried_iconic && e >= Duration::from_millis(160) {
            self.retried_iconic = true;
            for item in &self.items {
                if is_iconic(item.hwnd) {
                    // Elevated or busy app ignored SW_SHOWNOACTIVATE: use the
                    // shell activation path (SwitchToThisWindow fallback).
                    launcher::activate(&[item.hwnd]);
                }
            }
        }
        if !self.stacked && e >= Duration::from_millis(210) {
            self.stacked = true;
            stack_saved_order(&self.saved_front_to_back);
        }
        let all_back = self.items.iter().all(|item| !is_iconic(item.hwnd));
        e >= SETTLE_DURATION && (all_back || e >= SETTLE_HARD_LIMIT)
    }
}

impl super::App {
    /// Show Desktop button on the menu bar: first click minimizes everything;
    /// clicking again while those windows are still minimized flies them all
    /// back to where they were.
    pub(super) fn toggle_show_desktop(&mut self) -> Result<()> {
        // Clicked again mid-restore: hand every window back immediately so
        // nothing is left half-animated or still minimized.
        if self.show_desktop_wave.is_some() {
            return self.finish_show_desktop_wave(true);
        }

        let saved: Vec<isize> = self
            .show_desktop_saved
            .iter()
            .copied()
            .filter(|&hwnd| is_window(hwnd))
            .collect();
        if all_saved_minimized(&saved, is_iconic) {
            self.show_desktop_saved.clear();
            self.show_desktop_spots
                .retain(|spot| saved.contains(&spot.hwnd));

            // Leftover minimize flights/stand-ins must not paint over our wave.
            self.flights.clear();
            crate::flight::stand_in::stand_down();
            power::set_thread_efficiency(false);

            let duration = self.config.genie_speed.seconds().max(0.45);
            let wave = ShowDesktopWave::new(self, &saved, &self.show_desktop_spots, duration);
            let finished = wave.is_empty();
            self.show_desktop_wave = Some(wave);
            if finished {
                return self.finish_show_desktop_wave(false);
            }
            // SAFETY: Timer on our own input window, killed in finish.
            unsafe {
                let _ = windows::Win32::UI::WindowsAndMessaging::SetTimer(
                    Some(self.input),
                    super::SHOW_DESKTOP_TIMER,
                    TICK_MS,
                    None,
                );
            }
            return self.step_show_desktop_restore();
        }

        // Minimize everything currently showing on the desktop.
        self.show_desktop_saved.clear();
        self.show_desktop_spots.clear();
        let targets: Vec<isize> = self
            .windows
            .iter()
            .filter(|window| {
                !window.minimized
                    && !is_iconic(window.hwnd)
                    && unsafe { IsWindowVisible(HWND(window.hwnd as *mut _)) }.as_bool()
                    && !tracker::is_cloaked(HWND(window.hwnd as *mut _))
            })
            .map(|window| window.hwnd)
            .collect();
        if targets.is_empty() {
            return Ok(());
        }
        for &hwnd in &targets {
            let Some((whole, maximized)) = tracker::screen_rect(hwnd) else {
                continue;
            };
            let work = system::monitor_at(rect_center_point(whole)).map_or_else(
                || monitor_work(whole),
                |m| RECT {
                    left: m.work_left,
                    top: m.work_top,
                    right: m.work_right,
                    bottom: m.work_bottom,
                },
            );
            self.show_desktop_spots.push(SavedWindowSpot {
                hwnd,
                whole,
                work,
                maximized,
            });
        }
        self.show_desktop_saved = targets.clone();
        // Muelle's minimize hook and Genie handle the minimize side.
        launcher::minimize(&targets);
        Ok(())
    }

    pub(super) fn step_show_desktop_restore(&mut self) -> Result<()> {
        if self.show_desktop_wave.is_none() {
            // SAFETY: Our own timer; ignore failure if already gone.
            unsafe {
                let _ = KillTimer(Some(self.input), super::SHOW_DESKTOP_TIMER);
            }
            return Ok(());
        }
        // Temporarily take ownership so timer/re-entrant calls during finish
        // see `None` rather than a half-dropped wave.
        let Some(mut wave) = self.show_desktop_wave.take() else {
            return Ok(());
        };
        let done = wave.step();
        self.show_desktop_wave = Some(wave);
        if done {
            return self.finish_show_desktop_wave(false);
        }
        Ok(())
    }

    fn finish_show_desktop_wave(&mut self, immediate: bool) -> Result<()> {
        // SAFETY: Our own timer on our own window.
        unsafe {
            let _ = KillTimer(Some(self.input), super::SHOW_DESKTOP_TIMER);
        }
        let saved: Vec<isize> = self
            .show_desktop_saved
            .iter()
            .copied()
            .filter(|&hwnd| is_window(hwnd))
            .collect();
        if immediate {
            for &hwnd in saved.iter().rev() {
                if is_iconic(hwnd) {
                    // Shell activation path restores stubborn windows too.
                    launcher::activate(&[hwnd]);
                }
            }
            drop(self.show_desktop_wave.take());
            if foreground_allows_focus(&saved) {
                focus_front_if_needed(&saved);
            }
        } else {
            for &hwnd in saved.iter().rev() {
                restore_async(hwnd);
            }
            // Static covers are still in `self.show_desktop_wave` (on screen):
            // align Z order and focus once underneath them, then lift covers
            // in one go so nothing repaints in view.
            if foreground_allows_focus(&saved) {
                focus_front_if_needed(&saved);
            }
            stack_saved_order(&saved);
            drop(self.show_desktop_wave.take());
        }
        self.show_desktop_saved.clear();
        self.show_desktop_spots.clear();

        if !self.is_animating() {
            power::set_thread_efficiency(true);
        }
        self.sync()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restores_only_when_saved_windows_still_all_minimized() {
        assert!(!all_saved_minimized(&[], |_| true));
        assert!(all_saved_minimized(&[11, 22, 33], |hwnd| hwnd != 0));
        assert!(!all_saved_minimized(&[11, 22, 33], |hwnd| hwnd != 22));
    }

    #[test]
    fn ease_out_cubic_is_monotonic_and_hits_endpoints() {
        assert!((ease_out_cubic(0.0) - 0.0).abs() < f32::EPSILON);
        assert!((ease_out_cubic(1.0) - 1.0).abs() < f32::EPSILON);
        assert!((ease_out_cubic(0.5) - 0.875).abs() < 1e-5);
        let mut prev = -1.0f32;
        for step in 0..=100 {
            let value = ease_out_cubic(step as f32 / 100.0);
            assert!(value >= prev);
            prev = value;
        }
    }

    #[test]
    fn wave_rect_starts_small_lands_exact_and_keeps_aspect() {
        let from = RECT {
            left: 400,
            top: 1000,
            right: 460,
            bottom: 1037,
        };
        let to = RECT {
            left: 120,
            top: 80,
            right: 1320,
            bottom: 818,
        };
        assert_eq!(wave_rect(from, to, 0.0, 28.0), from);
        assert_eq!(wave_rect(from, to, 1.0, 28.0), to);
        let aspect = (to.right - to.left) as f32 / (to.bottom - to.top) as f32;
        let mid = wave_rect(from, to, 0.4, 28.0);
        let mid_aspect = (mid.right - mid.left) as f32 / (mid.bottom - mid.top) as f32;
        assert!(
            (mid_aspect - aspect).abs() < 0.03,
            "aspect drifted: {mid_aspect} vs {aspect}"
        );
        assert!(mid.right - mid.left > from.right - from.left);
        assert!(mid.bottom < from.bottom);
    }

    #[test]
    fn thumbnail_rect_strips_invisible_borders_symmetrically() {
        let whole = RECT {
            left: -8,
            top: -8,
            right: 1928,
            bottom: 1048,
        };
        let shown = thumbnail_rect(whole, (1920, 1040));
        assert_eq!(
            shown,
            RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1040,
            }
        );
        // Unknown source size falls back to `whole` instead of a bogus rect.
        assert_eq!(thumbnail_rect(whole, (0, 0)), whole);
    }

    #[test]
    fn slice_sub_rect_crops_rows_and_forces_opaque() {
        // 3x3 image with distinct first byte per pixel, alpha = 0 from backend.
        let mut bgra = Vec::new();
        for i in 0u8..9 {
            bgra.extend_from_slice(&[i * 10, i, 0, 0]);
        }
        let image = IconImage {
            width: 3,
            height: 3,
            bgra,
        };
        let rect = RECT {
            left: 101,
            top: 101,
            right: 103,
            bottom: 103,
        };
        // Image origin at (100, 100): 2x2 block at rows 1..3, cols 1..3.
        let Some((clipped, out)) = slice_sub_rect(&image, (100, 100), rect) else {
            panic!("slice inside the image must succeed");
        };
        assert_eq!(clipped.left, 101);
        assert_eq!(clipped.top, 101);
        assert_eq!(out.len(), 2 * 2 * 4);
        assert_eq!(&out[0..4], &[40, 4, 0, 255]);
        assert_eq!(&out[4..8], &[50, 5, 0, 255]);
        assert_eq!(&out[8..12], &[70, 7, 0, 255]);
        assert_eq!(&out[12..16], &[80, 8, 0, 255]);

        // Rect outside the capture is rejected rather than panicking.
        let outside = RECT {
            left: 500,
            top: 500,
            right: 600,
            bottom: 600,
        };
        assert!(slice_sub_rect(&image, (100, 100), outside).is_none());
    }
}
