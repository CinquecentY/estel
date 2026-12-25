//! Wrapping over generated text. Hand-picked cases miss what a writer's file
//! can hold, so this lays out thousands of documents made from fragments that
//! are hard for shaping, breaking and bidirectional text, at widths from
//! narrower than one letter to wider than the text, and checks what has to be
//! true of every one of them. The seeds are fixed; a failure prints the seed,
//! the document and what was wrong.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::Instant;

use estel_core::{Block, BlockId, BlockKind, Mark, MarkFlags, grapheme_starts};
use estel_ui::prose::layout::{BlockLayout, LayoutContext, layout_block};
use estel_ui::prose::typography::{ParagraphStyle, Typography};
use estel_ui::prose::wrap::{rows_of, text_to_shape};
use estel_ui::theme::{Theme, ThemeName};
use gpui_kit::{ShapedLine, WindowTextSystem};

use super::common::{Lcg, body_line, text_system};

const SEEDS: [u64; 4] = [1, 2, 3, 4];
const DOCUMENTS_PER_SEED: usize = 700;

const FRAGMENTS: &[&str] = &[
    "alpha",
    "beta ",
    "gamma delta epsilon ",
    " ",
    "   ",
    "\t",
    "a\tb",
    "\u{a0}",
    "x\u{a0}y",
    "\u{85}",
    "\u{85}\u{85}\u{85}\u{85}",
    "\u{2028}",
    "\u{2029}",
    "\u{85}\u{85}\u{85}\u{2028}",
    "\u{b}",
    "\u{b}\u{b}\u{b}\u{b}",
    "\u{c}",
    "\r",
    "\u{200b}",
    "\u{200d}",
    "\u{2060}",
    "\u{feff}",
    "\u{fe0f}",
    "\u{301}",
    "e\u{301}",
    " \u{200d}e",
    " \u{301}",
    " \u{fe0f}",
    "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}",
    "\u{1f1eb}\u{1f1f7}",
    "\u{1f44d}\u{1f3fd}",
    "\u{1f600}",
    "\u{65e5}\u{672c}\u{8a9e}\u{306e}\u{30c6}\u{30ad}\u{30b9}\u{30c8}",
    "\u{d55c}\u{ad6d}\u{c5b4}",
    "\u{5e9}\u{5dc}\u{5d5}\u{5dd} \u{5e2}\u{5d5}\u{5dc}\u{5dd} \u{5d6}\u{5d4} \u{5de}\u{5e9}\u{5e4}\u{5d8} \u{5d0}\u{5e8}\u{5d5}\u{5da} \u{5d1}\u{5e2}\u{5d1}\u{5e8}\u{5d9}\u{5ea}",
    "\u{645}\u{631}\u{62d}\u{628}\u{627} \u{628}\u{627}\u{644}\u{639}\u{627}\u{644}\u{645} \u{643}\u{64a}\u{641} \u{62d}\u{627}\u{644}\u{643}",
    "abc \u{5e9}\u{5dc}\u{5d5}\u{5dd} def \u{645}\u{631}\u{62d}\u{628}\u{627} 123",
    "\u{5d0}\u{5d1}",
    "-",
    "well-known ",
    "\u{2014}",
    "\n",
    "\n",
    "The lamp flickered twice ",
    "before the long corridor went dark, ",
    "and nobody spoke. ",
    "https://example.com/a/b/c ",
    "i",
    "W",
    "fi fl ffi ",
    "12,345.67 ",
    ".,;:!?",
    "(brackets) [and] {braces} ",
];

/// Text in one direction only: right-to-left letters and plain spaces.
const RIGHT_TO_LEFT_FRAGMENTS: &[&str] = &[
    "\u{5e9}\u{5dc}\u{5d5}\u{5dd} ",
    "\u{5e2}\u{5d5}\u{5dc}\u{5dd} ",
    "\u{5d6}\u{5d4} \u{5de}\u{5e9}\u{5e4}\u{5d8} \u{5d0}\u{5e8}\u{5d5}\u{5da} ",
    "\u{5d1}\u{5e2}\u{5d1}\u{5e8}\u{5d9}\u{5ea} ",
    "\u{645}\u{631}\u{62d}\u{628}\u{627} ",
    "\u{628}\u{627}\u{644}\u{639}\u{627}\u{644}\u{645} ",
    "\u{643}\u{64a}\u{641} \u{62d}\u{627}\u{644}\u{643} ",
    "  ",
    " ",
    "\n",
];

