//! Cutting a shaped line into rows.

use estel_ui::prose::wrap::{Cut, rows_of};
use gpui_kit::ShapedLine;

use super::common::{Cases, body_line, text_system};

/// Rows of a line whose shaped text is the text the writer wrote.
fn rows_for(line: &ShapedLine, first_limit: f32, limit: f32) -> Vec<Cut> {
    rows_of(line, &line.text, &[], first_limit, limit)
}

fn texts(rows: &[Cut]) -> Vec<&str> {
    rows.iter().map(|row| &*row.line.text).collect()
}

fn joined(rows: &[Cut]) -> String {
    rows.iter().map(|row| &*row.line.text).collect()
}

#[test]
fn rows_join_to_the_original_line_without_losing_a_byte() {
    let system = text_system();
    let text = "The lamp flickered twice before the long corridor went dark, and nobody spoke.";
    let line = body_line(&system, text);
    for limit in [90.0, 180.0, 300.0, 500.0, 2000.0] {
        let rows = rows_for(&line, limit, limit);
        assert_eq!(joined(&rows), text, "at {limit}");
        let mut at = 0;
        for row in &rows {
            assert_eq!(row.range.start, at);
            assert_eq!(row.line.text.len(), row.range.len());
            at = row.range.end;
        }
        assert_eq!(at, text.len());
    }
}

#[test]
fn no_row_is_wider_than_its_limit_unless_it_is_one_grapheme() {
    let system = text_system();
    let text = "A quiet morning on the harbour wall, with gulls and a very long unbroken \
                supercalifragilisticexpialidocious word to cut.";
    let line = body_line(&system, text);
    let limit = 160.0;
    let rows = rows_for(&line, limit, limit);
    assert!(rows.len() > 3);
    for row in &rows {
        assert!(
            row.width <= limit + 0.01,
            "{:?} is {} wide",
            row.line.text,
            row.width
        );
    }
}

#[test]
fn a_row_breaks_after_its_last_word_that_fits_and_the_spaces_hang() {
    let system = text_system();
    let line = body_line(&system, "alpha beta gamma delta");
    let alpha_beta = f32::from(body_line(&system, "alpha beta").width());
    let room = f32::from(body_line(&system, "gamma delta").width()) + 1.0;
    assert!(alpha_beta < room);
    let rows = rows_for(&line, room, room);
    assert_eq!(texts(&rows), ["alpha beta ", "gamma delta"]);
    // The space at the end of a row does not count toward its width.
    assert!((rows[0].width - alpha_beta).abs() < 0.01);
}

#[test]
fn a_hyphen_and_an_em_dash_allow_a_break() {
    let system = text_system();
    let hyphen = body_line(&system, "well-known");
    let room = f32::from(body_line(&system, "known").width()) + 1.0;
    assert_eq!(texts(&rows_for(&hyphen, room, room)), ["well-", "known"]);
    let dash = body_line(&system, "one\u{2014}two");
    let room = f32::from(body_line(&system, "one\u{2014}").width()) + 1.0;
    assert_eq!(texts(&rows_for(&dash, room, room)), ["one\u{2014}", "two"]);
}

#[test]
fn a_word_wider_than_the_row_is_cut_between_graphemes() {
    let system = text_system();
    let line = body_line(&system, "supercalifragilisticexpialidocious");
    let rows = rows_for(&line, 120.0, 120.0);
    assert!(rows.len() >= 3);
    assert_eq!(joined(&rows), "supercalifragilisticexpialidocious");
    for row in &rows {
        assert!(row.width <= 120.01);
    }
}

#[test]
fn a_limit_narrower_than_one_grapheme_still_ends_with_one_grapheme_per_row() {
    let system = text_system();
    let line = body_line(&system, "abc");
    let rows = rows_for(&line, 0.5, 0.5);
    assert_eq!(texts(&rows), ["a", "b", "c"]);
    let none = rows_for(&line, -3.0, -3.0);
    assert_eq!(texts(&none), ["a", "b", "c"]);
}

