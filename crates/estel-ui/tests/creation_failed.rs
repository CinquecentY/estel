//! A new scene, chapter or arc that cannot be made: a toast says so, with
//! the title the writer gave it, or its kind, and the page takes the keys
//! again.

mod support;

use estel_ui::theme::ThemeName;
use estel_ui::tree::row_id;
use estel_workspace::WorkspaceSession;
use estel_workspace::outline::Scope;
use gpui_kit::TestAppContext;
use gpui_kit::test::TestWindowExt;
use support::{Win, click, first_text, open, press, project, refuse_writes, with};

const ONE: (&str, &str) = ("a.md", "---\nid: scn_0000000a\ntitle: One\n---\n\nAlpha.\n");

fn toast_text(cx: &mut TestAppContext, win: &Win) -> Option<String> {
    win.view
        .read_with(cx, |main, cx| main.overlays.toast.read(cx).state().text())
}

fn choose(cx: &mut TestAppContext, win: &Win, label: &str) {
    let rows: Vec<String> = win.view.read_with(cx, |main, cx| {
        let menu = main.overlays.menu.as_ref().expect("a menu").view.read(cx);
        menu.entries()
            .iter()
            .filter_map(|entry| match entry {
                estel_ui::kit::menu::MenuEntry::Item(item) => Some(item.label.to_string()),
                estel_ui::kit::menu::MenuEntry::Separator
                | estel_ui::kit::menu::MenuEntry::Heading(_) => None,
            })
            .collect()
    });
    let index = rows
        .iter()
        .position(|row| row == label)
        .unwrap_or_else(|| panic!("{label} in {rows:?}"));
    with(cx, win, |window, cx| window.click(("menu-row", index), cx));
}

#[gpui_kit::test]
async fn a_creation_that_cannot_be_written_says_so_with_its_title_or_its_kind(
    cx: &mut TestAppContext,
) {
    let check = "Check that the project folder is writable and the disk isn’t full.";
    for (item, word) in [
        ("New Scene", "scene"),
        ("New Chapter", "chapter"),
        ("New Arc", "arc"),
    ] {
        for title in [Some("The Lantern"), None] {
            let dir = project(&[ONE]);
            let (session, _) = WorkspaceSession::open_project(dir.path()).unwrap();
            let win = open(cx, session, ThemeName::SlateDark).await;
            let before = std::fs::read(dir.path().join(".story/manifest.yaml")).unwrap();
            // The reading order cannot be written.
            let Some(_refusing) = refuse_writes(&dir.path().join(".story/manifest.yaml")) else {
                return;
            };
            assert_eq!(toast_text(cx, &win), None);
            click(cx, &win, "dock-plus");
            choose(cx, &win, item);
            if let Some(title) = title {
                with(cx, &win, |window, cx| window.input(title, cx));
            }
            press(cx, &win, "enter");
            let said = match title {
                Some(title) => format!("Couldn’t create “{title}”. {check}"),
                None => format!("Couldn’t create the {word}. {check}"),
            };
            assert_eq!(toast_text(cx, &win), Some(said), "{item} {title:?}");
            assert_eq!(
                std::fs::read(dir.path().join(".story/manifest.yaml")).unwrap(),
                before
            );
        }
    }
}

fn menu_rows(cx: &mut TestAppContext, win: &Win) -> Vec<String> {
    win.view.read_with(cx, |main, cx| {
        let menu = main.overlays.menu.as_ref().expect("a menu").view.read(cx);
        menu.entries()
            .iter()
            .filter_map(|entry| match entry {
                estel_ui::kit::menu::MenuEntry::Item(item) => Some(item.label.to_string()),
                estel_ui::kit::menu::MenuEntry::Separator
                | estel_ui::kit::menu::MenuEntry::Heading(_) => None,
            })
            .collect()
    })
}

#[gpui_kit::test]
async fn after_a_creation_that_cannot_be_written_the_page_takes_the_keys(cx: &mut TestAppContext) {
    let mut tried = Vec::new();
    for from_row in [false, true] {
        for item in ["New Scene", "New Chapter", "New Arc"] {
            let dir = project(&[ONE]);
            let yaml = std::fs::read_to_string(dir.path().join(".story/manifest.yaml")).unwrap();
            let chapter = match &estel_io::manifest::Manifest::parse(&yaml)
                .unwrap()
                .manuscript[0]
            {
                estel_io::manifest::Node::Container(c) => c.id.clone(),
                estel_io::manifest::Node::Scene(_) => {
                    unreachable!("a plain project starts with a chapter")
                }
            };
            let (session, _) = WorkspaceSession::open_project(dir.path()).unwrap();
            let win = open(cx, session, ThemeName::SlateDark).await;
            let Some(_refusing) = refuse_writes(&dir.path().join(".story/manifest.yaml")) else {
                return;
            };
            if from_row {
                let row = row_id(&Scope::Container(chapter));
                with(cx, &win, |window, cx| window.right_click(row, cx));
            } else {
                click(cx, &win, "dock-plus");
            }
            if !menu_rows(cx, &win).iter().any(|row| row == item) {
                press(cx, &win, "escape");
                continue;
            }
            tried.push((item, from_row));
            choose(cx, &win, item);
            with(cx, &win, |window, cx| window.input("Lantern", cx));
            press(cx, &win, "enter");
            assert!(toast_text(cx, &win).is_some(), "{item}, row {from_row}");
            with(cx, &win, |window, cx| window.input("Z", cx));
            assert!(
                first_text(cx, &win).contains('Z'),
                "{item}, row {from_row}: the letter went nowhere"
            );
        }
    }
    assert!(tried.len() > 3, "the row menu offered nothing: {tried:?}");
}
