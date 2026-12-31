//! A command the palette shows can act: every kind of "when" over every
//! kind of window, and every shown command changes something when run.

use super::*;

use estel_core::edit::Style;
use estel_io::creation::Kind;
use estel_ui::commands::{COMMANDS, When};

const THREE_TABS: &str = r#"{ "panes": [ { "tabs": [
    { "kind": "scene", "id": "s1", "preview": false },
    { "kind": "scene", "id": "s2", "preview": false },
    { "kind": "scene", "id": "s3", "preview": false } ], "active": ACTIVE, "recent": [] } ],
    "active_pane": 0, "left_dock": { "open": true, "width": 244 } }"#;

const PREVIEW_TAB: &str = r#"{ "panes": [ { "tabs": [
    { "kind": "scene", "id": "s1", "preview": true } ], "active": 0, "recent": [] } ],
    "active_pane": 0, "left_dock": { "open": true, "width": 244 } }"#;

/// The kinds of window the palette opens over.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Case {
    Launcher,
    EmptyProject,
    NoTab,
    Preview,
    Kept,
    FirstOfThree,
    MiddleOfThree,
    LastOfThree,
    TwoPanes,
    Selection,
    Undone,
    FocusElsewhere,
    /// The page shows as Raw Markdown Peek.
    Peek,
}

pub const CASES: [Case; 13] = [
    Case::Launcher,
    Case::EmptyProject,
    Case::NoTab,
    Case::Preview,
    Case::Kept,
    Case::FirstOfThree,
    Case::MiddleOfThree,
    Case::LastOfThree,
    Case::TwoPanes,
    Case::Selection,
    Case::Undone,
    Case::FocusElsewhere,
    Case::Peek,
];

fn focus_page(cx: &mut TestAppContext, win: &Win) {
    with(cx, win, |window, cx| {
        let page = win.view.read(cx).prose().read(cx).focus_handle().clone();
        window.focus(&page, cx);
    });
}

thread_local! {
    /// The test's clipboard, to read what a command wrote to it.
    static CLIPBOARD: std::cell::RefCell<Option<std::rc::Rc<estel_io::clipboard::MemoryClipboard>>> =
        const { std::cell::RefCell::new(None) };
}

/// A window of `case`, the clipboard holding text.
pub async fn window_of(cx: &mut TestAppContext, case: Case) -> Win {
    let win = match case {
        Case::Launcher => open_launcher(cx).await,
        Case::EmptyProject => open_story(cx, "", NO_SCENES, None).await,
        Case::Preview => open_with_tabs(cx, "", MANIFEST, Some(PREVIEW_TAB), None).await,
        Case::FirstOfThree | Case::MiddleOfThree | Case::LastOfThree => {
            let active = match case {
                Case::FirstOfThree => "0",
                Case::MiddleOfThree => "1",
                _ => "2",
            };
            let tabs = THREE_TABS.replace("ACTIVE", active);
            open_with_tabs(cx, "", MANIFEST, Some(&tabs), None).await
        }
        _ => open(cx, "").await,
    };
    let clipboard = std::rc::Rc::new(estel_io::clipboard::MemoryClipboard::new());
    clipboard.set_read(estel_io::clipboard::ClipboardRead {
        text: Some("Pasted.".into()),
        html: None,
    });
    CLIPBOARD.with(|kept| *kept.borrow_mut() = Some(clipboard.clone()));
    cx.update(|cx| cx.set_global(estel_ui::ClipboardGlobal(clipboard)));
    // A folder dialog an earlier window left open is answered.
    if cx.did_prompt_for_paths() {
        cx.simulate_path_prompt_response(|_| None);
        cx.run_until_parked();
    }
    if case != Case::Launcher && case != Case::EmptyProject {
        focus_page(cx, &win);
    }
    match case {
        Case::NoTab => press(cx, &win, "ctrl-w"),
        Case::TwoPanes => click(cx, &win, "split-pane"),
        Case::Selection => {
            press(cx, &win, "ctrl-end");
            type_in(cx, &win, " Zed");
            press(cx, &win, "ctrl-home shift-right shift-right shift-right");
        }
        Case::Undone => {
            press(cx, &win, "ctrl-end");
            type_in(cx, &win, " Zed");
            press(cx, &win, "ctrl-z");
        }
        Case::FocusElsewhere => with(cx, &win, |window, cx| {
            let tree = win.view.read(cx).dock_focus().clone();
            window.focus(&tree, cx);
        }),
        Case::Peek => {
            press(cx, &win, "ctrl-shift-p");
            run_command(cx, &win, "raw-markdown-peek");
        }
        _ => {}
    }
    win
}

