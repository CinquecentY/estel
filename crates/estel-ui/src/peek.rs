//! Raw Markdown Peek: the scenes of a page shown read-only as the Markdown
//! the next save writes, each under its path. A mode of the pane, in place of
//! the page; it never writes, and nothing typed reaches a scene.
//!
//! A scene's Markdown is made when its item is drawn and kept until the
//! scene changes, so a long story is never made whole.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

use estel_assets::icons::{self, Weight};
use estel_core::peek::{Ink, inks, scene_divider};
use estel_workspace::tabs::TabId;
use estel_workspace::{DocId, WorkspaceSession};
use gpui_kit::base::{SelectableText, TextSelectionHandle};
use gpui_kit::{
    AnyElement, App, AppContext, Context, Entity, FocusHandle, FontWeight, HighlightStyle,
    InteractiveElement, IntoElement, KeyBinding, ListAlignment, ListOffset, ListState,
    ParentElement, Render, Role, StatefulInteractiveElement, Styled, TestSupportExt, Window, div,
    list, prelude::*, px, svg,
};

use crate::actions::{ClosePeek, PeekScroll};
use crate::kit::ring;
use crate::prose::layout::MONO_FONT;
use crate::shown_text as shown;
use crate::theme::{ActiveTheme, Theme, Token};

/// The key context of Peek.
pub const PEEK_CONTEXT: &str = "Peek";

/// Peek's strip: its height with its hairline, padding, gap, icon and the
/// Close Peek button.
const STRIP_PADDING_LEFT: f32 = 16.0;
const STRIP_PADDING_RIGHT: f32 = 12.0;
const STRIP_GAP: f32 = 8.0;
const STRIP_ICON: f32 = 14.0;
const STRIP_TEXT: f32 = 12.0;
const CLOSE_HEIGHT: f32 = 22.0;
const CLOSE_PADDING: f32 = 10.0;
const RADIUS: f32 = 4.0;
const CLOSE_FILL: f32 = 0.1;
/// The column: at most 72 characters of the mono face at 13.5 px with a
/// line of 1.75, its padding, the room under a paragraph and between
/// scenes, and each scene's path line.
const TEXT: f32 = 13.5;
pub const LINE: f32 = TEXT * 1.75;
const COLUMN_CHARS: f32 = 72.0;
const PAD_TOP: f32 = 32.0;
const PAD_RIGHT: f32 = 56.0;
const PAD_LEFT: f32 = 40.0;
const PARAGRAPH_BELOW: f32 = TEXT * 1.2;
const SCENE_GAP: f32 = 12.0;
const PATH_TEXT: f32 = 11.0;
const PATH_BELOW: f32 = 6.0;
const PATH_GAP: f32 = 10.0;

/// One step of Peek's keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PeekStep {
    LineUp,
    LineDown,
    PageUp,
    PageDown,
    Start,
    End,
    /// Tab and Shift+Tab: between the column and Close Peek.
    Switch,
}

/// How far a step scrolls, for a view `height` high; `None` for the ends
/// and for a switch of the focus.
pub fn scroll_by(step: PeekStep, height: f32) -> Option<f32> {
    let page = (height - LINE).max(LINE);
    match step {
        PeekStep::LineUp => Some(-LINE),
        PeekStep::LineDown => Some(LINE),
        PeekStep::PageUp => Some(-page),
        PeekStep::PageDown => Some(page),
        PeekStep::Start | PeekStep::End | PeekStep::Switch => None,
    }
}

/// Peek's keys without a modifier; those with one are in the keymap.
pub fn bind_keys(cx: &mut App) {
    let peek = Some(PEEK_CONTEXT);
    cx.bind_keys([
        KeyBinding::new("up", PeekScroll(PeekStep::LineUp), peek),
        KeyBinding::new("down", PeekScroll(PeekStep::LineDown), peek),
        KeyBinding::new("pageup", PeekScroll(PeekStep::PageUp), peek),
        KeyBinding::new("pagedown", PeekScroll(PeekStep::PageDown), peek),
        KeyBinding::new("tab", PeekScroll(PeekStep::Switch), peek),
        KeyBinding::new("shift-tab", PeekScroll(PeekStep::Switch), peek),
        KeyBinding::new("escape", ClosePeek, peek),
    ]);
}

