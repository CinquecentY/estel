//! The caret places, the nearest byte, the selection fills and the lines
//! through struck text of rows cut from lines laid by hand the way each text
//! system lays out left-to-right, right-to-left and mixed paragraphs, from
//! either list of glyphs. The truth here is worked out from the widths of the
//! characters alone, never from the code under test.

use std::ops::Range;

use estel_ui::prose::geometry::{GlyphPoints, RowPoints};
use estel_ui::prose::wrap::{Cut, rows_of, text_to_shape};

use super::common::{Cases, hand_made};
use super::orders::{is_silent, model_with};

const SAME: f32 = 0.05;
const WIDE: f32 = 100_000.0;
const INDENT: f32 = 15.0;
const LIMITS: [f32; 7] = [12.0, 30.0, 60.0, 100.0, 160.0, 400.0, 5000.0];

const HEBREW: &str = "\u{5e9}\u{5dc}\u{5d5}\u{5dd} \u{5e2}\u{5d5}\u{5dc}\u{5dd} \u{5d6}\u{5d4} \u{5de}\u{5e9}\u{5e4}\u{5d8} ";
const MORE_HEBREW: &str = "\u{5d0}\u{5e8}\u{5d5}\u{5da} \u{5d1}\u{5e2}\u{5d1}\u{5e8}\u{5d9}\u{5ea} \u{5d1}\u{5e8}\u{5d5}\u{5e8} ";
const ARABIC: &str =
    "\u{627}\u{644}\u{633}\u{644}\u{627}\u{645} \u{639}\u{644}\u{64a}\u{643}\u{645} ";
/// A mark that takes no room and that the text system puts into the glyph of
/// the character before it, so that it has no glyph of its own.
const MARK: char = '\u{5b0}';
const ENGLISH: &str = "English words go on and on and on in a long line of text here ";

/// Characters differ in width, so a sum of widths does not come out right by
/// chance.
fn width_of(c: char) -> f32 {
    if is_silent(c) || c == MARK {
        0.0
    } else if c == ' ' {
        4.0
    } else {
        6.0 + (c as u32 % 5) as f32 * 2.0
    }
}

/// One character of a row that draws something: its byte, its length, the way
/// it runs and where its glyph is from the row's origin.
#[derive(Clone, Copy)]
struct Glyph {
    byte: usize,
    len: usize,
    rtl: bool,
    left: f32,
    width: f32,
}

impl Glyph {
    fn right(&self) -> f32 {
        self.left + self.width
    }

    /// The place before the character in reading order.
    fn before(&self) -> f32 {
        if self.rtl { self.right() } else { self.left }
    }

    /// The place after the character in reading order.
    fn after(&self) -> f32 {
        if self.rtl { self.left } else { self.right() }
    }
}

/// The stretches of glyphs that touch or overlap, left to right.
fn merged(mut spans: Vec<(f32, f32)>) -> Vec<(f32, f32)> {
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out: Vec<(f32, f32)> = Vec::new();
    for (left, right) in spans {
        match out.last_mut() {
            Some(last) if left <= last.1 => last.1 = last.1.max(right),
            _ => out.push((left, right)),
        }
    }
    out.retain(|(left, right)| right > left);
    out
}

fn same_spans(a: &[(f32, f32)], b: &[(f32, f32)]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(a, b)| (a.0 - b.0).abs() <= SAME && (a.1 - b.1).abs() <= SAME)
}

/// What a run of checks has looked at, so that a run that stopped looking at
/// something cannot pass.
#[derive(Default, Clone, Copy)]
struct Seen {
    /// Rows with a glyph that runs right to left.
    rows_with_right_to_left: usize,
    /// Lines of right-to-left text that need several rows.
    lines_over_several_rows: usize,
    /// Selections that lie inside one right-to-left stretch.
    inside_one_right_to_left_run: usize,
    /// Selections over a change of direction, that give two fills.
    two_fills_over_a_change: usize,
    /// Rows with struck right-to-left text.
    struck_right_to_left_rows: usize,
    /// Pieces of a row that hold no glyph.
    pieces_without_a_glyph: usize,
    /// Rows of spaces and controls that draw nothing, and no more.
    rows_of_spaces: usize,
}

