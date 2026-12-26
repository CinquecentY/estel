//! A line in which the first glyph of the list lies right of the line's edge,
//! as Windows lists a joined family of emoji, and some of its text runs right
//! to left so that the line is cut by where its glyphs are.

use estel_ui::prose::wrap::rows_of;

use super::common::hand_made;

/// Where the lines through `text[struck]` are drawn, from the row's left edge,
/// for a list whose first glyph is at `first`: a family of emoji (three glyphs
/// of one byte), a letter, a tab, a letter, and two Hebrew letters listed from
/// left to right.
fn strikes_with_the_first_glyph_at(first: f32, struck: std::ops::Range<usize>) -> Vec<(f32, f32)> {
    let text = "👨\u{200d}👩\u{200d}👧a\tb\u{5d0}\u{5d1}";
    let glyphs = [
        (0, first),
        (0, first + 7.9),
        (0, first + 3.8),
        (18, first + 17.25),
        (19, first + 26.5),
        (20, first + 31.1),
        (23, first + 41.0),
        (21, first + 50.0),
    ];
    let list = hand_made(text, first + 60.0, &glyphs);
    let rows = rows_of(&list, text, &[struck], 6000.0, 6000.0);
    rows[0]
        .pieces
        .iter()
        .flat_map(|piece| {
            piece.strikes.iter().map(move |strike| {
                (
                    piece.x - piece.shift + strike.start,
                    piece.x - piece.shift + strike.end,
                )
            })
        })
        .collect()
}

#[test]
#[ignore = "a known fault: the lines through the text of such a row lie too far right"]
fn the_lines_through_text_do_not_depend_on_where_the_first_glyph_of_the_list_is() {
    // The text is drawn from the row's left edge whatever room the first glyph
    // has before it, and the line goes over the tab and the letter after it.
    let at_the_edge = strikes_with_the_first_glyph_at(0.0, 19..21);
    let off_the_edge = strikes_with_the_first_glyph_at(3.4, 19..21);
    assert_eq!(at_the_edge, [(26.5, 41.0)]);
    assert_eq!(off_the_edge, [(26.5, 41.0)]);
}