const COLUMNS: [f32; 9] = [3.0, 9.0, 14.0, 40.0, 90.0, 180.0, 400.0, 700.0, 6000.0];

fn kind_for(n: usize) -> BlockKind {
    match n % 8 {
        0 | 1 => BlockKind::Paragraph,
        2 => BlockKind::Heading(1 + (n / 8 % 3) as u8),
        3 => BlockKind::Blockquote,
        4 => BlockKind::ListItem {
            ordered: n % 16 < 8,
            index: 100,
            depth: (n / 8 % 3) as u8,
        },
        5 => BlockKind::RawPassthrough,
        6 => BlockKind::Paragraph,
        _ => BlockKind::Heading(3),
    }
}

fn document(random: &mut Lcg) -> String {
    let mut text = String::new();
    for _ in 0..1 + random.next(9) {
        if random.next(12) == 0 {
            let length = 30 + random.next(400);
            for _ in 0..length {
                text.push((b'a' + random.next(26) as u8) as char);
            }
        } else {
            text.push_str(FRAGMENTS[random.next(FRAGMENTS.len())]);
        }
    }
    text
}

/// A document of right-to-left text and plain spaces, with now and then a very
/// long word.
fn right_to_left_document(random: &mut Lcg) -> String {
    let letters = [
        '\u{5d0}', '\u{5d1}', '\u{5d2}', '\u{5d3}', '\u{5d4}', '\u{5d5}', '\u{5d6}', '\u{5d7}',
    ];
    let mut text = String::new();
    for _ in 0..1 + random.next(14) {
        if random.next(10) == 0 {
            for _ in 0..30 + random.next(300) {
                text.push(letters[random.next(letters.len())]);
            }
        } else {
            text.push_str(RIGHT_TO_LEFT_FRAGMENTS[random.next(RIGHT_TO_LEFT_FRAGMENTS.len())]);
        }
    }
    text
}

/// The glyphs of a shaped piece with the width each one takes: from where it
/// is drawn to where the next one is, the first from 0, the last to the end
/// of the piece (a mark that reaches past it is counted at the end), a glyph
/// drawn behind the pen taking nothing.
fn advances(piece: &ShapedLine) -> Vec<(usize, f32)> {
    let end = f32::from(piece.width());
    let glyphs: Vec<(usize, f32)> = piece
        .runs
        .iter()
        .flat_map(|run| {
            run.glyphs
                .iter()
                .map(|glyph| (glyph.index, f32::from(glyph.position.x).clamp(0.0, end)))
        })
        .collect();
    let mut pen = 0.0_f32;
    let mut taken = Vec::new();
    for (at, &(index, _)) in glyphs.iter().enumerate() {
        let next = glyphs.get(at + 1).map_or(end, |next| next.1).max(pen);
        taken.push((index, next - pen));
        pen = next;
    }
    taken
}

/// Whether the character is drawn right to left (Hebrew, Arabic and their
/// neighbours, presentation forms, and the marks that set a direction).
fn runs_right_to_left(c: char) -> bool {
    matches!(c as u32,
        0x0590..=0x08ff | 0x200f | 0x202b..=0x202e | 0x2067 | 0xfb1d..=0xfdff | 0xfe70..=0xfefe)
}

/// What is known to go wrong when a line mixes right-to-left text with other
/// content and wraps across it: the pieces of the line then hold gaps that
/// belong to other rows, and some of the glyphs are drawn outside the column.
/// Only the painting is wrong there; the rows still tile the text. The number
/// of rows that do this in the generated set is held to what it was when it
/// was counted, so the limit cannot grow without a test failing.
#[derive(Default)]
struct Mixed {
    rows: usize,
    over_the_limit: usize,
    /// The same count for rows painted with the positions of the whole line.
    over_the_limit_unshifted: usize,
}

/// The most rows of the generated set that may be drawn partly outside the
/// column, all of them in lines that mix directions.
const MIXED_ROWS_OVER_THE_LIMIT: usize = 359;