impl Seen {
    fn add(&mut self, other: Seen) {
        self.rows_with_right_to_left += other.rows_with_right_to_left;
        self.lines_over_several_rows += other.lines_over_several_rows;
        self.inside_one_right_to_left_run += other.inside_one_right_to_left_run;
        self.two_fills_over_a_change += other.two_fills_over_a_change;
        self.struck_right_to_left_rows += other.struck_right_to_left_rows;
        self.pieces_without_a_glyph += other.pieces_without_a_glyph;
        self.rows_of_spaces += other.rows_of_spaces;
    }
}

/// The bytes struck in a line: most of the first stretch that runs right to
/// left (the first stretch if none does).
fn struck_in(stretches: &[(&str, bool)]) -> Vec<Range<usize>> {
    let starts: Vec<usize> = stretches
        .iter()
        .scan(0, |at, (part, _)| {
            let start = *at;
            *at += part.len();
            Some(start)
        })
        .collect();
    let index = stretches.iter().position(|(_, rtl)| *rtl).unwrap_or(0);
    let range = starts[index]..starts[index] + stretches[index].0.len();
    let text: String = stretches.iter().map(|(part, _)| *part).collect();
    let (start, end) = (range.start + 4, range.end.saturating_sub(6));
    if end > start + 2 && text.is_char_boundary(start) && text.is_char_boundary(end) {
        std::iter::once(start..end).collect()
    } else {
        std::iter::once(range).collect()
    }
}

