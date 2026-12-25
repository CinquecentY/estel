//! Cutting a shaped line into rows.

use estel_ui::prose::wrap::{Cut, rows_of};

use super::common::{body_line, text_system};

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
        let rows = rows_of(&line, limit, limit);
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
    let rows = rows_of(&line, limit, limit);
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
    let rows = rows_of(&line, room, room);
    assert_eq!(texts(&rows), ["alpha beta ", "gamma delta"]);
    // The space at the end of a row does not count toward its width.
    assert!((rows[0].width - alpha_beta).abs() < 0.01);
}

#[test]
fn a_hyphen_and_an_em_dash_allow_a_break() {
    let system = text_system();
    let hyphen = body_line(&system, "well-known");
    let room = f32::from(body_line(&system, "known").width()) + 1.0;
    assert_eq!(texts(&rows_of(&hyphen, room, room)), ["well-", "known"]);
    let dash = body_line(&system, "one\u{2014}two");
    let room = f32::from(body_line(&system, "one\u{2014}").width()) + 1.0;
    assert_eq!(texts(&rows_of(&dash, room, room)), ["one\u{2014}", "two"]);
}

#[test]
fn a_word_wider_than_the_row_is_cut_between_graphemes() {
    let system = text_system();
    let line = body_line(&system, "supercalifragilisticexpialidocious");
    let rows = rows_of(&line, 120.0, 120.0);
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
    let rows = rows_of(&line, 0.5, 0.5);
    assert_eq!(texts(&rows), ["a", "b", "c"]);
    let none = rows_of(&line, -3.0, -3.0);
    assert_eq!(texts(&none), ["a", "b", "c"]);
}

#[test]
fn the_first_row_may_have_its_own_limit() {
    let system = text_system();
    let line = body_line(&system, "alpha beta gamma delta epsilon");
    let wide = f32::from(body_line(&system, "alpha beta gamma").width());
    let narrow = wide - 24.75;
    let indented = rows_of(&line, narrow, wide + 1.0);
    let plain = rows_of(&line, wide + 1.0, wide + 1.0);
    assert!(indented[0].width <= narrow + 0.01);
    assert_eq!(plain[0].line.text.trim_end(), "alpha beta gamma");
    assert_eq!(indented[0].line.text.trim_end(), "alpha beta");
}

#[test]
fn japanese_text_is_cut_between_characters() {
    let system = text_system();
    let text = "吾輩は猫である。名前はまだ無い。どこで生れたかとんと見当がつかぬ。";
    let line = body_line(&system, text);
    let rows = rows_of(&line, 200.0, 200.0);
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
        let rows = rows_of(&line, limit, limit);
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
    let rows = rows_of(&line, 100.0, 100.0);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].range, 0..0);
    assert_eq!(rows[0].width, 0.0);
}

#[test]
fn a_cut_row_starts_at_zero() {
    let system = text_system();
    let line = body_line(&system, "alpha beta gamma delta epsilon zeta");
    let rows = rows_of(&line, 100.0, 100.0);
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
    let rows = rows_of(&line, 80.0, 80.0);
    assert_eq!(rows.len(), 1);
    assert!(rows[0].width < 80.0);
}
