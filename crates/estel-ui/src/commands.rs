//! Every command of the Command Palette, in one table: its id (the name
//! `config.yaml` keeps), its shown name, what it runs and when it can act.
//! The actions that are no command are listed with their reason, so that
//! every action of the program is in exactly one of the two lists.

use estel_core::edit::Style;
use estel_io::creation::Kind;
use gpui_kit::{Action, Context, Window};

use crate::MainWindow;
use crate::actions::*;
use crate::shown_text as shown;

/// What a command runs.
#[derive(Clone, Copy)]
pub enum Run {
    /// An action, sent to the active page for an editor command and to the
    /// window otherwise, through the same handlers as its keys.
    Action(fn() -> Box<dyn Action>),
    /// A step of the window that no key runs: the one the tab menu, the
    /// tree's `+` or the tree's pinned row runs.
    Window(fn(&mut MainWindow, &mut Window, &mut Context<MainWindow>)),
}

/// When a command can act.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum When {
    /// In every window, the Launcher too.
    Anywhere,
    /// In a project window.
    Project,
    /// In a project with a scene.
    Scenes,
    /// When the tree's `+` could make this kind now.
    Make(Kind),
    /// There is an active tab.
    Tab,
    /// The active tab is a preview.
    PreviewTab,
    /// There are other tabs in the active pane.
    OtherTabs,
    /// There are tabs right of the active one.
    TabsRight,
    /// There is an active tab and only one pane.
    Splittable,
    /// There is an active page to edit.
    Page,
    /// The active pane shows a page, as prose or as Raw Markdown Peek.
    Shown,
    /// The active pane shows Raw Markdown Peek.
    Peek,
    /// The window shows two panes and the focus is not in pane `n` already.
    FocusPane(usize),
    /// The active page has a step to undo.
    Undo,
    /// The active page has an undone step to do again.
    Redo,
    /// The active page has a selection that is not empty.
    Selection,
    /// The active page's caret is in a block of another style.
    NotStyle(Style),
    /// As the inner condition, and Zen Mode is off: the command needs a
    /// part of the window that Zen Mode hides.
    NotZen(&'static When),
    /// Zen Mode is on, or the active pane shows a page to write in.
    ZenMode,
}

/// What the window is like when the palette opens.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Situation {
    pub project: bool,
    pub scenes: bool,
    /// The kinds the tree's `+` could make now.
    pub makeable: Vec<Kind>,
    /// The active tab: whether it is a preview, the other tabs of its pane,
    /// and those right of it.
    pub tab: Option<(bool, usize, usize)>,
    pub panes: usize,
    /// The active pane shows a page to edit: there is a tab and Peek does
    /// not show.
    pub page: bool,
    /// The active pane shows a page, as prose or as Peek.
    pub shown: bool,
    pub peek: bool,
    /// The pane the focus was in when the palette opened.
    pub focus_pane: Option<usize>,
    pub undo: bool,
    pub redo: bool,
    pub selection: bool,
    /// The style of the caret's block on the active page.
    pub style: Option<Style>,
    pub zen: bool,
}

impl When {
    /// Whether the command acts on the active page, which takes the focus
    /// before it runs.
    pub fn on_page(self) -> bool {
        matches!(
            self,
            When::Page | When::Undo | When::Redo | When::Selection | When::NotStyle(_)
        )
    }
}

/// Whether a command with `when` can act in `situation`.
pub fn can_act(when: When, situation: &Situation) -> bool {
    let tab = situation.tab;
    match when {
        When::Anywhere => true,
        When::Project => situation.project,
        When::Scenes => situation.project && situation.scenes,
        When::Make(kind) => situation.project && situation.makeable.contains(&kind),
        When::Tab => tab.is_some(),
        When::PreviewTab => tab.is_some_and(|(preview, _, _)| preview),
        When::OtherTabs => tab.is_some_and(|(_, others, _)| others > 0),
        When::TabsRight => tab.is_some_and(|(_, _, right)| right > 0),
        When::Splittable => tab.is_some() && situation.panes == 1,
        When::Page => situation.page,
        When::Shown => situation.shown,
        When::Peek => situation.peek,
        When::FocusPane(n) => situation.panes > 1 && situation.focus_pane != Some(n),
        When::Undo => situation.page && situation.undo,
        When::Redo => situation.page && situation.redo,
        When::Selection => situation.page && situation.selection,
        When::NotStyle(style) => situation.page && situation.style != Some(style),
        When::NotZen(inner) => !situation.zen && can_act(*inner, situation),
        When::ZenMode => situation.zen || situation.page,
    }
}

