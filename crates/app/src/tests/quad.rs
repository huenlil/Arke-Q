// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.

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
                searches: Vec::new(),
                quadrant,
                quad_active: true,
                preview: Vec::new(),
                color: None,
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
                            Vec::new(),
                            Vec::new(),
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

fn drawn(cx: &mut VisualTestContext, selector: &str) -> bool {
    let id: &'static str = selector.to_owned().leak();
    cx.debug_bounds(id).is_some()
}

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..4 {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }
}

/// Every combination of (ClassicSingle, QuadGrid) × (Vertical, Horizontal+TitleBar,
/// Horizontal+OwnRow) pairs `layout-menu` directly left of `toggle-tab-layout` on the same row,
/// shows the top `tab-strip` symmetrically whenever tabs are on top (including clicking a tab
/// on it to switch quadrant in quad mode), and hiding `Item::PaneLayout` hides only `layout-menu`.
#[gpui::test]
#[expect(
    clippy::too_many_lines,
    reason = "checks all 6 layout/tab-mode combinations plus hide/show and dropdown"
)]
fn quad_top_tab_strip_matches_classic_across_all_modes(cx: &mut TestAppContext) {
    use crate::settings::{TabLayout, TabStripPlace};
    let fs = FakeFs::new();
    fs.insert_many(r"C:\a", 1);
    let (ws, cx) = setup_workspace(cx, fs, r"C:\a");
    let modes = [
        (TabLayout::Vertical, TabStripPlace::OwnRow, "vertical"),
        (TabLayout::Horizontal, TabStripPlace::TitleBar, "title-bar"),
        (TabLayout::Horizontal, TabStripPlace::OwnRow, "own-row"),
    ];
    for layout in [LayoutPreset::ClassicSingle, LayoutPreset::QuadGrid] {
        ws.update_in(cx, |ws, window, cx| {
            ws.apply_layout(layout, window, cx);
        });
        for (tab_layout, place, name) in modes {
            cx.update(|_, cx| {
                crate::settings::SettingsStore::global(cx).update(cx, |s, cx| {
                    s.update(
                        |st| {
                            st.tab_layout = tab_layout;
                            st.tab_strip_place = place;
                        },
                        cx,
                    );
                });
            });
            settle(cx);
            let layout_btn = cx
                .debug_bounds("layout-menu")
                .unwrap_or_else(|| panic!("{layout:?} / {name}: layout-menu drawn"));
            let tab_btn = cx
                .debug_bounds("toggle-tab-layout")
                .unwrap_or_else(|| panic!("{layout:?} / {name}: toggle-tab-layout drawn"));
            assert!(
                layout_btn.right() <= tab_btn.left() + gpui::px(12.),
                "{layout:?} / {name}: layout-menu immediately left of toggle-tab-layout: {layout_btn:?} vs {tab_btn:?}"
            );
            assert!(
                (layout_btn.center().y - tab_btn.center().y).abs() < gpui::px(4.),
                "{layout:?} / {name}: same row: {layout_btn:?} vs {tab_btn:?}"
            );
            if tab_layout == TabLayout::Horizontal {
                assert!(
                    drawn(cx, "tab-strip"),
                    "{layout:?} / {name}: top tab-strip drawn"
                );
                assert!(
                    drawn(cx, "strip-new-tab"),
                    "{layout:?} / {name}: top strip + button drawn"
                );
                if layout == LayoutPreset::QuadGrid {
                    assert!(
                        !drawn(cx, "open-workspaces"),
                        "workspaces stay in the sidebar bottom row while the sidebar is visible"
                    );
                    for quadrant in 0..4 {
                        assert!(
                            drawn(cx, &format!("quadrant-strip-{quadrant}")),
                            "quadrant {quadrant}'s own strip is drawn"
                        );
                    }
                    // Clicking a tab in the top strip focuses its quadrant.
                    let tab2 = cx
                        .debug_bounds("tab-2")
                        .unwrap_or_else(|| panic!("{layout:?} / {name}: tab-2 drawn on top strip"));
                    cx.simulate_click(tab2.center(), gpui::Modifiers::none());
                    settle(cx);
                    assert_eq!(
                        ws.update(cx, |ws, cx| ws.session_snapshot(cx).quad_active_quadrant),
                        2,
                        "{layout:?} / {name}: clicking tab-2 focuses quadrant 2"
                    );
                }
            }
        }
    }
    // Hiding PaneLayout in the layout model hides only layout-menu while keeping toggle-tab-layout.
    cx.update(|_, cx| {
        crate::settings::SettingsStore::global(cx).update(cx, |s, cx| {
            s.update(
                |st| crate::layout::set_hidden(st, crate::layout::Item::PaneLayout, true),
                cx,
            );
        });
    });
    settle(cx);
    assert!(!drawn(cx, "layout-menu"), "PaneLayout hidden");
    assert!(
        drawn(cx, "toggle-tab-layout"),
        "toggle-tab-layout stays visible"
    );
    cx.update(|_, cx| {
        crate::settings::SettingsStore::global(cx).update(cx, |s, cx| {
            s.update(
                |st| crate::layout::set_hidden(st, crate::layout::Item::PaneLayout, false),
                cx,
            );
        });
    });
    settle(cx);
    // The layout button opens a dropdown of the seven layouts; picking ClassicSingle restores its strip.
    let at = cx
        .debug_bounds("layout-menu")
        .expect("layout button restored")
        .center();
    cx.simulate_click(at, gpui::Modifiers::none());
    settle(cx);
    let labels = super::side_menus::labels(cx).expect("the layout dropdown opens");
    assert_eq!(labels.len(), 7, "the seven layouts: {labels:?}");
    super::side_menus::pick_row(cx, 0);
    settle(cx);
    assert_eq!(
        ws.update(cx, |ws, _| ws.layout()),
        LayoutPreset::ClassicSingle,
        "picking from the dropdown applies the layout"
    );
    assert!(drawn(cx, "tab-strip"), "classic restores its tab strip");
}