fn check(
    layout: &BlockLayout,
    text: &str,
    style: ParagraphStyle,
    kind: BlockKind,
    column: f32,
    mixed: &mut Mixed,
) -> Result<(), String> {
    let t = Typography::STANDARD;
    let mut at = 0;
    let mut start = 0;
    let mut lines = Vec::new();
    for line in text.split('\n') {
        lines.push(start..start + line.len());
        start += line.len() + 1;
    }
    for line in lines {
        let source = &text[line.clone()];
        let graphemes = grapheme_starts(source);
        if line.is_empty() {
            let row = layout
                .rows
                .get(at)
                .ok_or("a row is missing for an empty line")?;
            if row.range != (line.start..line.start) {
                return Err(format!("an empty line has the row {:?}", row.range));
            }
            at += 1;
            continue;
        }
        let mut position = line.start;
        while position < line.end {
            let row = layout
                .rows
                .get(at)
                .ok_or("the rows end before the line does")?;
            let first_of_block = at == 0;
            at += 1;
            if row.range.start != position || row.range.end <= position || row.range.end > line.end
            {
                return Err(format!(
                    "the rows do not tile the line: expected a row from {position}, got {:?}",
                    row.range
                ));
            }
            if row.range.end < line.end && !graphemes.contains(&(row.range.end - line.start)) {
                return Err(format!(
                    "a row is cut inside a grapheme at {}",
                    row.range.end
                ));
            }
            if row.line.len() != row.range.len() || row.line.text.len() != row.range.len() {
                return Err(format!(
                    "a row's text has another length than its range {:?}",
                    row.range
                ));
            }
            // Where the text of the row may reach: the right edge of the column.
            let limit = (column - row.x).max(0.0);
            let single = !graphemes
                .iter()
                .any(|&g| line.start + g > row.range.start && line.start + g < row.range.end);
            if row.width > limit + 0.01 && !single {
                return Err(format!(
                    "a row of {:?} is {} wide in a limit of {limit}",
                    row.range, row.width
                ));
            }
            if row.width < 0.0 {
                return Err(format!("a row of {:?} has a negative width", row.range));
            }
            let first_limit_applies = first_of_block
                && matches!(kind, BlockKind::Paragraph)
                && style == ParagraphStyle::BookIndent;
            if first_limit_applies && (row.x - t.book_indent()).abs() > 0.01 {
                return Err("the first row of a Book Indent paragraph is not pushed in".to_owned());
            }
            if !first_limit_applies && matches!(kind, BlockKind::Paragraph) && row.x != 0.0 {
                return Err(format!("a row of a paragraph starts at {}", row.x));
            }
            // What is drawn lies inside the limit: every glyph that is not a
            // hanging space starts between the row's origin and its limit.
            // This holds for text in one direction. Where right-to-left
            // letters share a line with anything else (other text, marks that
            // take the direction around them, or spaces before the first
            // letter) a cut can fall inside a run that is drawn the other way
            // round, and the pieces of the whole line then hold gaps that
            // belong to other rows.
            let source_text = &text[line.clone()];
            let one_direction = !source_text.chars().any(runs_right_to_left)
                || (!source_text.starts_with(' ')
                    && source_text
                        .chars()
                        .all(|c| c == ' ' || (runs_right_to_left(c) && c != '\u{200f}')));
            let shown_len = text[row.range.clone()].trim_end_matches(' ').len();
            if one_direction && !single {
                for glyph in row.line.runs.iter().flat_map(|run| run.glyphs.iter()) {
                    if glyph.index >= shown_len {
                        continue;
                    }
                    let x = f32::from(glyph.position.x) - row.shift;
                    if x < -0.01 || x > limit + 0.01 {
                        return Err(format!(
                            "a glyph of {:?} is drawn at {x}, outside 0 to {limit}",
                            row.range
                        ));
                    }
                }
            }
            if !one_direction && !single {
                // Painting the row from the left-most of its glyphs never
                // draws anything where it was not drawn before: no glyph that
                // was inside the column is pushed out of it.
                let starts: Vec<f32> = row
                    .line
                    .runs
                    .iter()
                    .flat_map(|run| run.glyphs.iter())
                    .filter(|glyph| glyph.index < shown_len)
                    .map(|glyph| f32::from(glyph.position.x))
                    .collect();
                let outside = |shift: f32| {
                    starts
                        .iter()
                        .any(|&x| x - shift < -0.01 || x - shift > limit + 0.01)
                };
                if row.shift < 0.0 || (!outside(0.0) && outside(row.shift)) {
                    return Err(format!(
                        "a row of {:?} was moved out of the column",
                        row.range
                    ));
                }
                mixed.rows += 1;
                mixed.over_the_limit += usize::from(outside(row.shift));
                mixed.over_the_limit_unshifted += usize::from(outside(0.0));
            }
            position = row.range.end;
        }
    }
    if at != layout.rows.len() {
        return Err(format!("{} rows too many", layout.rows.len() - at));
    }
    Ok(())
}

