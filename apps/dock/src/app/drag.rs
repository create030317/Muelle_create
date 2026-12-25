//! Icon reordering and OLE file drops, including spring-loaded activation.

use std::time::Instant;

use anyhow::Result;
use muelle_core::{bounce, layout::Rect, magnify::magnify, roster::is_separator_id};
use muelle_shell::{
    files, pins,
    tracker::{self, normalize_id},
};
use windows::Win32::{
    Foundation::{LPARAM, POINT, RECT, WPARAM},
    System::Ole::{DROPEFFECT, DROPEFFECT_LINK, DROPEFFECT_NONE},
    UI::{
        Input::KeyboardAndMouse::{GetAsyncKeyState, GetCapture, ReleaseCapture, VK_ESCAPE},
        WindowsAndMessaging::{
            GetCursorPos, GetSystemMetrics, KillTimer, PostMessageW, SM_CXDRAG, SetTimer,
        },
    },
};

use super::{
    App, DRAG_TIMER, DROP_RUN, Dragging, DropAction, HIDE_DELAY_MS, HIDE_TIMER, MERGE_SIDE,
    Outside, REMOVE_DISTANCE, Role, SPRING_DELAY_MS, SPRING_TIMER,
    input::{group_is_foreground, primary_button_down},
    preferences::{explorer_id, save_settings},
    window_of,
};

pub(super) fn group_drop_contains(rect: &Rect, x: f32, y: f32) -> bool {
    let side = rect.width * MERGE_SIDE;
    x >= rect.x + side && x <= rect.x + rect.width - side && y >= rect.y && y < rect.y + rect.height
}

/// Dragging a single app or shortcut onto the dock pins it at the cursor
/// rather than passing the executable as a document to another app, while
/// keeping Trash and folder targets intact.
fn should_pin_over_role(role: Role, has_incoming_pin: bool) -> bool {
    has_incoming_pin && !matches!(role, Role::Trash | Role::Folder | Role::PinnedFolder)
}

impl App {
    /// Starts a drag once the cursor moves past the system drag threshold.
    /// Returns `true` while a drag is in progress.
    pub(super) fn update_drag(&mut self, point: POINT) -> bool {
        if self.drag.is_none()
            && let Some(press) = self.press.as_ref().filter(|press| press.draggable)
            && primary_button_down()
        {
            // SAFETY: Read-only query.
            let threshold = unsafe { GetSystemMetrics(SM_CXDRAG) }.max(1);
            if (point.x - press.at.x).abs() > threshold || (point.y - press.at.y).abs() > threshold
            {
                let id = press.id.clone();
                // A picker the press left open goes once the icon is dragged.
                self.close_preview();
                self.drag = Some(Dragging {
                    id,
                    point,
                    removing: false,
                    merge: None,
                    from_group: false,
                    target_display: None,
                });
            }
        }
        self.drag.is_some()
    }

