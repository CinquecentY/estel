//! The prose page of the window: scrolls the scenes of a folder as one
//! column of text, lays out what is near the screen and hands the rows to the
//! one canvas element that draws them.

use std::collections::HashMap;

use estel_workspace::{MultibufferState, WorkspaceSession, estimate_scene_height};
use gpui_kit::{
    Context, Entity, FocusHandle, InteractiveElement, IntoElement, ParentElement, Render, Role,
    ScrollDelta, ScrollEvent, StatefulInteractiveElement, Styled, TestSupportExt, WindowTextSystem,
    div, font, px,
};
use gpui_kit::{Window, base::TestTextExt as _};

use super::accessibility::{push_runs, rows_for};
use super::cache::{LayoutCache, LayoutKey};
use super::flow::{SceneLayout, layout_scene};
use super::frame::{FrameBuilder, FrameRows, RowGeometry};
use super::layout::{LayoutContext, PROSE_FONT, layout_block, token_colour};
use super::paint::{ProseCanvasElement, Ring};
use super::typography::{ParagraphStyle, Typography};
use crate::theme::{ActiveTheme, Theme, Token};

/// How far a column or a height may move before it counts as changed, in
/// logical pixels. Layout is in floating point and the same text lays out to
/// the same number, so this only absorbs rounding.
const SAME_COLUMN: f32 = 0.001;
const SAME_HEIGHT: f64 = 0.01;

/// The row the writer is reading, as the first one that is at least partly on
/// the screen: which block it is in, the byte of the block's text where it
/// starts, and how far its top is from the top of the pane (negative while
/// the row is partly above the edge). A new style or a new column sets the
/// text in other rows, and the row that now holds that byte is put at the
/// same distance.
struct RowPlace {
    slot: usize,
    block: usize,
    byte: usize,
    y: f32,
}

impl RowPlace {
    /// The place of the first row that shows now, found in the scenes of the
    /// last frame at the page's scroll position as it is now, so that a
    /// scroll that came after that frame is taken into account. `None` when
    /// that row is a divider or a scene break (which have no text to find
    /// again), or when its scene was not laid out in the last frame.
    fn of(page: &MultibufferState, scenes: &HashMap<usize, SceneLayout>) -> Option<Self> {
        let scroll_top = page.scroll_top() as f32;
        for slot in page.visible_range() {
            let scene = scenes.get(&slot)?;
            let top = page.offset(slot) as f32 - scroll_top;
            if let Some(divider) = &scene.divider
                && top + divider.title_y + divider.title_height > 0.0
            {
                return None;
            }
            for (block, placed) in scene.blocks.iter().enumerate() {
                for row in &placed.layout.rows {
                    let y = top + placed.y + row.y;
                    if y + row.height > 0.0 {
                        return Some(Self {
                            slot,
                            block,
                            byte: row.range.start,
                            y,
                        });
                    }
                }
            }
        }
        None
    }

    /// How far into `scene` the page has to be scrolled from the scene's top
    /// for the row that holds the byte to be where the anchor row was.
    fn distance_in(&self, scene: &SceneLayout) -> Option<f64> {
        let placed = scene.blocks.get(self.block)?;
        let rows = &placed.layout.rows;
        let row = rows
            .iter()
            .rfind(|row| row.range.start <= self.byte)
            .or(rows.first())?;
        Some(f64::from(placed.y + row.y - self.y))
    }
}

/// The prose page of a window. It reads the scenes of the folder from the
/// session and owns everything about how they are shown: where the page is
/// scrolled to, how tall each scene was measured to be, the layouts kept for
/// the next frame and whether the focus ring shows. Two views of one folder
/// are two pages that scroll on their own.
///
/// The frame does its measuring inside [`Self::render`] and writes only to
/// the view's own fields, so a measured height or a scroll step never has to
/// notify anything: the next frame simply reads them back. The session is
/// only read.
pub struct ProseView {
    session: Entity<WorkspaceSession>,
    page: MultibufferState,
    style: ParagraphStyle,
    cache: LayoutCache,
    last_column: Option<f32>,
    last_style: Option<ParagraphStyle>,
    /// The scenes of the last frame, to find the row being read by.
    laid: HashMap<usize, SceneLayout>,
    frame: FrameRows,
    focus: FocusHandle,
    ring: bool,
}

