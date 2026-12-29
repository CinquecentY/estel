//! The caret in a window: where it starts, how the keys move it across
//! blocks and scenes, how the page keeps it in view, and what a resize, a
//! style switch or the wheel leave alone.

use estel_ui::prose::caret::pos_of;
use estel_ui::prose::typography::{ParagraphStyle, Typography};
use estel_ui::theme::ThemeName;
use estel_ui::{SetParagraphStyle, SetTheme};
use gpui_kit::test::TestWindowExt;
use gpui_kit::{ScrollDelta, point, px};

use super::common::activate;
use super::page::Page;

const T: Typography = Typography::STANDARD;

pub fn scenes() -> Vec<(String, String)> {
    vec![
        (
            "a.md".into(),
            "# Title\n\nFirst paragraph, with \"quotes\" and a dash \u{2014} too.\n\nSecond one.\n"
                .into(),
        ),
        (
            "b.md".into(),
            "Scene two opens.\n\n---\n\nAfter the break.\n".into(),
        ),
        ("c.md".into(), "Last scene.\n".into()),
    ]
}

pub fn open(files: &[(String, String)]) -> Page {
    Page::open(files, ThemeName::SlateDark, ParagraphStyle::WebSerialBlock)
}

/// The two ends of the selection as places of the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ends {
    pub anchor: (usize, usize, usize),
    pub head: (usize, usize, usize),
}

pub fn ends(page: &Page) -> Ends {
    page.view.read_with(&page.cx, |window, cx| {
        let prose = window.prose().read(cx);
        let session = window.session().read(cx);
        let selection = prose.selection().expect("a selection");
        let slots = prose.page().slots();
        let at = |place| {
            let pos = pos_of(session, slots, place).expect("a place on the page");
            (pos.scene, pos.block, pos.byte)
        };
        Ends {
            anchor: at(&selection.anchor),
            head: at(&selection.head),
        }
    })
}

pub fn head(page: &Page) -> (usize, usize, usize) {
    ends(page).head
}

pub fn key(page: &mut Page, keys: &str) {
    for one in keys.split(' ') {
        page.with_window(|window, cx| window.press(one, cx));
    }
}

fn goal(page: &Page) -> Option<f32> {
    page.view
        .read_with(&page.cx, |window, cx| window.prose().read(cx).goal_x())
}

pub fn scroll_top(page: &Page) -> f64 {
    page.view.read_with(&page.cx, |window, cx| {
        window.prose().read(cx).page().scroll_top()
    })
}

/// The screen row of the head: its top and height, when it is on screen.
pub fn head_row(page: &Page) -> Option<(f32, f32)> {
    let (scene, block, byte) = head(page);
    page.view.read_with(&page.cx, |window, cx| {
        window
            .prose()
            .read(cx)
            .rows()
            .iter()
            .filter(|row| row.scene == scene && row.block == Some(block))
            .find(|row| row.range.start <= byte && byte <= row.range.end)
            .map(|row| (row.y, row.height))
    })
}

#[test]
fn the_page_starts_with_the_caret_at_its_first_place_and_the_keyboard_on_the_page() {
    let mut page = open(&scenes());
    activate(&mut page);
    assert_eq!(
        ends(&page),
        Ends {
            anchor: (0, 0, 0),
            head: (0, 0, 0)
        }
    );
    page.view.read_with(&page.cx, |window, cx| {
        let prose = window.prose().read(cx);
        assert!(prose.caret_shown(), "the caret shows at once");
    });
}

#[test]
fn right_and_left_pass_a_letter_with_its_accent_and_a_joined_emoji_as_one_character() {
    let family = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}";
    let text = format!("ae\u{301}{family}b\n");
    let mut page = open(&[("a.md".into(), text)]);
    let steps: Vec<usize> = (0..4)
        .map(|_| {
            key(&mut page, "right");
            head(&page).2
        })
        .collect();
    assert_eq!(steps, [1, 4, 4 + family.len(), 5 + family.len()]);
    key(&mut page, "left left");
    assert_eq!(head(&page).2, 4);
}

#[test]
fn right_at_the_end_of_a_block_and_a_scene_goes_to_the_start_of_the_next() {
    let mut page = open(&scenes());
    key(&mut page, "ctrl-down ctrl-down");
    assert_eq!(head(&page), (0, 2, 0));
    key(&mut page, "end");
    assert_eq!(head(&page), (0, 2, 11));
    key(&mut page, "right");
    assert_eq!(head(&page), (1, 0, 0));
    key(&mut page, "left");
    assert_eq!(head(&page), (0, 2, 11));
}