/// Every paragraph style but `style`.
fn styles_but(style: Style) -> Vec<When> {
    [
        Style::Body,
        Style::Heading(1),
        Style::Heading(2),
        Style::Heading(3),
        Style::Quote,
    ]
    .into_iter()
    .filter(|other| *other != style)
    .map(When::NotStyle)
    .collect()
}

/// The kinds of "when" that can act in `case`.
pub fn acting(case: Case) -> Vec<When> {
    let project = vec![When::Anywhere, When::Project];
    let make = [
        When::Make(Kind::Scene),
        When::Make(Kind::Chapter),
        When::Make(Kind::Arc),
    ];
    let scenes = [project.clone(), make.to_vec(), vec![When::Scenes]].concat();
    let tab = [
        scenes.clone(),
        vec![
            When::Tab,
            When::Splittable,
            When::Page,
            When::Shown,
            When::ZenMode,
        ],
        styles_but(Style::Body),
    ]
    .concat();
    let with = |extra: &[When]| [tab.clone(), extra.to_vec()].concat();
    match case {
        Case::Launcher => vec![When::Anywhere],
        Case::EmptyProject => [project, make.to_vec()].concat(),
        Case::NoTab => scenes,
        Case::Preview => with(&[When::PreviewTab]),
        Case::Kept | Case::FocusElsewhere => tab,
        Case::FirstOfThree | Case::MiddleOfThree => with(&[When::OtherTabs, When::TabsRight]),
        Case::LastOfThree => with(&[When::OtherTabs]),
        Case::TwoPanes => [tab, vec![When::FocusPane(0)]]
            .concat()
            .into_iter()
            .filter(|when| *when != When::Splittable)
            .collect(),
        Case::Selection => with(&[When::Undo, When::Selection]),
        // Typing a space and a word is two steps: one is still there.
        Case::Undone => with(&[When::Undo, When::Redo]),
        // Peek shows no page to edit: nothing that edits acts.
        Case::Peek => [
            scenes,
            vec![When::Tab, When::Splittable, When::Shown, When::Peek],
        ]
        .concat(),
    }
}

/// The ids of the commands the open palette lists.
pub fn shown_ids(cx: &mut TestAppContext, win: &Win) -> Vec<&'static str> {
    win.view.read_with(cx, |main, _| {
        main.palette()
            .unwrap()
            .rows
            .iter()
            .filter_map(|row| match row {
                Row::Command { index, .. } => Some(COMMANDS[*index].id),
                _ => None,
            })
            .collect()
    })
}

