use super::*;
use crate::app::visibility::tests::{Fixture, queue};
use muelle_core::roster::Roster;
use muelle_shell::tracker::TrackedWindow;
use std::collections::BTreeMap;

fn screen(x: i32) -> RECT {
    RECT {
        left: x,
        top: 0,
        right: x + 1920,
        bottom: 1080,
    }
}

fn app_entry(id: &str) -> Entry {
    Entry {
        kind: ItemKind::Icon,
        id: Some(id.into()),
        role: Role::App,
        running: true,
        members: Vec::new(),
    }
}

fn separator_entry(id: Option<&str>) -> Entry {
    Entry {
        kind: ItemKind::Separator,
        id: id.map(str::to_owned),
        role: if id.is_some() {
            Role::Separator
        } else {
            Role::Folder
        },
        running: false,
        members: Vec::new(),
    }
}

fn entry_ids(entries: &[Entry]) -> Vec<String> {
    entries
        .iter()
        .filter_map(|entry| entry.id.clone())
        .collect()
}

fn has_item(entries: &[Entry], id: &str) -> bool {
    entries
        .iter()
        .any(|entry| entry.id.as_deref() == Some(id) || entry.members.iter().any(|m| m == id))
}

fn count_id(entries: &[Entry], id: &str) -> usize {
    entries
        .iter()
        .filter(|entry| entry.id.as_deref() == Some(id))
        .count()
}

fn tracked(hwnd: isize, app_id: &str, minimized: bool) -> TrackedWindow {
    TrackedWindow {
        hwnd,
        app_id: app_id.to_owned(),
        minimized,
    }
}

fn bare_config(app: &mut App, mode: DockApps) {
    app.config.dock_apps = mode;
    app.config.show_start = false;
    app.config.show_downloads = false;
    app.config.show_trash = false;
    app.config.show_minimized = false;
    app.config.shortcuts_folder = None;
    app.config.pinned_folders.clear();
}

#[test]
fn tidy_entry_separators_removes_leading_trailing_and_adjacent_dividers() {
    let mut entries = vec![
        separator_entry(None),
        separator_entry(Some("muelle:separator:1")),
        app_entry("a"),
        separator_entry(None),
        separator_entry(Some("muelle:separator:2")),
        app_entry("b"),
        separator_entry(None),
    ];
    tidy_entry_separators(&mut entries);
    assert_eq!(
        entries.iter().map(|e| e.kind).collect::<Vec<_>>(),
        [ItemKind::Icon, ItemKind::Separator, ItemKind::Icon]
    );
}

#[test]
fn clean_uninstalled_in_pins_keeps_groups_and_separators() {
    let mut list = vec![
        "kept.exe".to_owned(),
        "gone.exe".to_owned(),
        "muelle:group:1".to_owned(),
        "muelle:separator:1".to_owned(),
    ];
    assert!(super::clean_uninstalled_in_pins(&mut list, |id| id != "gone.exe"));
    assert_eq!(
        list,
        [
            "kept.exe".to_owned(),
            "muelle:group:1".to_owned(),
            "muelle:separator:1".to_owned()
        ]
    );
    assert!(!super::clean_uninstalled_in_pins(&mut list, |_| true));
}

#[test]
#[ignore = "Hidden off-screen fixture windows only; synthetic monitor map"]
fn all_mode_syncs_running_apps_while_keeping_per_display_pins() -> anyhow::Result<()> {
    let _queue = queue()?;
    let mut fixture = Fixture::new()?;
    let app = &mut fixture.app;
    bare_config(app, DockApps::All);
    app.config.show_recents = true;

    let mut roster = Roster::new(vec!["explorer.exe".into()], vec!["recent-qq.exe".into()]);
    // Group explorer with another app in the shared list; the secondary's own
    // list does not show this group.
    let group = roster
        .group_with("grouped.exe", "explorer.exe")
        .unwrap_or_default();
    assert!(roster.is_group(&group));
    app.roster = roster;

    app.config.dock_pinned_by_display = BTreeMap::from([(
        "secondary".to_owned(),
        vec![
            "muelle:separator:1".into(),
            "muelle:separator:2".into(),
            "qq.exe".into(),
            "wechat.exe".into(),
            "recent-qq.exe".into(),
        ],
    )]);
    app.display_ids = vec![
        (screen(0), "primary".to_owned()),
        (screen(-1920), "secondary".to_owned()),
    ];
    app.windows = vec![
        tracked(1, "qq.exe", true),
        tracked(2, "wechat.exe", false),
        tracked(3, "grouped.exe", false),
    ];
    app.roster
        .sync(app.windows.iter().map(|w| w.app_id.as_str()));
    app.display_apps.screens = HashMap::from([(1, screen(0)), (2, screen(0)), (3, screen(0))]);

    let left = app.entries_on_display(screen(-1920));
    let right = app.entries_on_display(screen(0));
    let left_ids = entry_ids(&left);

    // Leading stray separators on the custom list never render.
    assert_eq!(left.first().map(|e| e.kind), Some(ItemKind::Icon));
    // Own pins keep their order, deduplicated against recents.
    let first_three: Vec<&str> = left_ids.iter().take(3).map(String::as_str).collect();
    assert_eq!(first_three, ["qq.exe", "wechat.exe", "recent-qq.exe"]);
    assert_eq!(
        count_id(&left, "recent-qq.exe"),
        1,
        "pinned recent is not duplicated in recents"
    );

    // Every running app is reachable on BOTH docks, including a grouped app
    // whose group icon is not pinned on the secondary display.
    for running in ["qq.exe", "wechat.exe", "grouped.exe"] {
        assert!(
            has_item(&left, running),
            "{running} missing on secondary Dock"
        );
        assert!(
            has_item(&right, running),
            "{running} missing on primary Dock"
        );
    }
    assert!(
        !has_item(&left, "explorer.exe"),
        "a closed group member whose group is not pinned here does not float on this Dock"
    );

    // Click lookup finds windows on ANY monitor: QQ's window is on primary,
    // its pinned icon on secondary still resolves the window instead of launching new.
    assert_eq!(app.windows_of("qq.exe"), vec![1]);
    assert_eq!(app.windows_of("wechat.exe"), vec![2]);
    assert!(app.windows_of("not-running.exe").is_empty());

    // No adjacent or trailing separators on either Dock.
    for entries in [&left, &right] {
        for pair in entries.windows(2) {
            assert!(
                pair[0].kind != ItemKind::Separator || pair[1].kind != ItemKind::Separator,
                "adjacent separators"
            );
        }
        assert_ne!(entries.last().map(|e| e.kind), Some(ItemKind::Separator));
    }
    Ok(())
}

