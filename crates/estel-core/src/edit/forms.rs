//! The commands of the formatting bar that change what blocks are: a
//! paragraph style, a list, a scene break. Each is one edit of one scene,
//! so one undo step, and gives what the Markdown typed at that place gives.

use super::{Draft, Edit, Point, Selection, floor, is_raw, marks, structure, text};
use crate::scene::{Block, BlockKind, MarkFlags};

/// A paragraph style of the bar's style control.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    Body,
    Heading(u8),
    Quote,
}

impl Style {
    /// The style a block of `kind` shows: a list item and a scene break show
    /// as body text.
    pub fn of(kind: BlockKind) -> Self {
        match kind {
            BlockKind::Heading(level) => Self::Heading(level.clamp(1, 3)),
            BlockKind::Blockquote => Self::Quote,
            _ => Self::Body,
        }
    }

    fn kind(self) -> BlockKind {
        match self {
            Self::Body => BlockKind::Paragraph,
            Self::Heading(level) => BlockKind::Heading(level.clamp(1, 3)),
            Self::Quote => BlockKind::Blockquote,
        }
    }
}

/// Whether a block can take a style or a list: not a scene break, not raw
/// Markdown.
fn takes_form(block: &Block) -> bool {
    !is_raw(block) && block.kind() != BlockKind::SceneDivider
}

/// Gives every block the selection touches `style`.
pub fn set_style(blocks: &[Block], selection: Selection, style: Style) -> Option<Edit> {
    reform(blocks, selection, |_| Some(style.kind()))
}

/// The bullet or numbered list button: when every block the selection
/// touches already is an item of that kind they become paragraphs again;
/// otherwise each becomes an item of that kind, keeping its depth.
pub fn toggle_list(blocks: &[Block], selection: Selection, ordered: bool) -> Option<Edit> {
    let (start, end) = (selection.start(), selection.end());
    let last = end.index.min(blocks.len().checked_sub(1)?);
    let touched = &blocks[start.index.min(last)..=last];
    let formed: Vec<&Block> = touched.iter().filter(|b| takes_form(b)).collect();
    let all_of_kind = !formed.is_empty()
        && formed.iter().all(
            |block| matches!(block.kind(), BlockKind::ListItem { ordered: o, .. } if o == ordered),
        );
    reform(blocks, selection, |kind| {
        Some(if all_of_kind {
            BlockKind::Paragraph
        } else {
            let depth = match kind {
                BlockKind::ListItem { depth, .. } => depth,
                _ => 0,
            };
            BlockKind::ListItem {
                ordered,
                index: 1,
                depth,
            }
        })
    })
}

/// Gives each block the selection touches the kind `to` returns for its
/// kind.
fn reform(
    blocks: &[Block],
    selection: Selection,
    to: impl Fn(BlockKind) -> Option<BlockKind>,
) -> Option<Edit> {
    if blocks.is_empty() {
        return None;
    }
    let (start, end) = (selection.start(), selection.end());
    let last = end.index.min(blocks.len() - 1);
    let mut draft = Draft::window(blocks, start.index, last, true);
    for index in start.index.min(last)..=last {
        let w = draft.at(index);
        let block = &mut draft.new[w];
        if !takes_form(block) {
            continue;
        }
        if let Some(kind) = to(block.kind()) {
            block.set_kind(kind);
        }
    }
    let at = |point: Point| (draft.at(point.index), point.byte);
    let (anchor, head) = (at(selection.anchor), at(selection.head));
    draft.finish(anchor, head)
}

