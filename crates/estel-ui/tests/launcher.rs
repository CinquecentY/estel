//! A window without a project: the launcher, the New Project dialog, a
//! folder that is not a project, and opening another project from inside
//! one.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[cfg(feature = "driver")]
use estel_ui::kit::field::SeenInks;
#[cfg(feature = "driver")]
use estel_ui::kit::ring::SeenRing;
use estel_ui::theme::ThemeName;
#[cfg(feature = "driver")]
use estel_ui::theme::{Theme, Token};
use estel_ui::{ConfigFile, MainWindow, open_main_window, open_main_window_keeping_place};
use estel_workspace::WorkspaceSession;
#[cfg(feature = "driver")]
use gpui_kit::Hsla;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{AnyWindowHandle, AppContext, Entity, TestAppContext, VisualTestContext};

struct Win {
    handle: AnyWindowHandle,
    view: Entity<MainWindow>,
}

/// A place for settings and the list of projects, and a place for new
/// projects, both thrown away after the test.
struct Places {
    config: tempfile::TempDir,
    parent: tempfile::TempDir,
}

impl Places {
    fn new() -> Self {
        Self {
            config: tempfile::tempdir().unwrap(),
            parent: tempfile::tempdir().unwrap(),
        }
    }

    fn config_file(&self) -> PathBuf {
        self.config.path().join("config.yaml")
    }

    fn recent_file(&self) -> PathBuf {
        self.config.path().join("recent_projects.json")
    }

    /// Settings that name the parent folder as the last place used.
    fn with_last_place(self) -> Self {
        let text = format!(
            "last_parent_folder: '{}'\n",
            self.parent.path().display().to_string().replace('\'', "''")
        );
        std::fs::write(self.config_file(), text).unwrap();
        self
    }
}

async fn launcher(cx: &mut TestAppContext, places: &Places) -> Win {
    open_with(cx, WorkspaceSession::empty(), Some(places)).await
}

async fn open_with(
    cx: &mut TestAppContext,
    session: WorkspaceSession,
    places: Option<&Places>,
) -> Win {
    cx.update(estel_ui::prepare_app);
    #[cfg(feature = "driver")]
    cx.update(|cx| cx.set_global(SeenInks::default()));
    let (handle, view) = match places {
        Some(places) => {
            let config = ConfigFile::read(places.config_file());
            cx.update(|cx| {
                open_main_window_keeping_place(cx, ThemeName::SlateDark, session, config)
            })
            .await
        }
        None => {
            cx.update(|cx| open_main_window(cx, ThemeName::SlateDark, session))
                .await
        }
    }
    .expect("the window opens");
    VisualTestContext::from_window(handle, cx)
        .simulate_resize(gpui_kit::size(gpui_kit::px(1440.0), gpui_kit::px(900.0)));
    cx.update_window(handle, |_, window, _| window.activate_window())
        .unwrap();
    cx.run_until_parked();
    let win = Win { handle, view };
    draw(cx, &win);
    win
}

fn draw(cx: &mut TestAppContext, win: &Win) {
    let _ = cx.update_window(win.handle, |_, window, cx| window.render_frame(cx));
}