fn check(
    stretches: &[(&str, bool)],
    paragraph_rtl: bool,
    limit: f32,
    fill_spaces: bool,
) -> Result<Seen, String> {
    let mut model = model_with(stretches, paragraph_rtl, &|_, c| width_of(c));
    let marks: Vec<usize> = model
        .text
        .char_indices()
        .filter(|&(_, c)| c == MARK)
        .map(|(at, _)| at)
        .collect();
    if !marks.is_empty() {
        let (text, total) = (text_to_shape(&model.text).into_owned(), model.text.len());
        for (_, line) in &mut model.lists {
            let glyphs: Vec<(usize, f32)> = line
                .runs
                .iter()
                .flat_map(|run| run.glyphs.iter())
                .map(|glyph| (glyph.index, f32::from(glyph.position.x)))
                .filter(|(index, _)| !marks.contains(index))
                .collect();
            assert_eq!(text.len(), total);
            *line = hand_made(&text, f32::from(line.width()), &glyphs);
        }
    }
    let text = &model.text;
    let mut direction = vec![false; text.len()];
    let mut at = 0;
    for (part, rtl) in stretches {
        direction[at..at + part.len()].fill(*rtl);
        at += part.len();
    }
    let struck = struck_in(stretches);
    let is_struck = |byte: usize| struck.iter().any(|range| range.contains(&byte));
    // The glyphs of the whole line from left to right.
    let screen: Vec<usize> = model.lists[0]
        .1
        .runs
        .iter()
        .flat_map(|run| run.glyphs.iter().map(|glyph| glyph.index))
        .collect();
    let in_byte_order = screen.is_sorted();
    let mut wrong = Vec::new();
    let mut seen = Seen::default();
    for (name, line) in &model.lists {
        let rows = rows_of(line, text, &struck, (limit - INDENT).max(1.0), limit);
        let glyphs_of_row = |row: &Cut, shown: usize| -> Vec<Glyph> {
            let mut pen = 0.0;
            let mut glyphs = Vec::new();
            for &byte in screen
                .iter()
                .filter(|&&byte| byte >= row.range.start && byte < shown)
            {
                let c = text[byte..].chars().next().expect("a character");
                let width = width_of(c);
                if !is_silent(c) {
                    // A mark belongs to the character before it, which it
                    // makes one grapheme with.
                    let marks = text[byte + c.len_utf8()..]
                        .chars()
                        .take_while(|&c| c == MARK)
                        .count();
                    glyphs.push(Glyph {
                        byte,
                        len: c.len_utf8() + marks * MARK.len_utf8(),
                        rtl: direction[byte],
                        left: pen,
                        width,
                    });
                }
                pen += width;
            }
            glyphs
        };
        let mut rtl_rows = 0;
        for row in &rows {
            let shown = row.range.start + text[row.range.clone()].trim_end_matches(' ').len();
            let glyphs = glyphs_of_row(row, shown);
            if glyphs.iter().any(|glyph| glyph.rtl) {
                seen.rows_with_right_to_left += 1;
                rtl_rows += 1;
            }
            for piece in &row.pieces {
                let glyphs: Vec<(usize, f32)> = piece
                    .line
                    .runs
                    .iter()
                    .flat_map(|run| run.glyphs.iter())
                    .map(|glyph| (glyph.index, f32::from(glyph.position.x)))
                    .collect();
                // The glyphs of spaces hang off the end of the row and take
                // no room in a piece.
                let inked: Vec<f32> = glyphs
                    .iter()
                    .filter(|(index, _)| {
                        text[piece.range.start + index..].starts_with(|c| c != ' ')
                    })
                    .map(|&(_, x)| x)
                    .collect();
                let place = format!(
                    "{name}, paragraph rtl {paragraph_rtl}, limit {limit}, row {:?}: the piece {:?}",
                    row.range, piece.range
                );
                // A piece ends where its glyphs end; one that holds no glyph
                // draws nothing, and is empty at its own place.
                if glyphs.is_empty() {
                    seen.pieces_without_a_glyph += 1;
                    if (piece.width - piece.shift).abs() > SAME {
                        wrong.push(format!(
                            "{place} holds no glyph and ends at {}, not at its place {}",
                            piece.width, piece.shift
                        ));
                    }
                } else if inked.iter().any(|x| *x > piece.width + SAME) {
                    wrong.push(format!(
                        "{place} ends at {}, before one of its glyphs {inked:?}",
                        piece.width
                    ));
                }
            }
            let spaces = row.range.end - shown;
            if glyphs.is_empty() && spaces > 0 {
                seen.rows_of_spaces += 1;
            }
            let pieces: Vec<(Range<usize>, GlyphPoints)> = row
                .pieces
                .iter()
                .map(|piece| {
                    (
                        piece.range.clone(),
                        GlyphPoints::of(piece, &text[piece.range.clone()]),
                    )
                })
                .collect();
            let points =
                RowPoints::from_pieces(0.0, row.range.clone(), &text[row.range.clone()], pieces)
                    .with_hang(row.hang);
            let what = format!(
                "{name}, paragraph rtl {paragraph_rtl}, limit {limit}, row {:?}",
                row.range
            );

            // A row of nothing that draws but spaces (after controls that
            // draw nothing, or on its own) holds them in a piece, and every
            // space is filled in turn from the start of the row.
            if fill_spaces && glyphs.is_empty() && spaces > 0 {
                let of_spaces = glyphs_of_row(row, row.range.end);
                for glyph in &of_spaces {
                    let want = vec![(glyph.left, glyph.right())];
                    let got = points.spans(glyph.byte, glyph.byte + 1, WIDE);
                    if !same_spans(&got, &want) {
                        wrong.push(format!(
                            "{what}: the fill of the space at byte {} is {got:?}, not {want:?}",
                            glyph.byte
                        ));
                    }
                }
                let want = merged(of_spaces.iter().map(|g| (g.left, g.right())).collect());
                let got = points.spans(shown, row.range.end, WIDE);
                if !same_spans(&got, &want) {
                    wrong.push(format!(
                        "{what}: the fill of the spaces {shown}..{} is {got:?}, not {want:?}",
                        row.range.end
                    ));
                }
            }
            let by_byte = |byte: usize| glyphs.iter().find(|glyph| glyph.byte == byte);
            let before_byte = |byte: usize| {
                let previous = text[..byte].char_indices().next_back()?.0;
                by_byte(previous)
            };
            let mut unique_places: Vec<f32> = Vec::new();

            // Places. Between two characters that run the same way there is
            // one place. Where the direction changes the place is the end of
            // the one or the start of the other, and the code may show
            // either, for a place can be shown for one byte only. At the
            // start and the end of the text of a row there is one.
            for glyph in &glyphs {
                let got = points.caret_x(glyph.byte, WIDE);
                let wants = if glyph.byte == row.range.start {
                    Some(vec![glyph.before()])
                } else {
                    before_byte(glyph.byte).map(|previous| {
                        if previous.rtl == glyph.rtl {
                            vec![glyph.before()]
                        } else {
                            vec![previous.after(), glyph.before()]
                        }
                    })
                };
                if let Some(wants) = wants {
                    if wants.len() == 1 {
                        unique_places.push(wants[0]);
                    }
                    if !wants.iter().any(|want| (got - want).abs() <= SAME) {
                        wrong.push(format!(
                            "{what}: the place before byte {} is at {got}, not {wants:?}",
                            glyph.byte
                        ));
                    }
                }
            }
            if let Some(last) = glyphs.iter().find(|glyph| glyph.byte + glyph.len == shown) {
                let got = points.caret_x(shown, WIDE);
                unique_places.push(last.after());
                if (got - last.after()).abs() > SAME {
                    wrong.push(format!(
                        "{what}: the place at the end of the text, byte {shown}, is at {got}, not {}",
                        last.after()
                    ));
                }
                // The place at the end of the row, which is where the caret
                // of a wrapped row's end is drawn: after the text, and after
                // the spaces that hang off the end where the text runs left
                // to right (the spaces of right-to-left text hang off its
                // left end and take no room there).
                let hanging = (row.range.end - shown) as f32 * width_of(' ');
                let want = if last.rtl {
                    last.after()
                } else {
                    last.after() + hanging
                };
                let got = points.caret_x(row.range.end, WIDE);
                if (got - want).abs() > SAME {
                    wrong.push(format!(
                        "{what}: the place at the end of the row, byte {}, is at {got}, not {want}",
                        row.range.end
                    ));
                }
            }

            // Hits. A point inside a glyph is nearest to the edge it is
            // nearer to, when that edge is a place; when it is not (the
            // place at a change of direction that is shown for the other
            // byte) the answer is the other edge of the glyph.
            for glyph in &glyphs {
                for fraction in [0.25, 0.75] {
                    let inside = glyph.left + glyph.width * fraction;
                    let nearer = if fraction < 0.5 {
                        glyph.left
                    } else {
                        glyph.right()
                    };
                    let byte = points.byte_at(inside, WIDE);
                    let at = points.caret_x(byte, WIDE);
                    let nearer_is_a_place = unique_places
                        .iter()
                        .any(|place| (place - nearer).abs() <= SAME);
                    let fine = if nearer_is_a_place {
                        (at - nearer).abs() <= SAME
                    } else {
                        (at - glyph.left).abs() <= SAME || (at - glyph.right()).abs() <= SAME
                    };
                    if !fine {
                        wrong.push(format!(
                            "{what}: a point at {inside} in the glyph of byte {} ({}..{}) gives byte {byte}, whose place is {at}",
                            glyph.byte,
                            glyph.left,
                            glyph.right()
                        ));
                    }
                }
            }

            // Fills of runs of one, two and three neighbouring characters,
            // and of the whole text of the row.
            let mut ordered = glyphs.clone();
            ordered.sort_by_key(|glyph| glyph.byte);
            for size in 1..=3 {
                for run in ordered.windows(size) {
                    if run
                        .windows(2)
                        .any(|pair| pair[0].byte + pair[0].len != pair[1].byte)
                    {
                        continue;
                    }
                    let (first, last) = (run[0], run[run.len() - 1]);
                    let want = merged(run.iter().map(|g| (g.left, g.right())).collect());
                    let got = points.spans(first.byte, last.byte + last.len, WIDE);
                    if !same_spans(&got, &want) {
                        wrong.push(format!(
                            "{what}: the fill of bytes {}..{} is {got:?}, not {want:?}",
                            first.byte,
                            last.byte + last.len
                        ));
                    }
                    let one_run = run.iter().all(|g| g.rtl == first.rtl);
                    if one_run && first.rtl && size > 1 {
                        seen.inside_one_right_to_left_run += 1;
                    }
                    if !one_run && want.len() == 2 {
                        seen.two_fills_over_a_change += 1;
                    }
                }
            }
            if let (Some(first), Some(last)) = (ordered.first(), ordered.last()) {
                let want = merged(ordered.iter().map(|g| (g.left, g.right())).collect());
                let got = points.spans(first.byte, last.byte + last.len, WIDE);
                if !same_spans(&got, &want) {
                    wrong.push(format!(
                        "{what}: the fill of the whole text {got:?}, not {want:?}"
                    ));
                }
            }

            // The lines through struck text lie over the struck glyphs. In a
            // line in the order of its bytes, spaces that hang off the end of
            // a row and are struck have their line too.
            let struck_glyphs = if in_byte_order {
                glyphs_of_row(row, row.range.end)
            } else {
                glyphs.clone()
            };
            let want = merged(
                struck_glyphs
                    .iter()
                    .filter(|glyph| is_struck(glyph.byte))
                    .map(|g| (g.left, g.right()))
                    .collect(),
            );
            let got = merged(
                row.pieces
                    .iter()
                    .flat_map(|piece| {
                        let origin = piece.x - piece.shift;
                        piece
                            .strikes
                            .iter()
                            .map(move |strike| (origin + strike.start, origin + strike.end))
                    })
                    .collect(),
            );
            if !same_spans(&got, &want) {
                wrong.push(format!(
                    "{what}: the lines through struck text are {got:?}, not {want:?}"
                ));
            }
            if glyphs.iter().any(|g| g.rtl && is_struck(g.byte)) {
                seen.struck_right_to_left_rows += 1;
            }
        }
        if rtl_rows >= 3 {
            seen.lines_over_several_rows += 1;
        }
    }
    if wrong.is_empty() {
        Ok(seen)
    } else {
        Err(wrong.join("\n"))
    }
}

