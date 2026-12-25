//! The prose page of the window: scrolls the scenes of a folder as one
//! column of text, lays out what is near the screen and hands the rows to the
//! one canvas element that draws them.

use std::collections::HashMap;
use std::ops::Range;
use std::time::{Duration, Instant};

use estel_workspace::{WorkspaceSession, estimate_scene_height};
use gpui_kit::{
    App, Context, FocusHandle, InteractiveElement, IntoElement, ParentElement, Role, ScrollDelta,
    ScrollEvent, StatefulInteractiveElement, Styled, TestSupportExt, WindowTextSystem, div, font,
    px,
};
use gpui_kit::{Window, base::TestTextExt as _};

use super::accessibility::{push_runs, rows_for};
use super::cache::{LayoutCache, LayoutKey};
use super::flow::{SceneLayout, layout_scene};
use super::frame::{FrameBuilder, FrameRows, RowGeometry};
use super::layout::{LayoutContext, PROSE_FONT, layout_block, token_colour};
use super::paint::{ProseCanvasElement, Ring};
use super::typography::{ParagraphStyle, Typography};
use crate::MainWindow;
use crate::theme::{ActiveTheme, Theme, Token};

/// What one frame had to do, for tests and measurements.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FrameWork {
    /// The scenes that were ready for this frame.
    pub materialized: Range<usize>,
    /// How many blocks were shaped because the cache did not have them.
    pub blocks_shaped: usize,
    /// How long laying out the frame took.
    pub elapsed: Duration,
}

/// What the frames since the last reset had to do, for measurements.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Totals {
    pub frames: usize,
    pub blocks_shaped: usize,
    /// The most blocks one frame shaped.
    pub most_blocks_in_a_frame: usize,
    /// The most scenes one frame had ready.
    pub most_scenes_in_a_frame: usize,
    /// The slowest layout of one frame.
    pub slowest: Duration,
}

/// The state of the prose page: what was drawn last frame, the layouts kept
/// for the next one and whether the focus ring shows.
pub struct ProseView {
    style: ParagraphStyle,
    cache: LayoutCache,
    last_column: Option<f32>,
    frame: FrameRows,
    work: FrameWork,
    totals: Totals,
    focus: FocusHandle,
    ring: bool,
}

impl ProseView {
    pub fn new(cx: &App, style: ParagraphStyle) -> Self {
        Self {
            style,
            cache: LayoutCache::default(),
            last_column: None,
            frame: FrameRows::default(),
            work: FrameWork::default(),
            totals: Totals::default(),
            focus: cx.focus_handle().tab_stop(true),
            ring: false,
        }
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

    /// What the last frame had to lay out.
    pub fn last_work(&self) -> &FrameWork {
        &self.work
    }

    /// What the frames since the last [`Self::reset_totals`] had to do.
    pub fn totals(&self) -> &Totals {
        &self.totals
    }

    pub fn reset_totals(&mut self) {
        self.totals = Totals::default();
    }

    /// How many laid-out blocks are being kept.
    pub fn cached_blocks(&self) -> usize {
        self.cache.len()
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
    pub fn scroll(&mut self, session: &mut WorkspaceSession, delta: ScrollDelta) {
        let line = px(Typography::STANDARD.body_line_height());
        let moved = f64::from(f32::from(delta.pixel_delta(line).y));
        session.multibuffer_mut().scroll_by(-moved);
    }

    /// The scene at place `slot` laid out through the cache.
    fn scene_layout(
        &mut self,
        session: &WorkspaceSession,
        slot: usize,
        ctx: &LayoutContext,
        hash: u64,
        work: &mut FrameWork,
    ) -> Option<SceneLayout> {
        let doc = session.multibuffer().slots().get(slot)?.doc;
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
                self.cache.get_or_layout(key, || {
                    work.blocks_shaped += 1;
                    layout_block(block, ctx)
                })
            })
            .collect();
        Some(layout_scene(blocks, slot == 0, &open.title(), ctx))
    }

