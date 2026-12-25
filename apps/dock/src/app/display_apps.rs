//! Per-display presentation of the shared roster, never a second window tracker.
use super::{App, Entry, Role, window_of};
use muelle_config::DockApps;
use muelle_core::layout::ItemKind;
use muelle_core::roster::{SEPARATOR_PREFIX, is_group_id, is_separator_id};
use muelle_shell::system;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use windows::Win32::Foundation::RECT;

thread_local! {
    /// Windows that moved while the app state was borrowed (see
    /// [`defer_display_app`]); the next flush queues them.
    static DEFERRED: RefCell<HashSet<isize>> = RefCell::new(HashSet::new());
}

/// Keeps a window move that arrives while the app state is borrowed. Windows
/// delivers out-of-context window events whenever the UI thread waits inside
/// one of the app's own calls, and a display change moves every window at
/// once, so these moves come in bursts. The next flush queues them like any
/// other move instead of dropping them.
pub(super) fn defer_display_app(hwnd: isize) {
    DEFERRED.with(|deferred| {
        deferred.borrow_mut().insert(hwnd);
    });
}

#[derive(Default)]
pub(super) struct DisplayApps {
    screens: HashMap<isize, RECT>,
    pending: HashSet<isize>,
}

impl App {
    pub(super) fn sync_display_apps(&mut self) -> bool {
        if self.config.dock_apps == DockApps::All {
            let changed = !self.display_apps.screens.is_empty();
            self.display_apps = DisplayApps::default();
            return changed;
        }
        let tracked: HashSet<_> = self.windows.iter().map(|w| w.hwnd).collect();
        self.display_apps
            .pending
            .retain(|hwnd| tracked.contains(hwnd));
        let before = self.display_apps.screens.len();
        self.display_apps
            .screens
            .retain(|hwnd, _| tracked.contains(hwnd));
        let mut changed = before != self.display_apps.screens.len();
        for window in &self.windows {
            if let std::collections::hash_map::Entry::Vacant(entry) =
                self.display_apps.screens.entry(window.hwnd)
                && let Some(screen) = system::window_screen(window.hwnd)
            {
                entry.insert(screen);
                changed = true;
            }
        }
        changed | self.flush_display_apps()
    }

    /// Location bursts share the existing fullscreen timer. Unknown/child windows
    /// and disabled filtering cost no native query or enumeration.
    pub(super) fn queue_display_app(&mut self, hwnd: isize) -> bool {
        self.config.dock_apps == DockApps::Display
            && hwnd != 0
            && self.windows.iter().any(|window| window.hwnd == hwnd)
            && self.display_apps.pending.insert(hwnd)
    }

    pub(super) fn flush_display_apps(&mut self) -> bool {
        for hwnd in DEFERRED.with(|deferred| std::mem::take(&mut *deferred.borrow_mut())) {
            self.queue_display_app(hwnd);
        }
        let mut changed = false;
        for hwnd in self.display_apps.pending.drain() {
            if let Some(screen) = system::window_screen(hwnd)
                && self.display_apps.screens.get(&hwnd) != Some(&screen)
            {
                self.display_apps.screens.insert(hwnd, screen);
                changed = true;
            }
        }
        changed
    }

    /// Whether a window sits on `screen`, the display it was last seen on (or
    /// restores to, for a minimized window). Presentation-only: clicks use
    /// `windows_of` across all displays instead.
    pub(super) fn window_displayed_on(&self, hwnd: isize, screen: RECT) -> bool {
        self.display_apps
            .screens
            .get(&hwnd)
            .is_none_or(|cached| *cached == screen)
    }

    pub(super) fn app_display(&self) -> Option<RECT> {
        (self.config.dock_apps == DockApps::Display)
            .then(|| {
                self.stage
                    .as_ref()
                    .map(|stage| stage.key.screen)
                    .or_else(|| self.dock_monitor().map(|m| m.screen))
            })
            .flatten()
    }

    /// The pinned items this display's Dock shows: its own list when it has
    /// one, otherwise the shared pinned list.
    pub(super) fn pinned_for(&self, screen: RECT) -> Vec<String> {
        let raw = self
            .config
            .dock_pinned_for(self.display_id_for(screen))
            .unwrap_or_else(|| self.roster.pinned());
        self.roster.clean_display_pins(raw)
    }

