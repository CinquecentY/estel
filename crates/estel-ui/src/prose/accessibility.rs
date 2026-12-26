//! What assistive technology reads from the page: one text run for each
//! visible row, under the editor's own node.
//!
//! The editor's node holds the label and the whole visible text as its value.
//! The runs give a screen reader the text row by row, with the length of each
//! character and where each word starts, as the toolkit's own multi-line editor
//! does.

use gpui_kit::{A11ySubtreeBuilder, accesskit};

use super::frame::FrameRows;
use super::nav::{Pos, row_of};
use super::place::Selection;

/// A run holds at most this many characters: AccessKit's lists are of bytes.
const RUN_CHARACTERS: usize = u8::MAX as usize;

/// One row as a screen reader gets it.
pub struct A11yRow {
    /// The row's text, followed by its line end unless it is the last row.
    text: String,
    /// The row's box in physical pixels, from the window's top-left corner.
    bounds: accesskit::Rect,
}

/// The rows of a frame as runs. `scale` is the window's display scale and
/// `origin` is where the pane's top-left corner is in the window, in logical
/// pixels.
pub fn rows_for(frame: &FrameRows, scale: f32, origin: (f32, f32)) -> Vec<A11yRow> {
    let last = frame.rows().len().saturating_sub(1);
    frame
        .rows()
        .iter()
        .enumerate()
        .map(|(index, row)| {
            let mut text = frame.text(index).to_owned();
            if index != last {
                text.push('\n');
            }
            let (x, y) = (origin.0 + row.x, origin.1 + row.y);
            A11yRow {
                text,
                bounds: accesskit::Rect {
                    x0: f64::from(x * scale),
                    y0: f64::from(y * scale),
                    x1: f64::from((x + row.width) * scale),
                    y1: f64::from((y + row.height) * scale),
                },
            }
        })
        .collect()
}

/// One marker of a frame as assistive technology and the driver get it: its
/// name, whether it is a pin or open as source, and where it is.
pub struct A11yPin {
    name: &'static str,
    state: &'static str,
    bounds: accesskit::Rect,
}

/// The markers of a frame. `scale` and `origin` are as for [`rows_for`].
pub fn pins_for(frame: &FrameRows, scale: f32, origin: (f32, f32)) -> Vec<A11yPin> {
    frame
        .pins()
        .iter()
        .map(|pin| {
            let (x, y) = (origin.0 + pin.x, origin.1 + pin.y);
            A11yPin {
                name: estel_core::marker::REGISTERED
                    .get(pin.kind)
                    .copied()
                    .unwrap_or(""),
                state: pin.state.word(),
                bounds: accesskit::Rect {
                    x0: f64::from(x * scale),
                    y0: f64::from(y * scale),
                    x1: f64::from((x + pin.width) * scale),
                    y1: f64::from((y + pin.height) * scale),
                },
            }
        })
        .collect()
}

/// Pushes one node for each marker: a button named for the marker, whose value
/// is what it shows as.
pub fn push_pins(pins: &[A11yPin], builder: &mut A11ySubtreeBuilder) {
    for (index, pin) in pins.iter().enumerate() {
        let mut node = accesskit::Node::new(accesskit::Role::Button);
        node.set_label(pin.name);
        node.set_value(pin.state);
        node.set_bounds(pin.bounds);
        let id = builder.synthetic_node_id(("pin", index));
        builder.push_child(id, node);
    }
}

