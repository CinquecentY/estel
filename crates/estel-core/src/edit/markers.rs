//! Edits that belong to markers and no other text.

use std::ops::Range;

use super::{Edit, Point, Selection, marks, splice};
use crate::marker::marker_at;
use crate::scene::{Block, MarkFlags};

/// The edit that normalises a marker that was being edited, when it is
/// collapsed: a marker with an empty or blank-only note loses the blanks before
/// its colon, the colon and the blanks after it (`[Todo : ]` becomes `[Todo]`;
/// the name's spelling stays). `None` for a marker with a note, one with no
/// colon, one that is escaped, and a `start` that is no marker.
///
/// It is one edit, so one step of the history. The caret ends where the colon
/// was, after the name.
pub fn collapse_edit(blocks: &[Block], index: usize, start: usize) -> Option<Edit> {
    let block = blocks.get(index)?;
    if block.escaped().binary_search(&start).is_ok() {
        return None;
    }
    let found = marker_at(block.text(), start)?;
    let colon = found.colon?;
    if !found.note.is_empty() {
        return None;
    }
    let at = |byte| Point { index, byte };
    let selection = Selection {
        anchor: at(colon.start),
        head: at(colon.end),
    };
    splice(blocks, selection, "", None)
}

/// The bytes of the unescaped marker that starts at `start` of block `index`.
fn live_marker(blocks: &[Block], index: usize, start: usize) -> Option<Range<usize>> {
    let block = blocks.get(index)?;
    block
        .markers()
        .into_iter()
        .find(|marker| marker.found.range.start == start && !marker.escaped)
        .map(|marker| marker.found.range)
}

/// The edit that keeps the marker at `start` of block `index` as plain text:
/// it is escaped, as typing `\[` before it does, so the file holds `\[NAME…]`
/// and the page shows the same characters as words. One edit; the caret stays
/// after the marker. `None` when no unescaped marker starts there.
pub fn keep_as_text(blocks: &[Block], index: usize, start: usize) -> Option<Edit> {
    let range = live_marker(blocks, index, start)?;
    let mut draft = super::Draft::window(blocks, index, index, false);
    let w = draft.at(index);
    let block = &mut draft.new[w];
    let mut escaped = block.escaped().to_vec();
    escaped.push(start);
    block.set_escaped(escaped);
    let caret = (w, range.end);
    draft.finish(caret, caret)
}

/// The edit that deletes the marker at `start` of block `index`: its bytes
/// from `[` to `]` go and nothing else. One edit; the caret ends where the
/// marker was. `None` when no unescaped marker starts there.
pub fn delete_marker(blocks: &[Block], index: usize, start: usize) -> Option<Edit> {
    let range = live_marker(blocks, index, start)?;
    let at = |byte| Point { index, byte };
    let selection = Selection {
        anchor: at(range.start),
        head: at(range.end),
    };
    splice(blocks, selection, "", None)
}

/// What a marker's bytes carry: the flags of each run of them, from the start
/// of the marker.
type Carried = Vec<(Range<usize>, MarkFlags)>;

fn carried_by(block: &Block, range: &Range<usize>) -> Carried {
    marks::flags_in(block.text().len(), block.marks(), range.clone())
        .into_iter()
        .map(|(run, flags)| (run.start - range.start..run.end - range.start, flags))
        .collect()
}

/// The unescaped markers of `block`: their bytes and what they carry.
fn markers_of(block: &Block) -> Vec<(Range<usize>, String, Carried)> {
    block
        .markers()
        .into_iter()
        .filter(|marker| !marker.escaped)
        .map(|marker| {
            let range = marker.found.range;
            let text = block.text()[range.clone()].to_owned();
            let carried = carried_by(block, &range);
            (range, text, carried)
        })
        .collect()
}

