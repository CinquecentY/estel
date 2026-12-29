//! The window that offers unsaved text back, the save state at the right of
//! the status bar, and the prompt every way out of a project goes through
//! when a scene cannot be saved.

use std::path::{Path, PathBuf};
use std::time::Duration;

use estel_io::journal::{CORRUPT, Entry, PENDING, recovery_dir};
use estel_ui::theme::ThemeName;
use estel_ui::{MainWindow, open_main_window};
use estel_workspace::WorkspaceSession;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{AnyWindowHandle, AppContext, Entity, TestAppContext, VisualTestContext, px, size};

struct Win {
    handle: AnyWindowHandle,
    view: Entity<MainWindow>,
}

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    estel_io::project::write_plain_project(dir.path(), "Test", files).unwrap();
    dir
}

const ONE: (&str, &str) = (
    "a.md",
    "---\nid: scn_0000000a\ntitle: The Arrival\n---\n\nAlpha.\n",
);
const TWO: (&str, &str) = (
    "b.md",
    "---\nid: scn_0000000b\ntitle: The Gate\n---\n\nBravo.\n",
);

/// Leaves a copy of `text` for the scene `id` in `pending/`, as a stopped
/// program would.
fn leave_pending(root: &Path, id: &str, file: &str, text: &str, at: &str) -> PathBuf {
    let mut entry = Entry::new(
        id,
        &format!("manuscript/Chapter/{file}"),
        text.to_owned(),
        String::new(),
    );
    entry.written_at = at.to_owned();
    let folder = recovery_dir(root).join(PENDING);
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join(entry.pending_name(1));
    std::fs::write(&path, entry.to_json()).unwrap();
    path
}

async fn open(cx: &mut TestAppContext, session: WorkspaceSession, theme: ThemeName) -> Win {
    cx.update(gpui_kit::init);
    cx.update(estel_ui::prepare_app);
    let (handle, view) = cx
        .update(|cx| open_main_window(cx, theme, session))
        .await
        .expect("the main window opens");
    let win = Win { handle, view };
    VisualTestContext::from_window(win.handle, cx).simulate_resize(size(px(1440.0), px(900.0)));
    cx.update_window(win.handle, |_, window, _| window.activate_window())
        .unwrap();
    cx.run_until_parked();
    draw(cx, &win);
    win
}

fn draw(cx: &mut TestAppContext, win: &Win) {
    cx.update_window(win.handle, |_, window, cx| window.render_frame(cx))
        .unwrap();
}

fn with<R>(
    cx: &mut TestAppContext,
    win: &Win,
    body: impl FnOnce(&mut gpui_kit::Window, &mut gpui_kit::App) -> R,
) -> R {
    let result = cx
        .update_window(win.handle, |_, window, cx| {
            window.render_frame(cx);
            let result = body(window, cx);
            window.render_frame(cx);
            result
        })
        .unwrap();
    cx.run_until_parked();
    draw(cx, win);
    result
}

fn press(cx: &mut TestAppContext, win: &Win, keys: &str) {
    with(cx, win, |window, cx| {
        for key in keys.split(' ') {
            window.press(key, cx);
        }
    });
}

fn click(cx: &mut TestAppContext, win: &Win, id: impl Into<gpui_kit::ElementId>) {
    let id = id.into();
    with(cx, win, |window, cx| window.click(id, cx));
}

fn shows(cx: &mut TestAppContext, win: &Win, id: impl Into<gpui_kit::ElementId>) -> bool {
    let id = id.into();
    with(cx, win, |window, _| window.try_find(id).is_some())
}

fn label(cx: &mut TestAppContext, win: &Win, id: impl Into<gpui_kit::ElementId>) -> Option<String> {
    let id = id.into();
    with(cx, win, |window, _| {
        window
            .try_find(id)
            .and_then(|found| found.label().map(|l| l.to_string()))
    })
}

fn focused(
    cx: &mut TestAppContext,
    win: &Win,
    focus: impl Fn(&MainWindow) -> gpui_kit::FocusHandle,
) -> bool {
    with(cx, win, |window, cx| {
        focus(win.view.read(cx)).is_focused(window)
    })
}