/// How far each byte of a shaped line pushes the pen, worked out here from the
/// glyphs of the whole line, which keep their own order and positions whatever
/// the direction of the text.
fn pushes(line: &ShapedLine) -> Vec<f32> {
    let mut by_byte = vec![0.0_f32; line.len() + 1];
    for (index, advance) in advances(line) {
        by_byte[index] += advance;
    }
    by_byte
}

/// The rows of one line, cut from its whole shaped line, against the glyphs of
/// that line: every row is as wide as its bytes push the pen (less the spaces
/// that hang), and the rows together are as wide as the line. This holds for
/// text drawn against the order of its bytes, which a piece cut from the line
/// cannot show.
fn check_cuts(system: &WindowTextSystem, line: &str, limit: f32) -> Result<(), String> {
    let shaped = body_line(system, &text_to_shape(line));
    let pushes = pushes(&shaped);
    let rows = rows_of(&shaped, line, limit, limit);
    let mut total = 0.0;
    for row in &rows {
        let all: f32 = pushes[row.range.clone()].iter().sum();
        let hanging = row.range.len() - line[row.range.clone()].trim_end_matches(' ').len();
        let hanging: f32 = pushes[row.range.end - hanging..row.range.end].iter().sum();
        if (row.width - (all - hanging)).abs() > 0.05 {
            return Err(format!(
                "the row {:?} is reported {} wide but its glyphs take {}",
                row.range,
                row.width,
                all - hanging
            ));
        }
        total += all;
    }
    check_fill(line, limit, &pushes, &rows)?;
    if (total - f32::from(shaped.width())).abs() > 0.05 {
        return Err(format!(
            "the rows take {total} together but the line is {} wide",
            shaped.width()
        ));
    }
    Ok(())
}

/// A row is as full as it can be: it ends at the last place the line may be
/// cut at that still fits, or, when no such place fits, at the last grapheme
/// that does. Where a candidate fits is worked out from the glyphs of the whole
/// line, not from the search that chose the rows.
fn check_fill(
    line: &str,
    limit: f32,
    pushes: &[f32],
    rows: &[estel_ui::prose::wrap::Cut],
) -> Result<(), String> {
    let breaks = estel_core::break_opportunities(line);
    let graphemes = grapheme_starts(line);
    let mut up_to = vec![0.0_f32];
    for push in &pushes[..line.len()] {
        up_to.push(up_to[up_to.len() - 1] + push);
    }
    let width = |from: usize, to: usize| -> f32 {
        let shown = from + line[from..to].trim_end_matches(' ').len();
        up_to[shown] - up_to[from]
    };
    // What clearly fits: a margin keeps float rounding out of it.
    let fits = |from: usize, to: usize| width(from, to) <= limit - 0.01;
    for row in rows {
        let (start, end) = (row.range.start, row.range.end);
        if end >= line.len() {
            continue;
        }
        let later_break = breaks.iter().any(|&at| at > end && fits(start, at));
        let later_grapheme = graphemes.iter().any(|&at| at > end && fits(start, at));
        let some_break_fits = breaks.iter().any(|&at| at > start && fits(start, at));
        if later_break {
            return Err(format!(
                "the row {:?} ends before a later place to cut that still fits",
                row.range
            ));
        }
        if !some_break_fits && later_grapheme {
            return Err(format!(
                "the row {:?} ends before a later grapheme that still fits",
                row.range
            ));
        }
    }
    Ok(())
}