fn run(name: &str, lines: &[Vec<(&str, bool)>]) -> Seen {
    run_with(name, lines, false)
}

fn run_with(name: &str, lines: &[Vec<(&str, bool)>], fill_spaces: bool) -> Seen {
    let mut cases = Cases::new();
    let mut seen = Seen::default();
    for stretches in lines {
        for paragraph_rtl in [false, true] {
            for limit in LIMITS {
                if let Some(more) = cases.case(
                    || format!("{stretches:?}"),
                    || check(stretches, paragraph_rtl, limit, fill_spaces),
                ) {
                    seen.add(more);
                }
            }
        }
    }
    cases.finish(name);
    seen
}

#[test]
fn places_hits_and_fills_are_right_on_a_left_to_right_line() {
    let seen = run(
        "places_hits_and_fills_are_right_on_a_left_to_right_line",
        &[
            vec![(ENGLISH, false), (ENGLISH, false)],
            vec![("short", false)],
        ],
    );
    assert_eq!(seen.rows_with_right_to_left, 0);
}

#[test]
fn places_hits_and_fills_are_right_on_a_right_to_left_paragraph_over_several_rows() {
    let seen = run(
        "places_hits_and_fills_are_right_on_a_right_to_left_paragraph_over_several_rows",
        &[
            vec![
                (HEBREW, true),
                (MORE_HEBREW, true),
                (HEBREW, true),
                (MORE_HEBREW, true),
            ],
            vec![(ARABIC, true), (ARABIC, true), (ARABIC, true)],
        ],
    );
    assert!(seen.lines_over_several_rows > 0, "no line of three rows");
    assert!(
        seen.inside_one_right_to_left_run > 0,
        "no selection inside a run"
    );
    assert!(
        seen.struck_right_to_left_rows > 0,
        "no struck right-to-left text"
    );
}

