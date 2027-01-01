//! What a window without a project shows: the mark and the wordmark, the
//! four actions with their keys, and the projects opened lately as rows or
//! as cover tiles. The action rows are built from the parts of the empty
//! project's page.

pub mod backdrop;
pub(crate) mod covers;
pub mod entry;
pub mod keys;
mod recents;
pub mod splash;

use std::path::PathBuf;
use std::rc::Rc;
use std::time::Instant;

use estel_assets::icons::{self, Weight};
use estel_io::recent::{self, Changed, RecentProject, Snippet};
use gpui_kit::prelude::*;
use gpui_kit::{
    Action, AnyElement, App, Context, FocusHandle, InteractiveElement, IntoElement, ParentElement,
    Role, SharedString, StatefulInteractiveElement, Styled, TestSupportExt, Window, div, px, svg,
};

use crate::config_file::ConfigFile;
use crate::keymap::{self, Platform, Shortcut, Shown};
use crate::kit::keycap::keycaps;
use crate::kit::ring::{self, Reach};
use crate::kit::text::SECTION_TITLE;
use crate::kit::tooltip;
use crate::shown_text as shown;
use crate::theme::{ActiveTheme, Theme, Token};
use crate::{CommandPalette, MainWindow, NewProject, OpenProjectFolder, OpenSettings};

pub use covers::{Covers, Hands};

/// The column the empty project's page stands in.
pub const COLUMN: f32 = 460.0;
/// The launcher's own column, and the room between its blocks.
pub const LAUNCHER_COLUMN: f32 = 560.0;
pub const BLOCK_GAP: f32 = 32.0;
/// The mark and the wordmark beside it.
pub const MARK: f32 = 64.0;
pub const MARK_GAP: f32 = 16.0;
pub const WORDMARK: f32 = 44.0;
/// A row: at least 36 px high, 6 px above and below, 12 px either side,
/// 12 px between icon and label, 4 px corners, 14 px text, 16 px icon.
pub const ROW: f32 = 36.0;
pub const ROW_PADDING_Y: f32 = 6.0;
pub const ROW_PADDING_X: f32 = 12.0;
pub const ROW_GAP: f32 = 12.0;
pub const ROW_RADIUS: f32 = 4.0;
pub const ROW_TEXT: f32 = 14.0;
pub const ROW_ICON: f32 = 16.0;
/// The least room between a row's text and the keycaps at its right.
pub const KEYS_GAP: f32 = 16.0;
/// A recent project's path: mono, 11 px, as the design's row writes it.
pub const PATH_TEXT: f32 = 11.0;
pub const MONO_FONT: &str = "JetBrains Mono";
/// Above a section heading, below it, and between it and its hairline.
pub const HEADING_ABOVE: f32 = 18.0;
pub const HEADING_BELOW: f32 = 6.0;
/// Below a heading of the launcher.
pub const LAUNCHER_HEADING_BELOW: f32 = 8.0;
/// The view switch: two buttons 2 px apart, each 24 × 22 with a 14 px icon.
pub const SWITCH_WIDTH: f32 = 24.0;
pub const SWITCH_HEIGHT: f32 = 22.0;
pub const SWITCH_GAP: f32 = 2.0;
pub const SWITCH_ICON: f32 = 14.0;

/// What a row does when pressed.
pub use crate::kit::dialog::Press;
use splash::Splash;

/// The projects opened lately, the file they are kept in, when the window
/// keeps one, and how the launcher shows them now.
pub struct Recents {
    pub file: Option<PathBuf>,
    pub list: Vec<RecentProject>,
    /// Shown as cover tiles rather than rows.
    pub tiles: bool,
    /// The entry the list's focus is on.
    pub current: Option<usize>,
    /// The folder of the entry whose "Folder not found" card is open.
    pub card: Option<PathBuf>,
    /// The folder of the entry whose menu is open; none once it closes.
    pub menu_for: Option<PathBuf>,
    /// The entry under the pointer, and since when.
    pub hovered: Option<(usize, Instant)>,
    pub covers: Covers,
    /// Where the current entry, the hovered entry, its `×`, the heading and
    /// the two switch buttons were drawn.
    pub seen: Seen,
    /// When the backdrop started, and the timer it waits on.
    pub backdrop: backdrop::Clock,
    /// Where the list is scrolled to.
    pub scroll: gpui_kit::ScrollHandle,
}

