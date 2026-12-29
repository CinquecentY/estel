use super::*;

fn scene(id: &str) -> Scope {
    Scope::Scene(id.into())
}

/// One pane with the scenes `ids` open, permanent, the last active.
fn with_scenes(ids: &[&str]) -> Workspace {
    let mut workspace = Workspace::empty();
    for id in ids {
        workspace.open(0, scene(id), Opening::Permanent);
    }
    workspace.check().unwrap();
    workspace
}

fn scopes(workspace: &Workspace, pane: usize) -> Vec<Scope> {
    workspace.panes()[pane]
        .tabs()
        .iter()
        .map(|t| t.scope.clone())
        .collect()
}

fn active_scope(workspace: &Workspace) -> Scope {
    workspace.active_tab().unwrap().scope.clone()
}

#[test]
fn the_default_is_one_pane_with_the_manuscript() {
    let workspace = Workspace::default();
    assert_eq!(workspace.panes().len(), 1);
    assert_eq!(scopes(&workspace, 0), [Scope::Manuscript]);
    assert!(!workspace.active_tab().unwrap().preview);
}

#[test]
fn a_new_permanent_tab_goes_right_after_the_active_one() {
    let mut workspace = with_scenes(&["a", "b", "c"]);
    workspace.activate(0, 0);
    workspace.open(0, scene("d"), Opening::Permanent);
    assert_eq!(
        scopes(&workspace, 0),
        [scene("a"), scene("d"), scene("b"), scene("c")]
    );
    assert_eq!(active_scope(&workspace), scene("d"));
}

#[test]
fn a_preview_replaces_the_preview_slot_in_place_and_one_already_open_is_focused() {
    let mut workspace = with_scenes(&["a", "b"]);
    workspace.activate(0, 0);
    workspace.open(0, scene("p"), Opening::Preview);
    assert_eq!(scopes(&workspace, 0), [scene("a"), scene("p"), scene("b")]);
    workspace.activate(0, 2);
    let id = workspace.open(0, scene("q"), Opening::Preview);
    assert_eq!(scopes(&workspace, 0), [scene("a"), scene("q"), scene("b")]);
    assert!(workspace.panes()[0].tabs()[1].preview);
    assert_eq!(workspace.active_tab().unwrap().id, id);
    // Already open: focused, not opened twice.
    workspace.open(0, scene("a"), Opening::Preview);
    assert_eq!(workspace.panes()[0].tabs().len(), 3);
    assert_eq!(active_scope(&workspace), scene("a"));
    workspace.check().unwrap();
}

#[test]
fn keep_open_and_a_permanent_opening_make_a_preview_stay() {
    let mut workspace = with_scenes(&["a"]);
    let id = workspace.open(0, scene("p"), Opening::Preview);
    workspace.keep_open(id);
    assert!(!workspace.active_tab().unwrap().preview);
    let id = workspace.open(0, scene("q"), Opening::Preview);
    workspace.open(0, scene("q"), Opening::Permanent);
    assert_eq!(workspace.find(id), Some((0, 2)));
    assert!(!workspace.active_tab().unwrap().preview);
    // A new preview now takes a place of its own.
    workspace.open(0, scene("r"), Opening::Preview);
    assert_eq!(workspace.panes()[0].tabs().len(), 4);
}

#[test]
fn split_opens_the_active_scope_permanent_in_the_other_pane_and_never_a_third() {
    let mut workspace = Workspace::default();
    let first = workspace.split().unwrap();
    assert_eq!(workspace.panes().len(), 2);
    assert_eq!(workspace.active_pane(), 1);
    assert_eq!(scopes(&workspace, 1), [Scope::Manuscript]);
    // Again: the other pane shows it already, so that tab is focused.
    workspace.focus_pane(0);
    assert_eq!(workspace.split(), Some(first));
    assert_eq!(workspace.panes().len(), 2);
    assert_eq!(workspace.active_pane(), 1);
    // From pane 2 into pane 1, at the end there.
    workspace.open(1, scene("x"), Opening::Preview);
    workspace.split();
    assert_eq!(scopes(&workspace, 0), [Scope::Manuscript, scene("x")]);
    assert!(!workspace.active_tab().unwrap().preview);
    assert_eq!(workspace.active_pane(), 0);
    workspace.check().unwrap();
}