    /// Moves the dragged icon and reorders apps live.
    /// Held over the middle of another pinned app or a group, the dragged
    /// app would join it in a group instead (see `MERGE_SIDE`).
    pub(super) fn drag_to(&mut self, point: POINT) -> Result<()> {
        // Over another display's Dock: the app moves there when released.
        let over = self.display_dock_under(point);
        let main_screen = self.stage.as_ref().map(|stage| stage.key.screen);
        let custom_pins = main_screen
            .filter(|screen| self.has_custom_pins(Some(*screen)))
            .map(|screen| self.pinned_for(screen));
        let roster = &self.roster;
        let is_pinned_here = |item: &str| match &custom_pins {
            Some(list) => roster.display_pins_contain(list, item),
            None => roster.is_pinned(item),
        };
        let (Some(stage), Some(drag)) = (&self.stage, &mut self.drag) else {
            return Ok(());
        };
        drag.point = point;
        if let Some(ghost) = &self.ghost {
            ghost.move_to(point);
        }
        if let Some(screen) = over {
            drag.target_display = Some(screen);
            drag.removing = false;
            drag.merge = None;
            return self.render();
        }
        drag.target_display = None;
        let id = drag.id.clone();
        let pinned = is_pinned_here(&id);
        let group = self.roster.is_group(&id);
        let separator = is_separator_id(&id);
        // How far the pointer is from the dock, away from the screen edge.
        let (_, across) = stage.to_dock(point);
        let above = across < -stage.icon * (stage.magnifier.max_scale - 1.0 + REMOVE_DISTANCE);
        // A group never leaves the dock this way (it can be ungrouped from
        // its menu), and an app taken out of a group stays in the dock,
        // where it was last placed, wherever it is released.
        drag.removing = pinned && above && !group && !drag.from_group;
        drag.merge = None;
        if drag.removing || (above && drag.from_group) {
            return self.render();
        }

        let state = magnify(
            &stage.layout,
            self.cursor,
            self.amount.value,
            &stage.magnifier,
        );
        let explorer = explorer_id();
        let rise = stage.icon * (stage.magnifier.max_scale - 1.0);
        let in_dock = across >= -rise;
        if !group && !separator && in_dock {
            drag.merge = self
                .entries
                .iter()
                .zip(&state.rects)
                .find(|(entry, rect)| {
                    matches!(entry.role, Role::App | Role::Group)
                        && entry.id.as_ref().is_some_and(|other| {
                            *other != id && *other != explorer && roster.is_pinned(other)
                        })
                        && group_drop_contains(rect, self.cursor, across)
                })
                .and_then(|(entry, _)| entry.id.clone());
            if drag.merge.is_some() {
                return self.render();
            }
        }

        let mut before = None;
        let mut pinned_end = f32::MIN;
        let mut running_before = None;
        let mut running_end = f32::MIN;
        for (entry, rect) in self.entries.iter().zip(&state.rects) {
            let Some(other) = entry.id.as_deref() else {
                continue;
            };
            if !matches!(entry.role, Role::App | Role::Group | Role::Separator) {
                continue;
            }
            let ahead = rect.x + rect.width / 2.0 > self.cursor;
            if is_pinned_here(other) {
                if other != id {
                    pinned_end = rect.x + rect.width;
                    if other != explorer && ahead && before.is_none() {
                        before = Some(other);
                    }
                }
            } else if entry.running {
                running_end = rect.x + rect.width;
                if other != id && ahead && running_before.is_none() {
                    running_before = Some(other);
                }
            }
        }
        if !pinned {
            if !in_dock {
                return self.render();
            }
            // Moving among open apps keeps the icon unpinned. Explorer still
            // marks the end of the pinned section when it is the only pin.
            if before.is_none() && self.cursor > pinned_end + stage.gap {
                if self.cursor <= running_end + stage.gap
                    && self.roster.move_running_before(&id, running_before)
                {
                    return self.refresh();
                }
                return self.render();
            }
        }

        if let Some(main_screen) = main_screen.filter(|_| custom_pins.is_some()) {
            let list = self.pinned_for(main_screen);
            let current = list
                .iter()
                .position(|item| item == &id)
                .and_then(|index| list.get(index + 1))
                .map(String::as_str);
            if current == before {
                return self.render();
            }
            let mut next = list;
            self.roster.display_pins_pin_before(&mut next, &id, before);
            self.store_pins_for_screen(main_screen, next);
            save_settings(&self.roster, &self.config);
            return self.refresh();
        }

        let list = self.roster.pinned();
        let current = list
            .iter()
            .position(|pinned| *pinned == id)
            .map(|index| list.get(index + 1).map(String::as_str));
        if current == Some(before) {
            return self.render();
        }
        self.roster.pin_before(&id, before);
        self.refresh()
    }

