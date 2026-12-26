//! Marker pins: the room a collapsed marker takes in a line, and the shape it
//! is drawn as.
//!
//! A marker's bytes are shaped as spaces of the same lengths, so every offset
//! in the line stays the writer's. The shaped line is then patched: the
//! marker's glyphs are put at one place and every glyph to the right of it
//! moves so that the marker is exactly [`FOOTPRINT`] wide. The patch works on
//! where glyphs are, not on the order of the list they are in, so it holds
//! for text in either direction and for a line that mixes them.

use std::borrow::Cow;
use std::ops::Range;
use std::sync::Arc;

use gpui_kit::{LineLayout, ShapedGlyphs, ShapedLine, ShapedRun, px};

/// How wide a collapsed pin is in the line: the 2 px bar and 4 px of room on
/// each side of it.
pub const FOOTPRINT: f32 = 10.0;

/// Two glyph places closer than this are one place.
const SAME_PLACE: f32 = 0.01;

/// `source` with the bytes of each range replaced by spaces of the same length
/// in bytes, so that a marker takes the room of spaces when it is shaped.
pub fn blanked<'a>(source: &'a str, markers: &[Range<usize>]) -> Cow<'a, str> {
    if markers.is_empty() {
        return Cow::Borrowed(source);
    }
    let mut out = String::with_capacity(source.len());
    for (at, ch) in source.char_indices() {
        if markers.iter().any(|marker| marker.contains(&at)) {
            out.extend(std::iter::repeat_n(' ', ch.len_utf8()));
        } else {
            out.push(ch);
        }
    }
    Cow::Owned(out)
}

/// One marker's place in the line as it was shaped.
struct Gap {
    /// Where the marker's glyphs start and where the next glyph does.
    from: f32,
    to: f32,
}

impl Gap {
    fn delta(&self) -> f32 {
        FOOTPRINT - (self.to - self.from)
    }
}

/// `line` with each of `markers` (byte ranges of the line, apart, in order)
/// made [`FOOTPRINT`] wide. The marker's glyphs all sit at the left edge of its
/// room, the glyphs after it move by the difference and the line's width
/// follows. A marker the line has no glyph for is left out.
pub fn make_room(line: &ShapedLine, markers: &[Range<usize>]) -> ShapedLine {
    if markers.is_empty() {
        return line.clone();
    }
    let places: Vec<f32> = line
        .runs
        .iter()
        .flat_map(|run| run.glyphs.iter())
        .map(|glyph| f32::from(glyph.position.x))
        .collect();
    let width = f32::from(line.width());
    let in_marker = |index: usize| markers.iter().position(|m| m.contains(&index));
    let mut gaps: Vec<Option<Gap>> = markers.iter().map(|_| None).collect();
    for (marker, gap) in markers.iter().zip(gaps.iter_mut()) {
        let ours: Vec<f32> = line
            .runs
            .iter()
            .flat_map(|run| run.glyphs.iter())
            .filter(|glyph| marker.contains(&glyph.index))
            .map(|glyph| f32::from(glyph.position.x))
            .collect();
        let (Some(&from), Some(&last)) = (
            ours.iter().min_by(|a, b| a.total_cmp(b)),
            ours.iter().max_by(|a, b| a.total_cmp(b)),
        ) else {
            continue;
        };
        // The room ends at the next place to the right of the marker's glyphs.
        let to = places
            .iter()
            .copied()
            .filter(|&x| x > last + SAME_PLACE)
            .fold(width.max(last), f32::min);
        *gap = Some(Gap { from, to });
    }
    let gaps: Vec<(usize, Gap)> = gaps
        .into_iter()
        .enumerate()
        .filter_map(|(at, gap)| gap.map(|gap| (at, gap)))
        .collect();
    // How far a glyph at `x` moves: by the difference of every marker whose
    // room lies wholly to its left.
    let shift_at = |x: f32| -> f32 {
        gaps.iter()
            .filter(|(_, gap)| gap.to <= x + SAME_PLACE)
            .map(|(_, gap)| gap.delta())
            .sum()
    };
    let runs: Vec<ShapedRun> = line
        .runs
        .iter()
        .map(|run| {
            let mut glyphs = run.glyphs.clone().into_vec();
            for glyph in &mut glyphs {
                let x = f32::from(glyph.position.x);
                let new = match in_marker(glyph.index).and_then(|at| {
                    gaps.iter()
                        .find(|(marker, _)| *marker == at)
                        .map(|(_, g)| g)
                }) {
                    Some(gap) => gap.from + shift_at(gap.from),
                    None => x + shift_at(x),
                };
                glyph.position.x = px(new);
            }
            ShapedRun {
                font_id: run.font_id,
                glyphs: ShapedGlyphs::from_vec(glyphs),
            }
        })
        .collect();
    let total: f32 = gaps.iter().map(|(_, gap)| gap.delta()).sum();
    let mut patched = line.clone();
    *patched = Arc::new(LineLayout {
        font_size: line.font_size,
        width: px(width + total),
        ascent: line.ascent,
        descent: line.descent,
        runs,
        len: line.len(),
    });
    patched
}