/// Where the launcher's parts were drawn last.
#[derive(Default)]
pub struct Seen {
    pub current: tooltip::Seen,
    pub hovered: tooltip::Seen,
    pub cross: tooltip::Seen,
    pub heading: tooltip::Seen,
    pub switch: [tooltip::Seen; 2],
}

impl Recents {
    /// The list kept beside `config`, shown as `config` says; none when
    /// the window keeps no config.
    pub fn read(config: Option<&ConfigFile>) -> Self {
        let file = config.map(ConfigFile::recent_file);
        let tiles = config.is_some_and(ConfigFile::launcher_tiles);
        let list = file.as_deref().map(recent::read).unwrap_or_default();
        Self {
            file,
            list,
            tiles,
            current: None,
            card: None,
            menu_for: None,
            hovered: None,
            covers: Covers::default(),
            seen: Seen::default(),
            backdrop: backdrop::Clock::default(),
            scroll: gpui_kit::ScrollHandle::new(),
        }
    }
}

impl Recents {
    /// The list as another window wrote it: the focus stays on the same
    /// project, and a card or menu whose project left the list goes.
    fn take_list(&mut self, list: Vec<RecentProject>) {
        let listed = |folder: &PathBuf| list.iter().any(|entry| &entry.path == folder);
        let current = self.current.and_then(|at| self.list.get(at));
        self.current = current.and_then(|was| list.iter().position(|e| e.path == was.path));
        self.card = self.card.take().filter(listed);
        self.menu_for = self.menu_for.take().filter(listed);
        self.hovered = None;
        self.list = list;
    }
}

/// Gives every window `list`, the list as its file now holds it, once the
/// window that wrote it is done; a menu of an entry that left the list
/// closes.
pub(crate) fn spread_list(list: Vec<RecentProject>, cx: &mut App) {
    cx.defer(move |cx| {
        crate::windows::every_window(cx, |main, _, cx| {
            let menu = main.recents.menu_for.is_some();
            main.recents.take_list(list.clone());
            if menu && main.recents.menu_for.is_none() {
                main.close_menu(cx);
            }
            cx.notify();
        })
    });
}

/// The splash line of this program start, once a window showed the
/// launcher; the tagline before.
fn splash(cx: &App) -> Splash {
    cx.try_global::<Splash>()
        .copied()
        .unwrap_or(Splash::Tagline)
}

/// A number that differs from one program start to the next.
fn seed() -> u64 {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_nanos());
    splash::seed_of(nanos, std::process::id())
}

/// The keyboard stops of the launcher: its four actions, the two buttons
/// of the view switch, the recent list and the two buttons of a card.
pub struct LauncherFocus {
    pub new_project: FocusHandle,
    pub open_folder: FocusHandle,
    pub palette: FocusHandle,
    pub settings: FocusHandle,
    pub switch: [FocusHandle; 2],
    pub list: FocusHandle,
    pub card: [FocusHandle; 2],
}

impl LauncherFocus {
    pub fn new(cx: &mut App) -> Self {
        let stop = || cx.focus_handle().tab_stop(true);
        Self {
            new_project: stop(),
            open_folder: stop(),
            palette: stop(),
            settings: stop(),
            switch: [stop(), stop()],
            list: stop(),
            card: [stop(), stop()],
        }
    }
}

/// A section heading with its hairline, as the empty page draws it.
pub fn heading(label: &str, above: f32, theme: &Theme) -> AnyElement {
    heading_with(label, above, HEADING_BELOW, None, theme)
}

fn heading_with(
    label: &str,
    above: f32,
    below: f32,
    end: Option<AnyElement>,
    theme: &Theme,
) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap(px(ROW_GAP))
        .mt(px(above))
        .mb(px(below))
        .px(px(ROW_PADDING_X))
        .child(
            SECTION_TITLE
                .apply(div(), theme)
                .id(SharedString::from(format!("heading-{label}")))
                .role(Role::Heading)
                .aria_label(SharedString::from(label.to_owned()))
                .child(SECTION_TITLE.text(label))
                .test_support(),
        )
        .child(
            div()
                .flex_1()
                .h(px(1.0))
                .bg(theme.color(Token::BorderSubtle).rgba()),
        )
        .children(end)
        .into_any_element()
}

