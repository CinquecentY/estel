//! How the caret moves and what a selection is, as rules over plain data.
//!
//! Nothing here knows about layout, windows or fonts. A page is anything that
//! can say what text its blocks hold, how that text is cut into rows and where
//! a byte of a row is drawn; the window's page does it from the laid-out
//! scenes and the tests do it with rows of fixed width.

use std::ops::Range;

use estel_core::{
    grapheme_after, grapheme_before, word_end_after, word_range_at, word_start_before,
};

use super::place::Selection;

/// One place in the text of the page, by index: the scene, the block in the
/// scene, the byte of the block's text, and whether the place belongs to the
/// row that ends at the byte (it matters only where one row ends and the next
/// starts without a break in the text).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Pos {
    pub scene: usize,
    pub block: usize,
    pub byte: usize,
    pub upstream: bool,
}

impl Pos {
    /// A place that belongs to the row that starts at `byte`.
    pub fn at(scene: usize, block: usize, byte: usize) -> Self {
        Self {
            scene,
            block,
            byte,
            upstream: false,
        }
    }

    /// Where the place is in the text of the page, to order places by.
    pub fn order(&self) -> (usize, usize, usize) {
        (self.scene, self.block, self.byte)
    }
}

/// What the rules need to know about the page.
pub trait Page {
    /// How many scenes the page has.
    fn scene_count(&self) -> usize;
    /// How many blocks scene `scene` has. A scene with none has no place.
    fn block_count(&self, scene: usize) -> usize;
    /// The text of a block. A scene break has none.
    fn text(&self, scene: usize, block: usize) -> &str;
    /// The bytes each row of a block shows, in order. A block has at least one
    /// row; an empty block or a scene break has one with no bytes.
    fn rows(&self, scene: usize, block: usize) -> Vec<Range<usize>>;
    /// How far from the left edge of the column `byte` is drawn in row `row`.
    fn caret_x(&self, scene: usize, block: usize, row: usize, byte: usize) -> f32;
    /// The byte of row `row` whose place is nearest to `x` from the left edge
    /// of the column.
    fn byte_at(&self, scene: usize, block: usize, row: usize, x: f32) -> usize;
    /// How far the top of a row is from the top of its scene.
    fn row_top(&self, scene: usize, block: usize, row: usize) -> f32;
    /// How tall a row is.
    fn row_height(&self, scene: usize, block: usize, row: usize) -> f32;
    /// How far the top of a scene is from the top of the next one.
    fn scene_height(&self, scene: usize) -> f32;
    /// Whether the block is a scene break.
    fn is_break(&self, scene: usize, block: usize) -> bool;
    /// The bytes of the block's text that stand for one place each: a
    /// collapsed marker is one place wide. A key that is not a plain arrow
    /// never leaves the caret inside one, and a selection grows across one
    /// as a whole.
    fn atoms(&self, _scene: usize, _block: usize) -> Vec<Range<usize>> {
        Vec::new()
    }
}

/// Where the caret goes, by key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Left,
    Right,
    /// The start of the current word, or of the one before it.
    WordStart,
    /// The end of the current word, or of the one after it.
    WordEnd,
    RowStart,
    RowEnd,
    ParagraphUp,
    ParagraphDown,
    RowUp,
    RowDown,
    PageUp,
    PageDown,
    SceneOrPageStart,
    SceneOrPageEnd,
}

/// What a key did.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Moved {
    pub selection: Selection<Pos>,
    /// The column the caret keeps for the next vertical step.
    pub goal_x: Option<f32>,
    /// How far the caret moved down the page (negative: up), for the keys
    /// that move by a page, so the page can be scrolled by as much.
    pub travelled: f32,
}

/// A row of the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RowRef {
    scene: usize,
    block: usize,
    row: usize,
}

/// The row a place is drawn in: the row that holds the byte, and where two do
/// (a row cut without a break) the one the place belongs to.
pub fn row_of(rows: &[Range<usize>], byte: usize, upstream: bool) -> usize {
    let holds = |row: &Range<usize>| row.start <= byte && byte <= row.end;
    let first = rows.iter().position(holds);
    let last = rows.iter().rposition(holds);
    match (first, last) {
        (Some(first), Some(last)) => {
            if upstream {
                first
            } else {
                last
            }
        }
        // A byte that no row holds (it cannot be a place) is put in the row
        // before it.
        _ => rows
            .iter()
            .rposition(|row| row.start <= byte)
            .unwrap_or_default(),
    }
}

/// Whether a place at `byte` of row `row` is the one that belongs to the row
/// above the break: the row ends there and the next one starts there.
pub fn is_upstream(rows: &[Range<usize>], row: usize, byte: usize) -> bool {
    rows.get(row).is_some_and(|this| this.end == byte)
        && rows.get(row + 1).is_some_and(|next| next.start == byte)
}