impl ProseView {
    /// A page of every scene of `session`, in the order they were opened,
    /// scrolled to the top.
    pub fn new(
        cx: &mut Context<Self>,
        session: Entity<WorkspaceSession>,
        style: ParagraphStyle,
    ) -> Self {
        let store = session.read(cx).store();
        let mut page = MultibufferState::new(store.ids().iter().filter_map(|&id| {
            let open = store.get(id)?;
            Some((id, estimate_scene_height(&open.doc)))
        }));
        let pad = f64::from(Typography::STANDARD.pane_padding);
        page.set_padding(pad, pad);
        Self {
            session,
            page,
            style,
            cache: LayoutCache::default(),
            last_column: None,
            last_style: None,
            laid: HashMap::new(),
            frame: FrameRows::default(),
            focus: cx.focus_handle().tab_stop(true),
            ring: false,
        }
    }

    /// The page: where it is scrolled to and how tall each scene is.
    pub fn page(&self) -> &MultibufferState {
        &self.page
    }

    pub fn style(&self) -> ParagraphStyle {
        self.style
    }

    /// Shows the page in another paragraph style from the next frame on.
    pub fn set_style(&mut self, style: ParagraphStyle) {
        self.style = style;
    }

    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus
    }

    /// The rows of the last frame, in pane coordinates, top to bottom.
    pub fn rows(&self) -> &[RowGeometry] {
        self.frame.rows()
    }

    /// The text of the rows of the last frame, one row to a line.
    pub fn rows_text(&self) -> String {
        self.frame.rows_text()
    }

    /// How many laid-out blocks are being kept. For tests.
    #[doc(hidden)]
    pub fn cached_blocks(&self) -> usize {
        self.cache.len()
    }

    /// The laid-out blocks being kept, so a test can tell a layout that was
    /// kept from one that was made again. For tests.
    #[doc(hidden)]
    pub fn cached_layouts(&self) -> Vec<std::rc::Rc<super::layout::BlockLayout>> {
        self.cache.layouts()
    }

    /// Whether the focus ring is asked for. It shows only while the page also
    /// has the focus.
    pub fn ring(&self) -> bool {
        self.ring
    }

    /// A Tab or Shift+Tab reached the page.
    pub fn show_ring(&mut self) {
        self.ring = true;
    }

    /// A pointer button was pressed.
    pub fn hide_ring(&mut self) {
        self.ring = false;
    }

    /// Scrolls by a wheel or trackpad step. Moving the wheel down moves the
    /// text up, so the page goes down.
    pub fn scroll(&mut self, delta: ScrollDelta) {
        let line = px(Typography::STANDARD.body_line_height());
        let moved = f64::from(f32::from(delta.pixel_delta(line).y));
        self.page.scroll_by(-moved);
    }

    /// The scene at place `slot` laid out through the cache.
    fn scene_layout(
        &mut self,
        session: &WorkspaceSession,
        slot: usize,
        ctx: &LayoutContext,
        hash: u64,
    ) -> Option<SceneLayout> {
        let doc = self.page.slots().get(slot)?.doc;
        let open = session.store().get(doc)?;
        let blocks = open
            .doc
            .blocks
            .iter()
            .map(|block| {
                let key = LayoutKey {
                    doc,
                    block: block.id,
                    rev: block.rev(),
                    width: ctx.column.to_bits(),
                    typography_hash: hash,
                    markers_expanded: false,
                };
                self.cache.get_or_layout(key, || layout_block(block, ctx))
            })
            .collect();
        let before_divider = slot + 1 < self.page.slots().len();
        Some(layout_scene(
            blocks,
            slot == 0,
            before_divider,
            &open.title(),
            ctx,
        ))
    }

    /// Lays out what is near the pane and collects the rows it shows. This is
    /// everything a frame needs besides drawing it: it reads the page's
    /// scroll position, makes the scenes within reach ready, feeds the
    /// heights it measured back to the page (which keeps what the writer is
    /// looking at where it is), and keeps only the layouts this frame used.
    fn prepare(
        &mut self,
        session: &WorkspaceSession,
        text: &WindowTextSystem,
        theme: &Theme,
        pane_width: f32,
        pane_height: f32,
    ) {
        let typography = Typography::STANDARD;
        let room = (pane_width - 2.0 * typography.pane_padding).max(typography.column_min);
        // The column is the width of the characters per row the design asks
        // for, or all the room there is where that is more. A font that
        // cannot give the width of a character has no column of its own, so
        // the text takes the room.
        let column = text
            .ch_advance(
                text.resolve_font(&font(PROSE_FONT)),
                px(typography.body_size),
            )
            .map_or(room, |advance| {
                (typography.column_chars * f32::from(advance)).min(room)
            });
        let ctx = LayoutContext {
            text,
            typography: &typography,
            style: self.style,
            theme,
            column,
        };
        let hash = typography.hash(self.style, theme.name());

        let column_changed = self
            .last_column
            .is_some_and(|last| (last - column).abs() > SAME_COLUMN);
        let style_changed = self.last_style.is_some_and(|last| last != self.style);
        // What the writer is reading is found again by its text: the row that
        // holds the byte the anchor row started at is put where the anchor
        // row was. Until that scene is laid out the page is kept at the same
        // distance into the same scene, and while heights are still
        // estimates the page may be too short to hold the place, so it is
        // put back after every pass below.
        let changed = column_changed || style_changed;
        let kept_row = if changed {
            RowPlace::of(&self.page, &self.laid)
        } else {
            None
        };
        let mut kept_place = if changed {
            let anchor = self.page.anchor();
            // Every measured height is stale: go back to estimates and
            // measure again right here.
            let estimates: Vec<f64> = self
                .page
                .slots()
                .iter()
                .map(|slot| {
                    session
                        .store()
                        .get(slot.doc)
                        .map_or(0.0, |open| estimate_scene_height(&open.doc))
                })
                .collect();
            self.page.reset_to_estimates(estimates);
            anchor
        } else {
            None
        };
        if let Some((slot, distance)) = kept_place {
            self.page.restore_anchor(slot, distance);
        }
        let scroll_top = self.page.scroll_top();
        self.page.set_viewport(scroll_top, f64::from(pane_height));

        let mut layouts: HashMap<usize, SceneLayout> = HashMap::new();
        // Measuring a scene above the window moves the scroll position, which
        // can bring another scene within reach; a few passes settle it.
        for _ in 0..4 {
            let reach = self.page.materialize_range();
            for slot in reach.clone() {
                if layouts.contains_key(&slot) {
                    continue;
                }
                let Some(scene) = self.scene_layout(session, slot, &ctx, hash) else {
                    continue;
                };
                let known = self.page.slots()[slot].measured;
                let height = f64::from(scene.height);
                if !known || (height - self.page.height(slot)).abs() > SAME_HEIGHT {
                    self.page.set_measured_height(slot, height);
                }
                if let Some(row) = &kept_row
                    && row.slot == slot
                    && let Some(distance) = row.distance_in(&scene)
                {
                    kept_place = Some((slot, distance));
                }
                layouts.insert(slot, scene);
            }
            if let Some((slot, distance)) = kept_place {
                self.page.restore_anchor(slot, distance);
            }
            if self.page.materialize_range() == reach {
                break;
            }
        }

        let visible: Vec<(usize, f32)> = self
            .page
            .visible_range()
            .map(|slot| {
                (
                    slot,
                    (self.page.offset(slot) - self.page.scroll_top()) as f32,
                )
            })
            .collect();
        let mut builder = FrameBuilder::new(&ctx, pane_width, pane_height);
        for (slot, top) in visible {
            if !layouts.contains_key(&slot)
                && let Some(scene) = self.scene_layout(session, slot, &ctx, hash)
            {
                layouts.insert(slot, scene);
            }
            if let Some(scene) = layouts.get(&slot) {
                builder.add_scene(slot, top, scene);
            }
        }
        self.frame = builder.finish();
        self.laid = layouts;
        self.cache.finish_frame();
        self.last_column = Some(column);
        self.last_style = Some(self.style);
    }
}