/// The layout editor's preview bar shows in every folder quadrant, not just the active
/// one and whichever non-active quadrant happened to note its bar last.
#[gpui::test]
fn quad_layout_editor_previews_every_quadrant_bar(cx: &mut TestAppContext) {
    let fs = FakeFs::new();
    for dir in [r"C:\a", r"C:\b", r"C:\c", r"C:\d"] {
        fs.insert_many(dir, 1);
    }
    let (ws, cx) = setup_workspace(cx, fs, r"C:\a");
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
                searches: Vec::new(),
                quadrant,
                quad_active: true,
                preview: Vec::new(),
                color: None,
                other: serde_json::Map::new(),
            };
            store
                .update(
                    |w| {
                        w.save_layout(
                            "QuadBars",
                            vec![
                                tab(r"C:\a", 0),
                                tab(r"C:\b", 1),
                                tab(r"C:\c", 2),
                                tab(r"C:\d", 3),
                            ],
                            0,
                            Some(LayoutPreset::QuadGrid),
                            0.5,
                            0.5,
                            0,
                            Vec::new(),
                            Vec::new(),
                        )
                    },
                    cx,
                )
                .expect("saved");
        });
    });
    ws.update_in(cx, |ws, window, cx| {
        ws.open_saved_workspace("QuadBars", window, cx);
    });
    settle(cx);
    cx.dispatch_action(crate::layout::EditLayout);
    settle(cx);
    assert!(drawn(cx, "layout-pane-bar"), "the active quadrant's bar");
    for quadrant in 1..4 {
        assert!(
            drawn(cx, &format!("layout-pane-bar-other-{quadrant}")),
            "quadrant {quadrant}'s preview bar"
        );
    }
}