#[test]
fn the_first_row_may_have_its_own_limit() {
    let system = text_system();
    let line = body_line(&system, "alpha beta gamma delta epsilon");
    let wide = f32::from(body_line(&system, "alpha beta gamma").width());
    let narrow = wide - 24.75;
    let indented = rows_for(&line, narrow, wide + 1.0);
    let plain = rows_for(&line, wide + 1.0, wide + 1.0);
    assert!(indented[0].width <= narrow + 0.01);
    assert_eq!(plain[0].line.text.trim_end(), "alpha beta gamma");
    assert_eq!(indented[0].line.text.trim_end(), "alpha beta");
}

#[test]
fn japanese_text_is_cut_between_characters() {
    let system = text_system();
    let text = "吾輩は猫である。名前はまだ無い。どこで生れたかとんと見当がつかぬ。";
    let line = body_line(&system, text);
    let rows = rows_for(&line, 200.0, 200.0);
    assert!(rows.len() > 1);
    assert_eq!(joined(&rows), text);
    for row in &rows {
        assert!(row.width <= 200.01);
    }
}

#[test]
fn a_letter_with_its_accent_and_an_emoji_sequence_are_never_cut() {
    let system = text_system();
    let family = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}";
    let text = format!("e\u{0301}e\u{0301}e\u{0301}{family}{family}e\u{0301}");
    let line = body_line(&system, &text);
    for limit in [1.0, 5.0, 9.0, 14.0, 22.0] {
        let rows = rows_for(&line, limit, limit);
        assert_eq!(joined(&rows), text);
        for row in &rows {
            let first = row.line.text.chars().next().unwrap();
            assert_ne!(first, '\u{0301}', "a row starts inside a letter at {limit}");
            assert_ne!(first, '\u{200D}', "a row starts inside an emoji at {limit}");
        }
    }
}

#[test]
fn an_empty_line_is_one_empty_row() {
    let system = text_system();
    let line = body_line(&system, "");
    let rows = rows_for(&line, 100.0, 100.0);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].range, 0..0);
    assert_eq!(rows[0].width, 0.0);
}

#[test]
fn a_cut_row_starts_at_zero() {
    let system = text_system();
    let line = body_line(&system, "alpha beta gamma delta epsilon zeta");
    let rows = rows_for(&line, 100.0, 100.0);
    assert!(rows.len() > 2);
    for row in &rows {
        let first = row.line.x_for_index(0);
        assert_eq!(f32::from(first), 0.0);
        let whole = f32::from(row.line.x_for_index(row.line.len()));
        assert!(whole >= row.width - 0.01);
    }
}

#[test]
fn spaces_alone_do_not_make_a_row_too_wide() {
    let system = text_system();
    let line = body_line(&system, "word          ");
    let rows = rows_for(&line, 80.0, 80.0);
    assert_eq!(rows.len(), 1);
    assert!(rows[0].width < 80.0);
}

/// A line of Hebrew words, fifty-five characters.
fn hebrew() -> String {
    "\u{5e9}\u{5dc}\u{5d5}\u{5dd} \u{5e2}\u{5d5}\u{5dc}\u{5dd} \u{5d6}\u{5d4} \u{5de}\u{5e9}\u{5e4}\u{5d8} \
     \u{5d0}\u{5e8}\u{5d5}\u{5da} \u{5d1}\u{5e2}\u{5d1}\u{5e8}\u{5d9}\u{5ea} \u{5e9}\u{5dc}\u{5d5}\u{5dd} \
     \u{5e2}\u{5d5}\u{5dc}\u{5dd} \u{5d6}\u{5d4} \u{5de}\u{5e9}\u{5e4}\u{5d8}"
        .to_owned()
}

#[test]
fn right_to_left_rows_fit_their_limit_and_hold_every_byte_once() {
    let system = text_system();
    let text = hebrew();
    let line = body_line(&system, &text);
    let mut cases = Cases::new();
    for limit in [20.0, 60.0, 120.0, 200.0, 300.0] {
        cases.assert(String::new, || {
            let rows = rows_for(&line, limit, limit);
            let mut at = 0;
            for row in &rows {
                assert_eq!(row.range.start, at, "at {limit}");
                assert!(
                    row.width <= limit + 0.01 || row.range.len() <= 2,
                    "{:?} is {} wide in {limit}",
                    row.range,
                    row.width
                );
                assert!(row.width >= 0.0);
                at = row.range.end;
            }
            assert_eq!(at, text.len());
        });
    }
    cases.finish("right_to_left_rows_fit_their_limit_and_hold_every_byte_once");
}

