//! The window's clean close writes the text first and then only this
//! project's entry in the recent list, with what the backdrop shows of it.

use std::path::Path;

use estel_io::recent::{self, Backdrop, Kind, OutlineLine, RecentProject};
use estel_ui::theme::ThemeName;
use estel_workspace::WorkspaceSession;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{AppContext, TestAppContext, VisualTestContext};

use crate::support::refuse_writes;
use crate::{Settings, open, press, tree, with};

const SCENES: [(&str, &str); 2] = [
    ("a.md", "---\nid: a1\ntitle: Alpha\n---\n\nAlpha.\n"),
    ("b.md", "---\nid: b1\ntitle: Bravo\n---\n\nBravo.\n"),
];

fn old_backdrop() -> Backdrop {
    Backdrop {
        scene: "Before".into(),
        text: "Old words.".into(),
        outline: vec![OutlineLine {
            kind: Kind::Scene,
            title: "01. Before".into(),
            words: 2,
            current: true,
        }],
    }
}

fn other(root: &Path) -> RecentProject {
    let mut extra = estel_io::manifest::Extra::new();
    extra.insert("pinned".into(), true.into());
    RecentProject {
        path: root.join("elsewhere"),
        title: "Other".into(),
        time: "2026-12-29T10:00:00Z".into(),
        word_count: Some(7),
        backdrop: Some(old_backdrop()),
        extra,
    }
}

/// A project of two scenes listed with an old backdrop above another
/// entry, and its window.
pub(crate) async fn opened(
    cx: &mut TestAppContext,
    project: &tempfile::TempDir,
    settings: &Settings,
) -> crate::Win {
    let root = project.path();
    estel_io::project::write_plain_project(root, "Glass", &SCENES).unwrap();
    let list = vec![
        RecentProject {
            path: root.to_path_buf(),
            title: "Glass".into(),
            time: "2026-12-30T10:00:00Z".into(),
            word_count: Some(2),
            backdrop: Some(old_backdrop()),
            extra: Default::default(),
        },
        other(root),
    ];
    recent::write(&settings.list_file(), &list).unwrap();
    let (session, _) = WorkspaceSession::open_project(root).unwrap();
    open(cx, session, settings, ThemeName::SlateDark).await
}

pub(crate) fn type_text(cx: &mut TestAppContext, win: &crate::Win, text: &str) {
    with(cx, win, |window, cx| window.input(text, cx));
}

pub(crate) fn close(cx: &mut TestAppContext, win: &crate::Win) -> bool {
    let closed = VisualTestContext::from_window(win.handle, cx).simulate_close();
    cx.run_until_parked();
    closed
}

#[gpui_kit::test]
async fn closing_right_after_typing_saves_the_text_and_then_the_entry(cx: &mut TestAppContext) {
    let project = tempfile::tempdir().unwrap();
    let settings = Settings::new();
    let win = opened(cx, &project, &settings).await;
    let root = project.path();
    let before = tree(root);
    type_text(cx, &win, "Fresh ");
    assert!(close(cx, &win));

    let after = tree(root);
    let scene = String::from_utf8(after["manuscript/Chapter/a.md"].clone()).unwrap();
    assert!(scene.contains("\n\nFresh Alpha.\n"), "{scene}");
    assert!(after.contains_key(".story/workspace.json"));
    for (file, bytes) in &before {
        if file != "manuscript/Chapter/a.md" && file != ".story/workspace.json" {
            assert_eq!(after.get(file), Some(bytes), "{file}");
        }
    }
    let list = recent::read(&settings.list_file());
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].path, root);
    assert_eq!(list[0].word_count, Some(3));
    assert_ne!(list[0].time, "2026-12-30T10:00:00Z");
    let backdrop = list[0].backdrop.clone().unwrap();
    assert_eq!(backdrop.scene, "Alpha");
    assert_eq!(backdrop.text, "Fresh Alpha.");
    assert_eq!(
        backdrop
            .outline
            .iter()
            .map(|l| (&*l.title, l.current))
            .collect::<Vec<_>>(),
        [
            ("Chapter 1", false),
            ("01. Alpha", true),
            ("02. Bravo", false)
        ]
    );
    assert_eq!(list[1], other(root));
}

#[gpui_kit::test]
async fn a_close_never_brings_back_an_entry_removed_meanwhile(cx: &mut TestAppContext) {
    let project = tempfile::tempdir().unwrap();
    let settings = Settings::new();
    let win = opened(cx, &project, &settings).await;
    recent::write(&settings.list_file(), &[other(project.path())]).unwrap();
    let before = std::fs::read(settings.list_file()).unwrap();
    type_text(cx, &win, "Fresh ");
    assert!(close(cx, &win));
    assert_eq!(std::fs::read(settings.list_file()).unwrap(), before);
}

#[gpui_kit::test]
async fn a_close_never_writes_over_a_damaged_list(cx: &mut TestAppContext) {
    let project = tempfile::tempdir().unwrap();
    let settings = Settings::new();
    let win = opened(cx, &project, &settings).await;
    std::fs::write(settings.list_file(), b"[{\"path\": ").unwrap();
    assert!(close(cx, &win));
    assert_eq!(
        std::fs::read(settings.list_file()).unwrap(),
        b"[{\"path\": "
    );
    let scene = std::fs::read_to_string(project.path().join("manuscript/Chapter/a.md")).unwrap();
    assert!(scene.contains("Alpha."));
}

#[gpui_kit::test]
async fn close_anyway_keeps_the_old_backdrop_and_its_text_stays_out(cx: &mut TestAppContext) {
    let project = tempfile::tempdir().unwrap();
    let settings = Settings::new();
    let win = opened(cx, &project, &settings).await;
    type_text(cx, &win, "Secret ");
    let Some(_refusing) = refuse_writes(&project.path().join("manuscript/Chapter/a.md")) else {
        return;
    };
    assert!(!close(cx, &win), "the prompt holds the close");
    // The window closes with this click, so nothing is drawn after it.
    cx.update_window(win.handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("dialog-middle", cx);
    })
    .unwrap();
    cx.run_until_parked();
    let list = recent::read(&settings.list_file());
    assert_eq!(list[0].backdrop, Some(old_backdrop()));
    assert!(
        !std::fs::read_to_string(settings.list_file())
            .unwrap()
            .contains("Secret")
    );
}

#[gpui_kit::test]
async fn with_two_panes_the_focused_pane_names_the_scene(cx: &mut TestAppContext) {
    for (keys, scene) in [
        // The second press goes past the scene's end to the page's.
        ("ctrl-2 ctrl-end ctrl-end", "Bravo"),
        ("ctrl-2 ctrl-end ctrl-end ctrl-1", "Alpha"),
    ] {
        let project = tempfile::tempdir().unwrap();
        let settings = Settings::new();
        let win = opened(cx, &project, &settings).await;
        with(cx, &win, |window, cx| window.click("split-pane", cx));
        press(cx, &win, keys);
        assert!(close(cx, &win));
        let list = recent::read(&settings.list_file());
        assert_eq!(list[0].backdrop.as_ref().unwrap().scene, scene, "{keys}");
    }
}
