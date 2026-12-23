//! GPUI tests for the Q-Dir quad layouts: entering/leaving quad without losing tabs,
//! per-quadrant tab scope, and folder presets carrying the layout.

use super::*;
use crate::saved_workspaces::WorkspaceStore;
use crate::settings::LayoutPreset;

fn p(path: &str) -> PathBuf {
    PathBuf::from(path)
}

/// Each quadrant's tab folders, from the session snapshot (the saved form of the window).
fn quadrants(ws: &Entity<Workspace>, cx: &mut VisualTestContext) -> [Vec<PathBuf>; 4] {
    let snapshot = ws.update(cx, |ws, cx| ws.session_snapshot(cx));
    let mut out: [Vec<PathBuf>; 4] = Default::default();
    for tab in &snapshot.tabs {
        out[tab.quadrant.min(3)].extend(tab.panes.iter().cloned());
    }
    out
}

fn open_tab(ws: &Entity<Workspace>, cx: &mut VisualTestContext, path: &str) {
    ws.update_in(cx, |ws, window, cx| {
        let at = ws.tab_views().count();
        ws.open_tab(p(path), at, true, window, cx);
    });
    cx.run_until_parked();
}

#[gpui::test]
fn entering_quad_fills_quadrants_and_leaving_keeps_every_tab(cx: &mut TestAppContext) {
    let fs = FakeFs::new();
    for dir in [r"C:\a", r"C:\b"] {
        fs.insert_many(dir, 1);
    }
    let (ws, cx) = setup_workspace(cx, fs, r"C:\a");
    open_tab(&ws, cx, r"C:\b");

    ws.update_in(cx, |ws, window, cx| {
        ws.apply_layout(LayoutPreset::QuadGrid, window, cx);
    });
    cx.run_until_parked();
    let snapshot = ws.update(cx, |ws, cx| ws.session_snapshot(cx));
    assert_eq!(snapshot.pane_layout, Some(LayoutPreset::QuadGrid));
    // Both tabs survive in quadrant 1; the other quadrants got a tab each.
    let groups = quadrants(&ws, cx);
    assert_eq!(groups[0], [p(r"C:\a"), p(r"C:\b")]);
    assert!(groups[1..].iter().all(|g| g.len() == 1), "{groups:?}");
    // Each quadrant has exactly one active tab marked.
    for quadrant in 0..4 {
        assert_eq!(
            snapshot
                .tabs
                .iter()
                .filter(|t| t.quadrant == quadrant && t.quad_active)
                .count(),
            1,
            "quadrant {quadrant}"
        );
    }

    // Leaving quad keeps every tab; coming back restores the grouping.
    ws.update_in(cx, |ws, window, cx| {
        ws.apply_layout(LayoutPreset::ClassicSingle, window, cx);
    });
    cx.run_until_parked();
    assert_eq!(ws.update(cx, |ws, _| ws.tab_views().count()), 5);
    ws.update_in(cx, |ws, window, cx| {
        ws.apply_layout(LayoutPreset::QuadColumns, window, cx);
    });
    cx.run_until_parked();
    let groups = quadrants(&ws, cx);
    assert_eq!(groups[0], [p(r"C:\a"), p(r"C:\b")]);
    assert!(groups[1..].iter().all(|g| g.len() == 1), "{groups:?}");
}