    /// A drag over another display's Dock: it takes the drop, and the
    /// app under the pointer is pinned on that display alone.
    pub(super) fn on_drag_enter_on(
        &mut self,
        screen: RECT,
        incoming: Vec<String>,
        point: POINT,
    ) -> Result<DROPEFFECT> {
        let pin = dropped_pin(&incoming);
        Ok(self.drop_effect_on(screen, point, pin.is_some()))
    }

    pub(super) fn on_drag_over_on(&mut self, screen: RECT, point: POINT) -> Result<DROPEFFECT> {
        Ok(self.drop_effect_on(screen, point, true))
    }

    pub(super) fn on_drag_leave_on(&mut self, _screen: RECT) {}

    /// What is dropped on another display's Dock is pinned on that display
    /// alone: it leaves the shared list and joins that display's own, so the
    /// two Docks can show different apps.
    pub(super) fn on_drop_on_display(
        &mut self,
        screen: RECT,
        files: Vec<String>,
        point: POINT,
    ) -> Result<DROPEFFECT> {
        let Some(id) = dropped_pin(&files) else {
            return Ok(DROPEFFECT_NONE);
        };
        if !self.over_display_dock(screen, point) {
            return Ok(DROPEFFECT_NONE);
        }
        self.pin_on_display(screen, id, None)?;
        Ok(DROPEFFECT_LINK)
    }

    /// Whether `point` is over the Dock of `screen`.
    fn over_display_dock(&self, screen: RECT, point: POINT) -> bool {
        let Some(stage) = self
            .dock_mirrors
            .iter()
            .find(|mirror| mirror.screen == screen)
            .and_then(|mirror| mirror.stage.as_ref())
        else {
            return false;
        };
        let (along, across) = stage.to_dock(point);
        along >= 0.0
            && along < stage.layout.width
            && across >= -stage.icon
            && across < stage.layout.height
    }

    /// The drop effect a drag over that display's Dock gets.
    fn drop_effect_on(&self, screen: RECT, point: POINT, pinnable: bool) -> DROPEFFECT {
        if pinnable && self.over_display_dock(screen, point) {
            DROPEFFECT_LINK
        } else {
            DROPEFFECT_NONE
        }
    }

    /// Pins `id` on `target`'s own list, seeded from what that Dock already
    /// shows so a first custom entry never wipes its shared pins. External
    /// drops pass `move_from = None` and never unpin other displays; a drag
    /// from another Dock passes its source screen to move the pin over.
    fn pin_on_display(&mut self, target: RECT, id: String, move_from: Option<RECT>) -> Result<()> {
        let mut target_list = self.pinned_for(target);
        if !target_list.iter().any(|item| item == &id) {
            self.roster.display_pins_pin(&mut target_list, &id);
        }
        self.store_pins_for_screen(target, target_list);

        // Groups keep their membership metadata in the roster; copy a group
        // reference rather than dissolving it globally.
        if let Some(source) = move_from.filter(|source| *source != target)
            && !self.roster.is_group(&id)
            && !is_separator_id(&id)
        {
            if self.has_custom_pins(Some(source)) {
                let mut source_list = self.pinned_for(source);
                if self.roster.display_pins_unpin(&mut source_list, &id) {
                    self.store_pins_for_screen(source, source_list);
                }
            } else if self.roster.is_pinned(&id) {
                self.roster.unpin(&id);
            }
        }
        save_settings(&self.roster, &self.config);
        self.refresh()
    }

    /// Removes `id` from the main Dock's own custom list when it has one.
    /// Returns `false` when the main Dock follows the shared list (or `id` is
    /// not in its custom list), so callers fall back to the shared roster.
    fn unpin_custom_pin_on_main(&mut self, id: &str) -> bool {
        let Some(screen) = self.stage.as_ref().map(|stage| stage.key.screen) else {
            return false;
        };
        if !self.has_custom_pins(Some(screen)) {
            return false;
        }
        let mut list = self.pinned_for(screen);
        if !self.roster.display_pins_unpin(&mut list, id) {
            return false;
        }
        self.store_pins_for_screen(screen, list)
    }