// The shape of a pin ---------------------------------------------------------

use estel_core::BlockId;
use estel_workspace::DocId;

use super::typography::{NIB_LEFT, NIB_RIGHT};
use crate::theme::Token;

/// The side the note of a marker opens to, which is the side the pen nib
/// swells to. The page always asks for the right side for now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Right,
    Left,
}

/// The marker the writer is editing: shown unfolded as source until the caret
/// leaves it. A fact of the page; it is never saved and never a step of the
/// history.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EditingMarker {
    pub doc: DocId,
    pub block: BlockId,
    /// The byte of the block's text the marker's `[` is at.
    pub start: usize,
}

/// The colour token of a registered marker, by its place in the registry.
pub fn token_of(kind: usize) -> Token {
    if kind == 0 {
        Token::MarkerTodo
    } else {
        Token::MarkerRetcon
    }
}

/// How wide the bar is and how much room is on each side of it.
pub const BAR_WIDTH: f32 = 2.0;
pub const BAR_LEFT: f32 = 4.0;
/// How tall the bar is, without the point of the nib.
pub const BAR_HEIGHT: f32 = 14.0;
/// The head of the pin: a round dot centred on the top of the bar.
pub const HEAD_DIAMETER: f32 = 6.0;
/// How far a click may be from the bar and still be on the pin.
pub const HIT_BEYOND: f32 = 5.0;
/// How tall the area that takes a click is, up from the bottom of the bar.
const HIT_HEIGHT: f32 = 20.0;
/// A fifth of the text size, and one pixel less, is how far above the bottom of
/// the row the bar's foot stands once the room of the line is taken off.
const FOOT_EM: f32 = 0.2;
const FOOT_TRIM: f32 = 1.0;
/// How much of a marker's colour tints its source while it is edited.
pub const TINT_ALPHA: f32 = 0.14;
/// How far the tint reaches past the source's text on each side, above and
/// below it, and how round its corners are.
pub const TINT_PAD_X: f32 = 3.0;
pub const TINT_PAD_Y: f32 = 1.0;
pub const TINT_RADIUS: f32 = 3.0;
/// The most a colour channel can be.
const FULL: f32 = 1.0;
/// How much brighter a pin is when the pointer is over it.
pub const HOVER_BRIGHTNESS: f32 = 1.25;

/// A pin as it is drawn, in logical pixels of the pane. Every value that has
/// to lie on a device pixel does.
#[derive(Debug, Clone, PartialEq)]
pub struct PinShape {
    /// The bar, as the device pixels it covers: left and right, top and bottom.
    pub bar: [f32; 4],
    /// The bar in logical pixels: left, top, right, bottom.
    pub bar_logical: [f32; 4],
    /// The centre of the round head and its radius.
    pub head: (f32, f32, f32),
    /// The outline of the bar with the nib, left to right in drawing order.
    pub outline: Vec<(f32, f32)>,
}

/// How many device pixels thick the bar is at `scale`: its width, rounded down
/// and never less than one.
pub fn bar_device_pixels(scale: f32) -> f32 {
    (BAR_WIDTH * scale).floor().max(FULL)
}