#[gpui::test]
fn quad_tab_commands_stay_in_the_active_quadrant(cx: &mut TestAppContext) {
    let fs = FakeFs::new();
    for dir in [r"C:\a", r"C:\b", r"C:\c"] {
        fs.insert_many(dir, 1);
    }
    let (ws, cx) = setup_workspace(cx, fs, r"C:\a");
    open_tab(&ws, cx, r"C:\b");
    ws.update_in(cx, |ws, window, cx| {
        ws.apply_layout(LayoutPreset::QuadGrid, window, cx);
        ws.focus_quadrant(0, window, cx);
    });
    cx.run_until_parked();

    // Ctrl+Tab cycles quadrant 1's two tabs, never into another quadrant.
    let active_path = |ws: &Entity<Workspace>, cx: &mut VisualTestContext| {
        ws.update(cx, |ws, cx| {
            ws.active_view()
                .read(cx)
                .display_path()
                .map(Path::to_path_buf)
        })
    };
    assert_eq!(active_path(&ws, cx), Some(p(r"C:\b")));
    cx.simulate_keystrokes("ctrl-tab");
    cx.run_until_parked();
    assert_eq!(active_path(&ws, cx), Some(p(r"C:\a")));
    cx.simulate_keystrokes("ctrl-tab");
    cx.run_until_parked();
    assert_eq!(active_path(&ws, cx), Some(p(r"C:\b")));

    // Ctrl+Alt+2 focuses quadrant 2; Ctrl+W there closes its only tab and a
    // replacement keeps the quadrant filled.
    cx.simulate_keystrokes("ctrl-alt-2");
    cx.run_until_parked();
    let before = ws.update(cx, |ws, _| ws.tab_views().count());
    cx.simulate_keystrokes("ctrl-w");
    cx.run_until_parked();
    assert_eq!(ws.update(cx, |ws, _| ws.tab_views().count()), before);
    let groups = quadrants(&ws, cx);
    assert!(groups.iter().all(|g| !g.is_empty()), "{groups:?}");

    // Moving the active tab to the next quadrant regroups it there.
    ws.update_in(cx, |ws, window, cx| {
        ws.focus_quadrant(0, window, cx);
    });
    cx.run_until_parked();
    cx.simulate_keystrokes("ctrl-alt-shift-right");
    cx.run_until_parked();
    let groups = quadrants(&ws, cx);
    assert_eq!(groups[0], [p(r"C:\a")]);
    assert!(groups[1].contains(&p(r"C:\b")), "{groups:?}");
}

#[gpui::test]
fn a_quad_folder_preset_opens_with_its_layout(cx: &mut TestAppContext) {
    let fs = FakeFs::new();
    for dir in [r"C:\a", r"C:\b", r"C:\c", r"C:\d"] {
        fs.insert_many(dir, 1);
    }
    let (ws, cx) = setup_workspace(cx, fs, r"C:\a");
    // Save a quad preset directly in the store, as the panel would.
    cx.update(|_, cx| {
        WorkspaceStore::global(cx).update(cx, |store, cx| {
            let tab = |path: &str, quadrant: usize| crate::settings::SessionTab {
                panes: vec![p(path)],
                active_pane: 0,
                ratio: 0.5,
                pinned: false,
                name: None,
                synced: false,
                home: false,
                page: None,
                expanded: Vec::new(),
                quadrant,
                quad_active: true,
                other: serde_json::Map::new(),
            };
            store
                .update(
                    |w| {
                        w.save_layout(
                            "Quad",
                            vec![
                                tab(r"C:\a", 0),
                                tab(r"C:\b", 1),
                                tab(r"C:\c", 2),
                                tab(r"C:\d", 3),
                            ],
                            1,
                            Some(LayoutPreset::QuadGrid),
                            0.4,
                            0.6,
                            1,
                        )
                    },
                    cx,
                )
                .expect("saved");
        });
    });
    ws.update_in(cx, |ws, window, cx| {
        ws.open_saved_workspace("Quad", window, cx);
    });
    cx.run_until_parked();
    assert_eq!(ws.update(cx, |ws, _| ws.layout()), LayoutPreset::QuadGrid);
    let groups = quadrants(&ws, cx);
    assert_eq!(groups[0], [p(r"C:\a")]);
    assert_eq!(groups[1], [p(r"C:\b")]);
    assert_eq!(groups[2], [p(r"C:\c")]);
    assert_eq!(groups[3], [p(r"C:\d")]);
    // The preset's active quadrant (2, on C:\b) has the keyboard.
    let snapshot = ws.update(cx, |ws, cx| ws.session_snapshot(cx));
    assert_eq!(snapshot.quad_active_quadrant, 1);
    assert_eq!(snapshot.quad_col_ratio, 0.4);
    assert_eq!(snapshot.quad_row_ratio, 0.6);
}
