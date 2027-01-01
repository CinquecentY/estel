//! What the menus and About open outside the program: each goes to the
//! injected opener with exactly one path, or says that it could not.

use estel_ui::shown_text as shown;

use super::*;

/// The ways Show Project Folder is asked for.
#[derive(Debug, Clone, Copy)]
enum Way {
    StoryMenu,
    Palette,
}

/// Opens About and unfolds its licences.
fn about_with_licences(cx: &mut TestAppContext, win: &Win) {
    run_command(cx, win, "about-estel");
    assert!(shows(cx, win, "about"), "About opens");
    click(cx, win, "about-licences");
    wait(cx, win, 400);
}

/// Show Project Folder hands the open project's folder to the opener, once,
/// by its menu row and by the palette, and says nothing.
#[gpui_kit::test]
async fn show_project_folder_opens_the_project_folder_itself(cx: &mut TestAppContext) {
    for way in [Way::StoryMenu, Way::Palette] {
        let settings = Settings::default();
        let (win, dir) = open_project(cx, &settings).await;
        match way {
            Way::StoryMenu => {
                click(cx, &win, "title-story-menu");
                click(cx, &win, ("menu-row", 1usize));
                wait(cx, &win, 300);
            }
            Way::Palette => run_command(cx, &win, "show-project-folder"),
        }
        let handed = opened();
        assert_eq!(handed.len(), 1, "{way:?}: {handed:?}");
        assert!(same_place(&handed[0], dir.path()), "{way:?}: {handed:?}");
        assert_eq!(toast_text(cx, &win), None, "{way:?}");
    }
}

/// Open Log Folder makes the program's log folder when it is missing and
/// hands it to the opener; the second press opens it again.
#[gpui_kit::test]
async fn open_log_folder_makes_the_folder_then_opens_it(cx: &mut TestAppContext) {
    let folder = log_folder();
    let settings = Settings::default();
    let (win, _dir) = open_project(cx, &settings).await;
    run_command(cx, &win, "about-estel");
    for press in 0..2 {
        click(cx, &win, "about-log-folder");
        wait(cx, &win, 50);
        assert!(folder.is_dir(), "press {press}: the folder is made");
        assert_eq!(opened(), [folder.to_path_buf()], "press {press}");
        assert_eq!(toast_text(cx, &win), None, "press {press}");
    }
}

/// When the opener fails, Show Project Folder says so in a toast, as the
/// Launcher's Show in Folder does, by its menu row and by the palette.
#[gpui_kit::test]
async fn a_project_folder_that_does_not_open_says_so(cx: &mut TestAppContext) {
    for way in [Way::StoryMenu, Way::Palette] {
        let dir = project(&[("a.md", "---\nid: scn_0000000a\ntitle: A\n---\n\nAlpha.\n")]);
        let (session, _) = WorkspaceSession::open_project(dir.path()).unwrap();
        let settings = Settings::default();
        let win = open_with(cx, session, Some(&settings), refuse_open).await;
        match way {
            Way::StoryMenu => {
                click(cx, &win, "title-story-menu");
                click(cx, &win, ("menu-row", 1usize));
                wait(cx, &win, 300);
            }
            Way::Palette => run_command(cx, &win, "show-project-folder"),
        }
        assert_eq!(
            toast_text(cx, &win).as_deref(),
            Some(shown::FOLDER_DID_NOT_OPEN),
            "{way:?}"
        );
    }
}

/// When the opener fails, Open Log Folder says so in a toast.
#[gpui_kit::test]
async fn a_log_folder_that_does_not_open_says_so(cx: &mut TestAppContext) {
    log_folder();
    let dir = project(&[("a.md", "---\nid: scn_0000000a\ntitle: A\n---\n\nAlpha.\n")]);
    let (session, _) = WorkspaceSession::open_project(dir.path()).unwrap();
    let settings = Settings::default();
    let win = open_with(cx, session, Some(&settings), refuse_open).await;
    run_command(cx, &win, "about-estel");
    click(cx, &win, "about-log-folder");
    wait(cx, &win, 50);
    assert_eq!(
        toast_text(cx, &win).as_deref(),
        Some(shown::COULDNT_OPEN_LOG_FOLDER)
    );
}

