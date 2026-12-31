//! How the backdrop is drawn: its page set in the prose's own layout, the
//! outline beside it, and the veil behind the launcher's column.

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;
use std::time::{Duration, Instant};

use estel_assets::icons::{self, Weight};
use estel_core::SceneDoc;
use estel_io::recent::Kind;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, IntoElement, ParentElement, Rgba, SharedString, Styled, TestSupportExt,
    Window, WindowTextSystem, div, linear_color_stop, linear_gradient, px, svg,
};

use super::super::MONO_FONT;
use super::{
    Content, LAYER, Moment, PIN_OPENS, QUOTES, STILL_AT, Wait, content, line, moment, next_change,
    page_at, revised,
};
use crate::MainWindow;
use crate::prose::flow::layout_scene;
use crate::prose::frame::{FrameBuilder, PaintItem};
use crate::prose::geometry::RowPoints;
use crate::prose::layout::{BlockLayout, LayoutContext, PROSE_FONT, layout_block};
use crate::prose::look::ProseLook;
use crate::prose::motion::{PinKey, PinMotion, PinMotions, Pose};
use crate::prose::notes::{NoteCache, Notes};
use crate::prose::paint::ProseCanvasElement;
use crate::prose::pins;
use crate::prose::typography::{ParagraphStyle, Typography, opening::DISPLAY_FONT};
use crate::shown_text as shown;
use crate::theme::{Theme, ThemeName, Token};

/// The page: where it stands in the launcher, its size, padding and type.
const PAGE_LEFT: f32 = 56.0;
const PAGE_TOP: f32 = 132.0;
const PAGE_WIDTH: f32 = 330.0;
const PAGE_HEIGHT: f32 = 476.0;
const PAGE_PAD_TOP: f32 = 22.0;
const PAGE_PAD_X: f32 = 30.0;
const PAGE_PAD_BOTTOM: f32 = 30.0;
const PAGE_TEXT: f32 = 13.0;
const PAGE_LINE: f32 = 1.85;
const PAGE_GAP_EM: f32 = 0.9;
const HEADER_TEXT: f32 = 11.0;
const HEADER_LINE: f32 = 1.3;
const HEADER_ICON: f32 = 12.0;
const HEADER_GAP: f32 = 6.0;
const HEADER_BELOW: f32 = 14.0;
const RADIUS: f32 = 4.0;
/// A name's dotted line: 1.5 px dots, 2 px below the name, at 75 %.
const DOT: f32 = 1.5;
const DOT_BELOW: f32 = 2.0;
const DOT_ALPHA: f32 = 0.75;

/// The outline: where it stands, its title row and its lines.
const OUTLINE_TOP: f32 = 196.0;
const OUTLINE_RIGHT: f32 = 74.0;
const OUTLINE_WIDTH: f32 = 280.0;
const OUTLINE_TITLE: f32 = 34.0;
const OUTLINE_TITLE_TEXT: f32 = 15.0;
const OUTLINE_PAD_X: f32 = 12.0;
const OUTLINE_FIRST: f32 = 44.0;
const OUTLINE_STEP: f32 = 26.0;
const OUTLINE_BELOW: f32 = 16.0;
const LINE_HEIGHT: f32 = 24.0;
const LINE_INSET: f32 = 6.0;
const LINE_GAP: f32 = 6.0;
const LINE_INDENT: [f32; 2] = [8.0, 22.0];
const LINE_TEXT: f32 = 12.5;
const LINE_COUNT: f32 = 11.0;
const LINE_COUNT_PAD: f32 = 8.0;
const LINE_ICON: f32 = 11.0;
const LINE_FADE: f32 = 18.0;
const BAR_WIDTH: f32 = 3.0;
const BAR_RADIUS: f32 = 1.0;
const BAR_LOW: f32 = 4.0;
const BAR_HIGH: f32 = 13.0;
const BAR_ALPHA: f32 = 0.5;
const BAR_LIT_ALPHA: f32 = 0.8;

/// The veil behind the launcher's column: 64 px beyond it on every side,
/// fading out over those 64 px, its corners in 16 strips.
const VEIL: f32 = 64.0;
const VEIL_STRIPS: usize = 16;