#[test]
fn the_word_keys_stop_at_word_ends_and_starts_and_pass_quotes_and_dashes() {
    let mut page = open(&scenes());
    key(&mut page, "ctrl-down");
    let text = "First paragraph, with \"quotes\" and a dash \u{2014} too.";
    let end_of = |after: &str, word: &str| {
        let from = text.find(after).expect("a place in the text") + after.len();
        from + text[from..].find(word).expect("a word of the text") + word.len()
    };
    let stops: Vec<usize> = (0..8)
        .map(|_| {
            key(&mut page, "ctrl-right");
            head(&page).2
        })
        .collect();
    let expected = [
        end_of("", "First"),
        end_of("First ", "paragraph"),
        end_of("paragraph, ", "with"),
        end_of("with \"", "quotes"),
        end_of("quotes\" ", "and"),
        end_of("and ", "a"),
        end_of("a ", "dash"),
        end_of("dash \u{2014} ", "too"),
    ];
    assert_eq!(stops, expected);
    // Back, it stops at the starts, and the dash is not a stop of its own.
    key(&mut page, "ctrl-left ctrl-left");
    assert_eq!(&text[head(&page).2..head(&page).2 + 4], "dash");
    key(&mut page, "ctrl-left");
    assert_eq!(&text[head(&page).2..head(&page).2 + 1], "a");
}

#[test]
fn ctrl_home_and_ctrl_end_go_to_the_scene_edge_and_then_the_page_edge() {
    let mut page = open(&scenes());
    key(
        &mut page,
        "ctrl-down ctrl-down ctrl-down ctrl-down right right",
    );
    assert_eq!(head(&page).0, 1);
    key(&mut page, "ctrl-home");
    assert_eq!(head(&page), (1, 0, 0));
    key(&mut page, "ctrl-home");
    assert_eq!(head(&page), (0, 0, 0));
    key(&mut page, "ctrl-home");
    assert_eq!(head(&page), (0, 0, 0));
    key(&mut page, "ctrl-end");
    assert_eq!(head(&page), (0, 2, 11));
    key(&mut page, "ctrl-end");
    assert_eq!(head(&page), (2, 0, 11));
    key(&mut page, "ctrl-end");
    assert_eq!(head(&page), (2, 0, 11));
}

#[test]
fn paragraph_keys_go_to_block_starts_then_the_end_of_the_page() {
    let mut page = open(&scenes());
    key(&mut page, "ctrl-down");
    assert_eq!(head(&page), (0, 1, 0));
    key(&mut page, "right right ctrl-up");
    assert_eq!(head(&page), (0, 1, 0));
    key(&mut page, "ctrl-up");
    assert_eq!(head(&page), (0, 0, 0));
    key(&mut page, "ctrl-end");
    key(&mut page, "ctrl-end");
    key(&mut page, "ctrl-up");
    assert_eq!(head(&page), (2, 0, 0));
    key(&mut page, "ctrl-down");
    assert_eq!(head(&page), (2, 0, 11));
    key(&mut page, "ctrl-down");
    assert_eq!(head(&page), (2, 0, 11));
}

#[test]
fn up_and_down_keep_their_column_through_a_short_row() {
    let files = vec![(
        "a.md".to_owned(),
        "A long first paragraph of words to be on the line.\n\nHi.\n\nA long first paragraph, and other words for the last line.\n".to_owned(),
    )];
    let mut page = open(&files);
    key(&mut page, "ctrl-right ctrl-right ctrl-right ctrl-right");
    let byte = head(&page).2;
    assert!(byte > 10);
    key(&mut page, "down");
    assert_eq!(head(&page), (0, 1, 3), "the short row's end");
    assert!(goal(&page).is_some());
    key(&mut page, "down");
    assert_eq!(head(&page).1, 2);
    assert_eq!(head(&page).2, byte, "the column came back");
    key(&mut page, "left");
    assert_eq!(goal(&page), None);
}