/// Where the head of the pin whose room starts at `left` is drawn, from its
/// left edge to its right edge, at display scale `scale`. The head stands on
/// the bar as it lies on the device pixels, so it is not where the room's
/// numbers put it: up to two thirds of a pixel off.
pub fn head_span(left: f32, scale: f32) -> (f32, f32) {
    let left_device = ((left + BAR_LEFT) * scale).round();
    let centre = (left_device + bar_device_pixels(scale) / 2.0) / scale;
    (centre - HEAD_DIAMETER / 2.0, centre + HEAD_DIAMETER / 2.0)
}

/// Where the pin is drawn. `left` is where its room starts in the pane, `top`
/// and `height` the row's line box and `size` the text size of the row; the
/// bar's bottom stands where the design has it: half the room of the line above
/// and below the text, a fifth of the text size up, less one pixel, from the
/// bottom of the row.
pub fn pin_shape(left: f32, top: f32, height: f32, size: f32, scale: f32, side: Side) -> PinShape {
    let rise = (height - size) / 2.0 + FOOT_EM * size - FOOT_TRIM;
    let bar_top = top + height - rise - BAR_HEIGHT;
    let left_device = ((left + BAR_LEFT) * scale).round();
    let top_device = (bar_top * scale).round();
    let width_device = bar_device_pixels(scale);
    let bottom_device = top_device + (BAR_HEIGHT * scale).round();
    let outline = match side {
        Side::Right => NIB_RIGHT,
        Side::Left => NIB_LEFT,
    }
    .iter()
    .map(|&(along, down)| {
        let x = left_device + along / BAR_WIDTH * width_device;
        let y = top_device + down * scale;
        (x / scale, y / scale)
    })
    .collect();
    PinShape {
        bar: [
            left_device,
            left_device + width_device,
            top_device,
            bottom_device,
        ],
        bar_logical: [
            left_device / scale,
            top_device / scale,
            (left_device + width_device) / scale,
            bottom_device / scale,
        ],
        head: (
            (left_device + width_device / 2.0) / scale,
            top_device / scale,
            HEAD_DIAMETER / 2.0,
        ),
        outline,
    }
}

/// How far lower the head of an open pin is than the top of its bar.
pub const HEAD_STEP: f32 = 1.0;
/// How thick the hairline over a note is.
pub const HAIRLINE: f32 = 1.5;

/// An open pin as it is drawn: the bar and head as a collapsed pin has them,
/// and the hairline the note hangs from.
#[derive(Debug, Clone, PartialEq)]
pub struct OpenShape {
    pub shape: PinShape,
    /// The hairline's top and thickness in logical pixels. Its centre is the
    /// head's centre.
    pub hairline_top: f32,
    pub hairline_height: f32,
}

/// Where an open pin is drawn. The foot and the nib stay where a collapsed pin
/// has them; the top of the bar is `bar_height` above the foot, and `corner`
/// is how tall the bar is when it rests at the corner of its lifted row. The
/// part of the height above the corner is a whole number of device pixels of
/// its own, so an overshoot is the same size at every display scale. The head
/// and the hairline share one centre, which is the top of the bar, a pixel
/// lower once the head has stepped.
#[allow(clippy::too_many_arguments)]
pub fn open_pin_shape(
    left: f32,
    top: f32,
    height: f32,
    size: f32,
    scale: f32,
    side: Side,
    corner: f32,
    bar_height: f32,
    head_at_corner: bool,
) -> OpenShape {
    let base = pin_shape(left, top, height, size, scale, side);
    let [left_device, right_device, _, foot] = base.bar;
    let corner_device = (corner * scale).round();
    let top_device = if bar_height > corner {
        foot - corner_device - ((bar_height - corner) * scale).round()
    } else {
        foot - (bar_height * scale).round()
    };
    let outline = base
        .outline
        .iter()
        .enumerate()
        .map(|(at, &(x, y))| {
            if at < 2 {
                (x, top_device / scale)
            } else {
                (x, y)
            }
        })
        .collect();
    let thick = (HAIRLINE * scale).floor().max(FULL);
    let step = if head_at_corner {
        (HEAD_STEP * scale).round()
    } else {
        0.0
    };
    let hairline_device = (top_device + step - thick / 2.0).round();
    let head_y = if head_at_corner {
        hairline_device + thick / 2.0
    } else {
        top_device
    };
    OpenShape {
        shape: PinShape {
            bar: [left_device, right_device, top_device, foot],
            bar_logical: [
                left_device / scale,
                top_device / scale,
                right_device / scale,
                foot / scale,
            ],
            head: (base.head.0, head_y / scale, HEAD_DIAMETER / 2.0),
            outline,
        },
        hairline_top: hairline_device / scale,
        hairline_height: thick / scale,
    }
}