/// One state of the page's text, laid out.
pub(super) struct Stage {
    blocks: Vec<Rc<BlockLayout>>,
    /// The first pin: its block laid out with room for its note, its key
    /// and how tall its bar is at the corner.
    pin: Option<(usize, Rc<BlockLayout>, PinKey, f32)>,
    /// Each name of the first page: its block and bytes.
    names: Vec<(usize, Range<usize>)>,
}

/// The stages of one page, laid out once for its theme and scale.
pub(super) struct Laid {
    text: String,
    theme: ThemeName,
    scale: f32,
    stages: [Option<Rc<Stage>>; QUOTES + 2],
    notes: RefCell<NoteCache>,
}

fn look() -> ProseLook {
    let mut look = ProseLook::standard(ParagraphStyle::WebSerialBlock);
    look.typography = Typography {
        paragraph_gap_web_em: PAGE_GAP_EM,
        ..Typography::from_settings(PAGE_TEXT, PAGE_LINE, look.typography.column_chars)
    };
    look.family = PROSE_FONT.into();
    look
}

const COLUMN: f32 = PAGE_WIDTH - 2.0 * PAGE_PAD_X - 2.0;
const PROSE_HEIGHT: f32 =
    PAGE_HEIGHT - 2.0 - PAGE_PAD_TOP - PAGE_PAD_BOTTOM - HEADER_TEXT * HEADER_LINE - HEADER_BELOW;

fn lay_out(
    text: &str,
    fallback: bool,
    system: &WindowTextSystem,
    theme: &Theme,
    notes: &RefCell<NoteCache>,
) -> Stage {
    let look = look();
    let blocks = SceneDoc::parse(text)
        .map(|doc| doc.blocks)
        .unwrap_or_default();
    let ctx = |notes| LayoutContext {
        text: system,
        look: &look,
        theme,
        column: COLUMN,
        notes,
    };
    let flat = ctx(Notes::OFF);
    let laid: Vec<Rc<BlockLayout>> = blocks
        .iter()
        .map(|block| Rc::new(layout_block(block, &flat)))
        .collect();
    let pin = (!fallback)
        .then(|| {
            let at = laid
                .iter()
                .position(|block| block.rows.iter().any(|row| !row.pins.is_empty()))?;
            let lifted = ctx(Notes {
                cache: Some(notes),
                lifted: true,
            });
            let block = Rc::new(layout_block(&blocks[at], &lifted));
            let row = block.rows.iter().find(|row| !row.pins.is_empty())?;
            let place = row.pins.first()?;
            let key = PinKey {
                scene: 0,
                block: at,
                ordinal: 0,
                who: PinKey::who(place.kind, &place.range),
            };
            let corner = pins::corner_height(row.height, row.size, row.full_lift);
            Some((at, block, key, corner))
        })
        .flatten();
    let names = if fallback {
        shown::BACKDROP_NAMES
            .split('|')
            .filter_map(|name| {
                blocks.iter().enumerate().find_map(|(at, block)| {
                    let start = block.text().find(name)?;
                    Some((at, start..start + name.len()))
                })
            })
            .collect()
    } else {
        Vec::new()
    };
    Stage {
        blocks: laid,
        pin,
        names,
    }
}