    /// Hover driven by a drag from another app: OLE takes the mouse, so the
    /// dock gets no WM_MOUSEMOVE meanwhile.
    pub(super) fn hover_at(&mut self, point: POINT) -> Result<()> {
        let Some(stage) = &self.stage else {
            return Ok(());
        };
        self.cursor = stage.to_dock(point).0;
        if !self.hovering {
            self.hovering = true;
            self.amount.target = 1.0;
            self.slide.target = 0.0;
            self.last_frame = Instant::now();
            self.place_windows()?;
        }
        self.render()
    }

    pub(super) fn drop_action(&self) -> DropAction {
        if let Some(view) = &self.group_view
            && let Ok(Some((id, _))) = view.item_at_cursor()
            && (tracker::is_program(&id)
                || muelle_shell::browser_profiles::is_profile(&id)
                || tracker::is_shortcut(&id)
                || pins::launch_target(&id).is_some())
        {
            return DropAction::OpenWith(id);
        }
        let Some(stage) = &self.stage else {
            return DropAction::Nothing;
        };
        let state = magnify(
            &stage.layout,
            self.cursor,
            self.amount.value,
            &stage.magnifier,
        );
        let target = state
            .icon_at(&stage.layout, self.cursor, stage.gap)
            .and_then(|index| self.entries.get(index));
        let Some(entry) = target else {
            return self.pin_action(&state);
        };
        let Some(id) = entry.id.clone() else {
            return self.pin_action(&state);
        };
        match entry.role {
            role if should_pin_over_role(role, self.incoming_pin.is_some()) => {
                self.pin_action(&state)
            }
            Role::App
                if tracker::is_program(&id)
                    || muelle_shell::browser_profiles::is_profile(&id)
                    || tracker::is_shortcut(&id)
                    || pins::launch_target(&id).is_some() =>
            {
                DropAction::OpenWith(id)
            }
            Role::Trash => DropAction::Recycle,
            Role::Folder | Role::PinnedFolder
                if !self
                    .incoming
                    .iter()
                    .any(|file| file.eq_ignore_ascii_case(&id)) =>
            {
                DropAction::Transfer {
                    copy: !self
                        .incoming
                        .iter()
                        .all(|file| files::same_volume(file, &id)),
                    folder: id,
                }
            }
            // The user arranges the shortcuts folder in Explorer.
            Role::App
            | Role::Folder
            | Role::PinnedFolder
            | Role::Group
            | Role::Start
            | Role::Window
            | Role::Shortcuts
            | Role::Separator => DropAction::Nothing,
        }
    }

    /// A single app or shortcut dropped between icons is pinned there.
    pub(super) fn pin_action(&self, state: &muelle_core::magnify::Magnified) -> DropAction {
        if let Some(folder) = self.incoming_folder.clone()
            && self.pinned_folder(&folder).is_none()
        {
            return DropAction::PinFolder(folder);
        }
        let Some(id) = self.incoming_pin.clone() else {
            return DropAction::Nothing;
        };
        let explorer = explorer_id();
        let before = self
            .entries
            .iter()
            .zip(&state.rects)
            .find(|(entry, rect)| {
                matches!(entry.role, Role::App | Role::Group | Role::Separator)
                    && entry.id.as_ref().is_some_and(|other| {
                        *other != explorer && *other != id && self.roster.is_pinned(other)
                    })
                    && rect.x + rect.width / 2.0 > self.cursor
            })
            .and_then(|(entry, _)| entry.id.clone());
        DropAction::Pin { id, before }
    }