#[test]
#[ignore = "Hidden off-screen fixture windows only; synthetic monitor map"]
fn display_mode_keeps_pins_clickable_across_screens() -> anyhow::Result<()> {
    let _queue = queue()?;
    let mut fixture = Fixture::new()?;
    let app = &mut fixture.app;
    bare_config(app, DockApps::Display);
    app.config.show_recents = false;

    app.roster = Roster::new(vec![], Vec::new());
    app.config.dock_pinned_by_display =
        BTreeMap::from([("secondary".to_owned(), vec!["qq.exe".into()])]);
    app.display_ids = vec![
        (screen(0), "primary".to_owned()),
        (screen(-1920), "secondary".to_owned()),
    ];
    app.windows = vec![
        tracked(1, "qq.exe", false),
        tracked(2, "local-chat.exe", false),
    ];
    app.roster
        .sync(app.windows.iter().map(|w| w.app_id.as_str()));
    app.display_apps.screens = HashMap::from([(1, screen(0)), (2, screen(-1920))]);

    // QQ is pinned on the secondary Dock, though its window sits on the primary.
    let secondary = app.entries_on_display(screen(-1920));
    assert!(has_item(&secondary, "qq.exe"), "own pin stays on its Dock");
    assert!(
        has_item(&secondary, "local-chat.exe"),
        "local unpinned running app shown"
    );
    assert!(
        secondary
            .iter()
            .find(|e| e.id.as_deref() == Some("qq.exe"))
            .is_some_and(|e| e.running),
        "pinned icon's running dot reflects that the app is running"
    );
    // Click lookup from the secondary returns QQ's window on the primary, so
    // click_app cannot fall into Outside::Open and start a second QQ.
    assert_eq!(app.windows_of("qq.exe"), vec![1]);

    // Switching to "all displays" brings every running app onto both Docks.
    app.config.dock_apps = DockApps::All;
    assert!(has_item(&app.entries_on_display(screen(-1920)), "qq.exe"));
    assert!(has_item(
        &app.entries_on_display(screen(0)),
        "local-chat.exe"
    ));
    Ok(())
}

#[test]
#[ignore = "Hidden off-screen fixture windows only; no file writes"]
fn custom_pin_helpers_update_only_the_target_display() -> anyhow::Result<()> {
    let _queue = queue()?;
    let mut fixture = Fixture::new()?;
    let app = &mut fixture.app;
    bare_config(app, DockApps::All);
    app.roster = Roster::new(vec!["global-a".into(), "global-b".into()], Vec::new());
    app.display_ids = vec![
        (screen(0), "primary".to_owned()),
        (screen(-1920), "secondary".to_owned()),
    ];

    assert!(!app.has_custom_pins(Some(screen(-1920))));
    assert_eq!(
        app.pinned_for(screen(-1920)),
        vec!["global-a".to_owned(), "global-b".to_owned()]
    );

    // Seed a custom list from the current pins, then update it under the
    // existing key casing (no duplicate map key).
    let mut own = app.pinned_for(screen(-1920));
    app.roster.display_pins_pin(&mut own, "secondary-only.exe");
    assert!(app.store_pins_for_screen(screen(-1920), own));

    let list = app
        .config
        .dock_pinned_by_display
        .get_mut("secondary")
        .ok_or_else(|| anyhow::anyhow!("missing secondary list"))?;
    app.roster.display_pins_unpin(list, "global-a");
    assert_eq!(app.config.dock_pinned_by_display.len(), 1);
    assert_eq!(
        app.pinned_for(screen(-1920)),
        vec!["global-b".to_owned(), "secondary-only.exe".to_owned()]
    );
    // Main Dock's shared list is untouched.
    assert_eq!(
        app.pinned_for(screen(0)),
        vec!["global-a".to_owned(), "global-b".to_owned()]
    );
    assert!(app.is_pinned_on_display("secondary-only.exe", Some(screen(-1920))));
    assert!(!app.is_pinned_on_display("secondary-only.exe", Some(screen(0))));
    assert!(app.is_pinned_on_display("global-a", Some(screen(0))));
    Ok(())
}