/// A paragraph of a scene's Markdown and its inks, from its own start.
struct Paragraph {
    text: String,
    inks: Vec<(Range<usize>, Ink)>,
    /// A scene divider, drawn centred.
    divider: bool,
}

/// A scene as Peek shows it: its paragraphs, or none when it cannot be
/// written.
type Shown = Option<Vec<Paragraph>>;

/// The paragraphs of `body`, split at its blank lines, each with its inks.
fn paragraphs(body: &str) -> Vec<Paragraph> {
    let all = inks(body);
    let mut out = Vec::new();
    let mut start = 0;
    for part in body.split("\n\n") {
        let end = start + part.len();
        let text = part.trim_end_matches('\n');
        if !text.is_empty() {
            let range = start..start + text.len();
            let inks = all
                .iter()
                .filter_map(|(r, ink)| {
                    let (from, to) = (r.start.max(range.start), r.end.min(range.end));
                    (from < to).then(|| (from - range.start..to - range.start, *ink))
                })
                .collect();
            out.push(Paragraph {
                text: text.to_owned(),
                inks,
                divider: scene_divider(text),
            });
        }
        start = end + 2;
    }
    out
}

/// Raw Markdown Peek of one pane.
pub struct Peek {
    /// The tab whose page it shows; it closes when the pane shows another.
    pub tab: TabId,
    pub view: Entity<PeekView>,
}

pub struct PeekView {
    session: Entity<WorkspaceSession>,
    /// Each scene of the page, with its path from the project folder.
    scenes: Vec<(DocId, String)>,
    made: RefCell<HashMap<DocId, (u64, Rc<Shown>)>>,
    list: ListState,
    pub focus: FocusHandle,
    pub close_focus: FocusHandle,
    selection: TextSelectionHandle,
    height: f32,
}

impl PeekView {
    /// Peek of the scenes `docs`, scrolled to the top of scene `first`.
    pub fn new(
        session: Entity<WorkspaceSession>,
        docs: &[DocId],
        first: usize,
        cx: &mut Context<Self>,
    ) -> Self {
        let read = session.read(cx);
        let store = read.store();
        let root = store.root().map(|root| root.to_path_buf());
        let scenes = docs
            .iter()
            .map(|doc| {
                let path = store.get(*doc).map(|open| {
                    let shown = root
                        .as_deref()
                        .and_then(|root| open.path.strip_prefix(root).ok())
                        .unwrap_or(&open.path);
                    shown
                        .components()
                        .map(|part| part.as_os_str().to_string_lossy().into_owned())
                        .collect::<Vec<_>>()
                        .join("/")
                });
                (*doc, path.unwrap_or_default())
            })
            .collect::<Vec<_>>();
        let list = ListState::new(scenes.len(), ListAlignment::Top, px(LINE * 20.0));
        list.scroll_to(ListOffset {
            item_ix: first.min(scenes.len().saturating_sub(1)),
            offset_in_item: px(0.0),
        });
        Self {
            session,
            scenes,
            made: RefCell::new(HashMap::new()),
            list,
            focus: cx.focus_handle().tab_stop(true),
            close_focus: cx.focus_handle().tab_stop(true),
            selection: TextSelectionHandle::new(String::new(), cx),
            height: 0.0,
        }
    }

    /// The scene `doc` as Peek shows it, made again when it changed.
    fn shown(&self, doc: DocId, cx: &App) -> Rc<Shown> {
        let store = self.session.read(cx).store();
        let version = store.get(doc).map_or(0, |open| open.version);
        if let Some((at, shown)) = self.made.borrow().get(&doc)
            && *at == version
        {
            return shown.clone();
        }
        let shown = Rc::new(store.markdown(doc).ok().map(|body| paragraphs(&body)));
        self.made.borrow_mut().insert(doc, (version, shown.clone()));
        shown
    }