    pub(super) fn on_drag_enter(
        &mut self,
        incoming: Vec<String>,
        point: POINT,
    ) -> Result<DROPEFFECT> {
        self.close_preview();
        // What a single dropped app or shortcut would pin, worked out once:
        // drag-over runs on every mouse move, and reading a shortcut is a
        // COM call and a disk read.
        self.incoming_pin = match incoming.as_slice() {
            [file] if tracker::is_shortcut(file) => {
                pins::dropped_shortcut_id(std::path::Path::new(file))
            }
            [file] => Some(normalize_id(file)).filter(|id| id.ends_with(".exe")),
            _ => None,
        };
        self.incoming_folder = match incoming.as_slice() {
            [file] if std::path::Path::new(file).is_dir() => {
                super::folders::normalize_folder_path(file)
            }
            _ => None,
        };
        self.incoming = incoming;
        self.drag_over = true;
        self.on_drag_over(point)
    }

    pub(super) fn on_drag_over(&mut self, point: POINT) -> Result<DROPEFFECT> {
        self.hover_at(point)?;
        if self.spring_opened_group {
            let over_group = self.group_view.as_ref().is_some_and(|v| v.contains(point));
            let over_dock = self.stage.as_ref().is_some_and(|stage| {
                let dock_point = stage.to_dock(point);
                dock_point.0 >= 0.0
                    && dock_point.0 < stage.layout.width
                    && dock_point.1 >= -stage.icon
                    && dock_point.1 < stage.layout.height
            });
            if !over_group && !over_dock {
                self.spring_opened_group = false;
                self.close_group_view();
            }
        }
        self.aim_spring();
        Ok(self.drop_action().effect())
    }

    pub(super) fn on_drag_leave(&mut self) -> Result<()> {
        self.incoming.clear();
        self.incoming_pin = None;
        self.incoming_folder = None;
        self.end_drag_over();
        self.on_mouse_leave()
    }

    pub(super) fn end_drag_over(&mut self) {
        self.drag_over = false;
        if self.spring.take().is_some() {
            // SAFETY: Our own timer on our own window.
            unsafe {
                let _ = KillTimer(Some(self.input), SPRING_TIMER);
            }
        }
        if self.spring_opened_group {
            self.spring_opened_group = false;
            self.close_group_view();
        }
    }

    /// The entry under a drag that can spring open: an app with windows,
    /// a minimized window's thumbnail, or a group of pinned apps.
    pub(super) fn spring_target(&self) -> Option<String> {
        if self.incoming_pin.is_some() {
            return None;
        }
        if let Some(view) = &self.group_view
            && let Ok(Some((id, _))) = view.item_at_cursor()
            && !self.windows_of(&id).is_empty()
        {
            return Some(id);
        }
        let entry = self.hovered.and_then(|index| self.entries.get(index))?;
        let id = entry.id.clone()?;
        match entry.role {
            Role::App if !self.windows_of(&id).is_empty() => Some(id),
            Role::Window => Some(id),
            Role::Group => Some(id),
            _ => None,
        }
    }

    /// Starts the spring delay when the drag moves onto another entry; the
    /// delay restarts on each new entry, so sweeping across the dock opens
    /// nothing.
    pub(super) fn aim_spring(&mut self) {
        let target = self.spring_target();
        if target == self.spring {
            return;
        }
        // SAFETY: Our own timer on our own window; setting it again restarts it.
        unsafe {
            if target.is_some() {
                SetTimer(Some(self.input), SPRING_TIMER, SPRING_DELAY_MS, None);
            } else {
                let _ = KillTimer(Some(self.input), SPRING_TIMER);
            }
        }
        self.spring = target;
    }