/// The Scene Break button: what typing `* * *` on a line of its own at the
/// caret gives. A selection is deleted first. In the middle of a block the
/// block is split with the break between and the caret at the start of the
/// second half; at a block's start the break goes before it; at its end, or
/// in an empty paragraph, the break takes a line of its own and the caret
/// goes to the text block after it, or a new empty paragraph.
pub fn insert_scene_break(blocks: &[Block], selection: Selection) -> Option<Edit> {
    let mut now: Vec<Block> = blocks.to_vec();
    let mut caret = selection.head;
    if !selection.is_caret() {
        let edit = text::splice(&now, selection, "", None)?;
        caret = point_of(&edit, &now, true)?;
        edit.change.apply(&mut now).ok()?;
    }
    // Where the break goes, and whether a new line is made for it there.
    let (target, insert) = match now.get(caret.index) {
        None => (now.len(), true),
        Some(block) if block.kind() == BlockKind::Paragraph && block.text().is_empty() => {
            (caret.index, false)
        }
        Some(block) if !takes_form(block) => (caret.index + 1, true),
        Some(block) => {
            let byte = floor(block.text(), caret.byte);
            if byte == 0 {
                (caret.index, true)
            } else if byte >= block.text().len() {
                (caret.index + 1, true)
            } else {
                let point = Point {
                    index: caret.index,
                    byte,
                };
                let edit = structure::enter(&now, Selection::caret(point))?;
                edit.change.apply(&mut now).ok()?;
                (caret.index + 1, true)
            }
        }
    };
    if insert {
        let id = fresh(&now);
        now.insert(target, Block::new(id, BlockKind::Paragraph, ""));
    }
    let mut draft = Draft::window(&now, target, target, true);
    let w = draft.at(target);
    draft.new[w].set_text(String::new(), Vec::new());
    draft.new[w].set_kind(BlockKind::SceneDivider);
    let next_is_text = draft
        .new
        .get(w + 1)
        .is_some_and(|block| takes_form(block) && !is_raw(block));
    if !next_is_text {
        let id = fresh(&now);
        draft.new.insert(
            w + 1,
            Block::created(id, BlockKind::Paragraph, String::new(), Vec::new()),
        );
    }
    let last = draft.finish((w + 1, 0), (w + 1, 0))?;
    let mut done = now.clone();
    last.change.apply(&mut done).ok()?;
    Some(Edit {
        change: super::Change::between(blocks, &done),
        anchor: last.anchor,
        head: last.head,
    })
}

/// An id no block of `blocks` has.
fn fresh(blocks: &[Block]) -> crate::scene::BlockId {
    let largest = blocks
        .iter()
        .filter(|block| block.id != crate::scene::BlockId::VIRTUAL)
        .map(|block| block.id.0)
        .max();
    crate::scene::BlockId(largest.map_or(0, |largest| largest + 1))
}

/// Where the caret of `edit` stands in the blocks after it, as a point.
fn point_of(edit: &Edit, before: &[Block], head: bool) -> Option<Point> {
    let mut after = before.to_vec();
    edit.change.apply(&mut after).ok()?;
    let cursor = if head { edit.head } else { edit.anchor };
    let index = after.iter().position(|block| block.id == cursor.block)?;
    Some(Point {
        index,
        byte: cursor.byte,
    })
}