impl MainWindow {
    /// The backdrop as it is now, behind the launcher's column, and the veil
    /// for the column; nothing on the launcher's first frame. Asks for the
    /// next frame while a part moves, and waits on one timer otherwise.
    pub(in crate::launcher) fn backdrop(
        &mut self,
        theme: &Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<(AnyElement, AnyElement)> {
        let now = cx.background_executor().now();
        let Some(started) = self.recents.backdrop.started else {
            if !self.recents.backdrop.asked {
                self.recents.backdrop.asked = true;
                gpui_kit::base::apply_system_reduce_motion(cx);
                let this = cx.entity().downgrade();
                self.recents.backdrop.seen =
                    Some(window.observe_window_visibility(move |visibility, _, cx| {
                        let _ = this.update(cx, |main, cx| {
                            if visibility.is_visible() {
                                cx.notify();
                            } else {
                                main.recents.backdrop.timer = None;
                            }
                        });
                    }));
                window.request_animation_frame();
            } else {
                self.recents.backdrop.started = Some(now);
                return self.backdrop(theme, window, cx);
            }
            return None;
        };
        let reduced = cx.reduce_motion();
        let pages = super::shown(&self.recents.list);
        let (page, t) = if reduced {
            (pages[0], STILL_AT)
        } else {
            page_at(&pages, now.saturating_duration_since(started).as_secs_f32())
        };
        let content = content(page, &self.recents.list);
        let at = moment(t, content.fallback);
        let lines = content.outline.len().min(8);
        if reduced || !window.is_visible() {
            self.recents.backdrop.timer = None;
        } else {
            match next_change(t, lines, content.fallback) {
                Wait::Now => {
                    self.recents.backdrop.timer = None;
                    window.request_animation_frame();
                }
                Wait::For(secs) => {
                    let due = now + Duration::from_secs_f32(secs + 0.001);
                    let same = self
                        .recents
                        .backdrop
                        .timer
                        .as_ref()
                        .is_some_and(|(_, at)| *at == due);
                    if !same {
                        let wait = due - now;
                        let task = cx.spawn(async move |this, cx| {
                            cx.background_executor().timer(wait).await;
                            let _ = this.update(cx, |main, cx| {
                                main.recents.backdrop.timer = None;
                                cx.notify();
                            });
                        });
                        self.recents.backdrop.timer = Some((task, due));
                    }
                }
            }
        }
        let loop_start = now - Duration::from_secs_f32(t);
        // Every part is drawn in its colour as seen through the layer, so
        // parts that overlap never add up; only the fade in and out is an
        // opacity of the whole.
        let layered = theme.seen_through(Token::BgSidebar, LAYER);
        let page = self.backdrop_page(&content, &at, loop_start, now, &layered, window);
        let outline = outline(&content, &at, t, theme);
        let layer = div()
            .absolute()
            .inset_0()
            .overflow_hidden()
            .opacity(at.panels)
            .child(page)
            .child(outline)
            .into_any_element();
        Some((layer, veil(theme)))
    }

    fn backdrop_page(
        &mut self,
        content: &Content,
        at: &Moment,
        loop_start: Instant,
        now: Instant,
        theme: &Theme,
        window: &mut Window,
    ) -> AnyElement {
        let scale = window.scale_factor();
        let system = window.text_system().clone();
        let page_theme = theme.with(Token::TextPrimary, Token::TextSecondary);
        let clock = &mut self.recents.backdrop;
        let fresh = clock.laid.as_ref().is_none_or(|laid| {
            laid.text != content.text || laid.theme != theme.name() || laid.scale != scale
        });
        if fresh {
            clock.laid = Some(Laid {
                text: content.text.clone(),
                theme: theme.name(),
                scale,
                stages: Default::default(),
                notes: RefCell::new(NoteCache::default()),
            });
        }
        let laid = clock.laid.as_mut().expect("laid out above");
        let stage = if at.dash { QUOTES + 1 } else { at.quotes };
        let stage = match &laid.stages[stage] {
            Some(done) => done.clone(),
            None => {
                let text = revised(&content.text, at.quotes, at.dash, content.fallback);
                let done = Rc::new(lay_out(
                    &text,
                    content.fallback,
                    &system,
                    &page_theme,
                    &laid.notes,
                ));
                laid.stages[stage] = Some(done.clone());
                done
            }
        };
        let look = look();
        let ctx = LayoutContext {
            text: &system,
            look: &look,
            theme: &page_theme,
            column: COLUMN,
            notes: Notes {
                cache: Some(&laid.notes),
                lifted: true,
            },
        };
        let mut motions = PinMotions::default();
        let opened = loop_start + Duration::from_secs_f32(PIN_OPENS);
        let mut blocks = stage.blocks.clone();
        if let Some((block, lifted, key, corner)) = &stage.pin {
            let scale = if at.pin_opens {
                motions.insert(*key, PinMotion::opening(Pose::closed(), opened, *corner));
                motions.begin_lift(0.0, opened, true);
                motions.lift_scale(now)
            } else {
                0.0
            };
            blocks[*block] = Rc::new(lifted.slid(scale));
        }
        let scene = layout_scene(blocks, true, false, "", &ctx);
        let mut builder = FrameBuilder::new(&ctx, COLUMN, PROSE_HEIGHT);
        builder.motion(&motions, now, false);
        builder.add_scene(0, 0.0, &scene);
        let frame = builder.finish();
        let mut items = frame.items().to_vec();
        if let Some((block, _, key, _)) = &stage.pin
            && !at.pin_opens
            && let Some(first) = frame
                .pins()
                .iter()
                .find(|pin| pin.block == *block && PinKey::who(pin.kind, &pin.range) == key.who)
        {
            let (x, y) = (first.x, first.y);
            items.retain_mut(|item| match item {
                PaintItem::Pin {
                    left, top, color, ..
                } if *left == x && *top == y => {
                    color.a *= at.pin;
                    at.pin > 0.0
                }
                _ => true,
            });
        }
        let names = stage
            .names
            .iter()
            .enumerate()
            .filter_map(|(nth, (block, bytes))| {
                let placed = scene.blocks.get(*block)?;
                let row = placed
                    .layout
                    .rows
                    .iter()
                    .find(|row| row.range.contains(&bytes.start))?;
                let points = RowPoints::new(row);
                let from = points.caret_x(bytes.start, COLUMN);
                let to = points.caret_x(bytes.end.min(row.range.end), COLUMN);
                let top =
                    placed.y + row.y + row.lift + row.height / 2.0 + row.size * 0.6 + DOT_BELOW
                        - DOT;
                let token = if nth == 1 {
                    Token::CanonLocation
                } else {
                    Token::CanonCharacter
                };
                let mut colour = theme.color(token).rgba();
                colour.a *= DOT_ALPHA;
                Some(dotted(
                    nth,
                    from,
                    top,
                    (to - from) * at.underlines[nth],
                    colour,
                ))
            });
        let colour = |token| theme.color(token).rgba();
        div()
            .id("backdrop-page")
            .test_support()
            .absolute()
            .left(px(PAGE_LEFT))
            .top(px(PAGE_TOP))
            .w(px(PAGE_WIDTH))
            .h(px(PAGE_HEIGHT))
            .pt(px(PAGE_PAD_TOP))
            .px(px(PAGE_PAD_X))
            .pb(px(PAGE_PAD_BOTTOM))
            .border_1()
            .border_color(colour(Token::BorderSubtle))
            .rounded(px(RADIUS))
            .bg(colour(Token::BgCanvas))
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(HEADER_GAP))
                    .mb(px(HEADER_BELOW))
                    .font_family(crate::UI_FONT)
                    .text_size(px(HEADER_TEXT))
                    .line_height(px(HEADER_TEXT * HEADER_LINE))
                    .text_color(colour(Token::TextMuted))
                    .child(
                        svg()
                            .flex_none()
                            .path(icons::path("file-text", Weight::Regular))
                            .size(px(HEADER_ICON))
                            .text_color(colour(Token::TextMuted)),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(SharedString::from(content.header.clone())),
                    ),
            )
            .child(
                div()
                    .relative()
                    .w(px(COLUMN))
                    .h(px(PROSE_HEIGHT))
                    .overflow_hidden()
                    .child(ProseCanvasElement::new(items, None))
                    .children(names),
            )
            .into_any_element()
    }
}