    /// One of Peek's keys.
    pub fn step(&mut self, step: PeekStep, window: &mut Window, cx: &mut Context<Self>) {
        match step {
            PeekStep::Start => self.list.scroll_to(ListOffset {
                item_ix: 0,
                offset_in_item: px(0.0),
            }),
            PeekStep::End => self.list.scroll_to_end(),
            PeekStep::Switch => {
                let to = if self.focus.is_focused(window) {
                    &self.close_focus
                } else {
                    &self.focus
                };
                window.focus(to, cx);
            }
            _ => {
                if let Some(by) = scroll_by(step, self.height) {
                    self.list.scroll_by(px(by));
                }
            }
        }
        cx.notify();
    }

    fn item(&mut self, index: usize, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.global::<ActiveTheme>().0;
        let colour = |token| theme.color(token).rgba();
        let Some((doc, path)) = self.scenes.get(index).cloned() else {
            return div().into_any_element();
        };
        let shown = self.shown(doc, cx);
        let path_line = div()
            .w_full()
            .pb(px(PATH_BELOW))
            .mb(px(PATH_GAP))
            .border_b_1()
            .border_color(colour(Token::BorderSubtle))
            .text_size(px(PATH_TEXT))
            .text_color(colour(Token::TextMuted))
            .child(path);
        let mut scene = div()
            .id(("peek-scene", index))
            .w_full()
            .pt(px(if index == 0 { PAD_TOP } else { SCENE_GAP }))
            .child(path_line);
        match shown.as_ref() {
            Some(paragraphs) => {
                for (at, paragraph) in paragraphs.iter().enumerate() {
                    scene = scene.child(self.paragraph(index, at, paragraph, &theme));
                }
            }
            None => {
                scene = scene.child(
                    div()
                        .mb(px(PARAGRAPH_BELOW))
                        .text_color(colour(Token::TextMuted))
                        .child(shown::CANNOT_SHOW_MARKDOWN),
                );
            }
        }
        scene.test_support().into_any_element()
    }

    fn paragraph(
        &self,
        scene: usize,
        at: usize,
        paragraph: &Paragraph,
        theme: &Theme,
    ) -> AnyElement {
        let colour = |token| gpui_kit::Hsla::from(theme.color(token).rgba());
        let highlights = paragraph.inks.iter().filter_map(|(range, ink)| {
            let token = match ink {
                Ink::Text => return None,
                Ink::Symbol => Token::TextMuted,
                Ink::Marker(kind) => crate::prose::pins::token_of(*kind),
            };
            Some((
                range.clone(),
                HighlightStyle {
                    color: Some(colour(token)),
                    ..HighlightStyle::default()
                },
            ))
        });
        let order = ((scene as u64) << 32) | at as u64;
        let text = SelectableText::with_handle(
            ("peek-text", order as usize),
            self.selection.clone(),
            paragraph.text.clone(),
        )
        .document_order(order)
        .highlights(highlights)
        .selection_color(colour(Token::SelectionBg));
        div()
            .id(("peek-paragraph", order as usize))
            .w_full()
            .mb(px(PARAGRAPH_BELOW))
            .when(paragraph.divider, |el| el.flex().justify_center())
            .child(text)
            .test_support()
            .into_any_element()
    }
}