    /// The drag rested on an app, a minimized window, or a group:
    /// - For a group: unfolds its member apps.
    /// - For a window: restores it to the front.
    /// - For an app: brings its windows to the front under the pointer so the drop
    ///   lands in the app; or cycles to the next window if already foreground.
    pub(super) fn spring_open(&mut self) -> Result<Option<Outside>> {
        // SAFETY: Our own timer on our own window.
        unsafe {
            let _ = KillTimer(Some(self.input), SPRING_TIMER);
        }
        if !self.drag_over || self.spring_target() != self.spring {
            return Ok(None);
        }
        let Some(id) = self.spring.clone() else {
            return Ok(None);
        };
        if let Some(view) = &self.group_view
            && let Ok(Some((item_id, _))) = view.item_at_cursor()
            && item_id == id
        {
            let windows = self.windows_of(&id);
            if windows.is_empty() {
                return Ok(None);
            }
            self.start_bounce(id.clone(), Some(bounce::HOP_SECONDS));
            return Ok(self.activating(windows));
        }
        let Some(entry) = self.hovered.and_then(|index| self.entries.get(index)) else {
            return Ok(None);
        };
        match entry.role {
            Role::Group => {
                self.start_bounce(id.clone(), Some(bounce::HOP_SECONDS));
                self.spring_opened_group = true;
                self.open_group_view(&id)?;
                Ok(None)
            }
            Role::Window => {
                let Some(hwnd) = window_of(&id) else {
                    return Ok(None);
                };
                self.start_bounce(id.clone(), Some(bounce::HOP_SECONDS));
                Ok(self.activating(vec![hwnd]))
            }
            Role::App => {
                let windows = self.windows_of(&id);
                if windows.is_empty() {
                    return Ok(None);
                }
                let foreground = tracker::foreground_window();
                let target_windows = if group_is_foreground(&windows, foreground) {
                    if windows.len() <= 1 {
                        return Ok(None);
                    }
                    let pos = windows.iter().position(|&w| w == foreground).unwrap_or(0);
                    let next = windows[(pos + 1) % windows.len()];
                    unsafe {
                        SetTimer(Some(self.input), SPRING_TIMER, SPRING_DELAY_MS, None);
                    }
                    vec![next]
                } else {
                    windows
                };
                self.start_bounce(id.clone(), Some(bounce::HOP_SECONDS));
                Ok(self.activating(target_windows))
            }
            _ => Ok(None),
        }
    }

    pub(super) fn on_drop(&mut self, point: POINT) -> Result<DROPEFFECT> {
        self.hover_at(point)?;
        let action = self.drop_action();
        let effect = action.effect();
        let files = std::mem::take(&mut self.incoming);
        self.incoming_pin = None;
        self.incoming_folder = None;
        self.end_drag_over();
        self.pending_drop = match action {
            DropAction::Nothing => None,
            DropAction::OpenWith(app) => {
                self.start_bounce(app.clone(), None);
                Some(Outside::OpenWith(app, files))
            }
            DropAction::Recycle => Some(Outside::Recycle(files)),
            DropAction::Transfer { folder, copy } => Some(Outside::Transfer {
                folder,
                files,
                copy,
            }),
            DropAction::Pin { id, before } => {
                // A dropped shortcut that is needed to open the app (it has
                // arguments, or opens a script) is kept as Muelle's own copy,
                // so the pin keeps working if the original is deleted.
                let id = match files.first() {
                    Some(file) if tracker::is_shortcut(file) => {
                        pins::keep_shortcut(std::path::Path::new(file))
                    }
                    _ => Some(id),
                };
                if let Some(id) = id {
                    self.icons.invalidate(&id);
                    self.roster.pin_before(&id, before.as_deref());
                    save_settings(&self.roster, &self.config);
                    self.refresh()?;
                }
                None
            }
            DropAction::PinFolder(folder) => {
                self.pin_folder(folder)?;
                None
            }
        };
        if self.pending_drop.is_some() {
            // SAFETY: Posting a message to our own window.
            unsafe {
                let _ = PostMessageW(Some(self.input), DROP_RUN, WPARAM(0), LPARAM(0));
            }
        }
        // The mouse is still over the dock; the next WM_MOUSEMOVE starts a
        // tracked hover again.
        self.on_mouse_leave()?;
        Ok(effect)
    }