/// The lengths in bytes of the characters of `text` and the indexes of the
/// characters that start a word. A character is a grapheme, as the caret
/// moves over it; a word starts at the first character after whitespace.
/// This only tells a screen reader where to stop when it reads word by word,
/// so it follows the toolkit's own convention instead of the stricter blank
/// rule that applies to what the writer typed.
///
/// A length is one byte, so a grapheme of more than 255 bytes (a letter with
/// hundreds of accents) is described as several characters, cut between the
/// characters it is made of. Every byte of the text is still described.
fn characters(text: &str) -> (Vec<u8>, Vec<usize>) {
    let mut starts = vec![0];
    starts.extend(estel_core::grapheme_starts(text));
    starts.push(text.len());
    let mut lengths = Vec::with_capacity(starts.len());
    let mut words = Vec::new();
    let mut was_space = true;
    for pair in starts.windows(2) {
        let grapheme = &text[pair[0]..pair[1]];
        let is_space = grapheme.chars().all(char::is_whitespace);
        if was_space && !is_space {
            words.push(lengths.len());
        }
        was_space = is_space;
        let mut piece = 0_usize;
        for c in grapheme.chars() {
            if piece + c.len_utf8() > usize::from(u8::MAX) {
                lengths.push(u8::try_from(piece).unwrap_or(u8::MAX));
                piece = 0;
            }
            piece += c.len_utf8();
        }
        lengths.push(u8::try_from(piece).unwrap_or(u8::MAX));
    }
    (lengths, words)
}

/// Pushes one run for each row (more than one for a row of more than 255
/// characters).
pub fn push_runs(rows: &[A11yRow], builder: &mut A11ySubtreeBuilder) {
    for (row_index, row) in rows.iter().enumerate() {
        let (lengths, words) = characters(&row.text);
        let chunks: Vec<&[u8]> = lengths.chunks(RUN_CHARACTERS).collect();
        let ids: Vec<_> = (0..chunks.len())
            .map(|chunk| builder.synthetic_node_id(("row", row_index, chunk)))
            .collect();
        let mut byte = 0;
        for (chunk_index, chunk) in chunks.iter().enumerate() {
            let bytes: usize = chunk.iter().map(|length| usize::from(*length)).sum();
            let first = chunk_index * RUN_CHARACTERS;
            let word_starts: Vec<u8> = words
                .iter()
                .filter(|word| (first..first + chunk.len()).contains(word))
                .filter_map(|word| u8::try_from(word - first).ok())
                .collect();
            let mut node = accesskit::Node::new(accesskit::Role::TextRun);
            node.set_text_direction(accesskit::TextDirection::LeftToRight);
            node.set_value(&row.text[byte..byte + bytes]);
            node.set_character_lengths(chunk.to_vec());
            node.set_word_starts(word_starts);
            node.set_bounds(row.bounds);
            if chunk_index + 1 < chunks.len() {
                node.set_next_on_line(ids[chunk_index + 1]);
            }
            if chunk_index > 0 {
                node.set_previous_on_line(ids[chunk_index - 1]);
            }
            builder.push_child(ids[chunk_index], node);
            byte += bytes;
        }
    }
}

/// A place in the runs of a frame: the row, and how many characters into the
/// row's text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextPlace {
    pub row: usize,
    pub character: usize,
}

/// Where one end of a selection is among the rows of a frame.
enum End {
    Above,
    Inside(TextPlace),
    Below,
}

/// How many characters (graphemes) of `text` come before `byte`.
fn characters_before(text: &str, byte: usize) -> usize {
    let mut starts = vec![0];
    starts.extend(estel_core::grapheme_starts(text));
    starts.partition_point(|&start| start < byte.min(text.len()))
}

fn end_of(frame: &FrameRows, at: Pos) -> End {
    let rows = frame.rows();
    let key = |row: &super::frame::RowGeometry| (row.scene, row.block);
    let here = (at.scene, Some(at.block));
    let mine: Vec<usize> = (0..rows.len())
        .filter(|&index| rows[index].block.is_some() && key(&rows[index]) == here)
        .collect();
    let Some(first_visible) = rows.iter().position(|row| row.block.is_some()) else {
        return End::Above;
    };
    if mine.is_empty() {
        let first = &rows[first_visible];
        return if (at.scene, at.block) < (first.scene, first.block.unwrap_or(0)) {
            End::Above
        } else {
            End::Below
        };
    }
    let ranges: Vec<_> = mine
        .iter()
        .map(|&index| rows[index].range.clone())
        .collect();
    if at.byte < ranges[0].start {
        return End::Above;
    }
    if at.byte > ranges[ranges.len() - 1].end {
        return End::Below;
    }
    let row = mine[row_of(&ranges, at.byte, at.upstream)];
    let start = rows[row].range.start;
    End::Inside(TextPlace {
        row,
        character: characters_before(frame.text(row), at.byte.saturating_sub(start)),
    })
}