impl Render for PeekView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<ActiveTheme>().0;
        let colour = |token| theme.color(token).rgba();
        self.height = f32::from(self.list.viewport_bounds().size.height);
        let column_width = COLUMN_CHARS * char_width(window);
        let close_focused = self.close_focus.is_focused(window);
        let items = list(self.list.clone(), cx.processor(Self::item)).size_full();
        let strip =
            div()
                .id("peek-strip")
                .role(Role::Toolbar)
                .aria_label(shown::RAW_MARKDOWN)
                .flex()
                .flex_none()
                .items_center()
                .w_full()
                .h(px(crate::page_bars::FORMAT_BAR))
                .pl(px(STRIP_PADDING_LEFT))
                .pr(px(STRIP_PADDING_RIGHT))
                .gap(px(STRIP_GAP))
                .bg(colour(Token::BgSidebar))
                .border_b_1()
                .border_color(colour(Token::BorderSubtle))
                .text_size(px(STRIP_TEXT))
                .child(
                    svg()
                        .path(icons::path("code", Weight::Regular))
                        .size(px(STRIP_ICON))
                        .flex_none()
                        .text_color(colour(Token::TextSecondary)),
                )
                .child(
                    div()
                        .text_color(colour(Token::TextPrimary))
                        .font_weight(FontWeight::MEDIUM)
                        .child(shown::RAW_MARKDOWN),
                )
                .child(
                    div()
                        .text_color(colour(Token::TextMuted))
                        .child(shown::COUNT_DOT),
                )
                .child(
                    div()
                        .text_color(colour(Token::TextSecondary))
                        .child(shown::READ_ONLY),
                )
                .child(div().flex_1())
                .child(
                    div()
                        .id("close-peek")
                        .role(Role::Button)
                        .aria_label(shown::CLOSE_PEEK)
                        .track_focus(&self.close_focus)
                        .relative()
                        .flex()
                        .flex_none()
                        .items_center()
                        .h(px(CLOSE_HEIGHT))
                        .px(px(CLOSE_PADDING))
                        .rounded(px(RADIUS))
                        .text_color(colour(Token::TextPrimary))
                        // Hover and press lie under the rest fill, so each is a
                        // step stronger than rest in every theme.
                        .hover(|style| style.bg(theme.color(Token::BgHover).rgba()))
                        .active(|style| style.bg(theme.color(Token::BgActive).rgba()))
                        .child(
                            // The primary text at a tenth of its strength.
                            div().absolute().inset_0().rounded(px(RADIUS)).bg(
                                crate::theme::tinted(colour(Token::TextPrimary).into(), CLOSE_FILL),
                            ),
                        )
                        .child(div().relative().child(shown::CLOSE_PEEK))
                        .children(
                            close_focused
                                .then(|| ring::found(colour(Token::AccentPrimary), RADIUS)),
                        )
                        .on_key_down(cx.listener(
                            |_, event: &gpui_kit::KeyDownEvent, window, cx| {
                                if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                                    cx.stop_propagation();
                                    window.dispatch_action(Box::new(ClosePeek), cx);
                                }
                            },
                        ))
                        .on_click(|_, window, cx| window.dispatch_action(Box::new(ClosePeek), cx))
                        .test_support(),
                )
                .test_support();
        let column = div()
            .id("peek-column")
            .role(Role::Document)
            .aria_label(shown::RAW_MARKDOWN)
            .track_focus(&self.focus)
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .justify_center()
            .bg(colour(Token::BgCanvas))
            .child(
                div()
                    .h_full()
                    .w_full()
                    .max_w(px(column_width + PAD_LEFT + PAD_RIGHT))
                    .pl(px(PAD_LEFT))
                    .pr(px(PAD_RIGHT))
                    .font_family(MONO_FONT)
                    .text_size(px(TEXT))
                    .line_height(px(LINE))
                    .text_color(colour(Token::TextPrimary))
                    .child(items),
            )
            .test_support();
        div()
            .id("peek")
            .key_context(PEEK_CONTEXT)
            .on_action(
                cx.listener(|this, action: &PeekScroll, window, cx| {
                    this.step(action.0, window, cx)
                }),
            )
            .flex()
            .flex_col()
            .size_full()
            .child(strip)
            .child(column)
            .test_support()
    }
}

/// How wide one character of the column's face is.
fn char_width(window: &Window) -> f32 {
    let font = gpui_kit::font(MONO_FONT);
    let system = window.text_system();
    system
        .resolve_font(&font)
        .pipe(|id| {
            system
                .advance(id, px(TEXT), 'm')
                .map(|size| f32::from(size.width))
        })
        .unwrap_or(TEXT * 0.6)
}

trait Pipe: Sized {
    fn pipe<R>(self, f: impl FnOnce(Self) -> R) -> R {
        f(self)
    }
}

impl<T> Pipe for T {}

impl crate::MainWindow {
    /// Whether Peek shows in `pane`.
    pub fn peek_shows(&self, pane: usize) -> bool {
        self.panes.peek.get(pane).is_some_and(Option::is_some)
    }