fn pos_in_row(rows: &[Range<usize>], scene: usize, block: usize, row: usize, byte: usize) -> Pos {
    Pos {
        scene,
        block,
        byte,
        upstream: is_upstream(rows, row, byte),
    }
}

fn row_ref(page: &dyn Page, pos: Pos) -> RowRef {
    let rows = page.rows(pos.scene, pos.block);
    RowRef {
        scene: pos.scene,
        block: pos.block,
        row: row_of(&rows, pos.byte, pos.upstream),
    }
}

/// How far the place is drawn from the left edge of the column.
pub fn caret_x(page: &dyn Page, pos: Pos) -> f32 {
    let at = row_ref(page, pos);
    page.caret_x(at.scene, at.block, at.row, pos.byte)
}

/// The first place of the page, if any scene has a block.
pub fn page_start(page: &dyn Page) -> Option<Pos> {
    (0..page.scene_count())
        .find(|&scene| page.block_count(scene) > 0)
        .map(|scene| Pos::at(scene, 0, 0))
}

/// The last place of the page, if any scene has a block.
pub fn page_end(page: &dyn Page) -> Option<Pos> {
    (0..page.scene_count())
        .rev()
        .find(|&scene| page.block_count(scene) > 0)
        .map(|scene| scene_end(page, scene))
}

fn scene_start(scene: usize) -> Pos {
    Pos::at(scene, 0, 0)
}

fn scene_end(page: &dyn Page, scene: usize) -> Pos {
    let block = page.block_count(scene).saturating_sub(1);
    block_end(page, scene, block)
}

/// The end of a block's text. It is always on the block's last row, so the
/// side of a soft wrap it is on is the downstream one and no layout is
/// needed to say so.
fn block_end(page: &dyn Page, scene: usize, block: usize) -> Pos {
    Pos::at(scene, block, page.text(scene, block).len())
}

fn next_block(page: &dyn Page, scene: usize, block: usize) -> Option<(usize, usize)> {
    if block + 1 < page.block_count(scene) {
        return Some((scene, block + 1));
    }
    (scene + 1..page.scene_count())
        .find(|&next| page.block_count(next) > 0)
        .map(|next| (next, 0))
}

fn prev_block(page: &dyn Page, scene: usize, block: usize) -> Option<(usize, usize)> {
    if block > 0 {
        return Some((scene, block - 1));
    }
    (0..scene)
        .rev()
        .find(|&prev| page.block_count(prev) > 0)
        .map(|prev| (prev, page.block_count(prev) - 1))
}

fn row_below(page: &dyn Page, at: RowRef) -> Option<RowRef> {
    if at.row + 1 < page.rows(at.scene, at.block).len() {
        return Some(RowRef {
            row: at.row + 1,
            ..at
        });
    }
    next_block(page, at.scene, at.block).map(|(scene, block)| RowRef {
        scene,
        block,
        row: 0,
    })
}

fn row_above(page: &dyn Page, at: RowRef) -> Option<RowRef> {
    if at.row > 0 {
        return Some(RowRef {
            row: at.row - 1,
            ..at
        });
    }
    prev_block(page, at.scene, at.block).map(|(scene, block)| RowRef {
        scene,
        block,
        row: page.rows(scene, block).len() - 1,
    })
}

/// How far down the page the top of `to` is from the top of `from`, which is
/// the row above it or the same one.
fn distance_down(page: &dyn Page, from: RowRef, to: RowRef) -> f32 {
    let top = |at: RowRef| page.row_top(at.scene, at.block, at.row);
    if from.scene == to.scene {
        return top(to) - top(from);
    }
    let between: f32 = (from.scene + 1..to.scene)
        .map(|scene| page.scene_height(scene))
        .sum();
    page.scene_height(from.scene) - top(from) + between + top(to)
}

fn land(page: &dyn Page, at: RowRef, x: f32) -> Pos {
    let rows = page.rows(at.scene, at.block);
    let byte = page.byte_at(at.scene, at.block, at.row, x);
    pos_in_row(&rows, at.scene, at.block, at.row, byte)
}

/// The place one grapheme to the left, crossing into the block before.
fn left(page: &dyn Page, pos: Pos) -> Option<Pos> {
    if pos.byte > 0 {
        let byte = grapheme_before(page.text(pos.scene, pos.block), pos.byte);
        return Some(Pos::at(pos.scene, pos.block, byte));
    }
    prev_block(page, pos.scene, pos.block)
        .map(|(scene, block)| Pos::at(scene, block, page.text(scene, block).len()))
}