/// A row with an icon (or none), its text and, at its right edge, the
/// keycaps of its shortcut (or none) as the group `keys.0`; a Tab stop. The
/// focus ring shows, standing as `how` says, when `ring` says the keyboard
/// moved the focus. A click, or `Enter` or `Space` once let go, presses it.
#[allow(clippy::too_many_arguments)]
pub fn row(
    id: impl Into<gpui_kit::ElementId>,
    icon: Option<&'static str>,
    label: SharedString,
    under: Option<SharedString>,
    keys: Option<(&str, Shown)>,
    focus: &FocusHandle,
    ring: bool,
    how: Reach,
    theme: &Theme,
    window: &Window,
    on_press: Press,
) -> AnyElement {
    let colour = |token| theme.color(token).rgba();
    let focused = ring && focus.is_focused(window);
    let text = div()
        .flex()
        .flex_col()
        .gap(px(1.0))
        .min_w_0()
        .child(
            div()
                .whitespace_nowrap()
                .overflow_hidden()
                .text_ellipsis()
                .child(label.clone()),
        )
        .children(under.map(|path| {
            div()
                .font_family(MONO_FONT)
                .text_size(px(PATH_TEXT))
                .text_color(colour(Token::TextSecondary))
                .whitespace_nowrap()
                .overflow_hidden()
                .text_ellipsis()
                .child(path)
        }));
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label)
        .relative()
        .w_full()
        .min_h(px(ROW))
        .flex()
        .items_center()
        .gap(px(ROW_GAP))
        .px(px(ROW_PADDING_X))
        .py(px(ROW_PADDING_Y))
        .rounded(px(ROW_RADIUS))
        .text_size(px(ROW_TEXT))
        .text_color(colour(Token::TextPrimary))
        .hover(|style| style.bg(theme.color(Token::BgHover).rgba()))
        .children(icon.map(|name| {
            svg()
                .path(icons::path(name, Weight::Regular))
                .flex_none()
                .size(px(ROW_ICON))
                .text_color(colour(Token::TextSecondary))
        }))
        .child(text)
        .children(keys.map(|(id, keys)| {
            div()
                .ml_auto()
                .pl(px(KEYS_GAP))
                .flex_none()
                .child(keycaps(id, &keys, theme))
        }))
        .children(focused.then(|| ring::found_at(how, colour(Token::AccentPrimary), ROW_RADIUS)))
        .track_focus(focus)
        .on_click(move |_, window, cx| on_press(window, cx))
        .test_support()
        .into_any_element()
}

/// The mark and "estel" in the display face.
fn wordmark(theme: &Theme, line: AnyElement) -> AnyElement {
    div()
        .flex()
        .items_center()
        .justify_center()
        .gap(px(MARK_GAP))
        .child(div().size(px(MARK)).child(crate::mark::mark(MARK, theme)))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(splash::SPLASH_GAP))
                .child(
                    div()
                        .id("launcher-wordmark")
                        .role(Role::Heading)
                        .aria_label(shown::WORDMARK)
                        .font_family(crate::prose::typography::opening::DISPLAY_FONT)
                        .text_size(px(WORDMARK))
                        .line_height(px(WORDMARK))
                        .text_color(theme.color(Token::TextPrimary).rgba())
                        .child(shown::WORDMARK)
                        .test_support(),
                )
                .child(line),
        )
        .into_any_element()
}

/// A press that sends `action` as its key would, once the press is dealt
/// with: a surface it opens never takes the key that pressed it.
fn sends(action: fn() -> Box<dyn Action>) -> Press {
    Rc::new(move |window, cx| {
        window.defer(cx, move |window, cx| window.dispatch_action(action(), cx));
    })
}