    pub(super) fn on_release(&mut self) -> Result<Option<Outside>> {
        let press = self.press.take();
        // Sample the release position too: the final WM_MOUSEMOVE can be
        // coalesced or delivered to another window outside this dock.
        let positioned = if self.drag.is_some() {
            self.on_mouse_move()
        } else {
            Ok(())
        };
        let drag = self.drag.take();
        self.ghost = None;
        self.stop_drag_input();
        positioned?;
        let Some(drag) = drag else {
            // A late button-up after polling/cancellation must never launch
            // an app, nor should releasing over a different icon.
            if let Some(press) = press {
                return self.on_click(&press.id);
            }
            return Ok(None);
        };
        if let Some(target) = &drag.merge {
            self.roster.group_with(&drag.id, target);
        } else if drag.removing {
            if !self.unpin_custom_pin_on_main(&drag.id) {
                self.roster.unpin(&drag.id);
                pins::forget_shortcut(&drag.id);
            }
        } else if let Some(screen) = drag.target_display {
            // Released over another display's Dock: move it from the source
            // Dock's own list into that display's list.
            let source = self.stage.as_ref().map(|stage| stage.key.screen);
            self.pin_on_display(screen, drag.id.clone(), source)?;
            self.leave_if_outside(drag.point)?;
            self.render()?;
            return Ok(None);
        }
        // The drag may have left two separators side by side.
        self.roster.tidy_separators();
        save_settings(&self.roster, &self.config);
        self.refresh()?;
        self.leave_if_outside(drag.point)?;
        self.after_group_drag(&drag)?;
        // The order may already match the live drag. Repaint anyway so the
        // icon settles into its slot even if the pointer stops moving.
        self.render()?;
        Ok(None)
    }

    /// Capture can be lost mid-drag (Alt+Tab, a system dialog): keep the order
    /// reached so far.
    pub(super) fn cancel_drag(&mut self) -> Result<()> {
        self.press = None;
        self.group_was_open = None;
        self.folder_stack_was_open = None;
        self.ghost = None;
        self.stop_drag_input();
        let Some(drag) = self.drag.take() else {
            return Ok(());
        };
        self.roster.tidy_separators();
        save_settings(&self.roster, &self.config);
        self.leave_if_outside(drag.point)?;
        self.after_group_drag(&drag)?;
        self.render()
    }

    pub(super) fn stop_drag_input(&self) {
        // Never release capture now held by a menu or a different popup.
        // SAFETY: Our timer and the current thread's capture window.
        unsafe {
            let _ = KillTimer(Some(self.input), DRAG_TIMER);
            // The hide delay may have expired while a press held the dock
            // open. Resume it once capture/polling ends, including cancellation.
            if self.config.hides_automatically() && !self.hovering {
                SetTimer(Some(self.input), HIDE_TIMER, HIDE_DELAY_MS, None);
            }
            if GetCapture() == self.input {
                let _ = ReleaseCapture();
            }
        }
    }

    pub(super) fn poll_drag(&mut self) -> Result<Option<Outside>> {
        if self.press.is_none() && self.drag.is_none() {
            self.stop_drag_input();
            return Ok(None);
        }
        // SAFETY: Read-only physical button state, independent of capture.
        let (down, escape) = unsafe {
            (
                primary_button_down(),
                GetAsyncKeyState(i32::from(VK_ESCAPE.0)) < 0,
            )
        };
        if escape {
            self.cancel_drag()?;
        } else if !down {
            // Button-up may still be queued. Resolve the release once here;
            // on_release consumes the press, so a late message is harmless.
            return self.on_release();
        } else {
            let mut point = POINT::default();
            // SAFETY: Valid output for this query.
            unsafe { GetCursorPos(&mut point)? };
            let previous = self
                .drag
                .as_ref()
                .map(|drag| drag.point)
                .or_else(|| self.press.as_ref().map(|press| press.at));
            if previous != Some(point) {
                self.on_mouse_move()?;
            }
        }
        Ok(None)
    }