    /// Raw Markdown Peek: the active pane shows its page's scenes as
    /// Markdown, from the scene at the top of the page; the Find strip
    /// closes.
    pub(crate) fn open_peek(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let pane = self.panes.workspace.active_pane();
        let (Some(page), Some(index)) = (
            self.panes.shown(pane).cloned(),
            self.panes.workspace.panes()[pane].active(),
        ) else {
            return;
        };
        let tab = self.panes.workspace.panes()[pane].tabs()[index].id;
        self.close_find(pane, window, cx);
        let (docs, first) = {
            let page = page.read(cx);
            let docs: Vec<DocId> = page.scene_docs();
            (docs, page.top_slot())
        };
        let session = self.session.clone();
        let view = cx.new(|cx| PeekView::new(session, &docs, first, cx));
        let focus = view.read(cx).focus.clone();
        window.focus(&focus, cx);
        self.panes.peek[pane] = Some(Peek { tab, view });
        self.place_pages(&self.layout.panes.clone(), window.scale_factor(), cx);
        cx.notify();
    }

    /// Close Peek, `Esc` in Peek, or the palette's Close Peek: the page
    /// shows again where it was, and with `focus` it takes the focus.
    pub(crate) fn close_peek_of(
        &mut self,
        pane: usize,
        focus: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .panes
            .peek
            .get_mut(pane)
            .and_then(Option::take)
            .is_none()
        {
            return;
        }
        self.place_pages(&self.layout.panes.clone(), window.scale_factor(), cx);
        if focus && let Some(page) = self.panes.shown(pane) {
            window.focus(&page.read(cx).focus_handle().clone(), cx);
        }
        cx.notify();
    }

    /// Closes Peek of the active pane.
    pub(crate) fn close_peek(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let pane = self.panes.workspace.active_pane();
        self.close_peek_of(pane, true, window, cx);
    }

    /// After the tabs changed: Peek goes when its pane shows another tab.
    pub(crate) fn keep_peek_with_tabs(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        for pane in 0..self.panes.peek.len() {
            let active = self
                .panes
                .workspace
                .panes()
                .get(pane)
                .and_then(|p| p.active().map(|index| p.tabs()[index].id));
            if self.panes.peek[pane]
                .as_ref()
                .is_some_and(|peek| Some(peek.tab) != active)
            {
                self.panes.peek[pane] = None;
                cx.notify();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_key_scrolls_one_line_and_a_page_key_a_view_less_one_line() {
        let table = [
            (PeekStep::LineUp, 500.0, Some(-LINE)),
            (PeekStep::LineDown, 500.0, Some(LINE)),
            (PeekStep::PageUp, 500.0, Some(-(500.0 - LINE))),
            (PeekStep::PageDown, 500.0, Some(500.0 - LINE)),
            // A view no taller than a line still moves one line.
            (PeekStep::PageDown, 10.0, Some(LINE)),
            (PeekStep::Start, 500.0, None),
            (PeekStep::End, 500.0, None),
            (PeekStep::Switch, 500.0, None),
        ];
        for (step, height, by) in table {
            assert_eq!(scroll_by(step, height), by, "{step:?} {height}");
        }
        assert_eq!(LINE, 23.625);
    }

    #[test]
    fn a_scene_divider_is_centred_whatever_characters_the_file_has() {
        let body = "One\n\n---\n\n* * *\n\n___\n\nTwo --- three\n";
        let got: Vec<(String, bool)> = paragraphs(body)
            .into_iter()
            .map(|p| (p.text, p.divider))
            .collect();
        let want = [
            ("One", false),
            ("---", true),
            ("* * *", true),
            ("___", true),
            ("Two --- three", false),
        ]
        .map(|(text, divider)| (text.to_owned(), divider));
        assert_eq!(got, want);
    }

    #[test]
    fn a_body_splits_at_blank_lines_and_each_paragraph_keeps_its_own_inks() {
        let body = "# One\n\nTwo *three*\n\n---\n";
        let got: Vec<_> = paragraphs(body)
            .into_iter()
            .map(|p| (p.text, p.inks))
            .collect();
        assert_eq!(
            got,
            vec![
                (
                    "# One".to_owned(),
                    vec![(0..2, Ink::Symbol), (2..5, Ink::Text)]
                ),
                (
                    "Two *three*".to_owned(),
                    vec![
                        (0..4, Ink::Text),
                        (4..5, Ink::Symbol),
                        (5..10, Ink::Text),
                        (10..11, Ink::Symbol)
                    ]
                ),
                ("---".to_owned(), vec![(0..3, Ink::Symbol)]),
            ]
        );
    }
}