#[test]
fn home_and_end_stay_in_the_wrapped_row_they_are_in() {
    let long = "word ".repeat(60);
    let mut page = open(&[("a.md".into(), format!("{long}\n"))]);
    // Down to the second row, then End and Home.
    key(&mut page, "down");
    let rows: Vec<std::ops::Range<usize>> = page.view.read_with(&page.cx, |window, cx| {
        window
            .prose()
            .read(cx)
            .rows()
            .iter()
            .map(|row| row.range.clone())
            .collect()
    });
    assert!(rows.len() > 2);
    key(&mut page, "end");
    assert_eq!(head(&page).2, rows[1].end, "the end of the second row");
    key(&mut page, "home");
    assert_eq!(head(&page).2, rows[1].start);
    key(&mut page, "up");
    assert!(rows[0].contains(&head(&page).2));
}

#[test]
fn up_on_the_first_row_and_down_on_the_last_do_nothing() {
    let mut page = open(&scenes());
    let top = scroll_top(&page);
    for k in [
        "up",
        "pageup",
        "left",
        "ctrl-left",
        "ctrl-up",
        "home",
        "ctrl-home",
    ] {
        key(&mut page, k);
        assert_eq!(head(&page), (0, 0, 0), "{k}");
    }
    assert_eq!(scroll_top(&page), top);
    key(&mut page, "ctrl-end ctrl-end");
    let end = head(&page);
    for k in [
        "down",
        "pagedown",
        "right",
        "ctrl-right",
        "ctrl-down",
        "end",
        "ctrl-end",
    ] {
        key(&mut page, k);
        assert_eq!(head(&page), end, "{k}");
    }
}

#[test]
fn ctrl_home_and_ctrl_end_bring_the_page_edge_back_when_the_caret_is_there_already() {
    let mut page = open(&tall(4));
    assert_eq!(head(&page), (0, 0, 0));
    let wheel = |page: &mut Page, by: f32| {
        page.with_window(|window, cx| {
            window.scroll(
                "prose-editor",
                ScrollDelta::Pixels(point(px(0.0), px(by))),
                cx,
            );
        });
    };
    wheel(&mut page, -4000.0);
    assert!(head_row(&page).is_none(), "the wheel took the caret away");
    key(&mut page, "ctrl-home");
    assert_eq!(head(&page), (0, 0, 0));
    assert_eq!(scroll_top(&page), 0.0);
    key(&mut page, "ctrl-end ctrl-end");
    let end = head(&page);
    assert!(head_row(&page).is_some());
    wheel(&mut page, 4000.0);
    assert!(head_row(&page).is_none(), "the wheel took the caret away");
    key(&mut page, "ctrl-end");
    assert_eq!(head(&page), end);
    assert!(head_row(&page).is_some(), "the end is shown again");
}

#[test]
fn shift_keeps_the_anchor_and_every_caret_key_extends() {
    let mut page = open(&scenes());
    key(&mut page, "shift-right shift-right shift-right");
    assert_eq!(
        ends(&page),
        Ends {
            anchor: (0, 0, 0),
            head: (0, 0, 3)
        }
    );
    key(&mut page, "shift-down");
    assert_eq!(ends(&page).anchor, (0, 0, 0));
    assert_eq!(ends(&page).head.1, 1);
    key(&mut page, "shift-ctrl-end");
    assert_eq!(ends(&page).anchor, (0, 0, 0));
    assert_eq!(ends(&page).head.0, 0);
    // Left collapses a selection to its start without moving anything else.
    key(&mut page, "left");
    assert_eq!(ends(&page).anchor, ends(&page).head);
    assert_eq!(head(&page), (0, 0, 0));
}

#[test]
fn page_keys_cross_scenes_and_keep_the_caret_where_it_was_on_the_screen() {
    let files: Vec<(String, String)> = (0..4)
        .map(|scene| {
            let mut text = String::new();
            for paragraph in 0..30 {
                text.push_str(&format!(
                    "Scene {scene} paragraph {paragraph} has words enough to fill a few rows of \
                     the column when it is set at the size of the body text on this page.\n\n"
                ));
            }
            (format!("s{scene}.md"), text)
        })
        .collect();
    let mut page = open(&files);
    key(&mut page, "down down down down");
    let (y, height) = head_row(&page).expect("on screen");
    let before = head(&page);
    key(&mut page, "pagedown");
    let after = head(&page);
    assert!(after > before);
    let (now, _) = head_row(&page).expect("on screen");
    assert!((now - y).abs() <= height, "{now} against {y}");
    key(&mut page, "pageup");
    let (back, _) = head_row(&page).expect("on screen");
    assert!((back - y).abs() <= height);
    assert!(head(&page).0 == before.0);
    // Many page keys cross into later scenes.
    for _ in 0..40 {
        key(&mut page, "pagedown");
    }
    assert!(head(&page).0 >= 2, "{:?}", head(&page));
    assert!(head_row(&page).is_some());
}