#[test]
fn open_in_other_pane_goes_to_the_end_and_takes_the_focus() {
    let mut workspace = with_scenes(&["a", "b"]);
    workspace.split();
    workspace.open_in_other(0, 0);
    assert_eq!(scopes(&workspace, 1), [scene("b"), scene("a")]);
    assert_eq!(workspace.active_pane(), 1);
    assert_eq!(active_scope(&workspace), scene("a"));
}

#[test]
fn move_keeps_the_tab_and_closes_the_source_when_the_other_pane_has_the_scope() {
    let mut workspace = with_scenes(&["a", "b"]);
    let b = workspace.panes()[0].tabs()[1].id;
    assert_eq!(workspace.move_to_other(0, 1), Some(Moved::Moved(b)));
    assert_eq!(scopes(&workspace, 0), [scene("a")]);
    assert_eq!(workspace.find(b), Some((1, 0)));
    assert_eq!(workspace.active_pane(), 1);
    // The other pane shows `b` already: focused there, the source closes.
    workspace.open(0, scene("b"), Opening::Permanent);
    let source = workspace.active_tab().unwrap().id;
    assert_eq!(workspace.move_to_other(0, 1), Some(Moved::Closed(source)));
    assert_eq!(scopes(&workspace, 0), [scene("a")]);
    assert_eq!(workspace.active_tab().unwrap().id, b);
    workspace.check().unwrap();
}

#[test]
fn moving_a_preview_makes_it_permanent() {
    let mut workspace = with_scenes(&["a"]);
    workspace.open(0, scene("p"), Opening::Preview);
    workspace.move_to_other(0, 1);
    assert!(!workspace.active_tab().unwrap().preview);
}

#[test]
fn moving_pane_ones_last_tab_leaves_it_empty_and_pane_twos_closes_the_split() {
    let mut workspace = with_scenes(&["a"]);
    workspace.move_to_other(0, 0);
    assert_eq!(workspace.panes().len(), 2);
    assert!(workspace.panes()[0].is_empty());
    assert_eq!(workspace.panes()[0].active(), None);
    workspace.check().unwrap();
    // Pane 2's last tab goes back: one pane remains, holding it.
    workspace.move_to_other(1, 0);
    assert_eq!(workspace.panes().len(), 1);
    assert_eq!(scopes(&workspace, 0), [scene("a")]);
    assert_eq!(workspace.active_pane(), 0);
}

#[test]
fn closing_the_active_tab_activates_its_right_neighbour_else_its_left_one() {
    let mut workspace = with_scenes(&["a", "b", "c"]);
    workspace.activate(0, 1);
    workspace.close(0, 1);
    assert_eq!(active_scope(&workspace), scene("c"));
    workspace.close(0, 1);
    assert_eq!(active_scope(&workspace), scene("a"));
    // Closing a tab that is not active keeps the active one.
    let mut workspace = with_scenes(&["a", "b", "c"]);
    workspace.close(0, 0);
    assert_eq!(active_scope(&workspace), scene("c"));
    assert_eq!(workspace.panes()[0].active(), Some(1));
}

#[test]
fn closing_pane_twos_last_tab_leaves_one_pane_and_pane_ones_leaves_it_empty() {
    let mut workspace = with_scenes(&["a"]);
    workspace.split();
    workspace.close(1, 0);
    assert_eq!(workspace.panes().len(), 1);
    assert_eq!(workspace.active_pane(), 0);
    workspace.split();
    workspace.close(0, 0);
    assert_eq!(workspace.panes().len(), 2);
    assert!(workspace.panes()[0].is_empty());
    workspace.check().unwrap();
    workspace.close(1, 0);
    assert_eq!(workspace.panes().len(), 1);
    assert!(workspace.panes()[0].is_empty());
    assert_eq!(workspace.active_tab(), None);
    workspace.check().unwrap();
}