impl MainWindow {
    /// The launcher, filling the window below the title bar.
    pub(crate) fn launcher(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.global::<ActiveTheme>().0;
        let platform = Platform::of(cx);
        let actions: [(&str, &str, &'static str, Shortcut, &FocusHandle, Press); 4] = [
            (
                "launcher-new-project",
                shown::NEW_PROJECT,
                "plus",
                Shortcut::NewProject,
                &self.launcher.new_project,
                sends(|| Box::new(NewProject)),
            ),
            (
                "launcher-open-folder",
                shown::OPEN_PROJECT,
                "folder",
                Shortcut::OpenProjectFolder,
                &self.launcher.open_folder,
                sends(|| Box::new(OpenProjectFolder)),
            ),
            (
                "launcher-palette",
                shown::OPEN_COMMAND_PALETTE,
                "terminal-window",
                Shortcut::CommandPalette,
                &self.launcher.palette,
                sends(|| Box::new(CommandPalette)),
            ),
            (
                "launcher-settings",
                shown::SETTINGS,
                "gear-six",
                Shortcut::OpenSettings,
                &self.launcher.settings,
                sends(|| Box::new(OpenSettings)),
            ),
        ];
        let started = div()
            .flex()
            .flex_col()
            .child(heading_with(
                shown::GET_STARTED,
                0.0,
                LAUNCHER_HEADING_BELOW,
                None,
                &theme,
            ))
            .children(
                actions
                    .into_iter()
                    .map(|(id, label, icon, shortcut, focus, press)| {
                        row(
                            id,
                            Some(icon),
                            label.into(),
                            None,
                            Some((&format!("{id}-keys"), keymap::shown(shortcut, platform))),
                            focus,
                            self.keyboard_ring,
                            Reach::Inside,
                            &theme,
                            window,
                            press,
                        )
                    }),
            );
        let (layer, veil) = self.backdrop(&theme, window, cx).unzip();
        let mut column = div()
            .id("launcher-column")
            .test_support()
            .relative()
            .children(veil)
            .w(px(LAUNCHER_COLUMN))
            .max_h_full()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(BLOCK_GAP))
            .child(wordmark(
                &theme,
                splash::element(splash(cx), platform, &theme),
            ))
            .child(started);
        if !self.recents.list.is_empty() {
            let switch = self.view_switch(&theme, window, cx);
            column = column.child(
                div()
                    .flex()
                    .flex_col()
                    .min_h_0()
                    .flex_1()
                    .child(
                        div()
                            .id("launcher-recent-heading")
                            .relative()
                            .test_support()
                            .child(tooltip::seen_by(&self.recents.seen.heading))
                            .child(heading_with(
                                shown::RECENT_PROJECTS,
                                0.0,
                                LAUNCHER_HEADING_BELOW,
                                Some(switch),
                                &theme,
                            )),
                    )
                    .child(self.recent_list(&theme, window, cx)),
            );
        }
        div()
            .id("window-content")
            .test_support()
            .bg(theme.color(Token::BgSidebar).rgba())
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .items_center()
            .justify_center()
            .overflow_hidden()
            .children(layer)
            .child(column)
            .into_any_element()
    }