/// Each quadrant's preview is its own (Q-Dir's views each have one): toggling two
/// quadrants on leaves the others shut, the shared setting is untouched, the session
/// snapshot carries each tab's state, and changing the setting itself applies to all.
/// Quad layouts share one full-height preview pane on the right edge (like Q-Dir) that follows
/// the active quadrant and stays open across Home-covered quadrants without jumping.
#[gpui::test]
fn quad_shares_one_preview_pane_following_active_quadrant(cx: &mut TestAppContext) {
    let fs = FakeFs::new();
    fs.insert_dir(r"C:\a", vec![file("alpha.txt", 5)]);
    fs.set_content(p(r"C:\a\alpha.txt"), b"alpha".to_vec());
    fs.insert_dir(r"C:\b", vec![file("beta.txt", 4)]);
    fs.set_content(p(r"C:\b\beta.txt"), b"beta".to_vec());
    let (ws, cx) = setup_workspace(cx, fs, r"C:\a");
    cx.simulate_resize(gpui::size(gpui::px(1700.), gpui::px(900.)));
    ws.update_in(cx, |ws, window, cx| {
        ws.apply_layout(LayoutPreset::QuadGrid, window, cx);
        ws.focus_quadrant(1, window, cx);
        let v = ws.active_view().clone();
        v.update(cx, |e, cx| e.navigate(p(r"C:\b"), NavKind::New, cx));
        ws.focus_quadrant(0, window, cx);
    });
    settle(cx);
    let views: Vec<_> = ws.update(cx, |ws, _| ws.tab_views().cloned().collect());
    assert_eq!(views.len(), 4, "one tab per quadrant");
    let states = |cx: &mut VisualTestContext| {
        views
            .iter()
            .map(|v| v.update(cx, |v, _| v.display.preview_pane))
            .collect::<Vec<_>>()
    };
    let host = |cx: &mut VisualTestContext, ix: usize| {
        views[ix].update(cx, |v, _| v.pane.preview_host.is_some())
    };
    assert_eq!(states(cx), [false, false, false, false]);
    assert!(
        ws.update(cx, |ws, _| ws.shared_preview_for_test())
            .is_none()
    );
    assert!(!drawn(cx, "shared-preview"));

    // Toggle preview from Q1: all quadrants sync on and one shared preview opens on the right.
    views[0].update(cx, crate::explorer::Explorer::toggle_preview_pane);
    settle(cx);
    assert_eq!(states(cx), [true, true, true, true]);
    assert!(
        ws.update(cx, |ws, _| ws.shared_preview_for_test())
            .is_some(),
        "shared preview allocated"
    );
    assert!(drawn(cx, "shared-preview"), "shared preview drawn");
    for view in &views {
        assert!(
            !view.update(cx, |v, _| v.fit_for_test().0),
            "no quadrant draws its own inner preview"
        );
    }
    let q1 = cx.debug_bounds("quadrant-1").expect("quadrant-1 drawn");
    let shared = cx
        .debug_bounds("shared-preview")
        .expect("shared-preview drawn");
    assert!(
        shared.left() >= q1.right(),
        "shared preview sits right of quadrant-1: q1={q1:?}, shared={shared:?}"
    );
    assert!(host(cx, 0) && !host(cx, 1));

    // Focusing Q2 hands the shared preview host to Q2.
    ws.update_in(cx, |ws, window, cx| ws.focus_quadrant(1, window, cx));
    settle(cx);
    assert!(drawn(cx, "shared-preview"));
    assert!(!host(cx, 0) && host(cx, 1));

    // Focusing Q4 (Home) keeps the shared preview open so the layout doesn't jump.
    ws.update_in(cx, |ws, window, cx| ws.focus_quadrant(3, window, cx));
    settle(cx);
    assert!(drawn(cx, "shared-preview"));
    assert!(host(cx, 3));

    // Toggling off from Q2 hides the shared preview across all quadrants.
    views[1].update(cx, crate::explorer::Explorer::toggle_preview_pane);
    settle(cx);
    assert_eq!(states(cx), [false, false, false, false]);
    assert!(!drawn(cx, "shared-preview"));

    // Changing Settings › preview_pane applies to every quadrant; unrelated setting changes leave
    // a subsequent toggle untouched.
    cx.update(|_, cx| {
        crate::settings::SettingsStore::global(cx)
            .update(cx, |s, cx| s.update(|st| st.preview_pane = true, cx));
    });
    settle(cx);
    assert_eq!(states(cx), [true, true, true, true]);
    assert!(drawn(cx, "shared-preview"));
    views[1].update(cx, crate::explorer::Explorer::toggle_preview_pane);
    cx.update(|_, cx| {
        crate::settings::SettingsStore::global(cx).update(cx, |s, cx| {
            s.update(|st| st.show_hidden = !st.show_hidden, cx);
        });
    });
    settle(cx);
    assert_eq!(states(cx), [false, false, false, false]);
    assert!(!drawn(cx, "shared-preview"));
}

/// With `quad_shared_preview` turned off, each quadrant toggles and draws its own preview pane;
/// turning it back on immediately switches to the single shared preview on the right.
#[gpui::test]
fn quad_per_pane_preview_when_shared_setting_is_off(cx: &mut TestAppContext) {
    let fs = FakeFs::new();
    for dir in [r"C:\a", r"C:\b", r"C:\c", r"C:\d"] {
        fs.insert_many(dir, 1);
    }
    let (ws, cx) = setup_workspace(cx, fs, r"C:\a");
    cx.simulate_resize(gpui::size(gpui::px(1700.), gpui::px(900.)));
    cx.update(|_, cx| {
        crate::settings::SettingsStore::global(cx).update(cx, |s, cx| {
            s.update(|st| st.quad_shared_preview = false, cx);
        });
    });
    ws.update_in(cx, |ws, window, cx| {
        ws.apply_layout(LayoutPreset::QuadGrid, window, cx);
        ws.focus_quadrant(0, window, cx);
    });
    settle(cx);

    let views: Vec<_> = ws.update(cx, |ws, _| ws.tab_views().cloned().collect());
    let states = |cx: &mut VisualTestContext| {
        views
            .iter()
            .map(|v| v.update(cx, |v, _| v.display.preview_pane))
            .collect::<Vec<_>>()
    };
    views[0].update(cx, crate::explorer::Explorer::toggle_preview_pane);
    views[2].update(cx, crate::explorer::Explorer::toggle_preview_pane);
    settle(cx);

    assert_eq!(states(cx), [true, false, true, false]);
    assert!(
        ws.update(cx, |ws, _| ws.shared_preview_for_test())
            .is_none()
    );
    assert!(!drawn(cx, "shared-preview"));
    assert!(
        views[0].update(cx, |v, _| v.fit_for_test().0),
        "Q1 draws its own inner preview"
    );
    assert!(
        !views[1].update(cx, |v, _| v.fit_for_test().0),
        "Q2 stays without preview"
    );

    // Turning shared preview back on merges into one shared preview on the right.
    cx.update(|_, cx| {
        crate::settings::SettingsStore::global(cx)
            .update(cx, |s, cx| s.update(|st| st.quad_shared_preview = true, cx));
    });
    settle(cx);
    assert!(
        ws.update(cx, |ws, _| ws.shared_preview_for_test())
            .is_some()
    );
    assert!(drawn(cx, "shared-preview"));
    assert_eq!(states(cx), [true, true, true, true]);
    for view in &views {
        assert!(!view.update(cx, |v, _| v.fit_for_test().0));
    }
}