/// A name's dotted line, `width` of it drawn.
fn dotted(nth: usize, left: f32, top: f32, width: f32, colour: Rgba) -> AnyElement {
    let dots = (width / (2.0 * DOT)).ceil() as usize;
    div()
        .id(SharedString::from(format!("backdrop-name-{nth}")))
        .test_support()
        .absolute()
        .left(px(left))
        .top(px(top))
        .w(px(width.max(0.0)))
        .h(px(DOT))
        .overflow_hidden()
        .children((0..dots).map(|at| {
            div()
                .absolute()
                .left(px(at as f32 * 2.0 * DOT))
                .top_0()
                .size(px(DOT))
                .bg(colour)
        }))
        .into_any_element()
}

/// The bar's height for a scene of `words`, out of the longest of the
/// outline: from 4 to 13 px, halves rounded down.
fn bar_height(words: u64, most: u64) -> f32 {
    let share = words as f32 / most.max(1) as f32;
    (BAR_HIGH * share - 0.5).ceil().clamp(BAR_LOW, BAR_HIGH)
}

/// Takes `colour` `at` of the way to `to`.
fn mix(colour: &mut Rgba, to: Rgba, at: f32) {
    colour.r += (to.r - colour.r) * at;
    colour.g += (to.g - colour.g) * at;
    colour.b += (to.b - colour.b) * at;
    colour.a += (to.a - colour.a) * at;
}