    /// A drag out of a group starts away from the dock, so no hover ends
    /// with it: the input area shrinks back now, and an auto-hidden dock
    /// goes down.
    pub(super) fn after_group_drag(&mut self, drag: &Dragging) -> Result<()> {
        if !drag.from_group || self.hovering {
            return Ok(());
        }
        if self.config.hides_automatically() {
            // SAFETY: Timer on our own window.
            unsafe { SetTimer(Some(self.input), HIDE_TIMER, HIDE_DELAY_MS, None) };
        }
        self.place_windows()
    }

    /// The display whose Dock the pointer is over, when it is not this one's.
    fn display_dock_under(&self, point: POINT) -> Option<RECT> {
        self.dock_mirrors
            .iter()
            .find(|mirror| mirror.dock_under(point))
            .map(|mirror| mirror.screen)
    }
}
/// The app a dropped file would pin: a program's own path, or a shortcut
/// kept as Muelle's copy so the pin keeps working if the original goes.
fn dropped_pin(files: &[String]) -> Option<String> {
    match files {
        [file] if tracker::is_shortcut(file) => pins::keep_shortcut(std::path::Path::new(file)),
        [file] => Some(normalize_id(file)).filter(|id| id.ends_with(".exe")),
        _ => None,
    }
}

#[cfg(test)]
mod group_drop_tests {
    use super::{Rect, group_drop_contains};

    #[test]
    fn grouping_requires_the_pointer_over_the_icon_not_another_monitor_below_it() {
        let icon = Rect {
            x: 80.0,
            y: -24.0,
            width: 72.0,
            height: 72.0,
        };
        assert!(group_drop_contains(&icon, 116.0, 12.0));
        for y in [-25.0, 48.0, 200.0] {
            assert!(
                !group_drop_contains(&icon, 116.0, y),
                "outside the icon at y={y}"
            );
        }
    }

    #[test]
    fn the_sides_of_an_icon_remain_available_for_reordering() {
        let icon = Rect {
            x: 80.0,
            y: -24.0,
            width: 72.0,
            height: 72.0,
        };
        for x in [79.0, 81.0, 151.0, 153.0] {
            assert!(!group_drop_contains(&icon, x, 12.0));
        }
    }
}

#[cfg(test)]
mod spring_loaded_tests {
    #[test]
    fn window_cycling_rotates_through_open_windows() -> Result<(), &'static str> {
        let windows = [101, 102, 103];
        let foreground = 101;
        let pos = windows
            .iter()
            .position(|&w| w == foreground)
            .ok_or("foreground window missing")?;
        let next = windows[(pos + 1) % windows.len()];
        assert_eq!(next, 102);

        let pos = windows
            .iter()
            .position(|&w| w == 103)
            .ok_or("last window missing")?;
        let next = windows[(pos + 1) % windows.len()];
        assert_eq!(next, 101);
        Ok(())
    }

    #[test]
    fn single_window_does_not_cycle() {
        let windows = [101];
        let foreground = 101;
        let should_cycle = windows.len() > 1 && windows.contains(&foreground);
        assert!(!should_cycle);
    }
}

#[cfg(test)]
mod pin_drop_tests {
    use super::{Role, should_pin_over_role};

    #[test]
    fn dragging_a_program_pins_across_dock_icons_but_preserves_trash_and_folders() {
        for (name, role) in [
            ("App", Role::App),
            ("Group", Role::Group),
            ("Start", Role::Start),
            ("Window", Role::Window),
            ("Shortcuts", Role::Shortcuts),
            ("Separator", Role::Separator),
        ] {
            assert!(should_pin_over_role(role, true), "pin over {name}");
            assert!(!should_pin_over_role(role, false), "non-pin over {name}");
        }
        for (name, role) in [
            ("Trash", Role::Trash),
            ("Folder", Role::Folder),
            ("PinnedFolder", Role::PinnedFolder),
        ] {
            assert!(!should_pin_over_role(role, true), "keep {name} target");
        }
    }
}
