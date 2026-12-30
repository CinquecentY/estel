//! What a window without a project shows: New Project, Open Project Folder
//! and the projects opened lately, as plain rows. The rows are built from
//! the parts of the empty project's page.

use std::path::PathBuf;
use std::rc::Rc;

use estel_assets::icons::{self, Weight};
use estel_io::recent::{self, RecentProject};
use gpui_kit::{
    AnyElement, App, Context, FocusHandle, InteractiveElement, IntoElement, ParentElement, Role,
    SharedString, StatefulInteractiveElement, Styled, TestSupportExt, Window, div, px, svg,
};

use crate::MainWindow;
use crate::keymap::{self, Platform, Shortcut, Shown};
use crate::kit::keycap::keycaps;
use crate::kit::ring;
use crate::kit::text::SECTION_TITLE;
use crate::shown_text as shown;
use crate::theme::{ActiveTheme, Theme, Token};

/// The column the launcher and the empty project's page stand in.
pub const COLUMN: f32 = 460.0;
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
/// A path under a project's title: mono, 11.5 px.
pub const PATH_TEXT: f32 = 11.5;
pub const MONO_FONT: &str = "JetBrains Mono";
/// Above a section heading, below it, and between it and its hairline.
pub const HEADING_ABOVE: f32 = 18.0;
pub const HEADING_BELOW: f32 = 6.0;

/// What a row does when pressed.
pub type Press = Rc<dyn Fn(&mut Window, &mut App)>;

/// The projects opened lately and the file they are kept in, when the
/// window keeps one.
pub struct Recents {
    pub file: Option<PathBuf>,
    pub list: Vec<RecentProject>,
}

impl Recents {
    /// The list in `file`; none when the window keeps no list.
    pub fn read(file: Option<PathBuf>) -> Self {
        let list = file.as_deref().map(recent::read).unwrap_or_default();
        Self { file, list }
    }
}

/// The keyboard stops of the launcher: its two actions and one per row.
pub struct LauncherFocus {
    pub new_project: FocusHandle,
    pub open_folder: FocusHandle,
    pub rows: Vec<FocusHandle>,
}

impl LauncherFocus {
    pub fn new(cx: &mut App) -> Self {
        Self {
            new_project: cx.focus_handle().tab_stop(true),
            open_folder: cx.focus_handle().tab_stop(true),
            rows: Vec::new(),
        }
    }
}

/// A section heading with its hairline, as the empty page draws it.
pub fn heading(label: &str, above: f32, theme: &Theme) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap(px(ROW_GAP))
        .mt(px(above))
        .mb(px(HEADING_BELOW))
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
        .into_any_element()
}

/// A row with an icon (or none), its text and, at its right edge, the
/// keycaps of its shortcut (or none) as the group `keys.0`; a Tab stop. The
/// focus ring shows when `ring` says the keyboard moved the focus. A click
/// or `Enter` presses it.
#[allow(clippy::too_many_arguments)]
pub fn row(
    id: impl Into<gpui_kit::ElementId>,
    icon: Option<&'static str>,
    label: SharedString,
    under: Option<SharedString>,
    keys: Option<(&str, Shown)>,
    focus: &FocusHandle,
    ring: bool,
    theme: &Theme,
    window: &Window,
    on_press: Press,
) -> AnyElement {
    let colour = |token| theme.color(token).rgba();
    let focused = ring && focus.is_focused(window);
    let enter = on_press.clone();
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
        .children(focused.then(|| ring::found(colour(Token::AccentPrimary), ROW_RADIUS)))
        .track_focus(focus)
        .on_key_down(move |event, window, cx| {
            if event.keystroke.key == "enter" || event.keystroke.key == "space" {
                cx.stop_propagation();
                enter(window, cx);
            }
        })
        .on_click(move |_, window, cx| on_press(window, cx))
        .test_support()
        .into_any_element()
}

impl MainWindow {
    /// The launcher, filling the window below the title bar.
    pub(crate) fn launcher(&mut self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.global::<ActiveTheme>().0;
        while self.launcher.rows.len() < self.recents.list.len() {
            self.launcher.rows.push(cx.focus_handle().tab_stop(true));
        }
        self.launcher.rows.truncate(self.recents.list.len());
        let this = cx.entity().downgrade();
        let new_project: Press = {
            let this = this.clone();
            Rc::new(move |window, cx| {
                let _ = this.update(cx, |main, cx| main.new_project(window, cx));
            })
        };
        let open_folder: Press = {
            let this = this.clone();
            Rc::new(move |window, cx| {
                let _ = this.update(cx, |main, cx| main.open_project_folder(window, cx));
            })
        };
        let mut column = div()
            .id("launcher-column")
            .test_support()
            .w(px(COLUMN))
            .flex()
            .flex_col()
            .child(row(
                "launcher-new-project",
                Some("plus"),
                shown::NEW_PROJECT.into(),
                None,
                Some((
                    "launcher-new-project-keys",
                    keymap::shown(Shortcut::NewProject, Platform::of(cx)),
                )),
                &self.launcher.new_project,
                self.keyboard_ring,
                &theme,
                window,
                new_project,
            ))
            .child(row(
                "launcher-open-folder",
                Some("folder"),
                shown::OPEN_PROJECT.into(),
                None,
                Some((
                    "launcher-open-folder-keys",
                    keymap::shown(Shortcut::OpenProjectFolder, Platform::of(cx)),
                )),
                &self.launcher.open_folder,
                self.keyboard_ring,
                &theme,
                window,
                open_folder,
            ));
        if !self.recents.list.is_empty() {
            column = column.child(heading(shown::RECENT_PROJECTS, HEADING_ABOVE, &theme));
            for (index, project) in self.recents.list.iter().enumerate() {
                let folder = project.path.clone();
                let this = this.clone();
                let open: Press = Rc::new(move |window, cx| {
                    let folder = folder.clone();
                    let _ = this.update(cx, |main, cx| main.open_folder_here(folder, window, cx));
                });
                column = column.child(row(
                    ("launcher-recent", index),
                    None,
                    project.title.clone().into(),
                    Some(project.path.display().to_string().into()),
                    None,
                    &self.launcher.rows[index],
                    self.keyboard_ring,
                    &theme,
                    window,
                    open,
                ));
            }
        }
        div()
            .id("window-content")
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .items_center()
            .justify_center()
            .child(column)
            .into_any_element()
    }

    /// Puts the project the window now holds at the top of the list of
    /// projects opened lately, when the window keeps one.
    pub(crate) fn remember_project(&mut self, cx: &App) {
        let session = self.session.read(cx);
        let (Some(file), Some(folder), Some(title)) = (
            self.recents.file.clone(),
            session.folder().map(|f| f.to_path_buf()),
            session.title().map(str::to_owned),
        ) else {
            return;
        };
        let list = std::mem::take(&mut self.recents.list);
        self.recents.list = recent::touched(list, &folder, &title, recent::now());
        if let Err(error) = recent::write(&file, &self.recents.list) {
            eprintln!("estel: {error}");
        }
    }
}