/// One command of the palette.
pub struct Command {
    pub id: &'static str,
    pub name: &'static str,
    pub run: Run,
    pub when: When,
}

impl Command {
    /// The action the command sends, when it sends one.
    pub fn action(&self) -> Option<Box<dyn Action>> {
        match self.run {
            Run::Action(make) => Some(make()),
            Run::Window(_) => None,
        }
    }
}

macro_rules! command {
    ($id:literal, $name:expr, $when:expr, action $action:expr) => {
        Command {
            id: $id,
            name: $name,
            run: Run::Action(|| Box::new($action)),
            when: $when,
        }
    };
    ($id:literal, $name:expr, $when:expr, window $run:expr) => {
        Command {
            id: $id,
            name: $name,
            run: Run::Window($run),
            when: $when,
        }
    };
}

/// Every command, in the order of its group: window, project, tabs,
/// editor. The palette shows them alphabetically.
pub static COMMANDS: &[Command] = &[
    command!("new-project", shown::NEW_PROJECT_MORE, When::Anywhere, action NewProject),
    command!("open-project-folder", shown::OPEN_PROJECT_MORE, When::Anywhere, action OpenProjectFolder),
    command!("settings", shown::SETTINGS_MORE, When::Anywhere, action OpenSettings),
    command!("about-estel", shown::ABOUT_ESTEL, When::Anywhere, window MainWindow::open_about),
    command!("quit-estel", shown::QUIT_ESTEL, When::Anywhere, action Quit),
    command!("quick-open", shown::QUICK_OPEN, When::Project, action QuickOpen),
    command!("save-now", shown::SAVE_NOW, When::Project, action SaveAll),
    command!("project-settings", shown::PROJECT_SETTINGS_MORE, When::Project, window MainWindow::open_project_settings),
    command!("show-project-folder", shown::SHOW_PROJECT_FOLDER, When::Project, window MainWindow::show_project_folder),
    command!("close-project", shown::CLOSE_PROJECT, When::Project, window MainWindow::close_to_launcher),
    command!("open-full-manuscript", shown::OPEN_FULL_MANUSCRIPT, When::Scenes, window MainWindow::open_full_manuscript),
    command!(
        "new-scene",
        shown::NEW_SCENE,
        When::NotZen(&When::Make(Kind::Scene)),
        window | main,
        window,
        cx | main.make_from_palette(Kind::Scene, window, cx)
    ),
    command!(
        "new-chapter",
        shown::NEW_CHAPTER,
        When::NotZen(&When::Make(Kind::Chapter)),
        window | main,
        window,
        cx | main.make_from_palette(Kind::Chapter, window, cx)
    ),
    command!(
        "new-arc",
        shown::NEW_ARC,
        When::NotZen(&When::Make(Kind::Arc)),
        window | main,
        window,
        cx | main.make_from_palette(Kind::Arc, window, cx)
    ),
    command!("toggle-left-dock", shown::TOGGLE_LEFT_DOCK, When::NotZen(&When::Project), action ToggleLeftDock),
    command!("filter-manuscript", shown::FILTER_MANUSCRIPT_COMMAND, When::NotZen(&When::Scenes), window MainWindow::filter_from_palette),
    command!("close-tab", shown::CLOSE_TAB, When::Tab, action CloseTab),
    command!(
        "close-other-tabs",
        shown::CLOSE_OTHER_TABS,
        When::NotZen(&When::OtherTabs),
        window | main,
        window,
        cx | main.on_active_tab(window, cx, |w, pane, index| {
            w.close_others(pane, index);
        })
    ),
    command!(
        "close-tabs-to-the-right",
        shown::CLOSE_TABS_TO_THE_RIGHT,
        When::NotZen(&When::TabsRight),
        window | main,
        window,
        cx | main.on_active_tab(window, cx, |w, pane, index| {
            w.close_to_the_right(pane, index);
        })
    ),
    command!(
        "keep-tab-open",
        shown::KEEP_TAB_OPEN,
        When::NotZen(&When::PreviewTab),
        window | main,
        window,
        cx | main.on_active_tab(window, cx, |w, pane, index| {
            let id = w.panes()[pane].tabs()[index].id;
            w.keep_open(id);
        })
    ),
    command!(
        "open-in-other-pane",
        shown::OPEN_IN_OTHER_PANE,
        When::NotZen(&When::Tab),
        window | main,
        window,
        cx | main.with_active_tab(|main, pane, index| {
            main.open_in_other_pane(pane, index, window, cx);
        })
    ),
    command!(
        "move-to-other-pane",
        shown::MOVE_TO_OTHER_PANE,
        When::NotZen(&When::Tab),
        window | main,
        window,
        cx | main.with_active_tab(|main, pane, index| {
            main.move_to_other_pane(pane, index, window, cx);
        })
    ),
    command!("split-pane", shown::SPLIT_PANE, When::NotZen(&When::Splittable), action SplitPane),
    command!("next-tab", shown::NEXT_TAB, When::OtherTabs, action NextTab),
    command!("previous-tab", shown::PREVIOUS_TAB, When::OtherTabs, action PreviousTab),
    command!("focus-first-pane", shown::FOCUS_FIRST_PANE, When::NotZen(&When::FocusPane(0)), action FocusFirstPane),
    command!("focus-second-pane", shown::FOCUS_SECOND_PANE, When::NotZen(&When::FocusPane(1)), action FocusSecondPane),
    command!("bold", shown::BOLD, When::Page, action ToggleBold),
    command!("italic", shown::ITALIC, When::Page, action ToggleItalic),
    command!("strikethrough", shown::STRIKETHROUGH, When::Page, action ToggleStrike),
    command!("bullet-list", shown::BULLET_LIST, When::Page, action ToggleBulletList),
    command!("numbered-list", shown::NUMBERED_LIST, When::Page, action ToggleNumberedList),
    command!("paragraph-style-body", shown::STYLE_BODY, When::NotStyle(Style::Body), action SetBlockStyle(Style::Body)),
    command!("paragraph-style-heading-1", shown::STYLE_HEADING_1, When::NotStyle(Style::Heading(1)), action SetBlockStyle(Style::Heading(1))),
    command!("paragraph-style-heading-2", shown::STYLE_HEADING_2, When::NotStyle(Style::Heading(2)), action SetBlockStyle(Style::Heading(2))),
    command!("paragraph-style-heading-3", shown::STYLE_HEADING_3, When::NotStyle(Style::Heading(3)), action SetBlockStyle(Style::Heading(3))),
    command!("paragraph-style-quote", shown::STYLE_QUOTE, When::NotStyle(Style::Quote), action SetBlockStyle(Style::Quote)),
    command!("insert-scene-break", shown::INSERT_SCENE_BREAK, When::Page, action InsertSceneBreak),
    command!("undo", shown::UNDO, When::Undo, action Undo),
    command!("redo", shown::REDO, When::Redo, action Redo),
    command!("cut", shown::CUT, When::Selection, action CutSelection),
    command!("copy", shown::COPY, When::Selection, action CopySelection),
    command!("paste", shown::PASTE, When::Page, action Paste),
    command!("paste-as-plain-text", shown::PASTE_AS_PLAIN_TEXT, When::Page, action PasteAsPlainText),
    command!("select-all", shown::SELECT_ALL, When::Page, action SelectAll),
    command!("toggle-marker-notes", shown::TOGGLE_MARKER_NOTES, When::Page, action ToggleMarkerNotes),
    command!("find", shown::FIND, When::NotZen(&When::Shown), action Find),
    command!("raw-markdown-peek", shown::RAW_MARKDOWN_PEEK, When::NotZen(&When::Page), action RawMarkdownPeek),
    command!("close-peek", shown::CLOSE_PEEK, When::NotZen(&When::Peek), action ClosePeek),
    command!("zen-mode", shown::ZEN_MODE, When::ZenMode, action ToggleZenMode),
];