/// The outline, each line seen through the layer and its own slide in.
fn outline(content: &Content, at: &Moment, t: f32, theme: &Theme) -> AnyElement {
    let layered = theme.seen_through(Token::BgSidebar, LAYER);
    let colour = |token| layered.color(token).rgba();
    let lines = &content.outline[..content.outline.len().min(8)];
    let most = lines
        .iter()
        .filter(|line| line.kind == Kind::Scene)
        .map(|line| line.words)
        .max()
        .unwrap_or(1);
    let nested = lines.iter().any(|line| line.kind != Kind::Scene);
    let mut containers = 0;
    let shown_lines = lines.iter().enumerate().map(|(index, line)| {
        let (shown, shift) = self::line(t, index);
        let scene = line.kind == Kind::Scene;
        let depth = if scene {
            usize::from(nested)
        } else {
            containers += 1;
            usize::from(containers > 1)
        };
        let lit = if line.current { at.lit } else { 0.0 };
        let seen = theme.seen_through(Token::BgSidebar, LAYER * shown);
        let colour = |token| seen.color(token).rgba();
        let mut fill = colour(Token::BgSidebar);
        mix(&mut fill, colour(Token::BgActive), lit);
        let mut empty = fill;
        empty.a = 0.0;
        let mark = if scene {
            let mut low = colour(Token::TextMuted);
            low.a *= BAR_ALPHA;
            let mut high = colour(Token::AccentPrimary);
            high.a *= BAR_LIT_ALPHA;
            div()
                .w(px(LINE_ICON))
                .flex_none()
                .self_stretch()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .id(SharedString::from(format!("backdrop-bar-{index}")))
                        .test_support()
                        .w(px(BAR_WIDTH))
                        .h(px(bar_height(line.words, most)))
                        .rounded(px(BAR_RADIUS))
                        .bg({
                            mix(&mut low, high, lit);
                            low
                        }),
                )
                .into_any_element()
        } else {
            svg()
                .flex_none()
                .path(icons::path("caret-down", Weight::Regular))
                .size(px(LINE_ICON))
                .text_color(colour(Token::TextMuted))
                .into_any_element()
        };
        div()
            .id(SharedString::from(format!("backdrop-line-{index}")))
            .test_support()
            .absolute()
            .left(px(LINE_INSET + shift))
            .w(px(OUTLINE_WIDTH - 2.0 - 2.0 * LINE_INSET))
            .top(px(OUTLINE_FIRST + OUTLINE_STEP * index as f32))
            .h(px(LINE_HEIGHT))
            .flex()
            .items_center()
            .gap(px(LINE_GAP))
            .pl(px(LINE_INDENT[depth]))
            .rounded(px(RADIUS))
            .when(lit > 0.0, |el| el.bg(fill))
            .font_family(crate::UI_FONT)
            .text_size(px(LINE_TEXT))
            .text_color(colour(Token::TextPrimary))
            .whitespace_nowrap()
            .child(mark)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .child(SharedString::from(line.title.clone()))
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .bottom_0()
                            .right_0()
                            .w(px(LINE_FADE))
                            .bg(linear_gradient(
                                90.0,
                                linear_color_stop(empty, 0.0),
                                linear_color_stop(fill, 1.0),
                            )),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .pr(px(LINE_COUNT_PAD))
                    .font_family(MONO_FONT)
                    .text_size(px(LINE_COUNT))
                    .text_color(colour(Token::TextSecondary))
                    .child(super::super::entry::short_words(line.words)),
            )
            .into_any_element()
    });
    div()
        .id("backdrop-outline")
        .test_support()
        .absolute()
        .top(px(OUTLINE_TOP))
        .right(px(OUTLINE_RIGHT))
        .w(px(OUTLINE_WIDTH))
        .h(px(OUTLINE_FIRST
            + OUTLINE_STEP * lines.len().saturating_sub(1) as f32
            + LINE_HEIGHT
            + OUTLINE_BELOW))
        .border_1()
        .border_color(colour(Token::BorderSubtle))
        .rounded(px(RADIUS))
        .bg(colour(Token::BgSidebar))
        .overflow_hidden()
        .child(
            div()
                .h(px(OUTLINE_TITLE))
                .flex()
                .items_center()
                .px(px(OUTLINE_PAD_X))
                .border_b_1()
                .border_color(colour(Token::BorderSubtle))
                .font_family(DISPLAY_FONT)
                .text_size(px(OUTLINE_TITLE_TEXT))
                .text_color(colour(Token::TextPrimary))
                .whitespace_nowrap()
                .overflow_hidden()
                .text_ellipsis()
                .child(SharedString::from(content.title.clone())),
        )
        .children(shown_lines)
        .into_any_element()
}