#[test]
fn close_others_and_close_to_the_right_keep_the_menus_tab_and_the_other_pane() {
    let mut workspace = with_scenes(&["a", "b", "c", "d"]);
    workspace.open(0, scene("p"), Opening::Preview);
    workspace.split();
    workspace.activate(0, 4);
    assert_eq!(workspace.closable(0, 1), (4, 3));
    let closed = workspace.close_to_the_right(0, 1);
    assert_eq!(closed.len(), 3);
    assert_eq!(scopes(&workspace, 0), [scene("a"), scene("b")]);
    // The active tab was closed: the menu's tab is active.
    assert_eq!(workspace.panes()[0].active(), Some(1));
    let closed = workspace.close_others(0, 0);
    assert_eq!(closed.len(), 1);
    assert_eq!(scopes(&workspace, 0), [scene("a")]);
    assert_eq!(workspace.panes()[1].tabs().len(), 1);
    assert_eq!(workspace.closable(0, 0), (0, 0));
    assert!(workspace.close_others(0, 0).is_empty());
    workspace.check().unwrap();
}

#[test]
fn a_walk_follows_the_last_used_order_and_only_its_end_reorders_it() {
    let mut workspace = with_scenes(&["a", "b", "c"]);
    // Used in the order a, c, b.
    workspace.activate(0, 0);
    workspace.activate(0, 2);
    workspace.activate(0, 1);
    assert_eq!(
        workspace.walk(false).map(|_| active_scope(&workspace)),
        Some(scene("c"))
    );
    assert_eq!(
        workspace.walk(false).map(|_| active_scope(&workspace)),
        Some(scene("a"))
    );
    workspace.end_walk();
    // `a` is now the latest; `b` before it.
    assert_eq!(
        workspace.walk(false).map(|_| active_scope(&workspace)),
        Some(scene("b"))
    );
    workspace.end_walk();
    assert_eq!(
        workspace.walk(true).map(|_| active_scope(&workspace)),
        Some(scene("c"))
    );
    workspace.end_walk();
    assert_eq!(active_scope(&workspace), scene("c"));
    workspace.check().unwrap();
}

#[test]
fn tabs_never_active_rank_after_the_others_in_strip_order() {
    let file: WorkspaceFile = WorkspaceFile::parse(
        r#"{ "panes": [ { "tabs": [ {"kind":"scene","id":"a"}, {"kind":"scene","id":"b"},
             {"kind":"scene","id":"c"} ], "active": 2, "recent": [2] } ] }"#,
    )
    .unwrap();
    let (mut workspace, _) = Workspace::restore(&file, |_| true);
    let order: Vec<Scope> = workspace.panes()[0]
        .last_used()
        .iter()
        .map(|id| {
            workspace.panes()[0].tabs()[workspace.find(*id).unwrap().1]
                .scope
                .clone()
        })
        .collect();
    assert_eq!(order, [scene("c"), scene("a"), scene("b")]);
    workspace.walk(false);
    assert_eq!(active_scope(&workspace), scene("a"));
}

#[test]
fn stepping_goes_left_and_right_in_strip_order_round_the_end() {
    let mut workspace = with_scenes(&["a", "b", "c"]);
    workspace.activate(0, 1);
    workspace.step(true);
    assert_eq!(active_scope(&workspace), scene("c"));
    workspace.step(true);
    assert_eq!(active_scope(&workspace), scene("a"));
    workspace.step(false);
    assert_eq!(active_scope(&workspace), scene("c"));
}

#[test]
fn an_empty_pane_takes_no_tab_keys_and_a_missing_pane_no_focus() {
    let mut workspace = Workspace::empty();
    assert_eq!(workspace.step(true), None);
    assert_eq!(workspace.walk(false), None);
    assert_eq!(workspace.close(0, 0), None);
    assert_eq!(workspace.split(), None);
    assert!(!workspace.focus_pane(1));
    assert!(workspace.focus_pane(0));
}