/// Whether Markdown counts `c` as part of a word, for the delimiter of a mark
/// that stands next to it: it is neither a blank nor punctuation nor a symbol.
/// A letter or a digit is, and so is a mark that goes on a letter (an accent,
/// a joiner) and a character that formats text without showing (a direction
/// mark, a zero-width space).
fn is_wordlike(c: char) -> bool {
    use unicode_segmentation::UnicodeSegmentation;
    if c.is_alphanumeric() {
        return true;
    }
    if c.is_whitespace() || c.is_ascii() {
        return false;
    }
    let invisible = matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{FEFF}');
    invisible || format!("a{c}").graphemes(true).count() == 1
}

/// Whether the character that starts at `at` (or the one that ends there when
/// `before`) is part of a word.
fn is_word_next_to(text: &str, at: usize, before: bool) -> bool {
    let c = if before {
        text.get(..at).and_then(|head| head.chars().next_back())
    } else {
        text.get(at..).and_then(|tail| tail.chars().next())
    };
    c.is_some_and(is_wordlike)
}

/// After an edit: no delimiter of a mark is written between the brackets of a
/// marker, so no mark has an edge inside a marker the edit made or changed. A
/// mark that covers all of such a marker and goes on past it on both sides is
/// the text around it and stays. Any other mark on its bytes is taken off
/// them. The writer pushes the delimiter of a mark that stops at a marker's
/// edge into the marker when the letter or digit beyond the edge asks for it
/// (a delimiter cannot stand between a letter and a bracket), so that is
/// taken off the marker as well, for every marker, edited or not. A marker
/// that stands as it did (the same bytes carrying the same marks, in some
/// block of `old`) is left as the file had it, even with an edge inside.
pub(super) fn keep_marks_off_markers(old: &[Block], new: &mut [Block]) {
    let mut as_before: Vec<(String, Carried)> = old
        .iter()
        .flat_map(markers_of)
        .map(|(_, text, carried)| (text, carried))
        .collect();
    for block in new.iter_mut() {
        let mut marks_now = block.marks().to_vec();
        let len = block.text().len();
        for (range, text, carried) in markers_of(block) {
            let unchanged = as_before
                .iter()
                .position(|(was, flags)| *was == text && *flags == carried)
                .map(|at| as_before.remove(at))
                .is_some();
            for flag in [MarkFlags::BOLD, MarkFlags::ITALIC, MarkFlags::STRIKE] {
                let flags_at = |from: usize, to: usize| {
                    marks::flags_in(len, &marks_now, from..to)
                        .first()
                        .map_or(MarkFlags::default(), |(_, flags)| *flags)
                };
                let covered = |from: usize, to: usize| flags_at(from, to).contains(flag);
                let on: Vec<Range<usize>> = marks::flags_in(len, &marks_now, range.clone())
                    .into_iter()
                    .filter(|(_, flags)| flags.contains(flag))
                    .map(|(run, _)| run)
                    .collect();
                let (Some(first), Some(last)) = (on.first(), on.last()) else {
                    continue;
                };
                let whole = on.len() == 1 && first.start == range.start && last.end == range.end;
                let before = range.start > 0 && covered(range.start - 1, range.start);
                let after = range.end < len && covered(range.end, range.end + 1);
                let text = block.text();
                // A mark goes on past an edge whole only when the characters
                // beside it carry the very marks the marker's bytes do: the
                // writer cannot keep a run of one mark whole through a marker
                // where another mark stops or starts at its edge.
                let mine = flags_at(range.start, range.start + 1);
                let same = |from: usize| flags_at(from, from + 1) == mine;
                let through = whole && before && after && same(range.start - 1) && same(range.end);
                let remove = if unchanged {
                    // An edge inside is what the file had; one at the edge
                    // that a letter or digit makes unwritable is not, nor is
                    // a run that goes through beside other marks.
                    whole
                        && ((!before && is_word_next_to(text, range.start, true))
                            || (!after && is_word_next_to(text, range.end, false))
                            || (before && after && !through))
                } else {
                    !through
                };
                if remove {
                    marks_now = marks::with_flag(len, &marks_now, range.clone(), flag, false);
                }
            }
        }
        block.set_marks(marks_now);
    }
}