/// Where the two ends of `selection` are in the runs of a frame. An end above
/// the rows shown is put at the start of the first row, one below them at the
/// end of the last; when both are off the screen on the same side there is
/// nothing to say.
pub fn selection_ends(
    frame: &FrameRows,
    selection: Selection<Pos>,
) -> Option<(TextPlace, TextPlace)> {
    let last = frame.rows().len().checked_sub(1)?;
    let place = |end: End| match end {
        End::Above => Some((
            TextPlace {
                row: 0,
                character: 0,
            },
            -1,
        )),
        End::Below => Some((
            TextPlace {
                row: last,
                character: characters_before(frame.text(last), usize::MAX),
            },
            1,
        )),
        End::Inside(place) => Some((place, 0)),
    };
    let (anchor, anchor_side) = place(end_of(frame, selection.anchor))?;
    let (head, head_side) = place(end_of(frame, selection.head))?;
    (anchor_side != head_side || anchor_side == 0).then_some((anchor, head))
}

/// Which text-run node of a row holds the character `character` and its index
/// inside that node: a row is described in runs of at most `RUN_CHARACTERS`
/// characters.
pub fn run_of(character: usize) -> (usize, usize) {
    (character / RUN_CHARACTERS, character % RUN_CHARACTERS)
}

/// Tells the screen reader what is selected, as the first and last character
/// of the selection in the runs `push_runs` pushed.
pub fn push_selection(ends: Option<(TextPlace, TextPlace)>, builder: &mut A11ySubtreeBuilder) {
    let Some((anchor, focus)) = ends else { return };
    let position = |at: TextPlace| {
        let (run, character_index) = run_of(at.character);
        accesskit::TextPosition {
            node: builder.synthetic_node_id(("row", at.row, run)),
            character_index,
        }
    };
    let selection = accesskit::TextSelection {
        anchor: position(anchor),
        focus: position(focus),
    };
    builder.parent_node().set_text_selection(selection);
}

#[cfg(test)]
mod tests {
    use super::characters;

    #[test]
    fn the_lengths_of_the_characters_add_up_to_the_bytes_of_the_text() {
        for text in [
            "plain words\n",
            "caf\u{e9} cr\u{e8}me",
            "family \u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467} here",
            "e\u{301} with a mark",
            "",
        ] {
            let (lengths, _) = characters(text);
            let total: usize = lengths.iter().map(|length| usize::from(*length)).sum();
            assert_eq!(total, text.len(), "{text:?}");
        }
    }

    #[test]
    fn a_grapheme_is_one_character_and_a_word_starts_after_a_space() {
        let (lengths, words) = characters("ab \u{e9}\u{301}d\n");
        assert_eq!(lengths, [1, 1, 1, 4, 1, 1]);
        assert_eq!(words, [0, 3]);
    }

    #[test]
    fn a_character_too_long_to_describe_is_described_in_pieces() {
        // A letter with two hundred accents is 401 bytes: two characters of
        // at most 255 bytes, each ending between two characters of Unicode.
        let text = format!("a{}b", "\u{301}".repeat(200));
        let (lengths, words) = characters(&text);
        assert_eq!(lengths, [255, 146, 1]);
        assert_eq!(words, [0]);
        let mut at = 0;
        for length in lengths {
            at += usize::from(length);
            assert!(text.is_char_boundary(at), "a piece ends inside a character");
        }
        assert_eq!(at, text.len());
    }
}