#[gpui::test]
fn triple_layouts_keep_dormant_q4_and_tab_marks(cx: &mut TestAppContext) {
    let fs = FakeFs::new();
    for dir in [r"C:\a", r"C:\b", r"C:\c", r"C:\d"] {
        fs.insert_many(dir, 1);
    }
    let (ws, cx) = setup_workspace(cx, fs, r"C:\a");
    ws.update_in(cx, |ws, window, cx| {
        ws.apply_layout(LayoutPreset::QuadGrid, window, cx);
        ws.rename_pane(0, "Work");
        ws.rename_pane(1, "  ");
    });
    cx.run_until_parked();
    // Color the first tab through the menu action path.
    let rows = ws.update(cx, |ws, _| ws.tab_color_rows(0));
    assert_eq!(rows.len(), 9);
    ws.update_in(cx, |ws, window, _cx| {
        ws.set_tab_color(0, Some(crate::settings::TabColor::Red));
        let _ = window;
    });
    cx.run_until_parked();
    for layout in [
        LayoutPreset::TripleLeft,
        LayoutPreset::TripleRight,
        LayoutPreset::TripleColumns,
    ] {
        ws.update_in(cx, |ws, window, cx| ws.apply_layout(layout, window, cx));
        cx.run_until_parked();
        assert_eq!(ws.update(cx, |ws, _| ws.layout()), layout);
        // No tab lost: Q4's tab is dormant, still assigned to quadrant 4.
        let groups = quadrants(&ws, cx);
        assert!(
            groups.iter().all(|g| !g.is_empty()),
            "{layout:?} {groups:?}"
        );
        assert_eq!(ws.update(cx, |ws, _| ws.pane_label(0)), "Work");
        assert_eq!(ws.update(cx, |ws, _| ws.pane_label(1)), "Q2");
        // Ctrl+Alt+4 does nothing in a three-pane layout.
        let before = ws.update(cx, |ws, cx| ws.session_snapshot(cx).quad_active_quadrant);
        cx.simulate_keystrokes("ctrl-alt-4");
        cx.run_until_parked();
        assert_eq!(
            ws.update(cx, |ws, cx| ws.session_snapshot(cx).quad_active_quadrant),
            before
        );
    }
    // Back to quad: Q4 restored, color and pane name in the snapshot.
    ws.update_in(cx, |ws, window, cx| {
        ws.apply_layout(LayoutPreset::QuadGrid, window, cx);
    });
    cx.run_until_parked();
    let snapshot = ws.update(cx, |ws, cx| ws.session_snapshot(cx));
    assert_eq!(snapshot.pane_names[0].as_deref(), Some("Work"));
    assert_eq!(
        snapshot.pane_names.len(),
        1,
        "trailing unnamed panes left out"
    );
    assert!(
        snapshot
            .tabs
            .iter()
            .any(|t| t.color == Some(crate::settings::TabColor::Red)),
        "tab color persists"
    );
    // Layout dropdown lists all seven, current checked.
    let rows = crate::workspace::Workspace::layout_menu_rows(LayoutPreset::QuadGrid);
    assert_eq!(rows.len(), 7);
}