#[test]
fn a_move_that_leaves_the_view_brings_it_back_with_a_line_to_spare() {
    let files = vec![(
        "a.md".to_owned(),
        (0..60)
            .map(|n| format!("Paragraph {n} of the long scene.\n\n"))
            .collect::<String>(),
    )];
    let mut page = open(&files);
    let pane = 1080.0_f32;
    for _ in 0..40 {
        key(&mut page, "down");
        let (y, row) = head_row(&page).expect("the caret stays on screen");
        assert!(y >= 0.0 && y + row <= pane, "{y}");
    }
    let (y, row) = head_row(&page).expect("on screen");
    assert!(
        y + row <= pane - T.caret_margin() + 0.5,
        "a line is left below the caret: {y}"
    );
    // And back up.
    for _ in 0..80 {
        key(&mut page, "up");
    }
    let (y, _) = head_row(&page).expect("on screen");
    assert!(y >= T.caret_margin() - 0.5, "a line is left above: {y}");
}

#[test]
fn a_caret_far_away_is_brought_into_view_in_one_move() {
    let files: Vec<(String, String)> = (0..30)
        .map(|scene| {
            let text: String = (0..20)
                .map(|n| format!("Scene {scene} paragraph {n} of text that goes on.\n\n"))
                .collect();
            (format!("s{scene:02}.md"), text)
        })
        .collect();
    let mut page = open(&files);
    key(&mut page, "ctrl-end");
    assert!(head_row(&page).is_some(), "the end of the page is shown");
    key(&mut page, "ctrl-home ctrl-home");
    assert_eq!(head(&page), (0, 0, 0));
    assert!(head_row(&page).is_some());
    assert_eq!(scroll_top(&page), 0.0);
}

#[test]
fn the_wheel_never_moves_the_caret_and_the_next_key_moves_from_where_it_was() {
    let files: Vec<(String, String)> = (0..6)
        .map(|scene| {
            let text: String = (0..30)
                .map(|n| format!("Scene {scene} paragraph {n} has words enough for a few rows of the column.\n\n"))
                .collect();
            (format!("s{scene}.md"), text)
        })
        .collect();
    let mut page = open(&files);
    key(&mut page, "down down right right");
    let before = ends(&page);
    for delta in [-5000.0_f32, 5000.0, -300.0, 12000.0, -12000.0] {
        page.with_window(|window, cx| {
            window.scroll(
                "prose-editor",
                ScrollDelta::Pixels(point(px(0.0), px(delta))),
                cx,
            );
        });
        assert_eq!(ends(&page), before, "after a wheel of {delta}");
    }
    page.with_window(|window, cx| {
        window.scroll(
            "prose-editor",
            ScrollDelta::Pixels(point(px(0.0), px(-9000.0))),
            cx,
        );
    });
    let away = scroll_top(&page);
    key(&mut page, "right");
    assert_eq!(
        head(&page),
        (before.head.0, before.head.1, before.head.2 + 1)
    );
    assert!(head_row(&page).is_some(), "the key brought it back");
    assert!(scroll_top(&page) != away);
}

#[test]
fn a_resize_a_style_switch_and_a_theme_switch_leave_the_places_alone() {
    let mut page = open(&scenes());
    key(&mut page, "ctrl-down right right shift-right shift-right");
    let before = ends(&page);
    page.resize(500.0, 700.0);
    assert_eq!(ends(&page), before);
    let handle = page.handle;
    page.cx
        .dispatch_action(handle, SetParagraphStyle(ParagraphStyle::BookIndent));
    page.frame();
    assert_eq!(ends(&page), before);
    let handle = page.handle;
    page.cx
        .dispatch_action(handle, SetTheme(ThemeName::WarmLight));
    page.frame();
    assert_eq!(ends(&page), before);
}