    /// The two buttons that show the list as rows or as tiles.
    fn view_switch(&self, theme: &Theme, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let colour = |token| theme.color(token).rgba();
        let button = |index: usize, tiles: bool, icon: &'static str, name: &'static str| {
            let chosen = self.recents.tiles == tiles;
            let focus = &self.launcher.switch[index];
            let focused = self.keyboard_ring && focus.is_focused(window);
            let seen = self.recents.seen.switch[index].clone();
            let heading = self.recents.seen.heading.clone();
            let layer = self.tooltips.clone();
            div()
                .id(("launcher-view", index))
                .role(Role::Button)
                .aria_label(name)
                .aria_selected(chosen)
                .relative()
                .w(px(SWITCH_WIDTH))
                .h(px(SWITCH_HEIGHT))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(ROW_RADIUS))
                .when_else(
                    chosen,
                    |el| el.bg(colour(Token::BgActive)),
                    |el| el.hover(|style| style.bg(theme.color(Token::BgHover).rgba())),
                )
                .child(tooltip::seen_by(&seen))
                .child(
                    svg()
                        .path(icons::path(icon, Weight::Regular))
                        .size(px(SWITCH_ICON))
                        .text_color(colour(if chosen {
                            Token::TextPrimary
                        } else {
                            Token::TextSecondary
                        })),
                )
                .children(focused.then(|| {
                    ring::found_at(Reach::Inside, colour(Token::AccentPrimary), ROW_RADIUS)
                }))
                .track_focus(focus)
                .on_hover(move |hovered, window, cx| {
                    tooltip::hover(&layer, name, *hovered, &seen, &heading, window, cx);
                })
                .on_click(cx.listener(move |this, _, _, cx| this.show_tiles(tiles, cx)))
                .test_support()
                .into_any_element()
        };
        div()
            .id("launcher-view")
            .role(Role::Group)
            .aria_label(shown::RECENT_PROJECTS_VIEW)
            .flex()
            .gap(px(SWITCH_GAP))
            .child(button(0, false, "rows", shown::SHOW_AS_ROWS))
            .child(button(1, true, "squares-four", shown::SHOW_AS_TILES))
            .test_support()
            .into_any_element()
    }

    /// Shows the list as tiles or as rows, and keeps the choice.
    fn show_tiles(&mut self, tiles: bool, cx: &mut Context<Self>) {
        if self.recents.tiles == tiles {
            return;
        }
        self.recents.tiles = tiles;
        if let Some(config) = self.config.as_mut() {
            config.set_launcher_tiles(tiles);
        }
        cx.notify();
    }

    /// What a window does once it is open: with a project, puts it at the
    /// top of the list; without one it shows the launcher, and the first
    /// window of a program start to do so picks the splash line and notes
    /// it in the config.
    pub(crate) fn opened(&mut self, cx: &mut App) {
        if self.session.read(cx).folder().is_some() {
            self.remember_project(cx);
            return;
        }
        if cx.has_global::<Splash>() {
            return;
        }
        let splash = match self.config.as_mut() {
            Some(config) => {
                let (done, last) = config.launch();
                let splash = splash::decide(done, last, seed());
                config.note_launch(match splash {
                    Splash::Line(at) => Some(at),
                    Splash::Tagline => None,
                });
                splash
            }
            None => Splash::Tagline,
        };
        cx.set_global(splash);
    }

    /// Puts the project the window now holds at the top of the list of
    /// projects opened lately, with its count, when the window keeps one.
    pub(crate) fn remember_project(&mut self, cx: &mut App) {
        let session = self.session.read(cx);
        let words = session.manuscript_words() as u64;
        let (Some(file), Some(folder), Some(title)) = (
            self.recents.file.clone(),
            session.folder().map(|f| f.to_path_buf()),
            session.title().map(str::to_owned),
        ) else {
            return;
        };
        self.recents.current = None;
        self.recents.card = None;
        let touch = |list| {
            Some(recent::touched(
                list,
                &folder,
                &title,
                Some(words),
                recent::now(),
            ))
        };
        match recent::change(&file, touch) {
            Ok(Changed::Written(list) | Changed::Kept(list)) => {
                self.recents.list = list.clone();
                spread_list(list, cx);
            }
            Ok(Changed::Missing) => self.recents.list = Vec::new(),
            Ok(Changed::Unreadable) => {
                eprintln!(
                    "estel: {} cannot be read and is left as it is",
                    file.display()
                );
            }
            Err(error) => eprintln!("estel: {error}"),
        }
    }

    /// Lets go of the project the window holds, after its entry in the list
    /// took its count and backdrop. A list that cannot be written never
    /// stops it.
    pub(crate) fn let_go(&mut self, cx: &mut Context<Self>) {
        if !self.session.read(cx).is_released() {
            // Unsaved text goes to the journal before anything else is
            // written; letting go sends it again, which changes nothing.
            self.session
                .update(cx, |session, _| session.mirror_unsaved());
            self.remember_close(cx);
        }
        self.session.update(cx, |session, _| session.release());
    }

    /// Writes the count, the time and the backdrop into the entry of the
    /// project the window holds, as the list on disk has it now. A list that
    /// lost the entry, cannot be read or is missing is left as it is.
    fn remember_close(&mut self, cx: &mut App) {
        let session = self.session.read(cx);
        let (Some(file), Some(folder)) = (self.recents.file.clone(), session.folder()) else {
            return;
        };
        let snippet = match self.backdrop_place(cx) {
            Some((doc, block)) => session.backdrop(doc, block),
            None => Snippet::Clear,
        };
        let words = Some(session.manuscript_words() as u64);
        self.recents.list = match recent::closed(&file, folder, words, recent::now(), snippet) {
            Ok(Changed::Written(list)) => {
                spread_list(list.clone(), cx);
                list
            }
            Ok(Changed::Missing) => Vec::new(),
            Ok(left) => {
                eprintln!("estel: {} is left as it is ({left:?})", file.display());
                recent::read(&file)
            }
            Err(error) => {
                eprintln!("estel: {error}");
                recent::read(&file)
            }
        };
        self.recents.current = None;
        self.recents.card = None;
    }

    /// The scene and block of the caret in the focused pane's page; when it
    /// has none, the first scene that page shows.
    fn backdrop_place(&self, cx: &App) -> Option<(estel_workspace::DocId, usize)> {
        let session = self.session.read(cx);
        let pane = self.panes.workspace.active_pane();
        if let Some(head) = self
            .panes
            .shown(pane)
            .and_then(|page| page.read(cx).selection())
            .map(|selection| selection.head)
        {
            let blocks = &session.store().get(head.doc)?.doc.blocks;
            let block = blocks.iter().position(|block| block.id == head.block)?;
            return Some((head.doc, block));
        }
        let scope = &self.panes.workspace.active_tab()?.scope;
        Some((*session.docs_of(scope).first()?, 0))
    }
}

impl MainWindow {
    /// The projects opened lately, as the launcher holds them now.
    pub fn launcher_recents(&self) -> &Recents {
        &self.recents
    }
}