/// The program's actions that are no command, each with its reason.
pub static NOT_COMMANDS: &[(&str, &str)] = &[
    ("estel::MoveCaret", "caret and selection move"),
    ("estel::InsertNewline", "a typing key of the page"),
    ("estel::InsertSoftBreak", "a typing key of the page"),
    ("estel::DeleteBackward", "a typing key of the page"),
    ("estel::DeleteForward", "a typing key of the page"),
    ("estel::DeleteWordBackward", "a typing key of the page"),
    ("estel::DeleteWordForward", "a typing key of the page"),
    ("estel::IndentItem", "a typing key of the page"),
    ("estel::OutdentItem", "a typing key of the page"),
    (
        "estel::CollapseMarker",
        "acts on the marker at the caret, as Esc",
    ),
    (
        "estel::OpenContextMenu",
        "opens the menu of the place under the caret",
    ),
    (
        "estel::StartChord",
        "the first stroke of a chord; does nothing",
    ),
    ("estel::FocusNextRegion", "F6 focus cycling"),
    ("estel::FocusPreviousRegion", "F6 focus cycling"),
    ("estel::NextRecentTab", "the Ctrl+Tab walk"),
    ("estel::PreviousRecentTab", "the Ctrl+Tab walk"),
    ("estel::PressRail", "a key of the activity rail"),
    ("estel::RailUp", "a key of the activity rail"),
    ("estel::RailDown", "a key of the activity rail"),
    ("estel::StripNext", "a key of the tab strip"),
    ("estel::StripPrevious", "a key of the tab strip"),
    ("estel::StripFirst", "a key of the tab strip"),
    ("estel::StripLast", "a key of the tab strip"),
    ("estel::StripActivate", "a key of the tab strip"),
    ("estel::StripLeave", "a key of the tab strip"),
    ("estel::PeekScroll", "a key of Raw Markdown Peek"),
    ("estel::SetTheme", "driver only; Settings chooses the theme"),
    (
        "estel::SetParagraphStyle",
        "driver only; Settings chooses the style",
    ),
    ("estel::CommandPalette", "the palette's own key"),
    ("estel::TreeUp", "a key of the Manuscript tree"),
    ("estel::TreeDown", "a key of the Manuscript tree"),
    ("estel::TreeHome", "a key of the Manuscript tree"),
    ("estel::TreeEnd", "a key of the Manuscript tree"),
    ("estel::TreePageUp", "a key of the Manuscript tree"),
    ("estel::TreePageDown", "a key of the Manuscript tree"),
    ("estel::TreeRight", "a key of the Manuscript tree"),
    ("estel::TreeLeft", "a key of the Manuscript tree"),
    ("estel::TreeOpen", "a key of the Manuscript tree"),
    (
        "estel::TreeFilter",
        "a key of the Manuscript tree; Filter Manuscript is the command",
    ),
    ("estel::TreeEscape", "a key of the Manuscript tree"),
    ("estel::StayInNameField", "a key of the name field"),
    ("estel::RecentKey", "a key of the launcher's recent list"),
    ("estel_menu::MenuNext", "a key of an open menu"),
    ("estel_menu::MenuPrevious", "a key of an open menu"),
    ("estel_menu::MenuFirst", "a key of an open menu"),
    ("estel_menu::MenuLast", "a key of an open menu"),
    ("estel_menu::MenuChoose", "a key of an open menu"),
    ("estel_menu::MenuDismiss", "a key of an open menu"),
    ("estel_toast::ToastFollow", "a key of the toast"),
    ("estel_toast::ToastLeave", "a key of the toast"),
    ("estel_toast::ToastNextLink", "a key of the toast"),
];

/// Whether the action named `name` is listed as no command.
pub fn is_not_command(name: &str) -> bool {
    NOT_COMMANDS.iter().any(|(listed, _)| *listed == name)
}

/// The command with `id`.
pub fn command(id: &str) -> Option<&'static Command> {
    COMMANDS.iter().find(|command| command.id == id)
}

/// The command that sends `action`, if one does.
pub fn command_of(action: &dyn Action) -> Option<&'static Command> {
    COMMANDS
        .iter()
        .find(|command| command.action().is_some_and(|sent| sent.partial_eq(action)))
}