#[test]
fn the_most_recently_used_of_two_same_tabs_is_focused() {
    let file: WorkspaceFile = WorkspaceFile::parse(
        r#"{ "panes": [ { "tabs": [ {"kind":"scene","id":"a"}, {"kind":"scene","id":"x"},
             {"kind":"scene","id":"a"} ], "active": 1, "recent": [1, 2, 0] } ] }"#,
    )
    .unwrap();
    let (mut workspace, _) = Workspace::restore(&file, |_| true);
    workspace.open(0, scene("a"), Opening::Preview);
    assert_eq!(workspace.panes()[0].active(), Some(2));
}

#[test]
fn a_session_reads_back_as_written() {
    let mut workspace = with_scenes(&["a", "b"]);
    workspace.open(0, Scope::Container("ch".into()), Opening::Preview);
    workspace.split();
    workspace.open(1, scene("z"), Opening::Permanent);
    workspace.activate(0, 0);
    let page = |id: TabId| {
        (
            Some(Scroll {
                scene: format!("s{}", id.0),
                offset: id.0 as f64,
            }),
            Some(Caret {
                scene: format!("s{}", id.0),
                anchor: 1,
                head: 2,
            }),
        )
    };
    let file = workspace.to_file(page, LeftDock::default());
    let text = file.to_text();
    assert!(text.contains("\"kind\": \"container\""), "{text}");
    assert!(text.contains("\"preview\": true"), "{text}");
    assert!(!text.contains("version"));
    let back: WorkspaceFile = WorkspaceFile::parse(&text).unwrap();
    let (restored, places) = Workspace::restore(&back, |_| true);
    assert_eq!(restored.active_pane(), workspace.active_pane());
    for pane in 0..2 {
        assert_eq!(scopes(&restored, pane), scopes(&workspace, pane));
        assert_eq!(
            restored.panes()[pane].active(),
            workspace.panes()[pane].active()
        );
        let order = |w: &Workspace| -> Vec<usize> {
            w.panes()[pane]
                .last_used()
                .iter()
                .map(|id| w.find(*id).unwrap().1)
                .collect()
        };
        assert_eq!(order(&restored), order(&workspace));
        let previews = |w: &Workspace| -> Vec<bool> {
            w.panes()[pane].tabs().iter().map(|t| t.preview).collect()
        };
        assert_eq!(previews(&restored), previews(&workspace));
    }
    assert_eq!(places.len(), 5);
    // The second write equals the first.
    let again = restored.to_file(|id| places[&id].clone(), LeftDock::default());
    assert_eq!(again.panes.len(), 2);
    assert_eq!(again.panes[0].tabs[0].caret, file.panes[0].tabs[0].caret);
}

#[test]
fn restoring_skips_what_is_gone_and_reads_the_rest_leniently() {
    let file: WorkspaceFile = WorkspaceFile::parse(
        r#"{ "panes": [
             { "tabs": [ {"kind":"scene","id":"gone"}, {"kind":"scene","id":"a","preview":true},
                         {"kind":"scene","id":"b","preview":true}, {"kind":"odd"},
                         {"kind":"scene"} ], "active": 9, "recent": [7, 2, 2, 0] },
             { "tabs": [ {"kind":"container","id":"gone"} ] },
             { "tabs": [ {"kind":"manuscript"} ] } ],
           "active_pane": 5 }"#,
    )
    .unwrap();
    let (workspace, places) = Workspace::restore(&file, |scope| {
        *scope != scene("gone") && *scope != Scope::Container("gone".into())
    });
    workspace.check().unwrap();
    assert_eq!(workspace.panes().len(), 1);
    assert_eq!(scopes(&workspace, 0), [scene("a"), scene("b")]);
    assert_eq!(
        workspace.panes()[0]
            .tabs()
            .iter()
            .map(|t| t.preview)
            .collect::<Vec<_>>(),
        [true, false]
    );
    // The active index did not fit; the latest used that did is active.
    assert_eq!(workspace.panes()[0].active(), Some(1));
    assert_eq!(places.len(), 2);
    // Nothing left: the default.
    let (workspace, _) = Workspace::restore(&file, |_| false);
    assert_eq!(workspace, Workspace::default());
    let (workspace, _) = Workspace::restore(&WorkspaceFile::default(), |_| true);
    assert_eq!(workspace, Workspace::default());
}

