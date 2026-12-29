//! The pointer on the page: where a press lands, how a drag grows the
//! selection and how the page scrolls while a drag is held at its edge.

use std::collections::HashMap;

use estel_core::grapheme_before;
use estel_workspace::MultibufferState;
use gpui_kit::base::AutoScroll;
use gpui_kit::{Bounds, Context, Pixels, Window, point, px, size};

use super::flow::SceneLayout;
use super::geometry::RowPoints;
use super::layout::RowKind;
use super::nav::{self, Pos, is_upstream};
use super::place::{Granularity, Selection};
use super::view::ProseView;

/// What a point of the pane is over: the place it lands on, and the place of
/// the character under it, which is what a double press selects the word of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hit {
    pub pos: Pos,
    pub under: Pos,
}

/// One row of the laid-out scenes, by where it is in the pane.
struct Target {
    top: f32,
    bottom: f32,
    scene: usize,
    block: usize,
    row: usize,
}

/// Where a point lands. `x` and `y` are in the pane, in logical pixels;
/// `column_left` and `column` say where the text column is.
///
/// A point over a row lands in that row, at the place nearest to it. A point
/// beside the column lands at the start or the end of the row at its height;
/// between two blocks, on the nearer row (the middle goes to the lower); above
/// the first row on the first, below the last row on the last. A point over
/// the line between two scenes, or over the openings above a scene, lands at
/// the start of the scene that follows it. Only the scenes in `laid` are looked at.
pub fn hit_test(
    page: &MultibufferState,
    laid: &HashMap<usize, SceneLayout>,
    column_left: f32,
    column: f32,
    x: f32,
    y: f32,
) -> Option<Hit> {
    let scroll_top = page.scroll_top() as f32;
    let mut slots: Vec<usize> = laid.keys().copied().collect();
    slots.sort_unstable();
    let mut targets: Vec<Target> = Vec::new();
    for &slot in &slots {
        let scene = &laid[&slot];
        let top = page.offset(slot) as f32 - scroll_top;
        let above = scene
            .divider
            .as_ref()
            .map(|divider| divider.height)
            .or(scene.openings.as_ref().map(|openings| openings.height));
        if let Some(height) = above
            && y >= top
            && y < top + height
        {
            // The line or the openings before a scene: the start of that
            // scene, or of the next one that has text.
            let first = slots
                .iter()
                .copied()
                .find(|&next| next >= slot && !laid[&next].blocks.is_empty())?;
            let pos = Pos::at(first, 0, 0);
            return Some(Hit { pos, under: pos });
        }
        for (block, placed) in scene.blocks.iter().enumerate() {
            for (row, laid_row) in placed.layout.rows.iter().enumerate() {
                let row_top = top + placed.y + laid_row.y;
                targets.push(Target {
                    // The room a row lifts for its notes is the row's.
                    top: row_top - laid_row.lift,
                    bottom: row_top + laid_row.height,
                    scene: slot,
                    block,
                    row,
                });
            }
        }
    }
    let after = targets.partition_point(|target| target.bottom <= y);
    let target = match (
        after.checked_sub(1).map(|at| &targets[at]),
        targets.get(after),
    ) {
        (_, Some(target)) if target.top <= y => target,
        (Some(above), Some(below)) => {
            if y < (above.bottom + below.top) / 2.0 {
                above
            } else {
                below
            }
        }
        (Some(above), None) => above,
        (None, Some(below)) => below,
        (None, None) => return None,
    };
    let layout = &laid[&target.scene].blocks[target.block].layout;
    let row = &layout.rows[target.row];
    let ranges: Vec<_> = layout.rows.iter().map(|row| row.range.clone()).collect();
    let (byte, under) = if layout.kind == RowKind::SceneBreak {
        (0, 0)
    } else {
        let points = RowPoints::new(row);
        let at = x - column_left;
        let byte = points.byte_at(at, column);
        // The character the point is over is the one after the place that is
        // nearest, unless the point is before that place.
        let under = if at < points.caret_x(byte, column) && byte > row.range.start {
            row.range.start + grapheme_before(&row.text, byte - row.range.start)
        } else {
            byte
        };
        (byte, under)
    };
    Some(Hit {
        pos: Pos {
            scene: target.scene,
            block: target.block,
            byte,
            upstream: is_upstream(&ranges, target.row, byte),
        },
        under: Pos::at(target.scene, target.block, under),
    })
}

impl ProseView {
    /// Ends a drag: the selection stays as it is and nothing scrolls on its
    /// own any more.
    pub(super) fn end_drag(&mut self) {
        self.caret.dragging = false;
        self.caret.base = None;
        self.auto_scroll.stop();
    }

    /// The pointer left the window: nothing scrolls on its own any more, the
    /// selection stays as it was.
    pub fn stop_auto_scroll(&mut self) {
        self.auto_scroll.stop();
    }