/// Pane strip tabs drag: reorder inside a pane by the insertion line, drop at a
/// position in another pane, and append by dropping on a pane body.
#[gpui::test]
fn quad_strip_tabs_drag_to_reorder_and_between_panes(cx: &mut TestAppContext) {
    let fs = FakeFs::new();
    for dir in [r"C:\a", r"C:\b"] {
        fs.insert_many(dir, 1);
    }
    let (ws, cx) = setup_workspace(cx, fs, r"C:\a");
    open_tab(&ws, cx, r"C:\b");
    ws.update_in(cx, |ws, window, cx| {
        ws.apply_layout(LayoutPreset::QuadGrid, window, cx);
        ws.focus_quadrant(0, window, cx);
    });
    settle(cx);
    assert_eq!(quadrants(&ws, cx)[0], [p(r"C:\a"), p(r"C:\b")]);

    let drag = |cx: &mut VisualTestContext, from: &str, to: gpui::Point<gpui::Pixels>| {
        let from_id: &'static str = from.to_owned().leak();
        let at = cx.debug_bounds(from_id).expect("tab drawn").center();
        cx.simulate_mouse_down(at, gpui::MouseButton::Left, gpui::Modifiers::none());
        cx.simulate_mouse_move(
            at + gpui::point(gpui::px(12.), gpui::px(1.)),
            Some(gpui::MouseButton::Left),
            gpui::Modifiers::none(),
        );
        cx.run_until_parked();
        cx.update(|_, cx| assert!(cx.has_active_drag(), "pane tab drag starts"));
        cx.simulate_mouse_move(to, Some(gpui::MouseButton::Left), gpui::Modifiers::none());
        cx.run_until_parked();
        cx.simulate_mouse_up(to, gpui::MouseButton::Left, gpui::Modifiers::none());
        cx.run_until_parked();
        settle(cx);
    };

    // Reorder in Q1: drag b (tab 1) to the left half of a (tab 0).
    let a = cx.debug_bounds("quadrant-tab-0").expect("a drawn");
    drag(
        cx,
        "quadrant-tab-1",
        gpui::point(a.left() + gpui::px(4.), a.center().y),
    );
    assert_eq!(
        quadrants(&ws, cx)[0],
        [p(r"C:\b"), p(r"C:\a")],
        "reordered inside the pane"
    );

    // Across panes at a position: drag a (now tab 1) before Q2's tab (tab 2).
    let q2 = cx.debug_bounds("quadrant-tab-2").expect("Q2 tab drawn");
    drag(
        cx,
        "quadrant-tab-1",
        gpui::point(q2.left() + gpui::px(4.), q2.center().y),
    );
    let groups = quadrants(&ws, cx);
    assert_eq!(groups[0], [p(r"C:\b")], "{groups:?}");
    assert_eq!(
        groups[1][0],
        p(r"C:\a"),
        "landed before Q2's tab: {groups:?}"
    );
    assert_eq!(groups[1].len(), 2, "{groups:?}");

    // Append: drag b (tab 0) onto Q3's body; Q1 keeps a replacement tab.
    let body = cx.debug_bounds("quadrant-2").expect("Q3 drawn");
    drag(
        cx,
        "quadrant-tab-0",
        gpui::point(body.center().x, body.bottom() - gpui::px(40.)),
    );
    let groups = quadrants(&ws, cx);
    assert_eq!(groups[0].len(), 1, "replacement left behind: {groups:?}");
    assert_eq!(
        groups[2].last(),
        Some(&p(r"C:\b")),
        "appended to Q3: {groups:?}"
    );
}

/// Settings in quad opens full-page over the content area and has a close button that returns
/// directly to the four quadrants without disturbing them.
#[gpui::test]
fn quad_settings_opens_full_page_and_closes_back_to_quad(cx: &mut TestAppContext) {
    let fs = FakeFs::new();
    fs.insert_many(r"C:\a", 1);
    let (ws, cx) = setup_workspace(cx, fs, r"C:\a");
    ws.update_in(cx, |ws, window, cx| {
        ws.apply_layout(LayoutPreset::QuadGrid, window, cx);
    });
    cx.run_until_parked();
    cx.dispatch_action(crate::workspace::OpenSettings);
    cx.run_until_parked();
    assert!(
        cx.debug_bounds("settings-nav").is_some(),
        "Settings drawn full-page"
    );
    let close = cx
        .debug_bounds("settings-close")
        .expect("Settings close button drawn");
    for quadrant in 0..4 {
        assert!(
            !drawn(cx, &format!("quadrant-{quadrant}")),
            "quadrant {quadrant} covered while Settings is open"
        );
    }
    cx.simulate_click(close.center(), gpui::Modifiers::none());
    cx.run_until_parked();
    assert!(cx.debug_bounds("settings-nav").is_none(), "Settings closed");
    for quadrant in 0..4 {
        assert!(
            drawn(cx, &format!("quadrant-{quadrant}")),
            "quadrant {quadrant} restored after closing Settings"
        );
    }
}