/// Whether the bar shows `flag` pressed for a selection: every character of
/// it that can be marked has the flag. False for a caret or for a selection
/// with nothing that can be marked.
pub fn selection_has(blocks: &[Block], selection: Selection, flag: MarkFlags) -> bool {
    if selection.is_caret() {
        return false;
    }
    let (start, end) = (selection.start(), selection.end());
    let mut any = false;
    for index in start.index..=end.index.min(blocks.len().saturating_sub(1)) {
        let Some(block) = blocks.get(index) else {
            break;
        };
        if !takes_form(block) {
            continue;
        }
        let from = if index == start.index {
            floor(block.text(), start.byte)
        } else {
            0
        };
        let to = if index == end.index {
            floor(block.text(), end.byte)
        } else {
            block.text().len()
        };
        for piece in structure::outside_markers(block, from..to) {
            if piece.is_empty() {
                continue;
            }
            any = true;
            let every = marks::flags_in(block.text().len(), block.marks(), piece)
                .iter()
                .all(|(_, flags)| flags.contains(flag));
            if !every {
                return false;
            }
        }
    }
    any
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SceneDoc;
    use crate::edit::Change;

    fn blocks(markdown: &str) -> Vec<Block> {
        SceneDoc::parse(markdown).unwrap().blocks
    }

    fn caret(index: usize, byte: usize) -> Selection {
        Selection::caret(Point { index, byte })
    }

    fn range(a: (usize, usize), h: (usize, usize)) -> Selection {
        Selection {
            anchor: Point {
                index: a.0,
                byte: a.1,
            },
            head: Point {
                index: h.0,
                byte: h.1,
            },
        }
    }

    /// The scene after `edit`, as (kind, text) pairs, and the caret's
    /// place as (index, byte).
    fn after(before: &[Block], edit: &Edit) -> (Vec<(BlockKind, String)>, (usize, usize)) {
        let mut now = before.to_vec();
        edit.change.apply(&mut now).unwrap();
        let at = now.iter().position(|b| b.id == edit.head.block).unwrap();
        (
            now.iter()
                .map(|b| (b.kind(), b.text().to_owned()))
                .collect(),
            (at, edit.head.byte),
        )
    }

    fn undoes(before: &[Block], edit: &Edit) {
        let mut now = before.to_vec();
        edit.change.apply(&mut now).unwrap();
        edit.change.unapply(&mut now).unwrap();
        assert_eq!(now, before);
    }

    const P: BlockKind = BlockKind::Paragraph;
    const BREAK: BlockKind = BlockKind::SceneDivider;

    #[test]
    fn a_style_goes_on_every_block_the_selection_touches() {
        let b = blocks("One.\n\nTwo.\n\nThree.\n");
        let edit = set_style(&b, range((0, 1), (1, 2)), Style::Heading(2)).unwrap();
        let (kinds, _) = after(&b, &edit);
        assert_eq!(kinds[0].0, BlockKind::Heading(2));
        assert_eq!(kinds[1].0, BlockKind::Heading(2));
        assert_eq!(kinds[2].0, P);
        undoes(&b, &edit);
        let quote = set_style(&b, caret(2, 0), Style::Quote).unwrap();
        assert_eq!(after(&b, &quote).0[2].0, BlockKind::Blockquote);
        assert!(set_style(&b, caret(0, 0), Style::Body).is_none());
        assert_eq!(Style::of(BlockKind::Heading(3)), Style::Heading(3));
        assert_eq!(Style::of(BREAK), Style::Body);
    }

    #[test]
    fn a_style_matches_the_typed_trigger() {
        let b = blocks("Title\n");
        let edit = set_style(&b, caret(0, 0), Style::Heading(1)).unwrap();
        let typed = blocks("# Title\n");
        assert_eq!(
            after(&b, &edit).0,
            vec![(typed[0].kind(), "Title".to_owned())]
        );
    }

    #[test]
    fn a_list_button_converts_toggles_back_and_keeps_depth() {
        let b = blocks("One.\n\nTwo.\n");
        let bullets = toggle_list(&b, range((0, 0), (1, 0)), false).unwrap();
        let mut now = b.clone();
        bullets.change.apply(&mut now).unwrap();
        assert!(
            now.iter()
                .all(|block| matches!(block.kind(), BlockKind::ListItem { ordered: false, .. }))
        );
        let numbered = toggle_list(&now, range((0, 0), (1, 0)), true).unwrap();
        let mut numbered_now = now.clone();
        numbered.change.apply(&mut numbered_now).unwrap();
        assert!(
            numbered_now
                .iter()
                .all(|block| matches!(block.kind(), BlockKind::ListItem { ordered: true, .. }))
        );
        let back = toggle_list(&now, range((0, 0), (1, 0)), false).unwrap();
        let (kinds, _) = after(&now, &back);
        assert!(kinds.iter().all(|(kind, _)| *kind == P));
        let deep = blocks("- a\n  - b\n");
        let edit = toggle_list(&deep, caret(1, 0), true).unwrap();
        let (kinds, _) = after(&deep, &edit);
        assert!(matches!(
            kinds[1].0,
            BlockKind::ListItem {
                ordered: true,
                depth: 1,
                ..
            }
        ));
        undoes(&deep, &edit);
    }

    #[test]
    fn a_scene_break_in_the_middle_splits_the_block() {
        let b = blocks("Before after.\n");
        let edit = insert_scene_break(&b, caret(0, 7)).unwrap();
        let (kinds, at) = after(&b, &edit);
        assert_eq!(
            kinds,
            vec![
                (P, "Before ".to_owned()),
                (BREAK, String::new()),
                (P, "after.".to_owned())
            ]
        );
        assert_eq!(at, (2, 0));
        undoes(&b, &edit);
    }

    #[test]
    fn a_scene_break_at_the_end_or_in_an_empty_line_takes_its_own_line() {
        let b = blocks("Last line.\n");
        let edit = insert_scene_break(&b, caret(0, 10)).unwrap();
        let (kinds, at) = after(&b, &edit);
        assert_eq!(
            kinds,
            vec![
                (P, "Last line.".to_owned()),
                (BREAK, String::new()),
                (P, String::new())
            ]
        );
        assert_eq!(at, (2, 0));
        let b = blocks("One.\n\nTwo.\n");
        let edit = insert_scene_break(&b, caret(0, 4)).unwrap();
        let (kinds, at) = after(&b, &edit);
        assert_eq!(
            kinds,
            vec![
                (P, "One.".to_owned()),
                (BREAK, String::new()),
                (P, "Two.".to_owned())
            ]
        );
        assert_eq!(at, (2, 0));
        let at_start = insert_scene_break(&b, caret(1, 0)).unwrap();
        assert_eq!(after(&b, &at_start).0[1].0, BREAK);
        assert_eq!(after(&b, &at_start).1, (2, 0));
    }

    #[test]
    fn a_scene_break_over_a_selection_deletes_it_first_and_loses_no_other_text() {
        let b = blocks("Keep this part and that.\n");
        let edit = insert_scene_break(&b, range((0, 10), (0, 19))).unwrap();
        let (kinds, at) = after(&b, &edit);
        assert_eq!(
            kinds,
            vec![
                (P, "Keep this ".to_owned()),
                (BREAK, String::new()),
                (P, "that.".to_owned())
            ]
        );
        assert_eq!(at, (2, 0));
        undoes(&b, &edit);
        let empty: Vec<Block> = Vec::new();
        let edit = insert_scene_break(&empty, caret(0, 0)).unwrap();
        assert_eq!(after(&empty, &edit).0[0].0, BREAK);
    }

    #[test]
    fn a_scene_break_inside_a_list_item_and_a_heading_keeps_the_words() {
        for markdown in ["- one two\n- three\n", "## One two\n"] {
            let b = blocks(markdown);
            let edit = insert_scene_break(&b, caret(0, 3)).unwrap();
            let (kinds, _) = after(&b, &edit);
            let words: String = kinds.iter().map(|(_, t)| t.as_str()).collect();
            let was: String = b.iter().map(|b| b.text()).collect();
            assert_eq!(words, was, "{markdown:?}");
            assert!(kinds.iter().any(|(k, _)| *k == BREAK));
            undoes(&b, &edit);
        }
    }

    #[test]
    fn pressed_only_when_all_selected_text_has_the_format() {
        let b = blocks("**bold** plain\n");
        assert!(selection_has(&b, range((0, 0), (0, 4)), MarkFlags::BOLD));
        assert!(!selection_has(&b, range((0, 0), (0, 8)), MarkFlags::BOLD));
        assert!(!selection_has(&b, caret(0, 2), MarkFlags::BOLD));
    }

    #[test]
    fn the_change_between_two_runs_is_the_part_that_differs() {
        let b = blocks("A.\n\nB.\n\nC.\n");
        let change = Change::between(&b, &b);
        assert!(change.removed.is_empty() && change.inserted.is_empty());
        let mut c = b.clone();
        c.remove(1);
        let change = Change::between(&b, &c);
        assert_eq!(
            (change.at, change.removed.len(), change.inserted.len()),
            (1, 1, 0)
        );
    }
}