    pub(super) fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        hit_test(&self.page, &self.laid, self.column_left, self.column, x, y)
    }

    /// The left button went down at `x`, `y` in the pane. One press puts the
    /// caret there (with Shift it moves the end of the selection and leaves
    /// the start), two select the word, three the block. The page takes the
    /// keyboard focus.
    pub fn press(
        &mut self,
        count: usize,
        shift: bool,
        x: f32,
        y: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus_handle().clone(), cx);
        self.begin_action(cx);
        self.hide_ring();
        self.touch_caret(cx);
        if count == 1
            && !shift
            && let Some(pin) = self.pin_at(x, y)
            && self.open_pin(pin, true, cx)
        {
            self.caret.dragging = false;
            self.caret.base = None;
            return;
        }
        if let Some(hit) = self.hit(x, y) {
            let current = self.caret.selection;
            let made = self.with_page(cx, |live, _| {
                let anchor = current
                    .and_then(|selection| live.pos_of(&selection.anchor))
                    .unwrap_or(hit.pos);
                let (selection, base, granularity) = match count {
                    1 if shift => (
                        Selection {
                            anchor,
                            head: hit.pos,
                        },
                        None,
                        Granularity::Character,
                    ),
                    1 => (Selection::caret(hit.pos), None, Granularity::Character),
                    2 => {
                        let word = nav::word_at(live, hit.under);
                        (word, Some(word), Granularity::Word)
                    }
                    _ => {
                        let block = nav::block_at(live, hit.under);
                        (block, Some(block), Granularity::Block)
                    }
                };
                Some((
                    Selection {
                        anchor: live.place_of(selection.anchor)?,
                        head: live.place_of(selection.head)?,
                    },
                    base,
                    granularity,
                ))
            });
            if let Some((selection, base, granularity)) = made.flatten() {
                self.caret.selection = Some(selection);
                self.caret.base = base;
                self.caret.granularity = granularity;
                self.caret.dragging = true;
                self.caret.goal_x = None;
                self.caret_moved(cx);
                self.settle_marker(cx);
            }
        }
        cx.notify();
    }

    /// Makes the selection reach what is at `x`, `y`, as the press that
    /// started the drag grows it: by character, by word or by block.
    fn extend_to(&mut self, x: f32, y: f32, cx: &mut Context<Self>) {
        let Some(hit) = self.hit(x, y) else { return };
        let (current, base, granularity) = (
            self.caret.selection,
            self.caret.base,
            self.caret.granularity,
        );
        let Some(current) = current else { return };
        let made = self.with_page(cx, |live, _| {
            let selection = match (granularity, base) {
                (Granularity::Word, Some(base)) => nav::grow(live, base, hit.under, false),
                (Granularity::Block, Some(base)) => nav::grow(live, base, hit.under, true),
                _ => Selection {
                    anchor: live.pos_of(&current.anchor)?,
                    head: hit.pos,
                },
            };
            Some(Selection {
                anchor: live.place_of(selection.anchor)?,
                head: live.place_of(selection.head)?,
            })
        });
        if let Some(selection) = made.flatten() {
            self.caret.selection = Some(selection);
            self.caret.goal_x = None;
            self.caret_moved(cx);
            self.settle_marker(cx);
        }
    }

    /// The pointer moved to `x`, `y` in the pane with the left button down.
    /// The selection follows it; held at the top or bottom edge of the pane
    /// or beyond, the page scrolls on its own until the button comes up.
    pub fn drag_to(&mut self, x: f32, y: f32, cx: &mut Context<Self>) {
        if !self.caret.dragging {
            return;
        }
        let (width, height) = self.pane;
        let bounds = Bounds::new(
            point(Pixels::ZERO, Pixels::ZERO),
            size(px(width), px(height)),
        );
        let delta = AutoScroll::compute_delta(px(y), bounds);
        self.auto_scroll.last_drag_position = Some(point(px(x), px(y)));
        self.auto_scroll.set(
            delta,
            cx,
            |delta: Pixels, view: &mut ProseView, cx: &mut Context<ProseView>| {
                view.auto_scroll_tick(delta, cx);
            },
        );
        self.extend_to(x, y.clamp(0.0, height), cx);
        self.touch_caret(cx);
        cx.notify();
    }

    /// One step of the scroll a drag held at the edge of the pane makes: the
    /// page moves by `delta` and the end of the selection is put where the
    /// pointer now is.
    fn auto_scroll_tick(&mut self, delta: Pixels, cx: &mut Context<Self>) {
        self.page.scroll_by(f64::from(f32::from(delta)));
        if let Some(at) = self.auto_scroll.last_drag_position {
            let y = f32::from(at.y).clamp(0.0, self.pane.1);
            self.extend_to(f32::from(at.x), y, cx);
        }
        self.touch_caret(cx);
        cx.notify();
    }

    /// The left button came up: the drag is over.
    pub fn release(&mut self, cx: &mut Context<Self>) {
        if self.caret.dragging || self.auto_scroll.is_active() {
            self.end_drag();
            cx.notify();
        }
    }
}