fn first_text(cx: &mut TestAppContext, win: &Win) -> String {
    win.view.read_with(cx, |main, cx| {
        let session = main.session().read(cx);
        let doc = session.store().ids()[0];
        session.body_now(doc).unwrap()
    })
}

fn pending(root: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(recovery_dir(root).join(PENDING))
        .map(|items| {
            items
                .flatten()
                .map(|item| item.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

fn recovery_open(cx: &mut TestAppContext, win: &Win) -> bool {
    win.view.read_with(cx, |main, _| main.recovery.is_some())
}

#[gpui_kit::test]
async fn a_project_left_with_unsaved_text_opens_with_the_window_and_esc_decides_later(
    cx: &mut TestAppContext,
) {
    let dir = project(&[ONE, TWO]);
    let file = leave_pending(
        dir.path(),
        "scn_0000000a",
        "a.md",
        "---\nid: scn_0000000a\ntitle: The Arrival\n---\n\nAlpha. And more words.\n",
        "2026-12-29T18:51:00Z",
    );
    let (session, _) = WorkspaceSession::open_project(dir.path()).unwrap();
    let win = open(cx, session, ThemeName::SlateDark).await;
    assert!(recovery_open(cx, &win));
    assert_eq!(
        label(cx, &win, "recovery-title").as_deref(),
        Some("Recover Unsaved Text")
    );
    assert!(shows(cx, &win, ("recovery-row", 0usize)));
    assert!(!shows(cx, &win, ("recovery-row", 1usize)));
    // The focus opens on the first row.
    assert!(focused(cx, &win, |main| main
        .recovery
        .as_ref()
        .unwrap()
        .focus
        .list
        .clone()));
    let meta = label(cx, &win, "recovery-meta").unwrap();
    assert!(meta.starts_with("Recovered "), "{meta}");
    assert!(meta.contains(" vs saved "), "{meta}");
    assert!(meta.ends_with("· +3 w / −0 w"), "{meta}");
    // Tab stays inside: the list, Restore, Discard, ×, and round.
    let order: Vec<fn(&MainWindow) -> gpui_kit::FocusHandle> = vec![
        |main| main.recovery.as_ref().unwrap().focus.restore.clone(),
        |main| main.recovery.as_ref().unwrap().focus.discard.clone(),
        |main| main.recovery.as_ref().unwrap().focus.close.clone(),
        |main| main.recovery.as_ref().unwrap().focus.list.clone(),
    ];
    for next in order {
        press(cx, &win, "tab");
        assert!(focused(cx, &win, next));
    }
    // Esc: the window goes, the copy stays, the page has the focus.
    press(cx, &win, "escape");
    assert!(!recovery_open(cx, &win));
    assert!(file.exists());
    assert_eq!(first_text(cx, &win), "Alpha.\n");
    assert_eq!(
        label(cx, &win, "status-recovery").as_deref(),
        Some("Recovery pending")
    );
    // Review opens it again.
    click(cx, &win, "status-review");
    assert!(recovery_open(cx, &win));
    click(cx, &win, "recovery-close");
    assert!(!recovery_open(cx, &win));
    assert!(file.exists());
}

#[gpui_kit::test]
async fn restore_puts_the_text_in_as_one_step_and_discard_only_removes_the_copy(
    cx: &mut TestAppContext,
) {
    let dir = project(&[ONE, TWO]);
    leave_pending(
        dir.path(),
        "scn_0000000a",
        "a.md",
        "---\nid: scn_0000000a\ntitle: The Arrival\n---\n\nAlpha restored.\n",
        "2026-12-29T18:51:00Z",
    );
    leave_pending(
        dir.path(),
        "scn_0000000b",
        "b.md",
        "---\nid: scn_0000000b\ntitle: The Gate\n---\n\nBravo kept away.\n",
        "2026-12-29T18:50:00Z",
    );
    let (session, _) = WorkspaceSession::open_project(dir.path()).unwrap();
    let win = open(cx, session, ThemeName::SlateDark).await;
    assert!(shows(cx, &win, ("recovery-row", 1usize)));
    // Newest first; Down and Up move in the list.
    let selected = |cx: &mut TestAppContext| {
        win.view
            .read_with(cx, |main, _| main.recovery.as_ref().unwrap().selected)
    };
    press(cx, &win, "down");
    assert_eq!(selected(cx), 1);
    press(cx, &win, "down");
    assert_eq!(selected(cx), 1);
    press(cx, &win, "up");
    assert_eq!(selected(cx), 0);
    click(cx, &win, "recovery-restore");
    assert_eq!(first_text(cx, &win), "Alpha restored.\n");
    assert_eq!(pending(dir.path()).len(), 1);
    // The second copy is now the selected one; Discard leaves its scene.
    click(cx, &win, "recovery-discard");
    assert!(pending(dir.path()).is_empty());
    assert!(!recovery_open(cx, &win));
    let second = win.view.read_with(cx, |main, cx| {
        let session = main.session().read(cx);
        session.body_now(session.store().ids()[1]).unwrap()
    });
    assert_eq!(second, "Bravo.\n");
    // One undo takes the restored text back.
    press(cx, &win, "ctrl-z");
    assert_eq!(first_text(cx, &win), "Alpha.\n");
}

#[gpui_kit::test]
async fn a_damaged_copy_is_set_aside_and_named_in_one_toast(cx: &mut TestAppContext) {
    let dir = project(&[ONE]);
    let folder = recovery_dir(dir.path()).join(PENDING);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(
        folder.join("scn_0000000a_20261229T185100Z_00000000.json"),
        "{cut",
    )
    .unwrap();
    let (session, _) = WorkspaceSession::open_project(dir.path()).unwrap();
    let win = open(cx, session, ThemeName::SlateDark).await;
    let toast = win
        .view
        .read_with(cx, |main, cx| main.overlays.toast.read(cx).state().text());
    assert_eq!(
        toast.as_deref(),
        Some("Couldn’t read the recovered text of “The Arrival”. It was set aside.")
    );
    assert!(!recovery_open(cx, &win));
    assert_eq!(
        std::fs::read_dir(recovery_dir(dir.path()).join(CORRUPT))
            .unwrap()
            .count(),
        1
    );
}

/// Makes the system refuse to replace `file` until the guard drops; `None`
/// where it would not (Unix as root).
struct Restore(PathBuf, std::fs::Permissions);

impl Drop for Restore {
    fn drop(&mut self) {
        let _ = std::fs::set_permissions(&self.0, self.1.clone());
    }
}

fn refuse_writes(file: &Path) -> Option<Restore> {
    #[cfg(windows)]
    {
        let old = std::fs::metadata(file).unwrap().permissions();
        let mut permissions = old.clone();
        permissions.set_readonly(true);
        std::fs::set_permissions(file, permissions).unwrap();
        Some(Restore(file.to_path_buf(), old))
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let folder = file.parent().unwrap();
        let old = std::fs::metadata(folder).unwrap().permissions();
        std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o555)).unwrap();
        let guard = Restore(folder.to_path_buf(), old);
        let probe = folder.join(".probe");
        if std::fs::write(&probe, "x").is_ok() {
            let _ = std::fs::remove_file(&probe);
            return None;
        }
        Some(guard)
    }
}

#[gpui_kit::test]
async fn a_failed_save_says_so_until_a_save_works_and_the_tab_stays_as_it_was(
    cx: &mut TestAppContext,
) {
    let dir = project(&[ONE, TWO]);
    let (session, _) = WorkspaceSession::open_project(dir.path()).unwrap();
    let win = open(cx, session, ThemeName::SlateDark).await;
    with(cx, &win, |window, cx| window.input("Kept ", cx));
    let scene = dir.path().join("manuscript/Chapter/a.md");
    let Some(refusing) = refuse_writes(&scene) else {
        return;
    };
    let tabs = win
        .view
        .read_with(cx, |main, _| main.panes.workspace.clone());
    cx.executor().advance_clock(Duration::from_secs(3));
    cx.run_until_parked();
    draw(cx, &win);
    assert_eq!(
        label(cx, &win, "status-save-failed").as_deref(),
        Some("Couldn’t save: The Arrival")
    );
    assert!(shows(cx, &win, "status-retry"));
    assert_eq!(first_text(cx, &win), "Kept Alpha.\n");
    let after = win
        .view
        .read_with(cx, |main, _| main.panes.workspace.clone());
    assert_eq!(after, tabs, "the tabs are as they were");
    // Retry, with the way still blocked: still said.
    click(cx, &win, "status-retry");
    cx.run_until_parked();
    assert!(shows(cx, &win, "status-save-failed"));
    drop(refusing);
    click(cx, &win, "status-retry");
    cx.run_until_parked();
    draw(cx, &win);
    assert!(!shows(cx, &win, "status-save-failed"));
    assert!(
        std::fs::read_to_string(&scene)
            .unwrap()
            .contains("Kept Alpha.")
    );
}

#[gpui_kit::test]
async fn saving_is_said_only_once_a_write_has_run_for_a_second(cx: &mut TestAppContext) {
    let dir = project(&[ONE]);
    let (session, _) =
        WorkspaceSession::open_project_with(dir.path(), Some(Duration::from_millis(1600))).unwrap();
    let win = open(cx, session, ThemeName::SlateDark).await;
    with(cx, &win, |window, cx| window.input("Slow ", cx));
    win.view.update(cx, |main, cx| {
        main.session()
            .update(cx, |session, cx| session.save_dirty_in_background(cx));
    });
    draw(cx, &win);
    let found = |cx: &mut TestAppContext| {
        cx.update_window(win.handle, |_, window, cx| {
            window.render_frame(cx);
            window.try_find("status-saving").is_some()
        })
        .unwrap()
    };
    assert!(!found(cx), "not before a second");
    std::thread::sleep(Duration::from_millis(1100));
    assert!(found(cx), "a write running for over a second is said");
    cx.run_until_parked();
    draw(cx, &win);
    assert!(!found(cx), "gone once written");
}

#[gpui_kit::test]
async fn opening_another_project_with_a_scene_unsaved_asks_first(cx: &mut TestAppContext) {
    let dir = project(&[ONE]);
    let other = project(&[TWO]);
    let (session, _) = WorkspaceSession::open_project(dir.path()).unwrap();
    let win = open(cx, session, ThemeName::SlateDark).await;
    with(cx, &win, |window, cx| window.input("Kept ", cx));
    let scene = dir.path().join("manuscript/Chapter/a.md");
    let Some(_refusing) = refuse_writes(&scene) else {
        return;
    };
    let other_path = other.path().to_path_buf();
    with(cx, &win, |window, cx| {
        win.view.update(cx, |main, cx| {
            main.open_chosen(other_path.clone(), window, cx)
        });
    });
    let heading = label(cx, &win, "dialog-title");
    assert_eq!(heading.as_deref(), Some("Estel couldn’t save 1 file."));
    assert!(
        !other.path().join(".story/.lock").exists(),
        "nothing opened"
    );
    // Cancel: nothing opens.
    press(cx, &win, "escape");
    let folder = |cx: &mut TestAppContext| {
        win.view.read_with(cx, |main, cx| {
            main.session().read(cx).folder().map(Path::to_path_buf)
        })
    };
    assert_eq!(folder(cx).as_deref(), Some(dir.path()));
    assert!(shows(cx, &win, "status-save-failed"));
    // Close Anyway: the other project opens; the text stays in the journal.
    let other_path = other.path().to_path_buf();
    with(cx, &win, |window, cx| {
        win.view.update(cx, |main, cx| {
            main.open_chosen(other_path.clone(), window, cx)
        });
    });
    click(cx, &win, "dialog-middle");
    assert_eq!(folder(cx).as_deref(), Some(other.path()));
    assert!(!dir.path().join(".story/.lock").exists());
    let (again, _) = WorkspaceSession::open_project(dir.path()).unwrap();
    assert!(
        again
            .recovery()
            .iter()
            .any(|offered| offered.entry.text.contains("Kept Alpha.")),
        "the unsaved text is offered at the next open"
    );
}

#[gpui_kit::test]
async fn two_views_of_a_scene_share_one_undo_and_one_save_state(cx: &mut TestAppContext) {
    let dir = project(&[ONE]);
    let (session, _) = WorkspaceSession::open_project(dir.path()).unwrap();
    let win = open(cx, session, ThemeName::SlateDark).await;
    click(cx, &win, "split-pane");
    // Typed in the second view.
    with(cx, &win, |window, cx| window.input("Both ", cx));
    let texts = |cx: &mut TestAppContext| {
        win.view.read_with(cx, |main, cx| {
            let session = main.session().read(cx);
            let doc = session.store().ids()[0];
            [0, 1].map(|pane| {
                let page = main.panes.shown(pane).unwrap().read(cx);
                assert_eq!(page.current_doc(), Some(doc), "pane {pane} shows the scene");
                session.body_now(doc).unwrap()
            })
        })
    };
    assert_eq!(texts(cx), ["Both Alpha.\n", "Both Alpha.\n"]);
    let scene = dir.path().join("manuscript/Chapter/a.md");
    let Some(refusing) = refuse_writes(&scene) else {
        return;
    };
    cx.executor().advance_clock(Duration::from_secs(3));
    cx.run_until_parked();
    let failed = win.view.read_with(cx, |main, cx| {
        main.session().read(cx).save_state().failed.len()
    });
    assert_eq!(failed, 1, "one save state for the scene, whichever view");
    drop(refusing);
    // Undo from the first view takes back what the second typed.
    with(cx, &win, |window, cx| {
        let focus = win
            .view
            .read(cx)
            .panes
            .shown(0)
            .unwrap()
            .read(cx)
            .focus_handle()
            .clone();
        window.focus(&focus, cx);
    });
    press(cx, &win, "ctrl-z");
    assert_eq!(texts(cx), ["Alpha.\n", "Alpha.\n"]);
}

fn page_focused(cx: &mut TestAppContext, win: &Win) -> bool {
    with(cx, win, |window, cx| {
        win.view
            .read(cx)
            .prose()
            .read(cx)
            .focus_handle()
            .is_focused(window)
    })
}

fn toast_text(cx: &mut TestAppContext, win: &Win) -> Option<String> {
    win.view
        .read_with(cx, |main, cx| main.overlays.toast.read(cx).state().text())
}

const ARRIVAL_MORE: &str =
    "---\nid: scn_0000000a\ntitle: The Arrival\n---\n\nAlpha. And more words.\n";

#[gpui_kit::test]
async fn the_window_says_what_happened_and_how_to_leave_it(cx: &mut TestAppContext) {
    let dir = project(&[ONE, TWO]);
    leave_pending(
        dir.path(),
        "scn_0000000a",
        "a.md",
        ARRIVAL_MORE,
        "2026-12-29T18:51:00Z",
    );
    leave_pending(
        dir.path(),
        "scn_0000000b",
        "b.md",
        "---\nid: scn_0000000b\ntitle: The Gate\n---\n\nBravo too.\n",
        "2026-12-29T18:50:00Z",
    );
    let (session, _) = WorkspaceSession::open_project(dir.path()).unwrap();
    let win = open(cx, session, ThemeName::SlateDark).await;
    let said = [
        ("recovery-heading", "Estel closed unexpectedly"),
        ("recovery-sentence", "Nothing changes until you choose."),
        ("recovery-files", "FILES (2)"),
        ("recovery-hint", "Discard deletes the recovered copy."),
        ("recovery-footer", "Esc to decide later"),
    ];
    for (id, text) in said {
        assert_eq!(label(cx, &win, id).as_deref(), Some(text), "{id}");
    }
    // The selected row has its look at once; its ring only after a key.
    assert!(!shows(cx, &win, "focus-ring"), "no ring before a key");
    press(cx, &win, "down");
    assert!(shows(cx, &win, "focus-ring"), "the ring after a key");
}

#[gpui_kit::test]
async fn after_esc_the_page_has_the_focus_and_editing_says_nothing_of_recovery(
    cx: &mut TestAppContext,
) {
    let dir = project(&[ONE]);
    leave_pending(
        dir.path(),
        "scn_0000000a",
        "a.md",
        ARRIVAL_MORE,
        "2026-12-29T18:51:00Z",
    );
    let (session, _) = WorkspaceSession::open_project(dir.path()).unwrap();
    let win = open(cx, session, ThemeName::SlateDark).await;
    press(cx, &win, "escape");
    assert!(!recovery_open(cx, &win));
    assert!(page_focused(cx, &win), "the focus is back on the page");
    with(cx, &win, |window, cx| window.input("Typed ", cx));
    cx.executor().advance_clock(Duration::from_secs(5));
    cx.run_until_parked();
    draw(cx, &win);
    assert_eq!(first_text(cx, &win), "Typed Alpha.\n");
    assert_eq!(toast_text(cx, &win), None, "no toast while writing");
    assert!(!recovery_open(cx, &win));
    // Saved, the status bar says nothing of it: no “Saved” label.
    assert!(shows(cx, &win, "status-recovery"));
    assert!(!shows(cx, &win, "status-save-failed"));
    assert!(!shows(cx, &win, "status-saving"));
}

#[gpui_kit::test]
async fn a_saved_project_shows_nothing_at_the_right_of_the_status_bar(cx: &mut TestAppContext) {
    let dir = project(&[ONE]);
    let (session, _) = WorkspaceSession::open_project(dir.path()).unwrap();
    let win = open(cx, session, ThemeName::SlateDark).await;
    with(cx, &win, |window, cx| window.input("Typed ", cx));
    press(cx, &win, "ctrl-s");
    cx.run_until_parked();
    assert!(
        std::fs::read_to_string(dir.path().join("manuscript/Chapter/a.md"))
            .unwrap()
            .contains("Typed Alpha.")
    );
    assert!(!shows(cx, &win, "status-save-state"), "no “Saved” label");
}

#[gpui_kit::test]
async fn a_close_while_the_window_is_open_takes_it_away_first_and_cancel_keeps_the_copy(
    cx: &mut TestAppContext,
) {
    let dir = project(&[ONE, TWO]);
    leave_pending(
        dir.path(),
        "scn_0000000a",
        "a.md",
        ARRIVAL_MORE,
        "2026-12-29T18:51:00Z",
    );
    let kept = leave_pending(
        dir.path(),
        "scn_0000000b",
        "b.md",
        "---\nid: scn_0000000b\ntitle: The Gate\n---\n\nBravo too.\n",
        "2026-12-29T18:50:00Z",
    );
    let (session, _) = WorkspaceSession::open_project(dir.path()).unwrap();
    let win = open(cx, session, ThemeName::SlateDark).await;
    // Restore the first: its scene is now changed, and cannot be saved.
    click(cx, &win, "recovery-restore");
    assert!(recovery_open(cx, &win));
    let scene = dir.path().join("manuscript/Chapter/a.md");
    let Some(_refusing) = refuse_writes(&scene) else {
        return;
    };
    assert!(!VisualTestContext::from_window(win.handle, cx).simulate_close());
    cx.run_until_parked();
    assert!(!recovery_open(cx, &win), "one floating window at a time");
    assert_eq!(
        label(cx, &win, "dialog-title").as_deref(),
        Some("Estel couldn’t save 1 file.")
    );
    press(cx, &win, "escape");
    assert!(win.view.read_with(cx, |main, _| main.save_prompt.is_none()));
    assert!(!recovery_open(cx, &win));
    assert!(kept.exists());
    assert_eq!(
        label(cx, &win, "status-recovery").as_deref(),
        Some("Recovery pending")
    );
    assert!(shows(cx, &win, "status-review"));
}

#[gpui_kit::test]
async fn a_scene_made_for_restored_text_shows_in_the_open_manuscript_and_the_tree(
    cx: &mut TestAppContext,
) {
    let dir = project(&[ONE]);
    leave_pending(
        dir.path(),
        "scn_0000ffff",
        "gone.md",
        "---\nid: scn_0000ffff\ntitle: The Lost Scene\n---\n\nLost words come back.\n",
        "2026-12-29T18:51:00Z",
    );
    let (session, _) = WorkspaceSession::open_project(dir.path()).unwrap();
    let win = open(cx, session, ThemeName::SlateDark).await;
    let manuscript = |cx: &mut TestAppContext| {
        win.view.read_with(cx, |main, cx| {
            let tab = main
                .panes
                .workspace
                .panes()
                .iter()
                .flat_map(|pane| pane.tabs().to_vec())
                .find(|tab| tab.scope == estel_workspace::outline::Scope::Manuscript)?;
            let page = main.panes.view(tab.id)?.read(cx);
            let session = main.session().read(cx);
            let docs = session.docs_of(&estel_workspace::outline::Scope::Manuscript);
            let shown: Vec<_> = page.page().slots().iter().map(|slot| slot.doc).collect();
            Some((docs, shown))
        })
    };
    assert!(manuscript(cx).is_some(), "the full manuscript is open");
    let bar_before = win
        .view
        .read_with(cx, |main, _| main.tree.bar_of("scn_0000000a"));
    click(cx, &win, "recovery-restore");
    assert!(!recovery_open(cx, &win));
    let (docs, shown) = manuscript(cx).unwrap();
    assert_eq!(docs.len(), 2, "a scene was made");
    assert_eq!(shown, docs, "the open page takes it");
    let made = win.view.read_with(cx, |main, cx| {
        let session = main.session().read(cx);
        let doc = docs[1];
        (
            session.body_now(doc).unwrap(),
            session.store().get(doc).unwrap().scene_id.clone().unwrap(),
        )
    });
    assert_eq!(made.0, "Lost words come back.\n");
    assert!(
        shows(cx, &win, format!("tree-row:{}", made.1)),
        "its row in the tree"
    );
    // Its words count in the bars: the other scene's bar is shorter now.
    let bar_after = win
        .view
        .read_with(cx, |main, _| main.tree.bar_of("scn_0000000a"));
    assert_ne!(bar_after, bar_before);
}

#[gpui_kit::test]
async fn a_restore_that_fails_keeps_the_window_and_the_copy(cx: &mut TestAppContext) {
    let dir = project(&[ONE]);
    let file = leave_pending(
        dir.path(),
        "scn_0000000a",
        "a.md",
        ARRIVAL_MORE,
        "2026-12-29T18:51:00Z",
    );
    let (session, _) = WorkspaceSession::open_project(dir.path()).unwrap();
    let win = open(cx, session, ThemeName::SlateDark).await;
    // The journal cannot take the text first.
    let live = recovery_dir(dir.path()).join(estel_io::journal::LIVE);
    std::fs::write(&live, "not a folder").unwrap();
    click(cx, &win, "recovery-restore");
    assert!(recovery_open(cx, &win), "the window stays");
    assert!(
        shows(cx, &win, ("recovery-row", 0usize)),
        "the copy is listed"
    );
    assert!(file.exists());
}

#[gpui_kit::test]
async fn after_a_restore_that_fails_the_list_has_the_focus_again(cx: &mut TestAppContext) {
    let dir = project(&[ONE]);
    leave_pending(
        dir.path(),
        "scn_0000000a",
        "a.md",
        ARRIVAL_MORE,
        "2026-12-29T18:51:00Z",
    );
    let (session, _) = WorkspaceSession::open_project(dir.path()).unwrap();
    let win = open(cx, session, ThemeName::SlateDark).await;
    let live = recovery_dir(dir.path()).join(estel_io::journal::LIVE);
    std::fs::write(&live, "not a folder").unwrap();
    press(cx, &win, "tab");
    assert!(focused(cx, &win, |main| main
        .recovery
        .as_ref()
        .unwrap()
        .focus
        .restore
        .clone()));
    press(cx, &win, "enter");
    assert!(recovery_open(cx, &win));
    assert!(focused(cx, &win, |main| main
        .recovery
        .as_ref()
        .unwrap()
        .focus
        .list
        .clone()));
}