/// How tall the bar of an open pin is at the corner of a row lifted by `lift`:
/// from the foot of the bar up to a pixel under the top of the lifted room.
pub fn corner_height(height: f32, size: f32, lift: f32) -> f32 {
    height - foot_rise(height, size) + lift - CORNER_BELOW_TOP
}

/// How far above the bottom of the row's line box the foot of a bar stands.
pub fn foot_rise(height: f32, size: f32) -> f32 {
    (height - size) / 2.0 + FOOT_EM * size - FOOT_TRIM
}

/// How far under the top of its lifted room the top of an open bar stands.
const CORNER_BELOW_TOP: f32 = 1.0;

/// How wide the area that takes a click on an open pin is: the drawn bar and
/// head, a little wider than the head.
pub const OPEN_HIT_WIDTH: f32 = 12.0;

/// The area that takes a click on an open pin, as `(left, top, right, bottom)`
/// in the pane: from the foot of the bar up to the top of the head as the pin
/// rests open.
pub fn open_hit_area(
    left: f32,
    top: f32,
    height: f32,
    size: f32,
    corner: f32,
    pane: Pane,
) -> (f32, f32, f32, f32) {
    let (ox, oy) = pane.origin;
    let open = open_pin_shape(
        ox + left,
        oy + top,
        height,
        size,
        pane.scale,
        Side::Right,
        corner,
        corner,
        true,
    );
    let centre = open.shape.head.0 - ox;
    let up = open.shape.head.1 - open.shape.head.2 - oy;
    let foot = open.shape.bar_logical[3] - oy;
    (
        centre - OPEN_HIT_WIDTH / 2.0,
        up,
        centre + OPEN_HIT_WIDTH / 2.0,
        foot,
    )
}

/// Where the pane stands in the window and how many device pixels a logical
/// pixel is: what the painter snaps a pin to, so what a click is measured
/// against.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pane {
    pub origin: (f32, f32),
    pub scale: f32,
}

impl Default for Pane {
    fn default() -> Self {
        Self {
            origin: (0.0, 0.0),
            scale: FULL,
        }
    }
}

/// A hair that float error may take from a place on the edge of an area: far
/// less than one device pixel, which is what the first place beyond is away.
const HIT_SLACK: f32 = 0.002;

/// The area that takes a click on the pin whose room starts at `left` and
/// whose row's line box starts at `top`, as `(left, top, right, bottom)` in
/// the pane. It follows the pin as drawn, snapped to device pixels like the
/// bar: 6 px to each side of the drawn bar's centre, and 20 px up from the
/// drawn foot of the bar.
pub fn hit_area(left: f32, top: f32, height: f32, size: f32, pane: Pane) -> (f32, f32, f32, f32) {
    let (ox, oy) = pane.origin;
    let shape = pin_shape(ox + left, oy + top, height, size, pane.scale, Side::Right);
    let centre = shape.head.0 - ox;
    let foot = shape.bar_logical[3] - oy;
    let beyond = BAR_WIDTH / 2.0 + HIT_BEYOND;
    (centre - beyond, foot - HIT_HEIGHT, centre + beyond, foot)
}

/// Whether `x`, `y` is in `area`: its edges are in it, float error aside.
pub fn area_holds(area: (f32, f32, f32, f32), x: f32, y: f32) -> bool {
    let (left, up, right, down) = area;
    x >= left - HIT_SLACK && x <= right + HIT_SLACK && y >= up - HIT_SLACK && y <= down + HIT_SLACK
}

/// The pin the pointer is over: the scene's place on the page, the block's
/// index in it, and where the marker starts in the block's text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hovered {
    pub scene: usize,
    pub block: usize,
    pub start: usize,
}