/// The veil behind the column: the launcher's own colour, solid inside and
/// fading out over the 64 px around it, its corners where both fades meet.
fn veil(theme: &Theme) -> AnyElement {
    let solid = theme.color(Token::BgSidebar).rgba();
    let faded = |alpha: f32| {
        let mut faded = solid;
        faded.a *= alpha;
        faded
    };
    let clear = faded(0.0);
    // A fade towards `angle` over a box.
    let fade = |angle: f32, to: f32| {
        linear_gradient(
            angle,
            linear_color_stop(clear, 0.0),
            linear_color_stop(faded(to), 1.0),
        )
    };
    let strip = VEIL / VEIL_STRIPS as f32;
    let mut parts = vec![
        // The middle, and the four edges.
        div()
            .absolute()
            .top(px(VEIL))
            .bottom(px(VEIL))
            .left(px(VEIL))
            .right(px(VEIL))
            .bg(solid),
        div()
            .absolute()
            .top_0()
            .h(px(VEIL))
            .left(px(VEIL))
            .right(px(VEIL))
            .bg(fade(180.0, 1.0)),
        div()
            .absolute()
            .bottom_0()
            .h(px(VEIL))
            .left(px(VEIL))
            .right(px(VEIL))
            .bg(fade(0.0, 1.0)),
        div()
            .absolute()
            .left_0()
            .w(px(VEIL))
            .top(px(VEIL))
            .bottom(px(VEIL))
            .bg(fade(90.0, 1.0)),
        div()
            .absolute()
            .right_0()
            .w(px(VEIL))
            .top(px(VEIL))
            .bottom(px(VEIL))
            .bg(fade(270.0, 1.0)),
    ];
    // Each corner in strips across its height, each strip fading along it
    // to the height's share at the strip's middle.
    for at in 0..VEIL_STRIPS {
        let middle = (at as f32 + 0.5) / VEIL_STRIPS as f32;
        let from_edge = at as f32 * strip;
        for (left, top) in [(true, true), (false, true), (true, false), (false, false)] {
            let piece = div().absolute().w(px(VEIL)).h(px(strip));
            let piece = if left {
                piece.left_0()
            } else {
                piece.right_0()
            };
            let piece = if top {
                piece.top(px(from_edge))
            } else {
                piece.bottom(px(from_edge))
            };
            parts.push(piece.bg(fade(if left { 90.0 } else { 270.0 }, middle)));
        }
    }
    div()
        .id("backdrop-veil")
        .test_support()
        .absolute()
        .top(px(-VEIL))
        .bottom(px(-VEIL))
        .left(px(-VEIL))
        .right(px(-VEIL))
        .children(parts)
        .into_any_element()
}