impl Render for ProseView {
    /// The page as an element: the editor node with its accessibility
    /// information around the one canvas that draws the rows.
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<ActiveTheme>().0;
        let viewport = window.viewport_size();
        let text = window.text_system().clone();
        let session = self.session.clone();
        self.prepare(
            session.read(cx),
            &text,
            &theme,
            f32::from(viewport.width),
            f32::from(viewport.height),
        );

        let value = self.frame.rows_text();
        let runs = rows_for(&self.frame, window.scale_factor(), (0.0, 0.0));
        let ring = (self.ring && self.focus.is_focused(window)).then(|| Ring {
            width: Typography::STANDARD.focus_ring_width,
            color: token_colour(&theme, Token::AccentPrimary),
        });
        let canvas =
            ProseCanvasElement::new(self.frame.items().to_vec(), ring).test_text(value.clone());
        div()
            .id("prose-editor")
            .role(Role::MultilineTextInput)
            .aria_label(session.read(cx).folder_name().unwrap_or_default())
            .aria_value(value)
            .a11y_synthetic_children(move |builder| push_runs(&runs, builder))
            .size_full()
            .bg(token_colour(&theme, Token::BgCanvas))
            .child(canvas)
            .test_support()
            .track_focus(&self.focus)
            .on_scroll(
                cx.listener(|this: &mut ProseView, event: &ScrollEvent, _, cx| {
                    this.scroll(event.delta);
                    cx.notify();
                }),
            )
            .on_any_mouse_down(cx.listener(|this: &mut ProseView, _, _, cx| {
                this.hide_ring();
                cx.notify();
            }))
    }
}