#[test]
fn the_widths_of_right_to_left_rows_add_up_to_the_width_of_the_line() {
    let system = text_system();
    // One word without a space: every cut is between graphemes and nothing hangs.
    let text = "\u{5e9}\u{5dc}\u{5d5}\u{5dd}\u{5e2}\u{5d5}\u{5dc}\u{5dd}\u{5d6}\u{5d4}\u{5de}\u{5e9}\u{5e4}\u{5d8}";
    let line = body_line(&system, text);
    let whole = f32::from(line.width());
    let mut cases = Cases::new();
    for limit in [8.0, 20.0, 45.0, 90.0] {
        cases.assert(String::new, || {
            let rows = rows_for(&line, limit, limit);
            assert!(rows.len() > 1, "at {limit}");
            let total: f32 = rows.iter().map(|row| row.width).sum();
            assert!(
                (total - whole).abs() < 0.05,
                "{total} against {whole} at {limit}"
            );
        });
    }
    cases.finish("the_widths_of_right_to_left_rows_add_up_to_the_width_of_the_line");
}

#[test]
fn a_break_is_never_taken_inside_a_grapheme_cluster() {
    let system = text_system();
    // The line-breaking rules allow a break after the space even though a
    // joiner, a variation selector or an accent follows it.
    let mut cases = Cases::new();
    for text in [
        "- \u{200d}e",
        "wide wide wide \u{fe0f}more words here",
        "some words \u{301}after an accent and more words",
        "a \u{200d}b \u{200d}c \u{200d}d \u{200d}e \u{200d}f \u{200d}g",
    ] {
        let line = body_line(&system, text);
        let graphemes = estel_core::grapheme_starts(text);
        for limit in [1.0, 5.0, 12.0, 30.0, 60.0, 90.0] {
            cases.assert(String::new, || {
                for row in rows_for(&line, limit, limit) {
                    assert!(
                        row.range.end == text.len() || graphemes.contains(&row.range.end),
                        "{text:?} is cut inside a cluster at {} in {limit}",
                        row.range.end
                    );
                }
            });
        }
    }
    cases.finish("a_break_is_never_taken_inside_a_grapheme_cluster");
}

#[test]
fn separator_characters_that_the_shaper_gives_no_layout_for_are_still_cut() {
    let system = text_system();
    let mut cases = Cases::new();
    for text in [
        "\u{85}\u{85}\u{85}\u{85}",
        "x\u{85}\u{85}\u{85}\u{85}y",
        "\u{85}\u{85}\u{85}\u{2028}",
        "\u{b}\u{b}\u{b}\u{b}",
        "\u{c}\u{c}\u{c}\u{c}\u{c}",
        "a\r\r\r\rb",
        "\u{2028}\u{2029}\u{2028}\u{2029}\u{2028}",
    ] {
        let shaped = estel_ui::prose::wrap::text_to_shape(text);
        cases.assert(String::new, || {
            assert_eq!(
                shaped.len(),
                text.len(),
                "{text:?} changes length when shaped"
            );
        });
        let line = body_line(&system, &shaped);
        for limit in [3.0, 40.0, 4000.0] {
            cases.assert(String::new, || {
                let rows = rows_of(&line, text, &[], limit, limit);
                assert_eq!(
                    rows.first().map(|row| row.range.start),
                    Some(0),
                    "{text:?} at {limit}"
                );
                assert_eq!(
                    rows.last().map(|row| row.range.end),
                    Some(text.len()),
                    "{text:?} at {limit}"
                );
            });
        }
    }
    cases.finish("separator_characters_that_the_shaper_gives_no_layout_for_are_still_cut");
}

#[test]
fn a_layout_that_does_not_cover_the_text_is_still_cut() {
    let system = text_system();
    let text = "a line the shaper could not lay out";
    let line = body_line(&system, "").with_len(0);
    let rows = rows_of(&line, text, &[], 30.0, 30.0);
    assert_eq!(rows.last().map(|row| row.range.end), Some(text.len()));
    assert!(
        rows.windows(2)
            .all(|pair| pair[0].range.end == pair[1].range.start)
    );
}