/// What is on disk at the licence file before the press, and what must
/// follow: the file's bytes after, what the opener gets, the toast.
struct LicenceCase {
    name: &'static str,
    before: Option<&'static str>,
    refuse_writes: bool,
    opener_fails: bool,
    written: bool,
    opens: bool,
    toast: bool,
}

const LICENCE_CASES: [LicenceCase; 5] = [
    LicenceCase {
        name: "no file yet",
        before: None,
        refuse_writes: false,
        opener_fails: false,
        written: true,
        opens: true,
        toast: false,
    },
    LicenceCase {
        name: "an older text",
        before: Some("an older text\n"),
        refuse_writes: false,
        opener_fails: false,
        written: true,
        opens: true,
        toast: false,
    },
    LicenceCase {
        name: "the same text, kept as it is even where it cannot be written",
        before: Some(""),
        refuse_writes: true,
        opener_fails: false,
        written: true,
        opens: true,
        toast: false,
    },
    LicenceCase {
        name: "an older text that cannot be replaced",
        before: Some("an older text\n"),
        refuse_writes: true,
        opener_fails: false,
        written: false,
        opens: false,
        toast: true,
    },
    LicenceCase {
        name: "the system has no program for it",
        before: None,
        refuse_writes: false,
        opener_fails: true,
        written: true,
        opens: true,
        toast: true,
    },
];

/// Open Full Licence Texts writes the built-in text beside the settings
/// only when the file differs, hands that file to the opener, and says so
/// when either step fails.
#[gpui_kit::test]
async fn open_full_licence_texts_writes_the_text_once_then_opens_it(cx: &mut TestAppContext) {
    let text = estel_assets::LICENCES.as_bytes();
    for case in &LICENCE_CASES {
        let settings = Settings::default();
        let file = settings.licence_file();
        if let Some(before) = case.before {
            let bytes = if before.is_empty() {
                text
            } else {
                before.as_bytes()
            };
            std::fs::write(&file, bytes).unwrap();
        }
        let guard = if case.refuse_writes {
            match refuse_writes(&file) {
                Some(guard) => Some(guard),
                None => continue,
            }
        } else {
            None
        };
        let dir = project(&[("a.md", "---\nid: scn_0000000a\ntitle: A\n---\n\nAlpha.\n")]);
        let (session, _) = WorkspaceSession::open_project(dir.path()).unwrap();
        let opener = if case.opener_fails {
            refuse_open
        } else {
            record_open
        };
        let win = open_with(cx, session, Some(&settings), opener).await;
        about_with_licences(cx, &win);
        click(cx, &win, "about-licence-texts");
        wait(cx, &win, 50);
        drop(guard);
        let after = std::fs::read(&file).ok();
        assert_eq!(
            after.as_deref() == Some(text),
            case.written,
            "{}",
            case.name
        );
        let handed = opened();
        let expected = if case.opens {
            vec![file.clone()]
        } else {
            vec![]
        };
        assert_eq!(handed, expected, "{}", case.name);
        let toast = toast_text(cx, &win);
        let expected = case
            .toast
            .then(|| shown::COULDNT_OPEN_LICENCE_TEXTS.to_owned());
        assert_eq!(toast, expected, "{}", case.name);
    }
}

/// A window that keeps no settings has nowhere to write the licence file:
/// the toast says so and nothing is opened.
#[gpui_kit::test]
async fn without_a_settings_folder_the_licence_texts_say_so(cx: &mut TestAppContext) {
    let dir = project(&[("a.md", "---\nid: scn_0000000a\ntitle: A\n---\n\nAlpha.\n")]);
    let (session, _) = WorkspaceSession::open_project(dir.path()).unwrap();
    let win = open_with(cx, session, None, record_open).await;
    about_with_licences(cx, &win);
    click(cx, &win, "about-licence-texts");
    wait(cx, &win, 50);
    assert_eq!(opened(), Vec::<PathBuf>::new());
    assert_eq!(
        toast_text(cx, &win).as_deref(),
        Some(shown::COULDNT_OPEN_LICENCE_TEXTS)
    );
}