/// The place one grapheme to the right, crossing into the block after.
fn right(page: &dyn Page, pos: Pos) -> Option<Pos> {
    let text = page.text(pos.scene, pos.block);
    if pos.byte < text.len() {
        return Some(Pos::at(
            pos.scene,
            pos.block,
            grapheme_after(text, pos.byte),
        ));
    }
    next_block(page, pos.scene, pos.block).map(|(scene, block)| Pos::at(scene, block, 0))
}

fn word_end(page: &dyn Page, pos: Pos) -> Option<Pos> {
    let text = page.text(pos.scene, pos.block);
    if pos.byte < text.len() {
        return Some(Pos::at(
            pos.scene,
            pos.block,
            word_end_after(text, pos.byte),
        ));
    }
    let (scene, block) = next_block(page, pos.scene, pos.block)?;
    let text = page.text(scene, block);
    Some(Pos::at(scene, block, word_end_after(text, 0)))
}

fn word_start(page: &dyn Page, pos: Pos) -> Option<Pos> {
    if pos.byte > 0 {
        let text = page.text(pos.scene, pos.block);
        return Some(Pos::at(
            pos.scene,
            pos.block,
            word_start_before(text, pos.byte),
        ));
    }
    let (scene, block) = prev_block(page, pos.scene, pos.block)?;
    let text = page.text(scene, block);
    Some(Pos::at(scene, block, word_start_before(text, text.len())))
}

fn row_start(page: &dyn Page, pos: Pos) -> Pos {
    let at = row_ref(page, pos);
    let rows = page.rows(at.scene, at.block);
    Pos::at(at.scene, at.block, rows[at.row].start)
}

fn row_end(page: &dyn Page, pos: Pos) -> Pos {
    let at = row_ref(page, pos);
    let rows = page.rows(at.scene, at.block);
    pos_in_row(&rows, at.scene, at.block, at.row, rows[at.row].end)
}

fn paragraph_up(page: &dyn Page, pos: Pos) -> Option<Pos> {
    if pos.byte > 0 {
        return Some(Pos::at(pos.scene, pos.block, 0));
    }
    prev_block(page, pos.scene, pos.block).map(|(scene, block)| Pos::at(scene, block, 0))
}

fn paragraph_down(page: &dyn Page, pos: Pos) -> Option<Pos> {
    match next_block(page, pos.scene, pos.block) {
        Some((scene, block)) => Some(Pos::at(scene, block, 0)),
        None => page_end(page),
    }
}

fn scene_or_page_start(page: &dyn Page, pos: Pos) -> Option<Pos> {
    if pos.block == 0 && pos.byte == 0 {
        page_start(page)
    } else {
        Some(scene_start(pos.scene))
    }
}

fn scene_or_page_end(page: &dyn Page, pos: Pos) -> Option<Pos> {
    let end = scene_end(page, pos.scene);
    if pos.order() == end.order() {
        page_end(page)
    } else {
        Some(end)
    }
}

/// `pos` moved out of the collapsed marker it is inside, to the edge the key
/// was going towards. A plain arrow key is the one that goes inside, to open
/// the marker; every key that extends a selection goes across.
fn outside_atoms(page: &dyn Page, pos: Pos, step: Step, extend: bool) -> Pos {
    if matches!(step, Step::Left | Step::Right) && !extend {
        return pos;
    }
    let atoms = page.atoms(pos.scene, pos.block);
    let Some(atom) = atoms
        .iter()
        .find(|atom| atom.start < pos.byte && pos.byte < atom.end)
    else {
        return pos;
    };
    let backwards = matches!(
        step,
        Step::Left
            | Step::WordStart
            | Step::RowStart
            | Step::ParagraphUp
            | Step::RowUp
            | Step::PageUp
            | Step::SceneOrPageStart
    );
    Pos::at(
        pos.scene,
        pos.block,
        if backwards { atom.start } else { atom.end },
    )
}