#[test]
fn a_new_column_or_style_forgets_the_column_a_vertical_move_was_keeping() {
    let mut page = open(&scenes());
    key(&mut page, "ctrl-down right right right down");
    assert!(goal(&page).is_some());
    page.resize(500.0, 700.0);
    assert_eq!(goal(&page), None);
    key(&mut page, "up");
    assert!(goal(&page).is_some());
    let handle = page.handle;
    page.cx
        .dispatch_action(handle, SetParagraphStyle(ParagraphStyle::BookIndent));
    page.frame();
    assert_eq!(goal(&page), None);
}

#[test]
fn caret_keys_change_nothing_in_the_documents() {
    let mut page = open(&scenes());
    let revisions = |page: &Page| -> Vec<Vec<(u64, String)>> {
        page.view.read_with(&page.cx, |window, cx| {
            let session = window.session().read(cx);
            session
                .store()
                .ids()
                .iter()
                .map(|&id| {
                    session
                        .store()
                        .get(id)
                        .expect("an open scene")
                        .doc
                        .blocks
                        .iter()
                        .map(|block| (block.rev(), block.text().to_owned()))
                        .collect()
                })
                .collect()
        })
    };
    let before = revisions(&page);
    key(
        &mut page,
        "right down shift-ctrl-end ctrl-a ctrl-c left ctrl-home pagedown pageup",
    );
    assert_eq!(revisions(&page), before);
}

#[test]
fn a_press_on_a_key_the_page_does_not_bind_leaves_the_caret_alone() {
    let mut page = open(&scenes());
    key(&mut page, "right right");
    let before = ends(&page);
    for k in ["escape", "ctrl-v", "ctrl-k"] {
        key(&mut page, k);
        assert_eq!(ends(&page), before, "{k}");
    }
}

fn tall(count: usize) -> Vec<(String, String)> {
    (0..count)
        .map(|scene| {
            let mut text = String::new();
            for paragraph in 0..40 {
                let words = 3 + (paragraph * 7 + scene * 5) % 41;
                text.push_str(&format!("Scene {scene} paragraph {paragraph}:"));
                for word in 0..words {
                    text.push_str(&format!(" word{}", word * 13 % 97));
                }
                text.push_str("\n\n");
            }
            (format!("v{scene:02}.md"), text)
        })
        .collect()
}

#[test]
fn a_style_switch_and_a_resize_keep_the_row_of_the_caret_where_it_was_on_the_screen() {
    let mut page = open(&tall(4));
    // Put the caret in the middle of the screen, in the second scene.
    for _ in 0..60 {
        key(&mut page, "pagedown");
    }
    let (before, _) = head_row(&page).expect("the caret row is on the screen");
    let at = head(&page);
    let handle = page.handle;
    page.cx
        .dispatch_action(handle, SetParagraphStyle(ParagraphStyle::BookIndent));
    page.frame();
    assert_eq!(head(&page), at);
    let (after, height) = head_row(&page).expect("still on the screen");
    assert!((after - before).abs() <= height, "{before} then {after}");
    let (before, _) = head_row(&page).expect("on the screen");
    page.resize(700.0, 1080.0);
    assert_eq!(head(&page), at);
    let (after, height) = head_row(&page).expect("the caret row is still shown");
    assert!(
        (after - before).abs() <= 2.0 * height,
        "{before} then {after}"
    );
}

#[test]
fn the_page_keeps_the_row_of_the_caret_in_view_when_the_wheel_has_scrolled_it_away_and_a_resize_comes()
 {
    let mut page = open(&tall(4));
    key(&mut page, "down down down");
    page.with_window(|window, cx| {
        window.scroll(
            "prose-editor",
            ScrollDelta::Pixels(point(px(0.0), px(-4000.0))),
            cx,
        );
    });
    let place = head(&page);
    page.resize(900.0, 700.0);
    assert_eq!(head(&page), place, "a resize moves no place");
}

#[test]
fn the_layouts_a_move_made_are_the_ones_the_next_frame_draws_with() {
    let mut page = open(&scenes());
    let kept = |page: &Page| {
        page.view.read_with(&page.cx, |window, cx| {
            window.prose().read(cx).cached_layouts()
        })
    };
    key(&mut page, "down down end ctrl-down shift-right");
    let moved = kept(&page);
    assert!(!moved.is_empty());
    page.frame();
    page.frame();
    let drawn = kept(&page);
    assert_eq!(moved.len(), drawn.len());
    for layout in &moved {
        assert!(
            drawn.iter().any(|kept| std::rc::Rc::ptr_eq(kept, layout)),
            "a frame laid a block out again"
        );
    }
}