#[test]
fn places_hits_and_fills_are_right_on_mixed_lines_that_wrap_inside_a_run() {
    let seen = run(
        "places_hits_and_fills_are_right_on_mixed_lines_that_wrap_inside_a_run",
        &[
            vec![
                ("The lantern road ", false),
                (HEBREW, true),
                ("and the quiet river ", false),
                (MORE_HEBREW, true),
                ("bridge window", false),
            ],
            vec![
                (HEBREW, true),
                ("English words in the middle ", false),
                (MORE_HEBREW, true),
                (HEBREW, true),
            ],
            vec![
                ("Start ", false),
                (HEBREW, true),
                (MORE_HEBREW, true),
                (HEBREW, true),
                ("end", false),
            ],
        ],
    );
    assert!(seen.rows_with_right_to_left > 0);
    assert!(
        seen.two_fills_over_a_change > 0,
        "no selection over a change of direction with two fills"
    );
    assert!(
        seen.struck_right_to_left_rows > 0,
        "no struck right-to-left text"
    );
}

#[test]
fn places_hits_and_fills_are_right_beside_controls_that_draw_nothing() {
    run(
        "places_hits_and_fills_are_right_beside_controls_that_draw_nothing",
        &[
            vec![("\u{202b}", true), (ENGLISH, false), ("\u{202c}", true)],
            vec![("  ", true), (HEBREW, true), (ENGLISH, false)],
            vec![(HEBREW, true), ("\u{200f}", true), (ENGLISH, false)],
            vec![
                ("English words ", false),
                ("\u{200f}\u{61c}", true),
                (MORE_HEBREW, true),
                ("\u{2069}", true),
            ],
            vec![
                ("\u{61c}", true),
                (ENGLISH, false),
                ("\u{200f}\u{202c}", true),
            ],
            vec![
                ("\u{2067}", true),
                (HEBREW, true),
                ("\u{2069}", true),
                (ENGLISH, false),
            ],
            vec![("\u{200e}\u{200f}", false), (ENGLISH, false)],
        ],
    );
}