/// The palette lists exactly the commands whose "when" can act in each
/// kind of window.
#[gpui_kit::test]
async fn the_palette_shows_every_command_that_can_act_and_no_other(cx: &mut TestAppContext) {
    let mut wrong = Vec::new();
    for case in CASES {
        let win = window_of(cx, case).await;
        press(cx, &win, "ctrl-shift-p");
        let shown = shown_ids(cx, &win);
        let can = acting(case);
        for command in COMMANDS {
            // No case is in Zen Mode: what does not act there acts here
            // as it would without the mark.
            let when = match command.when {
                When::NotZen(inner) => *inner,
                when => when,
            };
            let expected = can.contains(&when);
            let listed = shown.contains(&command.id);
            if expected != listed {
                wrong.push(format!(
                    "{case:?}: {} ({:?}) shown {listed}, expected {expected}",
                    command.id, command.when
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The tabs of a pane, each with whether it is a preview, and the active one.
type PaneTabs = (Vec<(Place, bool)>, Option<usize>);

/// What a command can change.
#[derive(Debug, PartialEq)]
struct Seen {
    over: estel_ui::floating_keys::Over,
    palette: Option<Mode>,
    tabs: Vec<PaneTabs>,
    active_pane: usize,
    dock: bool,
    filter: bool,
    new_project: bool,
    folder_asked: bool,
    naming: bool,
    focus: Option<String>,
    texts: Vec<String>,
    dirty: Vec<bool>,
    selection: String,
    format: String,
    notes: bool,
    copied: Option<String>,
    find: bool,
    peek: bool,
    zen: bool,
}

fn seen(cx: &mut TestAppContext, win: &Win) -> Seen {
    let dock = shows(cx, win, "left-dock");
    let filter = shows(cx, win, "tree-filter");
    let find = shows(cx, win, "find-strip");
    let peek = shows(cx, win, "peek");
    let zen = shows(cx, win, "zen-page");
    let folder_asked = cx.did_prompt_for_paths();
    let copied = CLIPBOARD.with(|kept| {
        kept.borrow()
            .as_ref()
            .and_then(|clipboard| clipboard.last())
            .map(|content| content.text)
    });
    let focus = with(cx, win, |window, cx| {
        window.focused(cx).map(|focus| format!("{focus:?}"))
    });
    win.view.read_with(cx, |main, cx| {
        let session = main.session().read(cx);
        let store = session.store();
        let page = main.prose().read(cx);
        Seen {
            over: main.over(),
            palette: main.palette().map(|palette| palette.mode),
            tabs: main
                .panes
                .workspace
                .panes()
                .iter()
                .map(|pane| {
                    (
                        pane.tabs()
                            .iter()
                            .map(|tab| (tab.scope.clone(), tab.preview))
                            .collect(),
                        pane.active(),
                    )
                })
                .collect(),
            active_pane: main.panes.workspace.active_pane(),
            dock,
            filter,
            new_project: main.new_project_dialog().is_some(),
            folder_asked,
            naming: main.naming().is_some(),
            focus,
            texts: store
                .ids()
                .iter()
                .filter_map(|doc| session.body_now(*doc))
                .collect(),
            dirty: store
                .ids()
                .iter()
                .map(|doc| store.get(*doc).is_some_and(|open| open.is_dirty()))
                .collect(),
            selection: format!("{:?}", page.selection()),
            format: format!("{:?}", page.format_state(cx)),
            notes: page.markers_expanded(),
            copied,
            find,
            peek,
            zen,
        }
    })
}

/// Runs the palette's row for command `id`.
pub fn run_command(cx: &mut TestAppContext, win: &Win, id: &str) {
    let row =
        win.view.read_with(cx, |main, _| {
            main.palette().unwrap().rows.iter().position(
                |row| matches!(row, Row::Command { index, .. } if COMMANDS[*index].id == id),
            )
        });
    let row = row.unwrap_or_else(|| panic!("{id} is listed"));
    win.view.read_with(cx, |main, _| {
        main.palette()
            .unwrap()
            .scroll
            .scroll_to_item(row, gpui_kit::ScrollStrategy::Top)
    });
    draw(cx, win);
    click(cx, win, ("palette-row", row));
    // Every write the command asked for is answered.
    win.view
        .read_with(cx, |main, cx| main.session().read(cx).wait_for_writes());
    cx.executor()
        .advance_clock(estel_workspace::SAVE_LOOK_EVERY);
    cx.run_until_parked();
    draw(cx, win);
}

/// The commands that show though running them may change nothing, each
/// with its reason.
const MAY_CHANGE_NOTHING: [(&str, &str); 5] = [
    (
        "show-project-folder",
        "it hands the folder to another program, which a test never starts",
    ),
    ("paste", "the palette does not look into the clipboard"),
    (
        "paste-as-plain-text",
        "the palette does not look into the clipboard",
    ),
    (
        "save-now",
        "saving with nothing unsaved is allowed and changes nothing",
    ),
    (
        "open-full-manuscript",
        "over the Full Manuscript it focuses that page, as the tree's row does",
    ),
];

/// The commands the walk does not run, each with why.
const NOT_RUN: [(&str, &str); 1] = [(
    "quit-estel",
    "it closes the window; the close-ways tests follow it",
)];

/// Every command the palette shows changes something when it runs, in
/// every kind of window, but for the named exceptions.
#[gpui_kit::test]
async fn every_shown_command_changes_something(cx: &mut TestAppContext) {
    for (id, _) in MAY_CHANGE_NOTHING.iter().chain(&NOT_RUN) {
        assert!(COMMANDS.iter().any(|command| command.id == *id), "{id}");
    }
    let mut idle = Vec::new();
    for case in CASES {
        let win = window_of(cx, case).await;
        press(cx, &win, "ctrl-shift-p");
        let shown = shown_ids(cx, &win);
        for id in shown {
            if NOT_RUN.iter().any(|(named, _)| *named == id) {
                continue;
            }
            let win = window_of(cx, case).await;
            let before = seen(cx, &win);
            press(cx, &win, "ctrl-shift-p");
            run_command(cx, &win, id);
            let after = seen(cx, &win);
            if after == before && !MAY_CHANGE_NOTHING.iter().any(|(named, _)| *named == id) {
                idle.push(format!("{case:?}: {id}"));
            }
        }
    }
    assert!(idle.is_empty(), "these did nothing:\n{}", idle.join("\n"));
}