#[test]
#[ignore = "Owned hidden test window only; no user window, taskbar or display settings changes"]
fn minimized_window_screen_uses_restore_monitor_not_minus_32000() -> anyhow::Result<()> {
    use windows::Win32::{
        Foundation::HWND,
        UI::WindowsAndMessaging::{
            SW_HIDE, SW_SHOWMINNOACTIVE, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos, ShowWindow,
        },
    };
    let _queue = queue()?;
    let mut fixture = Fixture::new()?;
    let app = &mut fixture.app;
    app.config.dock_apps = DockApps::Display;
    let hwnd = app.input;
    let raw = hwnd.0 as isize;
    app.windows = vec![tracked(raw, "test", false)];
    let displays = system::monitor_rects();
    assert!(!displays.is_empty());
    for display in &displays {
        unsafe {
            SetWindowPos(
                hwnd,
                None::<HWND>,
                display.left + 50,
                display.top + 50,
                64,
                64,
                SWP_NOACTIVATE | SWP_NOZORDER,
            )?;
        }
        let landed = system::window_screen(raw);
        app.display_apps = DisplayApps::default();
        assert!(app.sync_display_apps());
        assert_eq!(app.display_apps.screens.get(&raw), landed.as_ref());
        assert!(app.queue_display_app(raw));
        assert!(!app.flush_display_apps());
        assert!(app.display_apps.pending.is_empty());
        assert_eq!(app.display_apps.screens.get(&raw), landed.as_ref());
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOWMINNOACTIVE);
        }
        // Minimized coords are -32000 (primary monitor), but window_screen
        // resolves the restore placement back to the original monitor.
        assert_eq!(system::window_screen(raw), landed);
        unsafe {
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
    }
    assert_eq!(system::window_screen(0), None);
    Ok(())
}

#[test]
#[ignore = "Hidden off-screen fixture windows only; synthetic monitor map"]
fn all_mode_prepares_and_keeps_assets_for_mirror_only_pins() -> anyhow::Result<()> {
    let _queue = queue()?;
    let mut fixture = Fixture::new()?;
    let app = &mut fixture.app;
    bare_config(app, DockApps::All);
    app.config.dock_all_displays = true;
    app.config.show_recents = false;
    app.roster = Roster::new(vec!["shared-pin.exe".into()], Vec::new());
    app.config.dock_pinned_by_display = BTreeMap::from([(
        "secondary".to_owned(),
        vec!["qq.exe".into(), "wechat.exe".into()],
    )]);
    app.display_ids = vec![
        (screen(0), "primary".to_owned()),
        (screen(-1920), "secondary".to_owned()),
    ];
    app.windows = vec![tracked(1, "qq.exe", false)];
    app.roster
        .sync(app.windows.iter().map(|w| w.app_id.as_str()));
    // Main Dock's entries contain shared pins + running apps; the non-running
    // mirror-only pin "wechat.exe" is absent from self.entries.
    app.entries = app.entries_on_display(screen(0));
    assert!(
        !app.entries
            .iter()
            .any(|e| e.id.as_deref() == Some("wechat.exe"))
    );

    let look = crate::appearance::resolve(muelle_config::Appearance::Dark, false, true);
    app.prepare_assets(48, 1.0, look, muelle_core::frame::DockEdge::Bottom);
    assert!(
        app.assets.contains_key("wechat.exe"),
        "mirror-only closed pin icon brush must be prepared"
    );

    // Re-running with unchanged main entries must not evict it via retain().
    app.prepare_assets(48, 1.0, look, muelle_core::frame::DockEdge::Bottom);
    assert!(
        app.assets.contains_key("wechat.exe"),
        "mirror-only icon brush must survive retain()"
    );

    // Switching Display -> All must not drop it either.
    app.config.dock_apps = DockApps::Display;
    app.prepare_assets(48, 1.0, look, muelle_core::frame::DockEdge::Bottom);
    app.config.dock_apps = DockApps::All;
    app.prepare_assets(48, 1.0, look, muelle_core::frame::DockEdge::Bottom);
    assert!(app.assets.contains_key("wechat.exe"));
    Ok(())
}