fn with<R>(
    cx: &mut TestAppContext,
    win: &Win,
    body: impl FnOnce(&mut gpui_kit::Window, &mut gpui_kit::App) -> R,
) -> R {
    let result = cx
        .update_window(win.handle, |_, window, cx| {
            window.render_frame(cx);
            body(window, cx)
        })
        .expect("the window is open");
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

fn input(cx: &mut TestAppContext, win: &Win, text: &str) {
    with(cx, win, |window, cx| window.input(text, cx));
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

fn width_of(cx: &mut TestAppContext, win: &Win, id: &'static str) -> (f32, f32) {
    with(cx, win, |window, _| {
        let b = window.find(id).bounds();
        (f32::from(b.size.width), f32::from(b.size.height))
    })
}

fn focused(
    cx: &mut TestAppContext,
    win: &Win,
    focus: impl Fn(&MainWindow, &gpui_kit::App) -> gpui_kit::FocusHandle,
) -> bool {
    with(cx, win, |window, cx| {
        let handle = focus(win.view.read(cx), cx);
        handle.is_focused(window)
    })
}

fn project_folder(cx: &mut TestAppContext, win: &Win) -> Option<PathBuf> {
    win.view.read_with(cx, |main, cx| {
        main.session().read(cx).folder().map(Path::to_path_buf)
    })
}

fn plain_project(parent: &Path, name: &str, title: &str) -> PathBuf {
    let folder = parent.join(name);
    std::fs::create_dir_all(&folder).unwrap();
    estel_io::project::write_plain_project(&folder, title, &[("a.md", "Words.\n")]).unwrap();
    folder
}

/// Every file and folder under `root`: its path, a folder's mark, a file's
/// bytes, and every time it was changed.
fn listing(root: &Path) -> BTreeMap<String, (Option<Vec<u8>>, std::time::SystemTime)> {
    fn walk(
        root: &Path,
        at: &Path,
        out: &mut BTreeMap<String, (Option<Vec<u8>>, std::time::SystemTime)>,
    ) {
        for entry in std::fs::read_dir(at).unwrap() {
            let path = entry.unwrap().path();
            let name = path.strip_prefix(root).unwrap().display().to_string();
            let changed = std::fs::metadata(&path).unwrap().modified().unwrap();
            if path.is_dir() {
                out.insert(name, (None, changed));
                walk(root, &path, out);
            } else if path.ends_with(".lock") {
                // Held by the open project: it cannot be read.
                out.insert(name, (None, changed));
            } else {
                out.insert(name, (Some(std::fs::read(&path).unwrap()), changed));
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

#[cfg(feature = "driver")]
fn colour(token: Token) -> Hsla {
    Hsla::from(Theme::new(ThemeName::SlateDark).color(token).rgba())
}

#[gpui_kit::test]
async fn without_a_project_the_launcher_shows_two_actions_and_the_recent_projects(
    cx: &mut TestAppContext,
) {
    let places = Places::new();
    let win = launcher(cx, &places).await;
    assert_eq!(
        label(cx, &win, "launcher-new-project").as_deref(),
        Some("New Project")
    );
    assert_eq!(
        label(cx, &win, "launcher-open-folder").as_deref(),
        Some("Open Project Folder")
    );
    assert!(
        !shows(cx, &win, "heading-Recent projects"),
        "no list, no heading"
    );
    assert_eq!(width_of(cx, &win, "launcher-column").0, 460.0);
    assert_eq!(width_of(cx, &win, "launcher-new-project").1, 36.0);
    assert!(focused(cx, &win, |main, _| main
        .launcher_focus()
        .new_project
        .clone()));
    // Tab goes from row to row.
    press(cx, &win, "tab");
    assert!(focused(cx, &win, |main, _| main
        .launcher_focus()
        .open_folder
        .clone()));
    // Nothing is written by a launcher at rest.
    assert!(!places.recent_file().exists());

    // A list on disk shows as rows; a row opens its project and moves it up.
    let a = plain_project(places.parent.path(), "A", "Alpha");
    let b = plain_project(places.parent.path(), "B", "Beta");
    let list = estel_io::recent::touched(Vec::new(), &a, "Alpha", "t1".into());
    let list = estel_io::recent::touched(list, &b, "Beta", "t2".into());
    estel_io::recent::write(&places.recent_file(), &list).unwrap();
    let win = launcher(cx, &places).await;
    assert!(shows(cx, &win, "heading-Recent projects"));
    assert_eq!(
        label(cx, &win, ("launcher-recent", 0usize)).as_deref(),
        Some("Beta")
    );
    assert_eq!(
        label(cx, &win, ("launcher-recent", 1usize)).as_deref(),
        Some("Alpha")
    );
    click(cx, &win, ("launcher-recent", 1usize));
    assert_eq!(project_folder(cx, &win).as_deref(), Some(a.as_path()));
    let list = estel_io::recent::read(&places.recent_file());
    let titles: Vec<&str> = list.iter().map(|p| p.title.as_str()).collect();
    assert_eq!(titles, ["Alpha", "Beta"]);
    assert!(!shows(cx, &win, "launcher-column"));
}

#[gpui_kit::test]
async fn a_recent_project_that_is_gone_gets_its_dialog_over_the_launcher(cx: &mut TestAppContext) {
    let places = Places::new();
    let gone = places.parent.path().join("Gone");
    let list = estel_io::recent::touched(Vec::new(), &gone, "Gone", "t".into());
    estel_io::recent::write(&places.recent_file(), &list).unwrap();
    let win = launcher(cx, &places).await;
    click(cx, &win, ("launcher-recent", 0usize));
    assert_eq!(
        label(cx, &win, "dialog-title").as_deref(),
        Some("Folder not found")
    );
    click(cx, &win, "dialog-cancel");
    assert!(shows(cx, &win, "launcher-column"));
    assert!(!gone.exists());
}

#[gpui_kit::test]
async fn an_unreadable_list_is_an_empty_list_and_stays_until_a_project_opens(
    cx: &mut TestAppContext,
) {
    let places = Places::new();
    std::fs::write(places.recent_file(), "{ not a list").unwrap();
    let win = launcher(cx, &places).await;
    assert!(!shows(cx, &win, ("launcher-recent", 0usize)));
    assert_eq!(
        std::fs::read(places.recent_file()).unwrap(),
        b"{ not a list"
    );
    let a = plain_project(places.parent.path(), "A", "Alpha");
    with(cx, &win, |window, cx| {
        win.view
            .update(cx, |main, cx| main.open_chosen(a.clone(), window, cx));
    });
    let list = estel_io::recent::read(&places.recent_file());
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].title, "Alpha");
}

#[gpui_kit::test]
async fn ctrl_n_opens_the_dialog_with_the_name_focused_and_no_place_without_one_known(
    cx: &mut TestAppContext,
) {
    // A test window never falls back to the real Documents folder.
    let places = Places::new();
    let win = launcher(cx, &places).await;
    press(cx, &win, "ctrl-n");
    assert_eq!(
        label(cx, &win, "new-project-title").as_deref(),
        Some("New Project")
    );
    assert_eq!(
        width_of(cx, &win, "new-project"),
        (420.0, width_of(cx, &win, "new-project").1)
    );
    assert_eq!(width_of(cx, &win, "new-project-name").1, 32.0);
    assert_eq!(width_of(cx, &win, "new-project-create").1, 28.0);
    assert_eq!(width_of(cx, &win, "new-project-close"), (28.0, 28.0));
    assert!(focused(cx, &win, |main, cx| {
        use gpui_kit::Focusable;
        main.new_project_dialog().unwrap().name.focus_handle(cx)
    }));
    let location = win.view.read_with(cx, |main, _| {
        main.new_project_dialog().unwrap().location.clone()
    });
    assert_eq!(location, None);
    assert!(!shows(cx, &win, "new-project-helper"));
    input(cx, &win, "The Salt Ledger");
    let check = win
        .view
        .read_with(cx, |main, cx| main.new_project_check(cx).unwrap());
    assert!(!check.can_create(None));
    press(cx, &win, "enter");
    assert!(
        win.view
            .read_with(cx, |main, _| main.new_project_dialog().is_some())
    );
    // The text is drawn in the theme's ink through the one field helper.
    #[cfg(feature = "driver")]
    {
        let ink = cx.update(|cx| {
            cx.global::<SeenInks>()
                .0
                .borrow()
                .get("new-project-name-text")
                .copied()
        });
        assert_eq!(ink, Some(colour(Token::TextPrimary)));
    }
}

#[gpui_kit::test]
async fn a_folder_of_that_name_with_anything_in_it_stops_creation_and_an_empty_one_does_not(
    cx: &mut TestAppContext,
) {
    let places = Places::new().with_last_place();
    let taken = places.parent.path().join("Iron & Rust");
    std::fs::create_dir(&taken).unwrap();
    std::fs::write(taken.join("notes.md"), "mine").unwrap();
    std::fs::create_dir(places.parent.path().join("Empty One")).unwrap();
    let win = launcher(cx, &places).await;
    press(cx, &win, "ctrl-n");
    let place = places
        .parent
        .path()
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    assert!(
        label(cx, &win, "new-project-location")
            .unwrap()
            .ends_with(&place)
    );
    input(cx, &win, "Iron & Rust");
    assert_eq!(
        label(cx, &win, "new-project-taken").as_deref(),
        Some("A folder with this name already exists.")
    );
    assert_eq!(
        label(cx, &win, "new-project-helper"),
        Some(format!("Creates the folder {place}/Iron & Rust"))
    );
    let before = listing(places.parent.path());
    click(cx, &win, "new-project-create");
    press(cx, &win, "enter");
    assert_eq!(listing(places.parent.path()), before);
    assert!(
        win.view
            .read_with(cx, |main, _| main.new_project_dialog().is_some())
    );
    // A blank name cannot create either.
    click(cx, &win, "new-project-name");
    press(cx, &win, &["backspace"; 11].join(" "));
    assert!(!shows(cx, &win, "new-project-taken"));
    assert!(
        !shows(cx, &win, "new-project-helper"),
        "no folder to name yet"
    );
    press(cx, &win, "enter");
    assert_eq!(listing(places.parent.path()), before);
    input(cx, &win, "Empty One");
    assert!(!shows(cx, &win, "new-project-taken"));
    press(cx, &win, "enter");
    let made = places.parent.path().join("Empty One");
    assert_eq!(project_folder(cx, &win).as_deref(), Some(made.as_path()));
    assert!(made.join(".story/manifest.yaml").is_file());
}

#[gpui_kit::test]
async fn enter_creates_the_project_and_opens_its_empty_page(cx: &mut TestAppContext) {
    let places = Places::new().with_last_place();
    let win = launcher(cx, &places).await;
    press(cx, &win, "ctrl-n");
    input(cx, &win, "The Salt: Ledger");
    press(cx, &win, "enter");
    let root = places.parent.path().join("The Salt Ledger");
    assert_eq!(project_folder(cx, &win).as_deref(), Some(root.as_path()));
    assert_eq!(
        std::fs::read_to_string(root.join(".story/manifest.yaml")).unwrap(),
        "title: \"The Salt: Ledger\"\nmanuscript: []\nchronology_order: []\n"
    );
    assert!(
        win.view
            .read_with(cx, |main, _| main.new_project_dialog().is_none())
    );
    assert_eq!(
        label(cx, &win, "empty-project-title").as_deref(),
        Some("Start your story")
    );
    assert_eq!(
        label(cx, &win, "empty-project-sentence").as_deref(),
        Some("Write in one continuous view. Estel splits it into scene files for you.")
    );
    assert_eq!(
        label(cx, &win, "no-scenes").as_deref(),
        Some("No scenes yet.")
    );
    assert!(shows(cx, &win, "title-bar-story"));
    // The list and the last place are written.
    let list = estel_io::recent::read(&places.recent_file());
    assert_eq!(list[0].title, "The Salt: Ledger");
    let config = std::fs::read_to_string(places.config_file()).unwrap();
    assert!(config.contains("last_parent_folder"), "{config}");
    // `+ New Scene` makes the first scene as the tree's `+` does.
    click(cx, &win, "empty-project-new-scene");
    press(cx, &win, "enter");
    assert!(root.join("manuscript/Chapter/Untitled Scene.md").is_file());
    assert!(!shows(cx, &win, "empty-project"));
    assert!(!shows(cx, &win, "no-scenes"));
}

#[gpui_kit::test]
async fn esc_the_cross_and_cancel_make_nothing_and_give_the_focus_back(cx: &mut TestAppContext) {
    let places = Places::new().with_last_place();
    let win = launcher(cx, &places).await;
    let before = listing(places.parent.path());
    for close in ["escape", "new-project-close", "new-project-cancel"] {
        press(cx, &win, "tab");
        let row = win
            .view
            .read_with(cx, |main, _| main.launcher_focus().open_folder.clone());
        with(cx, &win, |window, cx| window.focus(&row, cx));
        press(cx, &win, "ctrl-n");
        input(cx, &win, "Never Made");
        if close == "escape" {
            press(cx, &win, "escape");
        } else {
            click(cx, &win, close);
        }
        assert!(
            win.view
                .read_with(cx, |main, _| main.new_project_dialog().is_none()),
            "{close}"
        );
        assert_eq!(listing(places.parent.path()), before, "{close}");
        assert!(
            focused(cx, &win, |main, _| main
                .launcher_focus()
                .open_folder
                .clone()),
            "{close}"
        );
    }
}

#[gpui_kit::test]
async fn tab_and_shift_tab_stay_inside_the_dialog(cx: &mut TestAppContext) {
    let places = Places::new().with_last_place();
    let win = launcher(cx, &places).await;
    press(cx, &win, "ctrl-n");
    for key in ["tab"; 8].into_iter().chain(["shift-tab"; 8]) {
        press(cx, &win, key);
        let inside = with(cx, &win, |window, cx| {
            let main = win.view.read(cx);
            let dialog = main.new_project_dialog().unwrap();
            use gpui_kit::Focusable;
            [
                dialog.name.focus_handle(cx),
                dialog.focus.close.clone(),
                dialog.focus.choose.clone(),
                dialog.focus.cancel.clone(),
                dialog.focus.create.clone(),
            ]
            .iter()
            .any(|focus| focus.is_focused(window))
        });
        assert!(inside, "{key}");
    }
}

#[gpui_kit::test]
async fn a_creation_that_fails_keeps_the_dialog_with_its_line(cx: &mut TestAppContext) {
    let places = Places::new();
    let gone = places.parent.path().join("Gone");
    std::fs::write(
        places.config_file(),
        format!("last_parent_folder: '{}'\n", gone.display()),
    )
    .unwrap();
    let win = launcher(cx, &places).await;
    press(cx, &win, "ctrl-n");
    input(cx, &win, "Story");
    press(cx, &win, "enter");
    assert_eq!(
        label(cx, &win, "new-project-failed").as_deref(),
        Some("The project can’t be created here. Choose another location.")
    );
    assert!(!gone.exists());
    assert!(project_folder(cx, &win).is_none());
    // A choice of another place clears it and creates there.
    click(cx, &win, "new-project-choose");
    let chosen = places.parent.path().to_path_buf();
    cx.simulate_path_prompt_response(move |_| Some(vec![chosen]));
    cx.run_until_parked();
    assert!(!shows(cx, &win, "new-project-failed"));
    click(cx, &win, "new-project-create");
    assert!(
        places
            .parent
            .path()
            .join("Story/.story/manifest.yaml")
            .is_file()
    );
}

#[gpui_kit::test]
async fn a_folder_of_markdown_with_its_own_git_stays_byte_for_byte_through_every_button(
    cx: &mut TestAppContext,
) {
    let places = Places::new().with_last_place();
    let loose = tempfile::tempdir().unwrap();
    std::fs::write(loose.path().join("chapter one.md"), "# One\n\nText.\n").unwrap();
    std::fs::create_dir_all(loose.path().join(".git/objects")).unwrap();
    std::fs::write(loose.path().join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
    std::fs::write(loose.path().join(".git/config"), "[core]\n").unwrap();
    let before = listing(loose.path());
    let win = launcher(cx, &places).await;
    let open_loose = |cx: &mut TestAppContext| {
        press(cx, &win, "ctrl-o");
        assert!(cx.did_prompt_for_paths());
        let chosen = loose.path().to_path_buf();
        cx.simulate_path_prompt_response(move |_| Some(vec![chosen]));
        cx.run_until_parked();
        draw(cx, &win);
    };
    open_loose(cx);
    assert_eq!(
        label(cx, &win, "dialog-title").as_deref(),
        Some("This folder isn’t an Estel project")
    );
    let name = loose
        .path()
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    assert_eq!(
        label(cx, &win, "dialog-body"),
        Some(format!(
            "“{name}” has no story in it. Start a new project, or choose another folder."
        ))
    );
    assert_eq!(label(cx, &win, "dialog-cancel").as_deref(), Some("Cancel"));
    assert_eq!(
        label(cx, &win, "dialog-middle").as_deref(),
        Some("New Project…")
    );
    assert_eq!(
        label(cx, &win, "dialog-primary").as_deref(),
        Some("Choose Another…")
    );
    assert_eq!(listing(loose.path()), before);
    // Cancel: only the dialog goes.
    click(cx, &win, "dialog-cancel");
    assert!(shows(cx, &win, "launcher-column"));
    assert_eq!(listing(loose.path()), before);
    // New Project…: the New Project dialog takes its place.
    open_loose(cx);
    click(cx, &win, "dialog-middle");
    assert!(
        win.view
            .read_with(cx, |main, _| main.new_project_dialog().is_some())
    );
    press(cx, &win, "escape");
    assert_eq!(listing(loose.path()), before);
    // Choose Another…: the folder dialog again; a cancelled choice keeps it.
    open_loose(cx);
    click(cx, &win, "dialog-primary");
    cx.simulate_path_prompt_response(|_| None);
    cx.run_until_parked();
    assert!(label(cx, &win, "dialog-title").is_some());
    assert_eq!(listing(loose.path()), before);
    assert!(!loose.path().join(".story").exists());
}

#[gpui_kit::test]
async fn inside_a_project_a_folder_that_does_not_open_leaves_it_open(cx: &mut TestAppContext) {
    let places = Places::new();
    let current = plain_project(places.parent.path(), "Current", "Current");
    let (session, _) = WorkspaceSession::open_project(&current).unwrap();
    let win = open_with(cx, session, Some(&places)).await;
    let loose = tempfile::tempdir().unwrap();
    press(cx, &win, "ctrl-o");
    let chosen = loose.path().to_path_buf();
    cx.simulate_path_prompt_response(move |_| Some(vec![chosen]));
    cx.run_until_parked();
    assert!(label(cx, &win, "dialog-title").is_some());
    assert_eq!(project_folder(cx, &win).as_deref(), Some(current.as_path()));
    // Its lock is still held.
    assert!(matches!(
        estel_io::project::open(&current),
        Err(estel_io::project::OpenError::AlreadyOpen { .. })
    ));
    click(cx, &win, "dialog-cancel");
    assert_eq!(project_folder(cx, &win).as_deref(), Some(current.as_path()));
}

#[gpui_kit::test]
async fn inside_a_project_the_same_folder_changes_nothing(cx: &mut TestAppContext) {
    let places = Places::new();
    let current = plain_project(places.parent.path(), "Current", "Current");
    let (session, _) = WorkspaceSession::open_project(&current).unwrap();
    let win = open_with(cx, session, Some(&places)).await;
    let before = listing(&current);
    with(cx, &win, |window, cx| {
        win.view
            .update(cx, |main, cx| main.open_chosen(current.clone(), window, cx));
    });
    assert_eq!(listing(&current), before);
    assert_eq!(project_folder(cx, &win).as_deref(), Some(current.as_path()));
}

#[gpui_kit::test]
async fn inside_a_project_another_opens_after_the_current_one_closes_cleanly(
    cx: &mut TestAppContext,
) {
    let places = Places::new();
    let current = plain_project(places.parent.path(), "Current", "Current");
    let other = plain_project(places.parent.path(), "Other", "Other");
    let (session, _) = WorkspaceSession::open_project(&current).unwrap();
    let win = open_with(cx, session, Some(&places)).await;
    input(cx, &win, "Typed ");
    with(cx, &win, |window, cx| {
        win.view
            .update(cx, |main, cx| main.open_chosen(other.clone(), window, cx));
    });
    assert_eq!(project_folder(cx, &win).as_deref(), Some(other.as_path()));
    let text = std::fs::read_to_string(current.join("manuscript/Chapter/a.md")).unwrap();
    assert!(text.contains("Typed Words."), "{text}");
    assert!(current.join(".story/workspace.json").is_file());
    assert!(!current.join(".story/.lock").exists());
    assert!(estel_io::project::open(&current).is_ok());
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
async fn a_save_that_fails_keeps_the_current_project_and_lets_the_new_one_go(
    cx: &mut TestAppContext,
) {
    let places = Places::new();
    let current = plain_project(places.parent.path(), "Current", "Current");
    let other = plain_project(places.parent.path(), "Other", "Other");
    let (session, _) = WorkspaceSession::open_project(&current).unwrap();
    let win = open_with(cx, session, Some(&places)).await;
    input(cx, &win, "Kept ");
    let scene = current.join("manuscript/Chapter/a.md");
    let Some(_refusing) = refuse_writes(&scene) else {
        return;
    };
    let other_before = listing(&other);
    with(cx, &win, |window, cx| {
        win.view
            .update(cx, |main, cx| main.open_chosen(other.clone(), window, cx));
    });
    assert_eq!(project_folder(cx, &win).as_deref(), Some(current.as_path()));
    assert_eq!(std::fs::read_to_string(&scene).unwrap(), "Words.\n");
    let typed = win.view.read_with(cx, |main, cx| {
        let session = main.session().read(cx);
        let doc = session.store().ids()[0];
        session.store().get(doc).unwrap().doc.blocks[0]
            .text()
            .to_owned()
    });
    assert_eq!(typed, "Kept Words.");
    // The other project's lock is gone and its files are as they were.
    assert!(!other.join(".story/.lock").exists());
    let after = listing(&other);
    let names = |l: &BTreeMap<String, (Option<Vec<u8>>, std::time::SystemTime)>| {
        l.iter()
            .map(|(k, (bytes, _))| (k.clone(), bytes.clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(names(&after), names(&other_before));
}

#[gpui_kit::test]
async fn ctrl_n_and_ctrl_o_do_nothing_while_a_dialog_is_open(cx: &mut TestAppContext) {
    let places = Places::new().with_last_place();
    let win = launcher(cx, &places).await;
    press(cx, &win, "ctrl-n");
    press(cx, &win, "ctrl-o");
    assert!(!cx.did_prompt_for_paths());
    press(cx, &win, "escape");
    // A test window without settings keeps no list and no place.
    let bare = open_with(cx, WorkspaceSession::empty(), None).await;
    press(cx, &bare, "ctrl-n");
    let location = bare.view.read_with(cx, |main, _| {
        main.new_project_dialog().unwrap().location.clone()
    });
    assert_eq!(location, None);
}

/// The text of the project's first scene, as it is in memory.
fn first_scene_text(cx: &mut TestAppContext, win: &Win) -> String {
    win.view.read_with(cx, |main, cx| {
        let session = main.session().read(cx);
        let doc = session.store().ids()[0];
        session.store().get(doc).unwrap().doc.blocks[0]
            .text()
            .to_owned()
    })
}

fn names_and_bytes(root: &Path) -> Vec<(String, Option<Vec<u8>>)> {
    listing(root)
        .into_iter()
        .map(|(name, (bytes, _))| (name, bytes))
        .collect()
}

fn dialog_open(cx: &mut TestAppContext, win: &Win) -> bool {
    win.view
        .read_with(cx, |main, _| main.new_project_dialog().is_some())
}

#[gpui_kit::test]
async fn inside_a_project_a_save_that_fails_makes_no_new_project(cx: &mut TestAppContext) {
    let places = Places::new().with_last_place();
    let current = plain_project(places.parent.path(), "Current", "Current");
    let (session, _) = WorkspaceSession::open_project(&current).unwrap();
    let win = open_with(cx, session, Some(&places)).await;
    input(cx, &win, "Kept ");
    let scene = current.join("manuscript/Chapter/a.md");
    let Some(_refusing) = refuse_writes(&scene) else {
        return;
    };
    // Everything but the journal, which takes the unsaved text.
    let outside_journal = |root: &Path| {
        names_and_bytes(root)
            .into_iter()
            .filter(|(name, _)| !name.replace('\\', "/").contains(".story/recovery"))
            .collect::<Vec<_>>()
    };
    let before = outside_journal(places.parent.path());
    press(cx, &win, "ctrl-n");
    input(cx, &win, "New One");
    press(cx, &win, "enter");
    assert_eq!(outside_journal(places.parent.path()), before);
    assert!(!places.parent.path().join("New One").exists());
    // The dialog has closed and the prompt asks; Cancel makes nothing and
    // the project stays open with its text.
    assert!(!dialog_open(cx, &win));
    let failed = win
        .view
        .read_with(cx, |main, _| main.save_prompt.as_ref().map(|p| p.failed));
    assert_eq!(failed, Some(1));
    press(cx, &win, "escape");
    assert!(win.view.read_with(cx, |main, _| main.save_prompt.is_none()));
    assert_eq!(outside_journal(places.parent.path()), before);
    assert_eq!(project_folder(cx, &win).as_deref(), Some(current.as_path()));
    assert_eq!(first_scene_text(cx, &win), "Kept Words.");
}

#[gpui_kit::test]
async fn a_project_that_cannot_be_made_after_the_prompt_says_so(cx: &mut TestAppContext) {
    let places = Places::new().with_last_place();
    let current = plain_project(places.parent.path(), "Current", "Current");
    let (session, _) = WorkspaceSession::open_project(&current).unwrap();
    let win = open_with(cx, session, Some(&places)).await;
    input(cx, &win, "Kept ");
    let scene = current.join("manuscript/Chapter/a.md");
    let Some(_refusing) = refuse_writes(&scene) else {
        return;
    };
    press(cx, &win, "ctrl-n");
    input(cx, &win, "New One");
    press(cx, &win, "enter");
    assert!(win.view.read_with(cx, |main, _| main.save_prompt.is_some()));
    // While the prompt asks, the name is taken by a file.
    std::fs::write(places.parent.path().join("New One"), "mine").unwrap();
    click(cx, &win, "dialog-middle");
    let toast = win
        .view
        .read_with(cx, |main, cx| main.overlays.toast.read(cx).state().text());
    assert_eq!(
        toast.as_deref(),
        Some("The project can’t be created here. Choose another location.")
    );
    assert_eq!(project_folder(cx, &win).as_deref(), Some(current.as_path()));
    assert_eq!(first_scene_text(cx, &win), "Kept Words.");
    assert_eq!(
        std::fs::read_to_string(places.parent.path().join("New One")).unwrap(),
        "mine"
    );
}

#[gpui_kit::test]
async fn inside_a_project_a_damaged_or_already_open_project_leaves_it_open(
    cx: &mut TestAppContext,
) {
    let places = Places::new();
    let current = plain_project(places.parent.path(), "Current", "Current");
    let damaged = places.parent.path().join("Damaged");
    std::fs::create_dir_all(damaged.join(".story")).unwrap();
    std::fs::write(damaged.join(".story/manifest.yaml"), "title: [unclosed\n").unwrap();
    let busy = plain_project(places.parent.path(), "Busy", "Busy");
    let _held = WorkspaceSession::open_project(&busy).unwrap();
    let (session, _) = WorkspaceSession::open_project(&current).unwrap();
    let win = open_with(cx, session, Some(&places)).await;
    input(cx, &win, "Kept ");
    for other in [&damaged, &busy] {
        let other_before = names_and_bytes(other);
        with(cx, &win, |window, cx| {
            win.view.update(cx, |main, cx| {
                main.open_chosen(other.to_path_buf(), window, cx)
            });
        });
        assert!(label(cx, &win, "dialog-title").is_some(), "{other:?}");
        assert_eq!(project_folder(cx, &win).as_deref(), Some(current.as_path()));
        assert!(matches!(
            estel_io::project::open(&current),
            Err(estel_io::project::OpenError::AlreadyOpen { .. })
        ));
        assert_eq!(first_scene_text(cx, &win), "Kept Words.");
        assert_eq!(names_and_bytes(other), other_before, "{other:?}");
        click(cx, &win, "dialog-cancel");
        assert_eq!(project_folder(cx, &win).as_deref(), Some(current.as_path()));
    }
}

#[gpui_kit::test]
async fn esc_from_the_dialog_inside_a_project_gives_the_caret_back(cx: &mut TestAppContext) {
    let places = Places::new().with_last_place();
    let current = plain_project(places.parent.path(), "Current", "Current");
    let (session, _) = WorkspaceSession::open_project(&current).unwrap();
    let win = open_with(cx, session, Some(&places)).await;
    press(cx, &win, "ctrl-n");
    assert!(dialog_open(cx, &win));
    press(cx, &win, "escape");
    assert!(!dialog_open(cx, &win));
    input(cx, &win, "Z");
    assert_eq!(first_scene_text(cx, &win), "ZWords.");
}

#[gpui_kit::test]
async fn ctrl_n_and_ctrl_o_do_nothing_while_a_menu_a_name_field_or_the_picker_is_open(
    cx: &mut TestAppContext,
) {
    let places = Places::new().with_last_place();
    let current = plain_project(places.parent.path(), "Current", "Current");
    let (session, _) = WorkspaceSession::open_project(&current).unwrap();
    let win = open_with(cx, session, Some(&places)).await;
    let neither = |cx: &mut TestAppContext, what: &str| {
        press(cx, &win, "ctrl-n");
        assert!(!dialog_open(cx, &win), "{what}");
        press(cx, &win, "ctrl-o");
        assert!(!cx.did_prompt_for_paths(), "{what}");
        assert_eq!(project_folder(cx, &win).as_deref(), Some(current.as_path()));
    };
    // A menu.
    click(cx, &win, "dock-plus");
    assert!(
        win.view
            .read_with(cx, |main, _| main.overlays.menu.is_some())
    );
    neither(cx, "menu");
    press(cx, &win, "escape");
    // The tree's name field.
    click(cx, &win, "dock-plus");
    click(cx, &win, ("menu-row", 0usize));
    assert!(win.view.read_with(cx, |main, _| main.naming().is_some()));
    neither(cx, "name field");
    press(cx, &win, "escape");
    assert!(win.view.read_with(cx, |main, _| main.naming().is_none()));
    // The day-label picker.
    let scene = win.view.read_with(cx, |main, cx| {
        main.session().read(cx).outline().scenes()[0].clone()
    });
    click(
        cx,
        &win,
        estel_ui::tree::row_id(&estel_workspace::outline::Scope::Scene(scene)),
    );
    click(cx, &win, "chronology-pill");
    assert!(win.view.read_with(cx, |main, _| main.picker.is_some()));
    neither(cx, "picker");
    press(cx, &win, "escape");
}

#[gpui_kit::test]
async fn only_a_reading_order_with_no_scene_shows_the_empty_page(cx: &mut TestAppContext) {
    // Listed scenes that cannot be read: the pages show, not the empty page.
    let places = Places::new();
    let unreadable = plain_project(places.parent.path(), "Unreadable", "Unreadable");
    std::fs::write(
        unreadable.join("manuscript/Chapter/a.md"),
        [0xff, 0xfe, 0x00, 0xc3],
    )
    .unwrap();
    let (session, _) = WorkspaceSession::open_project(&unreadable).unwrap();
    assert!(session.store().ids().is_empty(), "the scene was not read");
    let win = open_with(cx, session, Some(&places)).await;
    assert!(!shows(cx, &win, "empty-project"));
    assert!(!shows(cx, &win, "no-scenes"));
    // A project whose reading order is empty: the empty page.
    let root = estel_io::scaffold::create_project(places.parent.path(), "Fresh", "Fresh").unwrap();
    let (session, _) = WorkspaceSession::open_project(&root).unwrap();
    let win = open_with(cx, session, Some(&places)).await;
    assert!(shows(cx, &win, "empty-project"));
}

#[gpui_kit::test]
async fn a_click_on_create_that_cannot_create_leaves_the_name_field_its_focus(
    cx: &mut TestAppContext,
) {
    let places = Places::new().with_last_place();
    let win = launcher(cx, &places).await;
    press(cx, &win, "ctrl-n");
    click(cx, &win, "new-project-create");
    let name_focused = |cx: &mut TestAppContext| {
        focused(cx, &win, |main, cx| {
            use gpui_kit::Focusable;
            main.new_project_dialog().unwrap().name.focus_handle(cx)
        })
    };
    assert!(name_focused(cx));
    assert!(!shows(cx, &win, "focus-ring"));
    input(cx, &win, "Typed");
    let typed = win.view.read_with(cx, |main, cx| {
        main.new_project_dialog()
            .map(|dialog| dialog.name.read(cx).value().to_string())
    });
    assert_eq!(typed.as_deref(), Some("Typed"));
}

/// Whether a ring is drawn round `row`, in the theme's focus colour.
#[cfg(feature = "driver")]
fn ring_round(cx: &mut TestAppContext, win: &Win, row: &'static str) -> bool {
    cx.update(|cx| *cx.global::<SeenRing>().0.borrow_mut() = None);
    let found = with(cx, win, |window, _| {
        let ring = window.try_find("focus-ring")?.bounds();
        Some(ring == window.find(row).bounds())
    });
    let seen = cx.update(|cx| *cx.global::<SeenRing>().0.borrow());
    found == Some(true) && seen == Some(colour(Token::AccentPrimary))
}

#[cfg(feature = "driver")]
#[gpui_kit::test]
async fn the_rows_show_the_focus_ring_after_a_key_and_not_after_a_click(cx: &mut TestAppContext) {
    let places = Places::new().with_last_place();
    let win = launcher(cx, &places).await;
    cx.update(|cx| cx.set_global(SeenRing::default()));
    // At rest the first row has the focus, with no ring.
    assert!(!shows(cx, &win, "focus-ring"));
    press(cx, &win, "tab");
    assert!(ring_round(cx, &win, "launcher-open-folder"));
    press(cx, &win, "shift-tab");
    assert!(ring_round(cx, &win, "launcher-new-project"));
    // A click: the row has the focus, the ring is gone.
    click(cx, &win, "launcher-open-folder");
    cx.simulate_path_prompt_response(|_| None);
    cx.run_until_parked();
    assert!(focused(cx, &win, |main, _| main
        .launcher_focus()
        .open_folder
        .clone()));
    assert!(!shows(cx, &win, "focus-ring"));
    // A dialog opened from a row by the keyboard gives it back with the ring.
    press(cx, &win, "shift-tab");
    press(cx, &win, "enter");
    assert!(dialog_open(cx, &win));
    press(cx, &win, "escape");
    assert!(focused(cx, &win, |main, _| main
        .launcher_focus()
        .new_project
        .clone()));
    assert!(ring_round(cx, &win, "launcher-new-project"));

    // The empty page's `+ New Scene` row.
    press(cx, &win, "enter");
    input(cx, &win, "Fresh");
    press(cx, &win, "enter");
    assert!(shows(cx, &win, "empty-project"));
    click(cx, &win, "empty-project-title");
    assert!(!shows(cx, &win, "focus-ring"));
    with(cx, &win, |window, cx| {
        let focus = win.view.read(cx).panes.empty_focus.clone();
        window.focus(&focus, cx);
    });
    assert!(!shows(cx, &win, "focus-ring"), "focus set by the program");
    press(cx, &win, "tab");
    let stops = 8;
    for _ in 0..stops {
        if focused(cx, &win, |main, _| main.panes.empty_focus.clone()) {
            break;
        }
        press(cx, &win, "tab");
    }
    assert!(focused(cx, &win, |main, _| main.panes.empty_focus.clone()));
    assert!(ring_round(cx, &win, "empty-project-new-scene"));
}

#[gpui_kit::test]
async fn a_project_made_with_enter_shows_its_empty_page_without_a_ring(cx: &mut TestAppContext) {
    let places = Places::new().with_last_place();
    let win = launcher(cx, &places).await;
    press(cx, &win, "enter");
    input(cx, &win, "Fresh");
    press(cx, &win, "enter");
    assert!(shows(cx, &win, "empty-project"));
    assert!(focused(cx, &win, |main, _| main.panes.empty_focus.clone()));
    assert!(!shows(cx, &win, "focus-ring"));
    // The status bar counts nothing on this page.
    assert!(!shows(cx, &win, "status-counts"));
}

#[gpui_kit::test]
async fn the_foreign_folder_dialog_opens_without_a_ring_until_a_key_moves_the_focus(
    cx: &mut TestAppContext,
) {
    let places = Places::new().with_last_place();
    let loose = tempfile::tempdir().unwrap();
    std::fs::write(loose.path().join("chapter one.md"), "# One\n\nText.\n").unwrap();
    let win = launcher(cx, &places).await;
    press(cx, &win, "tab");
    press(cx, &win, "ctrl-o");
    let chosen = loose.path().to_path_buf();
    cx.simulate_path_prompt_response(move |_| Some(vec![chosen]));
    cx.run_until_parked();
    draw(cx, &win);
    assert!(shows(cx, &win, "dialog-primary"));
    assert!(!shows(cx, &win, "focus-ring"));
    press(cx, &win, "shift-tab");
    let ring = with(cx, &win, |window, _| {
        window.try_find("focus-ring").map(|ring| ring.bounds())
    });
    let middle = with(cx, &win, |window, _| window.find("dialog-middle").bounds());
    assert_eq!(ring, Some(middle));
}

#[gpui_kit::test]
async fn a_project_opened_by_a_key_shows_its_recovery_window_without_a_ring(
    cx: &mut TestAppContext,
) {
    let places = Places::new().with_last_place();
    let story = plain_project(places.parent.path(), "Story", "Story");
    let mut entry = estel_io::journal::Entry::new(
        "scn_0000000a",
        "manuscript/Chapter/a.md",
        "Words. And more.\n".to_owned(),
        String::new(),
    );
    entry.written_at = "2026-12-29T18:51:00Z".to_owned();
    let pending = estel_io::journal::recovery_dir(&story).join(estel_io::journal::PENDING);
    std::fs::create_dir_all(&pending).unwrap();
    std::fs::write(pending.join(entry.pending_name(1)), entry.to_json()).unwrap();
    let list = estel_io::recent::touched(Vec::new(), &story, "Story", "t1".into());
    estel_io::recent::write(&places.recent_file(), &list).unwrap();
    let win = launcher(cx, &places).await;
    press(cx, &win, "tab tab");
    press(cx, &win, "enter");
    assert_eq!(project_folder(cx, &win).as_deref(), Some(story.as_path()));
    assert!(win.view.read_with(cx, |main, _| main.recovery.is_some()));
    assert!(
        !shows(cx, &win, "focus-ring"),
        "no ring before the next key"
    );
    press(cx, &win, "down");
    assert!(shows(cx, &win, "focus-ring"));
}