    /// Lays out what is near the pane and collects the rows it shows. This is
    /// everything a frame needs besides drawing it: it reads the page's
    /// scroll position, makes the scenes within reach ready, feeds the
    /// heights it measured back to the page (which keeps what the writer is
    /// looking at where it is), and keeps only the layouts this frame used.
    pub fn prepare(
        &mut self,
        session: &mut WorkspaceSession,
        text: &WindowTextSystem,
        theme: &Theme,
        pane_width: f32,
        pane_height: f32,
    ) -> &FrameWork {
        let started = Instant::now();
        let typography = Typography::STANDARD;
        let advance = text
            .ch_advance(
                text.resolve_font(&font(PROSE_FONT)),
                px(typography.body_size),
            )
            .map_or(typography.body_size * 0.6, f32::from);
        let column = (typography.column_chars * advance)
            .min(pane_width - 2.0 * typography.pane_padding)
            .max(1.0);
        let ctx = LayoutContext {
            text,
            typography: &typography,
            style: self.style,
            theme,
            column,
        };
        let hash = typography.hash(self.style, theme.name());
        let mut work = FrameWork::default();

        if self.last_column.is_none() {
            let pad = f64::from(typography.pane_padding);
            session.multibuffer_mut().set_padding(pad, pad);
        }
        let column_changed = self
            .last_column
            .is_some_and(|last| (last - column).abs() > 0.001);
        // What the writer is looking at when the column changes, as a scene
        // and a distance into it, put back after every pass below: while
        // heights are still estimates the page may be too short to hold the
        // place, and the measured heights are what it can be set against.
        let kept_place = if column_changed {
            let anchor = session.multibuffer().anchor();
            // Every measured height is stale. Go back to estimates and
            // measure again right here.
            let estimates: Vec<f64> = session
                .multibuffer()
                .slots()
                .iter()
                .map(|slot| {
                    session
                        .store()
                        .get(slot.doc)
                        .map_or(0.0, |open| estimate_scene_height(&open.doc))
                })
                .collect();
            session.multibuffer_mut().reset_to_estimates(estimates);
            anchor
        } else {
            None
        };
        if let Some((slot, distance)) = kept_place {
            session.multibuffer_mut().restore_anchor(slot, distance);
        }
        let scroll_top = session.multibuffer().scroll_top();
        session
            .multibuffer_mut()
            .set_viewport(scroll_top, f64::from(pane_height));

        let mut layouts: HashMap<usize, SceneLayout> = HashMap::new();
        // Measuring a scene above the window moves the scroll position, which
        // can bring another scene within reach; a few passes settle it.
        for _ in 0..4 {
            let reach = session.multibuffer().materialize_range();
            for slot in reach.clone() {
                if layouts.contains_key(&slot) {
                    continue;
                }
                let Some(scene) = self.scene_layout(session, slot, &ctx, hash, &mut work) else {
                    continue;
                };
                let page = session.multibuffer_mut();
                let known = page.slots()[slot].measured;
                let height = f64::from(scene.height);
                if !known || (height - page.height(slot)).abs() > 0.01 {
                    page.set_measured_height(slot, height);
                }
                layouts.insert(slot, scene);
            }
            if let Some((slot, distance)) = kept_place {
                session.multibuffer_mut().restore_anchor(slot, distance);
            }
            if session.multibuffer().materialize_range() == reach {
                break;
            }
        }
        work.materialized = session.multibuffer().materialize_range();

        let visible: Vec<(usize, f32)> = {
            let page = session.multibuffer();
            page.visible_range()
                .map(|slot| (slot, (page.offset(slot) - page.scroll_top()) as f32))
                .collect()
        };
        let mut builder = FrameBuilder::new(&ctx, pane_width, pane_height);
        for (slot, top) in visible {
            if !layouts.contains_key(&slot)
                && let Some(scene) = self.scene_layout(session, slot, &ctx, hash, &mut work)
            {
                layouts.insert(slot, scene);
            }
            if let Some(scene) = layouts.get(&slot) {
                builder.add_scene(slot, top, scene);
            }
        }
        self.frame = builder.finish();
        self.cache.finish_frame();
        self.last_column = Some(column);
        work.elapsed = started.elapsed();
        self.totals.frames += 1;
        self.totals.blocks_shaped += work.blocks_shaped;
        self.totals.most_blocks_in_a_frame =
            self.totals.most_blocks_in_a_frame.max(work.blocks_shaped);
        self.totals.most_scenes_in_a_frame = self
            .totals
            .most_scenes_in_a_frame
            .max(work.materialized.len());
        self.totals.slowest = self.totals.slowest.max(work.elapsed);
        self.work = work;
        &self.work
    }

    /// The page as an element: the editor node with its accessibility
    /// information around the one canvas that draws the rows.
    pub fn render(
        &mut self,
        session: &mut WorkspaceSession,
        window: &mut Window,
        cx: &mut Context<MainWindow>,
    ) -> impl IntoElement {
        let theme = cx.global::<ActiveTheme>().0;
        let viewport = window.viewport_size();
        let text = window.text_system().clone();
        self.prepare(
            session,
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
            .aria_label(session.folder_name().unwrap_or_default())
            .aria_value(value)
            .a11y_synthetic_children(move |builder| push_runs(&runs, builder))
            .size_full()
            .bg(token_colour(&theme, Token::BgCanvas))
            .child(canvas)
            .test_support()
            .track_focus(&self.focus)
            .on_scroll(
                cx.listener(|this: &mut MainWindow, event: &ScrollEvent, _, cx| {
                    this.scroll_prose(event.delta);
                    cx.notify();
                }),
            )
            .on_any_mouse_down(cx.listener(|this: &mut MainWindow, _, _, cx| {
                this.hide_prose_ring();
                cx.notify();
            }))
    }
}