#[gpui::test]
fn quad_pane_color_presets_and_gradient_propagation(cx: &mut TestAppContext) {
    use crate::settings::{PaneColor, PaneGradientDir};
    use crate::workspace::SidebarAction;

    let fs = FakeFs::new();
    fs.insert_many(r"C:\a", 1);
    let (ws, cx) = setup_workspace(cx, fs, r"C:\a");
    ws.update_in(cx, |ws, window, cx| {
        ws.apply_layout(LayoutPreset::QuadGrid, window, cx);
        ws.focus_quadrant(0, window, cx);
    });
    cx.run_until_parked();

    let rows = ws.update(cx, |ws, _| ws.pane_color_rows(0));
    assert_eq!(rows.len(), 8 + 6 + 2);
    let solids: Vec<String> = rows
        .iter()
        .filter_map(|(_, action)| match action {
            SidebarAction::SetPaneColor {
                spec: Some(spec), ..
            } if !spec.starts_with("grad:") => Some(spec.clone()),
            _ => None,
        })
        .collect();
    let grads: Vec<String> = rows
        .iter()
        .filter_map(|(_, action)| match action {
            SidebarAction::SetPaneColor {
                spec: Some(spec), ..
            } if spec.starts_with("grad:") => Some(spec.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(solids.len(), 8);
    assert_eq!(grads.len(), 6);
    for spec in &solids {
        assert!(matches!(PaneColor::parse(spec), Some(PaneColor::Solid(_))));
    }
    for spec in &grads {
        assert!(matches!(
            PaneColor::parse(spec),
            Some(PaneColor::Gradient(_, _, PaneGradientDir::Diag))
        ));
    }

    let picked = grads[0].clone();
    ws.update(cx, |ws, cx| {
        ws.set_pane_color(0, Some(picked.clone()));
        cx.notify();
    });
    cx.run_until_parked();
    let pane_color = ws.update(cx, |ws, cx| ws.active_view().read(cx).pane.color);
    assert_eq!(pane_color, PaneColor::parse(&picked));
    assert!(drawn(cx, "pane-color-wash"));

    ws.update(cx, |ws, cx| {
        ws.set_pane_color(0, None);
        cx.notify();
    });
    cx.run_until_parked();
    let cleared = ws.update(cx, |ws, cx| ws.active_view().read(cx).pane.color);
    assert_eq!(cleared, None);
}

/// Multi-pane quad layouts replace the single-target "next quadrant" peer actions with explicit
/// target-pane submenus for Copy, Move, and Open, and hide the ambiguous toolbar peer buttons.
#[gpui::test]
fn quad_context_menu_offers_target_pane_submenus_and_hides_peer_toolbar(cx: &mut TestAppContext) {
    let fs = FakeFs::new();
    fs.insert_dir(r"C:\a", vec![dir("sub"), file("one.txt", 1)]);
    fs.insert_dir(r"C:\b", vec![]);
    fs.insert_dir(r"C:\c", vec![]);
    let shell = Arc::new(FakeShell::default());
    apply_to_fake_fs(&fs, &shell);
    let (ws, cx) = setup_workspace_with(cx, Arc::clone(&fs), Arc::clone(&shell), r"C:\a");
    let q0 = ws.update(cx, |ws, _| ws.active_view().clone());
    wait_until(cx, &q0, "load Q1", loaded(r"C:\a"));

    ws.update_in(cx, |ws, window, cx| {
        ws.apply_layout(LayoutPreset::QuadGrid, window, cx);
        ws.focus_quadrant(1, window, cx);
        let v = ws.active_view().clone();
        v.update(cx, |e, cx| e.navigate(p(r"C:\b"), NavKind::New, cx));
        ws.focus_quadrant(2, window, cx);
        let v = ws.active_view().clone();
        v.update(cx, |e, cx| e.navigate(p(r"C:\c"), NavKind::New, cx));
        ws.focus_quadrant(0, window, cx);
    });
    cx.run_until_parked();
    let (q1, q2) = ws.update(cx, |ws, _| {
        let views: Vec<_> = ws.tab_views().collect();
        (views[1].clone(), views[2].clone())
    });
    wait_until(cx, &q1, "load Q2", loaded(r"C:\b"));
    wait_until(cx, &q2, "load Q3", loaded(r"C:\c"));
    cx.run_until_parked();

    // Selecting a file in Q1: peer toolbar buttons stay hidden in quad mode.
    assert!(
        q0.update(cx, |v, _| v.pane.peer.is_none()
            && v.pane.quad_peers.len() == 3),
        "quad pane carries quad_peers without single-target peer"
    );
    right_click(&q0, cx, Some(1));
    assert!(cx.debug_bounds("sel-copy-peer").is_none());
    assert!(cx.debug_bounds("sel-move-peer").is_none());
    let labels = menu_labels(&q0, cx).expect("file context menu opens");
    assert!(labels.contains(&format!("{} ›", t!("menu.copy_to_pane"))));
    assert!(labels.contains(&format!("{} ›", t!("menu.move_to_pane"))));

    // Submenu lists only the panes currently showing folders (Q2 and Q3, skipping Q4 on Home).
    super::popup_menus::highlight_row(cx, &t!("menu.copy_to_pane"));
    cx.simulate_keystrokes("right");
    let copy_targets = q0.update(cx, |v, _| {
        v.context_menu.open.as_ref().map(|m| m.labels_at(1))
    });
    let expected_copy = vec![
        format!("{} — b", t!("quad.quadrant", n = 2)),
        format!("{} — c", t!("quad.quadrant", n = 3)),
    ];
    assert_eq!(copy_targets, Some(expected_copy));

    // Triggering CopyToQuadrant(2) copies one.txt into Q3 (C:\c).
    run_command(&q0, cx, MenuCommand::CopyToQuadrant(2));
    wait_shell("copy to Q3", || !shell.ops().is_empty());
    assert_eq!(
        shell.ops(),
        [FileOp::Copy {
            sources: vec![p(r"C:\a\one.txt")],
            dest: p(r"C:\c"),
        }]
    );

    // Right-clicking a folder offers "Open in pane" listing all three other quadrants (incl. Q4).
    right_click(&q0, cx, Some(0));
    let labels = menu_labels(&q0, cx).expect("folder context menu opens");
    assert!(labels.contains(&format!("{} ›", t!("menu.open_in_pane"))));
    super::popup_menus::highlight_row(cx, &t!("menu.open_in_pane"));
    cx.simulate_keystrokes("right");
    let open_targets = q0.update(cx, |v, _| {
        v.context_menu.open.as_ref().map(|m| m.labels_at(1))
    });
    assert_eq!(
        open_targets,
        Some(vec![
            format!("{} — b", t!("quad.quadrant", n = 2)),
            format!("{} — c", t!("quad.quadrant", n = 3)),
            t!("quad.quadrant", n = 4).into_owned(),
        ])
    );
    cx.simulate_keystrokes("escape escape");
    cx.run_until_parked();
}

/// With saved workspaces present, clicking `layout-menu` or `toggle-tab-layout` inside the
/// sidebar Tabs heading must not bubble up to `tabs-header`'s workspace-list popup.
#[gpui::test]
fn sidebar_tabs_header_buttons_do_not_trigger_workspace_list(cx: &mut TestAppContext) {
    use crate::settings::{SettingsStore, TabLayout};
    let fs = FakeFs::new();
    fs.insert_many(r"C:\a", 1);
    let (_ws, cx) = setup_workspace(cx, fs, r"C:\a");
    cx.update(|_, cx| {
        SettingsStore::global(cx).update(cx, |s, cx| {
            s.update(|st| st.tab_layout = TabLayout::Vertical, cx);
        });
        WorkspaceStore::global(cx).update(cx, |store, cx| {
            let tab = crate::settings::SessionTab {
                panes: vec![p(r"C:\a")],
                active_pane: 0,
                ratio: 0.5,
                pinned: false,
                name: None,
                synced: false,
                home: false,
                page: None,
                expanded: Vec::new(),
                searches: Vec::new(),
                quadrant: 0,
                quad_active: false,
                preview: Vec::new(),
                color: None,
                other: serde_json::Map::new(),
            };
            store
                .update(|w| w.save("Work", vec![tab], 0), cx)
                .expect("save workspace");
        });
    });
    settle(cx);

    let layout_btn = cx
        .debug_bounds("layout-menu")
        .expect("layout-menu drawn in sidebar tabs heading");
    cx.simulate_click(layout_btn.center(), gpui::Modifiers::none());
    settle(cx);
    let labels = super::side_menus::labels(cx).expect("layout dropdown opens");
    assert_eq!(
        labels.len(),
        7,
        "opened layout dropdown, not workspaces: {labels:?}"
    );
    cx.simulate_keystrokes("escape");
    settle(cx);

    let tab_btn = cx
        .debug_bounds("toggle-tab-layout")
        .expect("toggle-tab-layout drawn in sidebar tabs heading");
    cx.simulate_click(tab_btn.center(), gpui::Modifiers::none());
    settle(cx);
    assert_eq!(
        cx.update(|_, cx| SettingsStore::global(cx).read(cx).settings.tab_layout),
        TabLayout::Horizontal,
        "tabs switched to top"
    );
    assert!(
        super::side_menus::labels(cx).is_none(),
        "no workspace list popped up when toggling tab layout"
    );
}

/// Quad panes sit flush inside their quadrant border (no nested `paper_gap` or duplicate
/// `active-pane-outline`) and use the compact `s_20()` status row with no dead `file-list` padding.
#[gpui::test]
fn quad_paper_fills_border_flush_and_status_row_is_compact(cx: &mut TestAppContext) {
    let fs = FakeFs::new();
    fs.insert_many(r"C:\a", 4);
    let (ws, cx) = setup_workspace(cx, fs, r"C:\a");
    let q0 = ws.update(cx, |ws, _| ws.active_view().clone());
    wait_until(cx, &q0, "load Q1", loaded(r"C:\a"));

    ws.update_in(cx, |ws, window, cx| {
        ws.apply_layout(LayoutPreset::QuadGrid, window, cx);
        ws.focus_quadrant(0, window, cx);
    });
    settle(cx);

    for colored in [false, true] {
        ws.update(cx, |ws, cx| {
            ws.set_pane_color(0, colored.then(|| "#d97706".to_owned()));
            cx.notify();
        });
        settle(cx);
        assert!(
            !drawn(cx, "active-pane-outline"),
            "no duplicate inner border (colored={colored})"
        );
        let quad = cx.debug_bounds("quadrant-0").expect("quadrant-0 drawn");
        let list = q0.update(cx, |v, _| v.list_bounds_for_test());
        let right_gap = quad.right() - list.right();
        let bottom_gap = quad.bottom() - list.bottom();
        assert!(
            right_gap <= gpui::px(4.),
            "paper sits flush on right edge (colored={colored}): right_gap={right_gap:?}, quad={quad:?}, list={list:?}"
        );
        assert!(
            bottom_gap <= crate::theme::s_20() + gpui::px(4.),
            "compact status row with no dead gap (colored={colored}): bottom_gap={bottom_gap:?}, quad={quad:?}, list={list:?}"
        );
    }
}

#[gpui::test]
fn dual_columns_supports_pane_names_colors_and_shared_preview(cx: &mut TestAppContext) {
    let fs = FakeFs::new();
    for dir in [r"C:\a", r"C:\b"] {
        fs.insert_many(dir, 2);
    }
    let (ws, cx) = setup_workspace(cx, fs, r"C:\a");
    cx.simulate_resize(gpui::size(gpui::px(1600.), gpui::px(900.)));

    ws.update_in(cx, |ws, window, cx| {
        ws.apply_layout(LayoutPreset::DualColumns, window, cx);
        ws.focus_quadrant(0, window, cx);
    });
    settle(cx);

    assert_eq!(
        ws.update(cx, |ws, _| ws.layout()),
        LayoutPreset::DualColumns
    );
    assert!(drawn(cx, "quadrant-0"));
    assert!(drawn(cx, "quadrant-1"));
    assert!(drawn(cx, "quadrant-strip-0"));
    assert!(drawn(cx, "quadrant-strip-1"));
    assert!(!drawn(cx, "quadrant-strip-2"));
    let q0_bounds = cx.debug_bounds("quadrant-0").expect("quadrant-0 drawn");
    let q1_bounds = cx.debug_bounds("quadrant-1").expect("quadrant-1 drawn");
    assert!(q0_bounds.right() < q1_bounds.left());

    ws.update(cx, |ws, cx| {
        ws.rename_pane(0, "Left");
        ws.rename_pane(1, "Right");
        ws.set_pane_color(0, Some("#4f8ef7".to_owned()));
        ws.set_pane_color(1, Some("grad:#ff7e5f:#feb47b:diag".to_owned()));
        cx.notify();
    });
    settle(cx);

    let (labels, snapshot) = ws.update(cx, |ws, cx| {
        (
            (ws.pane_label(0), ws.pane_label(1)),
            ws.session_snapshot(cx),
        )
    });
    assert_eq!(labels, ("Left".to_owned(), "Right".to_owned()));
    assert_eq!(snapshot.pane_layout, Some(LayoutPreset::DualColumns));
    assert_eq!(
        snapshot.pane_names,
        vec![Some("Left".to_owned()), Some("Right".to_owned())]
    );
    assert_eq!(
        snapshot.pane_colors,
        vec![
            Some("#4f8ef7".to_owned()),
            Some("grad:#ff7e5f:#feb47b:diag".to_owned())
        ]
    );

    let views: Vec<_> = ws.update(cx, |ws, _| ws.tab_views().cloned().collect());
    assert_eq!(views.len(), 2);
    assert!(views[0].update(cx, |v, _| v.pane.color.is_some()));
    assert!(views[1].update(cx, |v, _| v.pane.color.is_some()));

    views[0].update(cx, crate::explorer::Explorer::toggle_preview_pane);
    settle(cx);
    assert!(
        ws.update(cx, |ws, _| ws.shared_preview_for_test())
            .is_some()
    );
    assert!(drawn(cx, "shared-preview"));
}