/// Moves the head of `selection` by `step`. With `extend` the anchor stays;
/// without it the selection becomes a caret at the new head, except that
/// `Left` and `Right` on a selection collapse it to its start or end instead
/// of moving. `goal_x` is the column the caret kept from the last vertical
/// step and `page_height` how far a page key goes. `None` when nothing
/// changes: the key would go past either end of the page, or lands where the
/// caret already is.
pub fn apply(
    page: &dyn Page,
    selection: Selection<Pos>,
    goal_x: Option<f32>,
    step: Step,
    extend: bool,
    page_height: f32,
) -> Option<Moved> {
    let head = selection.head;
    if !extend && !selection.is_empty() && matches!(step, Step::Left | Step::Right) {
        let at = if step == Step::Left {
            selection.start_by(Pos::order)
        } else {
            selection.end_by(Pos::order)
        };
        return Some(Moved {
            selection: Selection::caret(at),
            goal_x: None,
            travelled: 0.0,
        });
    }
    let mut travelled = 0.0;
    let mut goal = None;
    let target = match step {
        Step::Left => left(page, head),
        Step::Right => right(page, head),
        Step::WordStart => word_start(page, head),
        Step::WordEnd => word_end(page, head),
        Step::RowStart => Some(row_start(page, head)),
        Step::RowEnd => Some(row_end(page, head)),
        Step::ParagraphUp => paragraph_up(page, head),
        Step::ParagraphDown => paragraph_down(page, head),
        Step::SceneOrPageStart => scene_or_page_start(page, head),
        Step::SceneOrPageEnd => scene_or_page_end(page, head),
        Step::RowUp | Step::RowDown => {
            let here = row_ref(page, head);
            let x = goal_x.unwrap_or_else(|| caret_x(page, head));
            goal = Some(x);
            let next = if step == Step::RowUp {
                row_above(page, here)
            } else {
                row_below(page, here)
            };
            next.map(|at| land(page, at, x))
        }
        Step::PageUp | Step::PageDown => {
            let down = step == Step::PageDown;
            let mut here = row_ref(page, head);
            let x = goal_x.unwrap_or_else(|| caret_x(page, head));
            goal = Some(x);
            let mut moved = 0.0_f32;
            while moved < page_height {
                let next = if down {
                    row_below(page, here)
                } else {
                    row_above(page, here)
                };
                let Some(next) = next else { break };
                moved += if down {
                    distance_down(page, here, next)
                } else {
                    distance_down(page, next, here)
                };
                here = next;
            }
            travelled = if down { moved } else { -moved };
            (here != row_ref(page, head)).then(|| land(page, here, x))
        }
    };
    let target = target.map(|target| outside_atoms(page, target, step, extend));
    // A key that cannot move the head (it is at the edge of the page) still
    // gives up a selection when it is not extended: the caret stays where the
    // head is.
    let target = match target {
        Some(target) => target,
        None if !extend && !selection.is_empty() => head,
        None => return None,
    };
    let moved = Selection {
        anchor: if extend { selection.anchor } else { target },
        head: target,
    };
    // The goal is kept by vertical steps and forgotten by the others.
    if moved == selection && goal == goal_x {
        return None;
    }
    Some(Moved {
        selection: moved,
        goal_x: goal,
        travelled,
    })
}

/// What `Ctrl+A` selects: the scene that holds the head, or the whole page
/// when that is what is selected already. Nothing changes when the whole page
/// is selected. The anchor is at the start.
pub fn select_all(page: &dyn Page, selection: Selection<Pos>) -> Option<Selection<Pos>> {
    let (first, last) = (page_start(page)?, page_end(page)?);
    let whole = Selection {
        anchor: first,
        head: last,
    };
    let scene = selection.head.scene;
    let of_scene = Selection {
        anchor: scene_start(scene),
        head: scene_end(page, scene),
    };
    let same = |a: Selection<Pos>, b: Selection<Pos>| {
        a.start_by(Pos::order).order() == b.start_by(Pos::order).order()
            && a.end_by(Pos::order).order() == b.end_by(Pos::order).order()
    };
    if same(selection, whole) {
        None
    } else if same(selection, of_scene) {
        Some(whole)
    } else {
        Some(of_scene)
    }
}

/// The word, or the run of punctuation and spaces, that the character at `pos`
/// is in, as a selection from its start to its end.
pub fn word_at(page: &dyn Page, pos: Pos) -> Selection<Pos> {
    let range = word_range_at(page.text(pos.scene, pos.block), pos.byte);
    Selection {
        anchor: Pos::at(pos.scene, pos.block, range.start),
        head: Pos::at(pos.scene, pos.block, range.end),
    }
}

/// The whole block that holds `pos`, as a selection from its start to its end.
pub fn block_at(page: &dyn Page, pos: Pos) -> Selection<Pos> {
    Selection {
        anchor: Pos::at(pos.scene, pos.block, 0),
        head: block_end(page, pos.scene, pos.block),
    }
}

/// The selection a drag has after the pointer reached the character at
/// `under`, when it started with a double or triple press that selected
/// `base`: the selection covers `base` and whole words (or blocks) up to the
/// pointer.
pub fn grow(page: &dyn Page, base: Selection<Pos>, under: Pos, by_block: bool) -> Selection<Pos> {
    let (start, end) = (base.start_by(Pos::order), base.end_by(Pos::order));
    let unit = if by_block {
        block_at(page, under)
    } else {
        word_at(page, under)
    };
    if under.order() < start.order() {
        Selection {
            anchor: end,
            head: unit.start_by(Pos::order),
        }
    } else if under.order() >= end.order() {
        Selection {
            anchor: start,
            head: unit.end_by(Pos::order),
        }
    } else {
        Selection {
            anchor: start,
            head: end,
        }
    }
}
