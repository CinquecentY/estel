//! The page of a project with no scene yet: a heading, one sentence,
//! `+ New Scene`, which makes the first scene as the tree's `+` does, and
//! under a hairline the `Command Palette` row with its keys. The dock says
//! "No scenes yet." while the tree has no row.

use std::rc::Rc;

use estel_io::creation::{Kind, Origin};
use estel_workspace::shell::Rect;
use gpui_kit::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Role,
    StatefulInteractiveElement, Styled, TestSupportExt, Window, div, px,
};

use crate::MainWindow;
use crate::kit::ring::Reach;
use crate::launcher::{COLUMN, Press, ROW_PADDING_X, heading, row};
use crate::shown_text as shown;
use crate::theme::{ActiveTheme, Token};

/// The heading: 20 px semibold; the sentence: 13 px, 6 px below it; 20 px
/// under the sentence before the first section.
pub const TITLE_TEXT: f32 = 20.0;
pub const SENTENCE_TEXT: f32 = 13.0;
pub const SENTENCE_LINE: f32 = 20.0;
pub const SENTENCE_ABOVE: f32 = 6.0;
pub const INTRO_BELOW: f32 = 20.0;
/// "No scenes yet.": 12 px muted, 16 px from the dock's top, 12 px in.
pub const NOTE_TEXT: f32 = 12.0;
pub const NOTE_LINE: f32 = 18.0;
pub const NOTE_TOP: f32 = 16.0;
pub const NOTE_SIDE: f32 = 12.0;
/// The hairline over the `Command Palette` row: 18 px above, 8 px below,
/// 12 px in from either side.
pub const HAIRLINE_ABOVE: f32 = 18.0;
pub const HAIRLINE_BELOW: f32 = 8.0;
pub const HAIRLINE_SIDE: f32 = 12.0;

impl MainWindow {
    /// Whether the project's reading order lists no scene at all. A scene
    /// that is listed but could not be read still counts: its project shows
    /// its pages, not this one.
    pub(crate) fn has_no_scene(&self, cx: &gpui_kit::App) -> bool {
        self.session.read(cx).outline().scenes().is_empty()
    }

    /// The page over the panes' place `area`.
    pub(crate) fn empty_page(
        &mut self,
        area: Rect,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.global::<ActiveTheme>().0;
        let colour = |token| theme.color(token).rgba();
        let this = cx.entity().downgrade();
        let new_scene: Press = Rc::new(move |window, cx| {
            let _ = this.update(cx, |main, cx| {
                main.start_naming(Kind::Scene, Origin::Plus { selected: None }, window, cx);
            });
        });
        let this = cx.entity().downgrade();
        let palette: Press = Rc::new(move |window, cx| {
            let _ = this.update(cx, |main, cx| {
                main.palette_key(crate::palette::Mode::Commands, window, cx);
            });
        });
        let keys = crate::keymap::shown(
            crate::keymap::Shortcut::CommandPalette,
            crate::keymap::Platform::of(cx),
        );
        div()
            .id("empty-project")
            .role(Role::Group)
            .absolute()
            .left(px(area.x))
            .top(px(area.y))
            .w(px(area.width))
            .h(px(area.height))
            .flex()
            .items_center()
            .justify_center()
            .bg(colour(Token::BgCanvas))
            .child(
                div()
                    .w(px(COLUMN))
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .px(px(ROW_PADDING_X))
                            .pb(px(INTRO_BELOW))
                            .child(
                                div()
                                    .id("empty-project-title")
                                    .role(Role::Heading)
                                    .aria_label(shown::START_YOUR_STORY)
                                    .text_size(px(TITLE_TEXT))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(colour(Token::TextPrimary))
                                    .child(shown::START_YOUR_STORY)
                                    .test_support(),
                            )
                            .child(
                                div()
                                    .id("empty-project-sentence")
                                    .role(Role::Label)
                                    .aria_label(shown::START_SENTENCE)
                                    .mt(px(SENTENCE_ABOVE))
                                    .text_size(px(SENTENCE_TEXT))
                                    .line_height(px(SENTENCE_LINE))
                                    .text_color(colour(Token::TextSecondary))
                                    .child(shown::START_SENTENCE)
                                    .test_support(),
                            ),
                    )
                    .child(heading(shown::BEGIN_WITH, 0.0, &theme))
                    .child(row(
                        "empty-project-new-scene",
                        Some("plus"),
                        shown::NEW_SCENE.into(),
                        None,
                        None,
                        &self.panes.empty_focus,
                        self.keyboard_ring,
                        Reach::Outside,
                        &theme,
                        window,
                        new_scene,
                    ))
                    .child(
                        div()
                            .id("empty-project-hairline")
                            .mt(px(HAIRLINE_ABOVE))
                            .mb(px(HAIRLINE_BELOW))
                            .mx(px(HAIRLINE_SIDE))
                            .h(px(1.0))
                            .bg(colour(Token::BorderSubtle))
                            .test_support(),
                    )
                    .child(row(
                        "empty-project-command-palette",
                        Some("terminal-window"),
                        shown::COMMAND_PALETTE.into(),
                        None,
                        Some(("empty-project-palette-keys", keys)),
                        &self.panes.palette_row_focus,
                        self.keyboard_ring,
                        Reach::Outside,
                        &theme,
                        window,
                        palette,
                    )),
            )
            .test_support()
            .into_any_element()
    }

    /// "No scenes yet.", for a dock whose tree has no row.
    pub(crate) fn no_scenes_note(&self, cx: &Context<Self>) -> Option<AnyElement> {
        if !self.tree.rows().is_empty() {
            return None;
        }
        let theme = cx.global::<ActiveTheme>().0;
        Some(
            div()
                .id("no-scenes")
                .role(Role::Label)
                .aria_label(shown::NO_SCENES_YET)
                .pt(px(NOTE_TOP))
                .px(px(NOTE_SIDE))
                .text_size(px(NOTE_TEXT))
                .line_height(px(NOTE_LINE))
                .text_color(theme.color(Token::TextMuted).rgba())
                .child(shown::NO_SCENES_YET)
                .test_support()
                .into_any_element(),
        )
    }
}