#[test]
fn any_run_of_operations_keeps_the_rules() {
    let mut seed: u64 = 0x5eed;
    let mut next = |n: u64| {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (seed >> 33) % n
    };
    for _ in 0..20 {
        let mut workspace = Workspace::default();
        for step in 0..400 {
            let panes = workspace.panes().len() as u64;
            let pane = next(panes) as usize;
            let count = workspace.panes()[pane].tabs().len().max(1) as u64;
            let index = next(count) as usize;
            let scope = match next(3) {
                0 => Scope::Manuscript,
                1 => Scope::Container(format!("c{}", next(3))),
                _ => scene(&format!("s{}", next(6))),
            };
            match next(14) {
                0 => {
                    workspace.open(pane, scope, Opening::Preview);
                }
                1 => {
                    workspace.open(pane, scope, Opening::Permanent);
                }
                2 => {
                    workspace.split();
                }
                3 => {
                    workspace.open_in_other(pane, index);
                }
                4 => {
                    workspace.move_to_other(pane, index);
                }
                5 => {
                    workspace.close(pane, index);
                }
                6 => {
                    workspace.close_others(pane, index);
                }
                7 => {
                    workspace.close_to_the_right(pane, index);
                }
                8 => {
                    workspace.walk(next(2) == 0);
                }
                9 => workspace.end_walk(),
                10 => {
                    workspace.step(next(2) == 0);
                }
                11 => {
                    workspace.focus_pane(next(3) as usize);
                }
                12 => workspace.activate(pane, index),
                _ => {
                    if let Some(id) = workspace.tab_ids().first().copied() {
                        workspace.keep_open(id);
                    }
                }
            }
            if let Err(error) = workspace.check() {
                panic!("step {step}: {error}: {workspace:?}");
            }
        }
    }
}

#[test]
fn an_empty_first_pane_beside_a_second_with_tabs_comes_back_as_it_was() {
    let mut workspace = with_scenes(&["a"]);
    workspace.split();
    workspace.close(0, 0);
    let file = workspace.to_file(|_| (None, None), LeftDock::default());
    let (restored, _) = Workspace::restore(&file, |_| true);
    restored.check().unwrap();
    assert_eq!(restored.panes().len(), 2);
    assert!(restored.panes()[0].is_empty());
    assert_eq!(scopes(&restored, 1), [scene("a")]);
    assert_eq!(restored.active_pane(), workspace.active_pane());
    // With the second pane's scene gone as well, the default.
    let (restored, _) = Workspace::restore(&file, |_| false);
    assert_eq!(restored, Workspace::default());
}

#[test]
fn a_tab_opened_behind_the_active_one_leaves_it_active() {
    let mut w = Workspace::default();
    let first = w.open(0, Scope::Scene("a".into()), Opening::Permanent);
    let behind = w.open_behind(0, Scope::Scene("b".into()));
    assert_eq!(w.active_tab().map(|tab| tab.id), Some(first));
    let tabs: Vec<_> = w.panes()[0]
        .tabs()
        .iter()
        .map(|tab| (tab.id, tab.preview))
        .collect();
    assert!(tabs.contains(&(behind, false)));
    // In a pane with no tab it is the active one.
    let mut empty = Workspace::default();
    empty.close(0, 0);
    let only = empty.open_behind(0, Scope::Scene("c".into()));
    assert_eq!(empty.active_tab().map(|tab| tab.id), Some(only));
}