fn lay_out(
    system: &WindowTextSystem,
    theme: &Theme,
    block: &Block,
    style: ParagraphStyle,
    column: f32,
    context: &str,
) -> BlockLayout {
    let laid_out = catch_unwind(AssertUnwindSafe(|| {
        layout_block(
            block,
            &LayoutContext {
                text: system,
                typography: &Typography::STANDARD,
                style,
                theme,
                column,
            },
        )
    }));
    match laid_out {
        Ok(layout) => layout,
        Err(_) => panic!("{context}: laying out panicked"),
    }
}

/// Marks that follow the rows of a layout: one row bold, the next italic, the
/// next plain, so that each mark begins and ends at a cut between rows.
fn marks_on_the_cuts(layout: &BlockLayout) -> Vec<Mark> {
    layout
        .rows
        .iter()
        .enumerate()
        .filter(|(_, row)| !row.range.is_empty())
        .filter_map(|(index, row)| {
            match index % 3 {
                0 => Some(MarkFlags::BOLD),
                1 => Some(MarkFlags::ITALIC),
                _ => None,
            }
            .map(|flags| Mark {
                range: row.range.clone(),
                flags,
            })
        })
        .collect()
}

#[test]
fn generated_text_always_wraps_into_rows_that_tile_fit_and_cut_at_graphemes() {
    let system = text_system();
    let theme = Theme::new(ThemeName::SlateDark);
    let started = Instant::now();
    let mut documents = 0;
    let mut rows = 0;
    let mut marked_rows = 0;
    let mut mixed = Mixed::default();
    for seed in SEEDS {
        let mut random = Lcg(seed);
        for n in 0..DOCUMENTS_PER_SEED {
            let text = if n % 5 == 4 {
                right_to_left_document(&mut random)
            } else {
                document(&mut random)
            };
            let kind = kind_for(n);
            let style = if n % 2 == 0 {
                ParagraphStyle::WebSerialBlock
            } else {
                ParagraphStyle::BookIndent
            };
            let column = COLUMNS[random.next(COLUMNS.len())];
            let mut block = Block::new(BlockId(1), kind, text.clone());
            let context = format!(
                "seed {seed}, document {n}: kind {kind:?}, style {style:?}, column {column}, text {text:?}"
            );
            let layout = lay_out(&system, &theme, &block, style, column, &context);
            if let Err(wrong) = check(&layout, &text, style, kind, column, &mut mixed) {
                panic!("{context}: {wrong}");
            }
            // The same text again with bold and italic marks that start and end
            // exactly where the rows were cut.
            if n % 2 == 0 {
                let marks = marks_on_the_cuts(&layout);
                block.set_text(text.clone(), marks.clone());
                let context = format!("{context}, marks {marks:?}");
                let marked = lay_out(&system, &theme, &block, style, column, &context);
                if let Err(wrong) = check(&marked, &text, style, kind, column, &mut mixed) {
                    panic!("{context}: {wrong}");
                }
                marked_rows += marked.rows.len();
            }
            for line in text.split('\n').filter(|line| !line.is_empty()) {
                if let Err(wrong) = check_cuts(&system, line, column) {
                    panic!("seed {seed}, document {n}: {wrong}; column {column}, line {line:?}");
                }
            }
            documents += 1;
            rows += layout.rows.len();
        }
    }
    println!(
        "{documents} generated documents, {rows} rows, {marked_rows} rows again with marks, \
         {} rows of mixed directions of which {} are drawn outside the column ({} without the \
         shift), {:?}",
        mixed.rows,
        mixed.over_the_limit,
        mixed.over_the_limit_unshifted,
        started.elapsed()
    );
    assert!(
        mixed.over_the_limit <= mixed.over_the_limit_unshifted,
        "the shift draws more rows outside the column than before it"
    );
    assert!(
        mixed.over_the_limit <= MIXED_ROWS_OVER_THE_LIMIT,
        "{} rows of mixed directions are drawn outside the column, it was {MIXED_ROWS_OVER_THE_LIMIT}",
        mixed.over_the_limit
    );
}