#[test]
fn places_hits_and_fills_are_right_beside_a_mark_that_has_no_glyph_of_its_own() {
    let seen = run(
        "places_hits_and_fills_are_right_beside_a_mark_that_has_no_glyph_of_its_own",
        &[
            vec![
                ("  ", true),
                ("  ", true),
                ("  ", true),
                ("\u{200f}\u{5b0}", true),
            ],
            vec![
                ("  ", true),
                ("  ", true),
                ("\u{200f}", true),
                ("\u{200f}\u{5b0}", true),
            ],
            vec![
                ("\u{5b0}", true),
                ("\u{5b0}", true),
                ("\u{5b0}", true),
                ("e\u{200e}", false),
            ],
            vec![
                ("ab ", false),
                ("\u{5d0}\u{5d1} ", true),
                ("\u{200f}\u{5b0}", true),
                ("\u{5d2}\u{5b0}\u{5d3} ", true),
                ("cd ", false),
            ],
        ],
    );
    assert!(seen.pieces_without_a_glyph > 0, "no piece without a glyph");
}

#[test]
fn every_space_of_a_row_of_spaces_is_filled() {
    let seen = run_with(
        "every_space_of_a_row_of_spaces_is_filled",
        &[
            vec![("ab ", false), ("    ", false), ("\u{5d0}\u{5d1} ", true)],
            vec![
                ("\u{5d0}\u{5d1}\u{5d2}", true),
                ("        ", true),
                ("cd", false),
            ],
            vec![
                ("\u{200f}", true),
                ("    ", true),
                ("\u{5d0}\u{5d1}\u{5d2}\u{5d3}", true),
            ],
            vec![
                ("ab\u{200e}    ", false),
                ("\u{5d0}\u{5d1}\u{5d2}\u{5d3}", true),
            ],
            vec![
                ("\u{5d0}\u{5d1}\u{5d2}\u{5d3}", true),
                ("\u{200f}  ", true),
                ("\u{5d0}\u{5d1}", true),
                ("\u{200e}    ", false),
                ("xy", false),
            ],
        ],
        true,
    );
    assert!(seen.rows_of_spaces > 0, "no row of spaces");
}