    pub(super) fn has_custom_pins(&self, screen: Option<RECT>) -> bool {
        screen.is_some_and(|screen| {
            self.config
                .dock_pinned_for(self.display_id_for(screen))
                .is_some()
        })
    }

    /// Stores a display's own pinned list under its existing (or canonical)
    /// display id key. Caller persists with `save_settings` and refreshes.
    pub(super) fn store_pins_for_screen(&mut self, screen: RECT, list: Vec<String>) -> bool {
        let Some(display_id) = self.display_id_for(screen).map(str::to_owned) else {
            return false;
        };
        let key = self
            .config
            .dock_pinned_by_display
            .keys()
            .find(|key| key.eq_ignore_ascii_case(&display_id))
            .cloned()
            .unwrap_or(display_id);
        self.config.dock_pinned_by_display.insert(key, list);
        true
    }

    pub(super) fn is_pinned_on_display(&self, id: &str, screen: Option<RECT>) -> bool {
        let Some(screen) = screen else {
            return self.roster.is_pinned(id);
        };
        if self.has_custom_pins(Some(screen)) {
            self.roster
                .display_pins_contain(&self.pinned_for(screen), id)
        } else {
            self.roster.is_pinned(id)
        }
    }

    pub(super) fn can_add_separator_on(&self, id: &str, screen: Option<RECT>) -> bool {
        if let Some(screen) = screen
            && self.has_custom_pins(Some(screen))
        {
            return self
                .roster
                .display_pins_can_add_separator_after(&self.pinned_for(screen), id);
        }
        self.roster.can_add_separator_after(id)
    }

    /// A separator id unused by the shared list or any display's own list.
    pub(super) fn fresh_separator_id(&self) -> String {
        let used: HashSet<&str> = self
            .roster
            .pinned()
            .iter()
            .map(String::as_str)
            .chain(
                self.config
                    .dock_pinned_by_display
                    .values()
                    .flat_map(|list| list.iter().map(String::as_str)),
            )
            .collect();
        (1u32..)
            .map(|n| format!("{SEPARATOR_PREFIX}{n}"))
            .find(|id| !used.contains(id.as_str()))
            .unwrap_or_else(|| format!("{SEPARATOR_PREFIX}0"))
    }

    pub(super) fn entries_on_display(&self, screen: RECT) -> Vec<Entry> {
        let pinned = self.pinned_for(screen);
        let pinned_ids: HashSet<&str> = pinned.iter().map(String::as_str).collect();
        let mut entries = self.entries_with(&pinned);
        if self.config.dock_apps == DockApps::All {
            return entries;
        }
        let local_running: HashSet<&str> = self
            .windows
            .iter()
            .filter(|w| self.window_displayed_on(w.hwnd, screen))
            .map(|w| w.app_id.as_str())
            .collect();
        entries.retain(|entry| match entry.role {
            Role::App => {
                let Some(id) = entry.id.as_deref() else {
                    return true;
                };
                // This Dock's own pinned items stay wherever their windows are.
                if pinned_ids.contains(id) {
                    return true;
                }
                // A running, unpinned app is scoped to this display; a closed
                // recent app still shows as recent.
                !entry.running || local_running.contains(id)
            }
            Role::Window => window_of(entry.id.as_deref().unwrap_or_default())
                .is_none_or(|hwnd| self.window_displayed_on(hwnd, screen)),
            _ => true,
        });
        tidy_entry_separators(&mut entries);
        entries
    }
}

/// Never leaves leading, trailing or adjacent separator tiles (user
/// separators and automatic section dividers share `ItemKind::Separator`).
pub(super) fn tidy_entry_separators(entries: &mut Vec<Entry>) {
    let mut previous_separator = true;
    entries.retain(|entry| {
        let separator = entry.kind == ItemKind::Separator;
        let keep = !separator || !previous_separator;
        previous_separator = separator;
        keep
    });
    while entries
        .last()
        .is_some_and(|entry| entry.kind == ItemKind::Separator)
    {
        entries.pop();
    }
}

/// Drops uninstalled app ids from a pinned list while keeping group and
/// separator ids (they are not executable paths). Returns whether it changed.
pub(super) fn clean_uninstalled_in_pins(
    list: &mut Vec<String>,
    exists: impl Fn(&str) -> bool,
) -> bool {
    let before = list.len();
    list.retain(|id| is_group_id(id) || is_separator_id(id) || exists(id));
    list.len() != before
}

#[cfg(test)]
mod tests;
