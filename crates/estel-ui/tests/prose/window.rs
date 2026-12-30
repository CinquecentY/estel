//! The page in a window: where its rows are, what the editor node says about
//! them, how the wheel moves it and when the focus ring is asked for.

use std::rc::Rc;

use estel_ui::prose::frame::RowGeometry;
use estel_ui::prose::layout::RowKind;
use estel_ui::prose::typography::{ParagraphStyle, Typography};
use estel_ui::theme::{Theme, ThemeName, Token};
use estel_ui::{SetParagraphStyle, SetTheme};
use gpui_kit::test::TestWindowExt;
use gpui_kit::{
    AppContext, Hsla, Role, ScrollDelta, TestAppContext, VisualTestContext, font, point, px,
};

use super::common::activate;
use super::page::{PANE_LEFT, PANE_TOP, Page};

const T: Typography = Typography::STANDARD;

/// The width of the window the headless platform opens, in logical pixels,
/// at its scale factor of 2.
const WINDOW_WIDTH: f32 = 1536.0;
const WINDOW_HEIGHT: f32 = 1080.0;

fn three_scenes() -> Vec<(String, String)> {
    vec![
        (
            "a.md".into(),
            "# Opening\n\nThe first scene begins here.\n".into(),
        ),
        ("b.md".into(), "The second scene follows it.\n".into()),
        ("c.md".into(), "And the third scene ends the page.\n".into()),
    ]
}

/// Scenes with enough paragraphs to be much taller than the window.
fn tall_scenes(count: usize) -> Vec<(String, String)> {
    (0..count)
        .map(|scene| {
            let mut text = String::new();
            for paragraph in 0..40 {
                text.push_str(&format!(
                    "Scene {scene} paragraph {paragraph} has words enough to fill a few rows of \
                     the column when it is set at the size of the body text on this page.\n\n"
                ));
            }
            (format!("s{scene:02}.md"), text)
        })
        .collect()
}

/// Scenes of paragraphs of every length from one row to many, so a change of
/// the column or the style changes how many rows a paragraph has.
fn varied_scenes(count: usize) -> Vec<(String, String)> {
    (0..count)
        .map(|scene| {
            let mut text = String::new();
            for paragraph in 0..60 {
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

fn open(files: &[(String, String)]) -> Page {
    Page::open(files, ThemeName::SlateDark, ParagraphStyle::WebSerialBlock)
}

fn body_advance(page: &mut Page) -> f32 {
    page.with_window(|window, _| {
        let text = window.text_system();
        text.ch_advance(text.resolve_font(&font("Merriweather")), px(T.body_size))
            .map(f32::from)
            .expect("the body font has an advance")
    })
}

fn scroll_top(page: &Page) -> f64 {
    page.view.read_with(&page.cx, |window, cx| {
        window.prose().read(cx).page().scroll_top()
    })
}

fn wheel(page: &mut Page, y: f32) {
    page.with_window(|window, cx| {
        window.scroll(
            "prose-editor",
            ScrollDelta::Pixels(point(px(0.0), px(y))),
            cx,
        );
    });
}

#[test]
fn the_rows_of_the_scenes_come_in_the_order_of_the_scenes() {
    let page = open(&three_scenes());
    assert_eq!(
        page.rows_text(),
        "Opening\nThe first scene begins here.\n02. b\nThe second scene follows it.\n\
         03. c\nAnd the third scene ends the page."
    );
}

#[test]
fn the_column_is_sixty_six_characters_wide_and_centred_under_the_padding() {
    let mut page = open(&three_scenes());
    let advance = body_advance(&mut page);
    let left = (WINDOW_WIDTH - 66.0 * advance) / 2.0;
    let rows = page.rows();
    assert!(
        (rows[0].0 - left).abs() < 0.01,
        "{} against {left}",
        rows[0].0
    );
    // A page of the whole story starts with the story's opening, at the
    // padding, and the first row is below it.
    let openings = page.openings();
    assert_eq!(openings[0].0, 40.0, "the opening starts at the padding");
    assert!(rows[0].1 > openings[0].0 + openings[0].1);
}

#[test]
fn a_window_narrower_than_the_column_keeps_the_padding_at_both_sides() {
    let mut page = open(&three_scenes());
    page.resize(400.0, 600.0);
    let rows = page.rows();
    assert!(rows.iter().all(|row| row.0 == 40.0), "{rows:?}");
}

#[test]
fn the_editor_node_names_the_folder_and_holds_the_visible_rows() {
    let mut page = open(&three_scenes());
    let folder = page
        .folder
        .path()
        .file_name()
        .expect("a folder name")
        .to_string_lossy()
        .into_owned();
    let rows = page.rows_text();
    page.with_window(|window, _| {
        let editor = window.find("prose-editor");
        assert_eq!(editor.role(), Some(Role::MultilineTextInput));
        assert_eq!(editor.label(), Some(folder.as_str()));
        assert_eq!(editor.value(), Some(rows.as_str()));
        assert!(editor.visible());
        let bounds = editor.bounds();
        assert_eq!(f32::from(bounds.size.width), WINDOW_WIDTH);
        assert_eq!(f32::from(bounds.size.height), WINDOW_HEIGHT);
        assert_eq!(
            f32::from(bounds.origin.x),
            PANE_LEFT,
            "the page is right of the rail and the dock"
        );
        assert_eq!(
            f32::from(bounds.origin.y),
            PANE_TOP,
            "the page is under the title bar"
        );
    });
}

#[test]
fn the_text_the_test_support_sees_is_the_value_of_the_node() {
    let mut page = open(&three_scenes());
    let rows = page.rows_text();
    page.with_window(|window, _| {
        let texts: Vec<String> = gpui_kit::base::test_support::texts(window)
            .iter()
            .map(|text| text.text().to_string())
            .collect();
        assert_eq!(texts, std::slice::from_ref(&rows));
    });
}

#[test]
fn a_screen_reader_finds_one_run_for_every_visible_row() {
    let mut page = open(&three_scenes());
    VisualTestContext::from_window(page.handle, &page.cx).simulate_accessibility_activation();
    let tree = page.with_window(|window, _| window.debug_a11y_tree_json().unwrap_or_default());
    let runs: Vec<&str> = tree
        .split("\"role\": \"TextRun\"")
        .skip(1)
        .map(|node| {
            let value = node.split("\"value\": \"").nth(1).expect("a value");
            value.split('"').next().expect("a closing quote")
        })
        .collect();
    // The node itself, as a screen reader gets it, not as the test support
    // reports it.
    let folder = page
        .folder
        .path()
        .file_name()
        .expect("a folder name")
        .to_string_lossy()
        .into_owned();
    assert!(tree.contains("\"role\": \"MultilineTextInput\""));
    assert!(tree.contains(&format!("\"label\": \"{folder}\"")));
    assert!(tree.contains("\"value\": \"Opening\\nThe first scene begins here.\\n02. b\\n"));
    let rows = page.rows();
    assert_eq!(runs.len(), rows.len(), "one run to a row");
    for (run, row) in runs.iter().zip(&rows) {
        assert_eq!(run.trim_end_matches("\\n"), row.3);
    }
}

#[test]
fn the_wheel_moves_the_page_by_what_it_turned_and_stops_at_the_ends() {
    let mut page = open(&tall_scenes(3));
    assert_eq!(scroll_top(&page), 0.0);
    wheel(&mut page, -120.0);
    assert_eq!(
        scroll_top(&page),
        120.0,
        "a wheel turned down moves the page down"
    );
    wheel(&mut page, 50.0);
    assert_eq!(scroll_top(&page), 70.0);
    wheel(&mut page, 500.0);
    assert_eq!(scroll_top(&page), 0.0, "the top stops it");
    // Measuring the last scenes can move the end, so go there until it stays.
    for _ in 0..8 {
        wheel(&mut page, -1.0e7);
    }
    let end = scroll_top(&page);
    wheel(&mut page, -120.0);
    assert_eq!(scroll_top(&page), end, "the bottom stops it");
    let last = page.rows().last().cloned().expect("a last row");
    assert!(
        last.1 + last.2 <= WINDOW_HEIGHT - 40.0 + 0.5,
        "the last row ends above the bottom padding: {last:?}"
    );
}

#[test]
fn a_frame_at_the_same_place_keeps_what_it_held_and_draws_the_same() {
    let mut page = open(&three_scenes());
    let kept = |page: &Page| {
        page.view.read_with(&page.cx, |window, cx| {
            window.prose().read(cx).cached_layouts()
        })
    };
    let (before, rows) = (kept(&page), page.rows());
    assert_eq!(before.len(), 4);
    // Asking for the theme it already has draws the page again.
    let handle = page.handle;
    page.cx
        .dispatch_action(handle, SetTheme(ThemeName::SlateDark));
    page.frame();
    let after = kept(&page);
    assert_eq!(after.len(), before.len());
    for layout in &before {
        assert!(
            after.iter().any(|kept| Rc::ptr_eq(kept, layout)),
            "a layout was made again that the frame already held"
        );
    }
    assert_eq!(page.rows(), rows);
}

#[test]
fn another_theme_is_shaped_again_and_keeps_the_rows() {
    let mut page = open(&three_scenes());
    let before = page.rows();
    let handle = page.handle;
    let state = |page: &Page| {
        page.view.read_with(&page.cx, |window, cx| {
            let prose = window.prose().read(cx);
            (
                prose.cached_layouts(),
                prose.rows().iter().map(|row| row.color).collect::<Vec<_>>(),
            )
        })
    };
    let (old_layouts, old_colours) = state(&page);
    page.cx
        .dispatch_action(handle, SetTheme(ThemeName::WarmLight));
    let (layouts, colours) = state(&page);
    assert_eq!(layouts.len(), 4, "the old layouts are not kept");
    for layout in &old_layouts {
        assert!(
            !layouts.iter().any(|new| Rc::ptr_eq(new, layout)),
            "a colour is part of a layout, so every block is laid out again"
        );
    }
    // A stale layout would still carry the old theme's colour.
    let want = |token| Hsla::from(Theme::new(ThemeName::WarmLight).color(token).rgba());
    assert_ne!(colours, old_colours);
    let rows = page.view.read_with(&page.cx, |window, cx| {
        window.prose().read(cx).rows().to_vec()
    });
    for row in &rows {
        let token = match row.kind {
            RowKind::SceneDivider => Token::TextSecondary,
            RowKind::SceneBreak => Token::TextMuted,
            _ => Token::TextPrimary,
        };
        assert_eq!(row.color, want(token), "{row:?}");
    }
    assert_eq!(page.rows(), before);
}

#[test]
fn the_book_indent_indents_each_paragraph_and_closes_the_gap() {
    let files = vec![(
        "a.md".to_owned(),
        "First paragraph.\n\nSecond paragraph.\n".to_owned(),
    )];
    let mut web = Page::open(&files, ThemeName::SlateDark, ParagraphStyle::WebSerialBlock);
    let mut book = Page::open(&files, ThemeName::SlateDark, ParagraphStyle::BookIndent);
    let web_rows = web.rows();
    let book_rows = book.rows();
    assert_eq!(web_rows[0].0, web_rows[1].0, "no indent in the web style");
    assert!((book_rows[0].0 - web_rows[0].0 - T.book_indent()).abs() < 0.01);
    assert!((book_rows[1].0 - web_rows[0].0 - T.book_indent()).abs() < 0.01);
    let gap = |rows: &[(f32, f32, f32, String)]| rows[1].1 - (rows[0].1 + rows[0].2);
    assert!((gap(&web_rows) - T.paragraph_gap(ParagraphStyle::WebSerialBlock)).abs() < 0.01);
    assert!((gap(&book_rows) - T.paragraph_gap(ParagraphStyle::BookIndent)).abs() < 0.01);
    web.frame();
    book.frame();
}

#[test]
fn the_style_action_changes_the_rows_and_back() {
    let files = vec![(
        "a.md".to_owned(),
        "First paragraph.\n\nSecond paragraph.\n".to_owned(),
    )];
    let mut page = open(&files);
    let web = page.rows();
    let handle = page.handle;
    page.cx
        .dispatch_action(handle, SetParagraphStyle(ParagraphStyle::BookIndent));
    page.frame();
    let book = page.rows();
    assert_ne!(web, book);
    assert!(book[0].0 > web[0].0);
    page.cx
        .dispatch_action(handle, SetParagraphStyle(ParagraphStyle::WebSerialBlock));
    page.frame();
    assert_eq!(page.rows(), web);
}

#[test]
fn a_resize_keeps_the_place_the_writer_was_reading() {
    let mut page = open(&tall_scenes(4));
    let opening = below_the_opening(&page);
    wheel(&mut page, -3_000.0 - opening);
    let anchor = |page: &Page| {
        page.view.read_with(&page.cx, |window, cx| {
            window.prose().read(cx).page().anchor()
        })
    };
    let (slot, distance) = anchor(&page).expect("an anchor");
    let wide = page.rows();
    // 600 px less the padding on both sides is narrower than the column of
    // 66 characters, so the column shrinks and every scene is set again.
    page.resize(600.0, 700.0);
    let after = page.rows();
    assert_ne!(
        after.iter().map(|row| &row.3).collect::<Vec<_>>(),
        wide.iter().map(|row| &row.3).collect::<Vec<_>>(),
        "the narrower column wraps the text differently"
    );
    page.frame();
    assert_eq!(
        page.rows(),
        after,
        "the frame after a resize is the one the resize drew"
    );
    let (kept_slot, kept) = anchor(&page).expect("an anchor");
    assert_eq!(kept_slot, slot);
    assert!(
        (kept - distance).abs() < 0.5,
        "the distance into the scene was {distance} and is {kept}"
    );
}

#[test]
fn hovering_the_page_moves_nothing() {
    let mut page = open(&three_scenes());
    let before = page.rows();
    page.with_window(|window, cx| window.hover("prose-editor", cx));
    assert_eq!(page.rows(), before);
}

#[test]
fn the_focus_ring_follows_keyboard_traversal_and_goes_with_a_click() {
    let mut page = open(&three_scenes());
    let rows = page.rows();
    let ring = |page: &Page| {
        page.view
            .read_with(&page.cx, |window, cx| window.prose().read(cx).ring())
    };
    let focused =
        |page: &mut Page| page.with_window(|window, _| window.find("prose-editor").focused());
    activate(&mut page);
    assert!(!ring(&page), "a start has no ring");
    assert_eq!(
        focused(&mut page),
        Some(true),
        "the page holds the focus at the start"
    );

    page.with_window(|window, cx| window.press("escape", cx));
    assert!(!ring(&page), "a key asks for none");
    wheel(&mut page, -50.0);
    assert!(!ring(&page), "the wheel asks for none");

    // The page is the only stop, so traversal arrives at it from nowhere.
    page.with_window(|window, cx| window.press("escape", cx));
    page.with_window(|window, cx| window.blur(cx));
    page.with_window(|window, cx| window.press("tab", cx));
    assert!(ring(&page), "arriving by traversal asks for the ring");
    assert_eq!(focused(&mut page), Some(true), "and the page has the focus");

    page.with_window(|window, cx| window.press("right", cx));
    assert!(ring(&page), "moving the caret leaves it");
    wheel(&mut page, -50.0);
    assert!(ring(&page), "the wheel leaves it");

    page.with_window(|window, cx| window.click("prose-editor", cx));
    assert!(!ring(&page), "a pointer press takes it away");

    page.with_window(|window, cx| window.blur(cx));
    page.with_window(|window, cx| window.focus_prev(cx));
    assert!(!ring(&page), "the pointer was the last input, so no ring");
    wheel(&mut page, 50.0);
    assert_eq!(page.rows(), rows, "the ring never moves a row");
}

#[test]
fn typing_keeps_the_ring_and_a_return_to_the_window_brings_none() {
    let mut page = open(&three_scenes());
    let ring = |page: &Page| {
        page.view
            .read_with(&page.cx, |window, cx| window.prose().read(cx).ring())
    };
    activate(&mut page);
    page.with_window(|window, cx| window.press("escape", cx));
    page.with_window(|window, cx| window.blur(cx));
    page.with_window(|window, cx| window.press("tab", cx));
    assert!(ring(&page));
    page.with_window(|window, cx| window.press("a", cx));
    assert!(ring(&page), "typing does not hide it");

    VisualTestContext::from_window(page.handle, &page.cx).deactivate_window();
    assert!(ring(&page), "leaving the window keeps what was shown");
    activate(&mut page);
    assert!(ring(&page), "and returning brings it back as it was");

    page.with_window(|window, cx| window.click("prose-editor", cx));
    assert!(!ring(&page));
    VisualTestContext::from_window(page.handle, &page.cx).deactivate_window();
    page.with_window(|window, cx| window.press("escape", cx));
    activate(&mut page);
    assert!(!ring(&page), "a return newly shows none");
}

#[test]
fn a_project_without_scenes_has_no_page() {
    let folder = super::page::project_of(&[]);
    let (session, _) =
        estel_workspace::WorkspaceSession::open_project(folder.path()).expect("a project");
    let mut page = Page::with_session(
        folder,
        session,
        ThemeName::SlateDark,
        ParagraphStyle::WebSerialBlock,
    );
    page.with_window(|window, _| assert!(window.try_find("prose-editor").is_none()));
    assert!(page.rows().is_empty());
}

#[test]
fn the_page_moves_only_its_pins_and_has_no_spacing_of_its_own() {
    let here = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = vec![here.join("lib.rs")];
    let mut folders = vec![here.join("prose")];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).expect("a folder") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                folders.push(path);
            } else {
                files.push(path);
            }
        }
    }
    for file in files {
        let text = std::fs::read_to_string(&file).expect("a source file");
        // The one timer of the page is the caret's blink, in `blink.rs`; no
        // other file starts a task or waits for a time, but the search of
        // Find.
        let own = file.ends_with("blink.rs");
        // Find searches the page off the main thread, in `find.rs`; it
        // starts that task and nothing else.
        let search = file.ends_with("find.rs");
        // The one motion of the page is the pins': its curves and times are
        // in `motion.rs` and nowhere else, and the page asks for a frame only
        // in `view.rs`, while one of them runs.
        let curves = file.ends_with("motion.rs");
        let frames = file.ends_with("view.rs");
        assert!(
            curves || !text.contains("cubic_bezier"),
            "a curve in {}: curves are in the motion file",
            file.display()
        );
        for word in [
            "Animation",
            "with_animation",
            "Transition",
            "request_animation_frame",
            // Any way to start a task or wait for a time: `cx.spawn`,
            // `window.spawn`, `background_spawn`, `spawn_in`, a timer made with
            // `.timer(`, an interval or a sleep.
            "spawn",
            "Timer",
            ".timer(",
            "Interval",
            "interval",
            "sleep",
            "cursor_style",
            "CursorStyle",
        ] {
            if own && matches!(word, "spawn" | "Timer" | ".timer(") {
                continue;
            }
            if search && word == "spawn" {
                continue;
            }
            if frames && word == "request_animation_frame" {
                continue;
            }
            assert!(!text.contains(word), "{word} in {}", file.display());
        }
        if own {
            // The blink flips a flag and asks for a frame; it never lays out.
            for word in ["layout", "Layout", "prepare", "shape_line", "wrap"] {
                assert!(
                    !text.contains(word),
                    "{word} in {}: a blink must not lay anything out",
                    file.display()
                );
            }
        }
        if !file.ends_with("typography.rs") {
            let wrong = numbers_written_in_place(&text);
            assert!(
                wrong.is_empty(),
                "{}: a number written in place: {wrong:?}",
                file.display()
            );
        }
    }
}

/// The lines of a source file, without comments and without its tests, that
/// write a pixel value: a `px(` or `Pixels::from(` with a literal, or a
/// decimal number that is not zero, a half or a halving, or the value of a
/// named constant.
fn numbers_written_in_place(source: &str) -> Vec<String> {
    let code = source.split("#[cfg(test)]").next().unwrap_or(source);
    let mut found = Vec::new();
    for line in code.lines() {
        let line = line.split("//").next().unwrap_or("");
        let trimmed = line.trim_start();
        let named = [
            "const ",
            "pub const ",
            "pub(super) const ",
            "pub(crate) const ",
        ]
        .iter()
        .any(|start| trimmed.starts_with(start));
        for call in ["px(", "Pixels::from("] {
            let mut rest = line;
            while let Some(at) = rest.find(call) {
                let after = rest[at + call.len()..].trim_start();
                if after.starts_with(|c: char| c.is_ascii_digit() || c == '-' || c == '.') {
                    found.push(line.trim().to_owned());
                }
                rest = &rest[at + call.len()..];
            }
        }
        if named {
            continue;
        }
        let bytes = line.as_bytes();
        let mut at = 0;
        while at < bytes.len() {
            let starts = bytes[at].is_ascii_digit()
                && (at == 0 || !(bytes[at - 1].is_ascii_alphanumeric() || bytes[at - 1] == b'_'));
            if !starts {
                at += 1;
                continue;
            }
            let mut end = at;
            while end < bytes.len() && bytes[end].is_ascii_digit() {
                end += 1;
            }
            if end + 1 < bytes.len() && bytes[end] == b'.' && bytes[end + 1].is_ascii_digit() {
                end += 1;
                while end < bytes.len() && bytes[end].is_ascii_digit() {
                    end += 1;
                }
                let number = &line[at..end];
                let halving = number == "2.0"
                    && (line[..at].ends_with("/ ") || line[end..].trim_start().starts_with('*'));
                if number != "0.0" && !halving {
                    found.push(line.trim().to_owned());
                }
            }
            at = end.max(at + 1);
        }
    }
    found
}

#[test]
fn the_scan_for_numbers_written_in_place_sees_what_it_should() {
    for wrong in [
        "let a = px(12.0);",
        "let a = px(-1.0);",
        "let a = px( 3);",
        "let a = Pixels::from(4.0);",
        "let a = width * 0.6;",
        "let a = x.max(1.0);",
        "let a = 1.5_f32;",
    ] {
        assert!(!numbers_written_in_place(wrong).is_empty(), "{wrong}");
    }
    for right in [
        "let a = px(x);",
        "let a = (b - c) / 2.0;",
        "let a = 2.0 * pad;",
        "let a = 0.0_f32;",
        "const SAME: f32 = 0.001;",
        "// px(12.0) in a comment",
        "let a = b; // 0.6 after code",
        "let a = items[1];",
        "#[cfg(test)]\nlet a = px(12.0);",
    ] {
        assert!(numbers_written_in_place(right).is_empty(), "{right}");
    }
}

#[gpui_kit::test]
async fn the_driver_free_window_still_works_with_the_test_platform(cx: &mut TestAppContext) {
    // The plain test platform has no text system; a window with a page in it
    // must still open and take a frame.
    let folder = super::page::project_of(&[("a.md".into(), "Words.\n".into())]);
    let (session, _) =
        estel_workspace::WorkspaceSession::open_project(folder.path()).expect("a project");
    cx.update(estel_ui::prepare_app);
    let (handle, _) = cx
        .update(|cx| estel_ui::open_main_window(cx, ThemeName::SlateDark, session))
        .await
        .expect("the main window opens");
    cx.update_window(handle, |_, window, cx| window.render_frame(cx))
        .expect("a frame");
}

#[test]
fn a_page_of_every_kind_of_block_shows_all_its_words() {
    let scene = "Plain **bold** and *italic* and ~~struck~~ words\nafter a forced break.\n\n\
                 # Heading one\n\n## Heading two\n\n### Heading three\n\n\
                 > Quoted *words* and **bold** ones.\n\n\
                 - top bullet\n  - middle bullet\n    - deep bullet\n\n\
                 Between.\n\n\
                 100. numbered item\n101. next item\n\n\
                 ---\n\n\
                 ```\nlet x = 1;\n```\n\n\
                 #### Title\n\n\
                 Setext head\n-----------\n\n\
                 Last paragraph.\n";
    let page = open(&[("a.md".to_owned(), scene.to_owned())]);
    let shown = page.rows_text();
    let words: Vec<&str> = shown.split_whitespace().collect();
    assert_eq!(
        words,
        [
            "Plain",
            "bold",
            "and",
            "italic",
            "and",
            "struck",
            "words",
            "after",
            "a",
            "forced",
            "break.",
            "Heading",
            "one",
            "Heading",
            "two",
            "Heading",
            "three",
            "Quoted",
            "words",
            "and",
            "bold",
            "ones.",
            "top",
            "bullet",
            "middle",
            "bullet",
            "deep",
            "bullet",
            "Between.",
            "numbered",
            "item",
            "next",
            "item",
            "*",
            "*",
            "*",
            "```",
            "let",
            "x",
            "=",
            "1;",
            "```",
            "####",
            "Title",
            "Setext",
            "head",
            "Last",
            "paragraph."
        ],
        "the list markers are drawn beside the rows, so they are not among the words"
    );
    let kinds = page.view.read_with(&page.cx, |window, cx| {
        window
            .prose()
            .read(cx)
            .rows()
            .iter()
            .map(|row| row.kind)
            .collect::<Vec<_>>()
    });
    use estel_ui::prose::layout::RowKind;
    assert!(kinds.contains(&RowKind::Heading(1)));
    assert!(kinds.contains(&RowKind::Heading(2)));
    assert!(kinds.contains(&RowKind::Heading(3)));
    let second_level = kinds
        .iter()
        .filter(|kind| **kind == RowKind::Heading(2))
        .count();
    assert_eq!(second_level, 2, "`## Heading two` and the Setext heading");
    assert!(kinds.contains(&RowKind::SceneBreak));
    assert!(kinds.contains(&RowKind::Raw));
}

#[test]
fn each_scene_after_the_first_starts_with_its_own_title() {
    let long = "A very long title that cannot possibly fit on one line of the column however wide \
                the column is set because it just keeps going and going";
    let files = vec![
        ("a.md".to_owned(), "One.\n".to_owned()),
        (
            "b.md".to_owned(),
            "---\ntitle: Chapter Two\n---\nTwo.\n".to_owned(),
        ),
        (
            "c.md".to_owned(),
            "---\ntitle:   \n---\nThree.\n".to_owned(),
        ),
        (
            "d.md".to_owned(),
            format!("---\ntitle: {long}\n---\nFour.\n"),
        ),
    ];
    let page = open(&files);
    let rows = page.rows();
    let texts: Vec<&str> = rows.iter().map(|row| row.3.as_str()).collect();
    assert_eq!(
        texts[..5],
        ["One.", "02. Chapter Two", "Two.", "03. c", "Three."]
    );
    assert_eq!(texts.len(), 7, "one row for the long title, not several");
    assert!(texts[5].ends_with('\u{2026}'), "{:?}", texts[5]);
    assert!(texts[5].starts_with("04. A very long title"));
    assert_eq!(texts[6], "Four.");
}

#[test]
fn after_a_scroll_the_value_holds_the_rows_now_on_screen() {
    let mut page = open(&tall_scenes(3));
    let first = page.rows_text();
    wheel(&mut page, -900.0);
    let now = page.rows_text();
    assert_ne!(now, first);
    page.with_window(|window, _| {
        assert_eq!(window.find("prose-editor").value(), Some(now.as_str()));
        let texts: Vec<String> = gpui_kit::base::test_support::texts(window)
            .iter()
            .map(|text| text.text().to_string())
            .collect();
        assert_eq!(texts, std::slice::from_ref(&now));
    });
}

#[test]
fn other_keys_move_no_row_and_no_scroll_position() {
    let mut page = open(&tall_scenes(2));
    let rows = page.rows();
    // The caret keys move the caret and the page now; these never did and
    // still do not.
    for key in ["escape", "ctrl-v", "ctrl-k"] {
        page.with_window(|window, cx| window.press(key, cx));
    }
    assert_eq!(page.rows(), rows);
    assert_eq!(scroll_top(&page), 0.0);
}

#[test]
fn a_short_page_keeps_its_place_through_a_narrow_window_and_back() {
    // A page only a little taller than the window: the estimates of the
    // scenes that were not near the window are too short to hold the position
    // until they are measured.
    let scene = "Plain words with **bold words**, *italic words* and ~~struck words~~ in one \
                 paragraph that is long enough to wrap onto a second row and a third row of the \
                 column, so the cut between rows can be seen.\nA second line in the same \
                 paragraph, after a forced break.\n\n\
                 ## A second level heading\n\n### A third level heading\n\n\
                 > A quotation set in italic, long enough to wrap onto a second row of the quote \
                 when the column is a little narrow than it was.\n\n\
                 - first bullet at the top level\n  - second bullet one level in\n\n\
                 Between the lists.\n\n100. a numbered item\n101. the next numbered item\n\n\
                 ---\n\n```\nfn main() {\n    let spaced = 1;\n}\n```\n\n\
                 Setext heading\n--------------\n\nThe last paragraph of the scene.\n";
    let files = vec![
        ("a.md".to_owned(), scene.repeat(2)),
        (
            "b.md".to_owned(),
            "Two paragraphs.\n\nThe second one.\n".to_owned(),
        ),
        ("c.md".to_owned(), "The third scene.\n".to_owned()),
    ];
    let mut page = open(&files);
    wheel(&mut page, -700.0);
    let before = page.rows();
    let top = scroll_top(&page);
    assert!(top > 100.0, "the page scrolled: {top}");
    page.resize(560.0, 800.0);
    assert_ne!(page.rows(), before, "the narrow column wraps differently");
    page.resize(WINDOW_WIDTH, WINDOW_HEIGHT);
    assert_eq!(scroll_top(&page), top);
    assert_eq!(page.rows(), before);
}

#[test]
fn a_row_with_a_character_of_hundreds_of_bytes_still_has_its_run() {
    let accents = "\u{301}".repeat(200);
    let files = vec![(
        "a.md".to_owned(),
        format!("Before a{accents} and after.\n\nPlain row.\n"),
    )];
    let mut page = open(&files);
    VisualTestContext::from_window(page.handle, &page.cx).simulate_accessibility_activation();
    let tree = page.with_window(|window, _| window.debug_a11y_tree_json().unwrap_or_default());
    let runs = tree.matches("\"role\": \"TextRun\"").count();
    assert_eq!(
        runs,
        page.rows().len(),
        "one run to a row, the long one too"
    );
    assert!(
        tree.contains(&format!("a{accents}")),
        "its text is in a run"
    );
}

#[test]
fn the_editor_value_and_the_screen_reader_runs_hold_the_writers_characters() {
    let text = "tab\there nel\u{85}here ls\u{2028}here ps\u{2029}here vt\u{b}here";
    let files = vec![("a.md".to_owned(), format!("{text}\n"))];
    let mut page = open(&files);
    assert_eq!(page.rows_text(), text);
    VisualTestContext::from_window(page.handle, &page.cx).simulate_accessibility_activation();
    let tree = page.with_window(|window, _| window.debug_a11y_tree_json().unwrap_or_default());
    let editor =
        page.with_window(|window, _| window.find("prose-editor").value().map(str::to_owned));
    assert_eq!(editor.as_deref(), Some(text));
    // The tree is written out as JSON: a tab and a vertical tab are escaped,
    // the other separators stand as they are. The node and its one run hold
    // the same text.
    let written =
        "\"value\": \"tab\\there nel\u{85}here ls\u{2028}here ps\u{2029}here vt\\u000bhere\"";
    assert_eq!(tree.matches(written).count(), 2, "{tree}");
    assert_eq!(tree.matches("\"role\": \"TextRun\"").count(), 1);
}

/// How far the story's opening at the top of the page puts the first row
/// down.
fn below_the_opening(page: &Page) -> f32 {
    page.rows()[0].1 - T.pane_padding
}

/// The first row of the last frame that is at least partly on the screen.
fn first_shown(page: &Page) -> RowGeometry {
    page.view.read_with(&page.cx, |window, cx| {
        window
            .prose()
            .read(cx)
            .rows()
            .iter()
            .find(|row| row.y + row.height > 0.0)
            .cloned()
            .expect("a row on the screen")
    })
}

/// Scrolls a little at a time until the first row on the screen is a row of
/// text with a good part of it above the edge, and gives that row.
fn scroll_to_a_row_partly_above_the_edge(page: &mut Page) -> RowGeometry {
    let opening = below_the_opening(page);
    wheel(page, -3_000.0 - opening);
    for _ in 0..200 {
        let row = first_shown(page);
        if row.block.is_some() && row.range.start > 0 && row.y < -8.0 && row.y + row.height > 8.0 {
            return row;
        }
        wheel(page, -3.0);
    }
    panic!("no row of text was found partly above the edge");
}

/// The row of the last frame that holds byte `at` of block `block` of scene
/// `scene`.
fn row_holding(page: &Page, scene: usize, block: usize, at: usize) -> RowGeometry {
    page.view.read_with(&page.cx, |window, cx| {
        window
            .prose()
            .read(cx)
            .rows()
            .iter()
            .filter(|row| row.scene == scene && row.block == Some(block))
            .rfind(|row| row.range.start <= at)
            .cloned()
            .expect("a row holding the byte")
    })
}

#[test]
fn a_style_switch_puts_the_row_holding_the_anchor_byte_where_the_anchor_row_was() {
    let mut page = open(&varied_scenes(4));
    let anchor = scroll_to_a_row_partly_above_the_edge(&mut page);
    let (scene, block, at) = (anchor.scene, anchor.block.unwrap(), anchor.range.start);
    let before = page.rows();
    let handle = page.handle;

    page.cx
        .dispatch_action(handle, SetParagraphStyle(ParagraphStyle::BookIndent));
    page.frame();
    assert_ne!(page.rows(), before, "the page was set again");
    let now = row_holding(&page, scene, block, at);
    assert!(
        (now.y - anchor.y).abs() < 0.5,
        "the row holding byte {at} was {} from the top and is {}",
        anchor.y,
        now.y
    );
    assert!(now.y < 0.0, "and it is still partly above the edge");
}

#[test]
fn a_resize_that_changes_the_column_puts_the_row_holding_the_anchor_byte_where_the_anchor_row_was()
{
    let mut page = open(&varied_scenes(4));
    let anchor = scroll_to_a_row_partly_above_the_edge(&mut page);
    let (scene, block, at) = (anchor.scene, anchor.block.unwrap(), anchor.range.start);
    let before = page.rows();

    page.resize(600.0, 700.0);
    assert_ne!(
        page.rows().iter().map(|row| &row.3).collect::<Vec<_>>(),
        before.iter().map(|row| &row.3).collect::<Vec<_>>(),
        "the narrower column wraps the text differently"
    );
    let now = row_holding(&page, scene, block, at);
    assert!(
        (now.y - anchor.y).abs() < 0.5,
        "the row holding byte {at} was {} from the top and is {}",
        anchor.y,
        now.y
    );
}

#[test]
fn a_switch_and_back_or_a_resize_and_back_leaves_the_anchor_byte_within_a_row_of_where_it_was() {
    let mut page = open(&varied_scenes(4));
    let anchor = scroll_to_a_row_partly_above_the_edge(&mut page);
    let (scene, block, at) = (anchor.scene, anchor.block.unwrap(), anchor.range.start);
    let handle = page.handle;
    let within_a_row = |page: &Page, what: &str| {
        let now = row_holding(page, scene, block, at);
        assert!(
            (now.y - anchor.y).abs() <= anchor.height,
            "after {what} the row holding byte {at} is {} from the top, it was {}",
            now.y,
            anchor.y
        );
    };

    page.cx
        .dispatch_action(handle, SetParagraphStyle(ParagraphStyle::BookIndent));
    page.frame();
    page.cx
        .dispatch_action(handle, SetParagraphStyle(ParagraphStyle::WebSerialBlock));
    page.frame();
    within_a_row(&page, "a style switch and back");

    page.resize(600.0, 700.0);
    page.resize(WINDOW_WIDTH, WINDOW_HEIGHT);
    within_a_row(&page, "a resize and back");
}

#[test]
fn a_wrapped_line_that_mixes_directions_is_reported_in_full_wherever_it_is_painted() {
    let hebrew = "\u{5e9}\u{5dc}\u{5d5}\u{5dd} \u{5e2}\u{5d5}\u{5dc}\u{5dd} \u{5d6}\u{5d4} "
        .repeat(9)
        .trim_end()
        .to_owned();
    let paragraphs = [
        format!("lead in words then {hebrew}and back to the end of the line."),
        format!("\u{a0}\u{a0}{hebrew}"),
        format!("{hebrew}and then English at the end of this line, wrapped again."),
    ];
    let files = vec![("a.md".to_owned(), paragraphs.join("\n\n"))];
    let mut page = open(&files);
    page.resize(420.0, 900.0);
    let rows = page.rows_text();
    let rows: Vec<&str> = rows.split('\n').collect();
    assert!(
        rows.len() > paragraphs.len(),
        "the paragraphs wrap: {rows:?}"
    );
    // The rows of the last frame hold every character of every paragraph, in
    // order: joined, they are the paragraphs again (the paragraphs here have
    // no line ends of their own, so a line end in the rows is a cut).
    let mut remaining = rows.join("");
    for paragraph in &paragraphs {
        let (head, rest) = remaining.split_at(paragraph.len());
        assert_eq!(head, paragraph);
        remaining = rest.to_owned();
    }
    assert!(
        remaining.is_empty(),
        "nothing more than the paragraphs: {remaining:?}"
    );

    // The editor node and its runs say the same.
    VisualTestContext::from_window(page.handle, &page.cx).simulate_accessibility_activation();
    let tree = page.with_window(|window, _| window.debug_a11y_tree_json().unwrap_or_default());
    let editor =
        page.with_window(|window, _| window.find("prose-editor").value().map(str::to_owned));
    assert_eq!(editor.as_deref(), Some(page.rows_text().as_str()));
    assert_eq!(tree.matches("\"role\": \"TextRun\"").count(), rows.len());
    for row in &rows {
        assert!(tree.contains(row), "a run holds {row:?}");
    }
}

/// Scrolls the page by the wheel's pixels without drawing a frame after it.
fn scroll_without_a_frame(page: &mut Page, y: f32) {
    let prose = page
        .view
        .read_with(&page.cx, |window, _| window.prose().clone());
    prose.update(&mut page.cx, |prose, _| {
        prose.scroll(ScrollDelta::Pixels(point(px(0.0), px(y))));
    });
}

fn switch_without_a_frame(page: &mut Page, style: ParagraphStyle) {
    let prose = page
        .view
        .read_with(&page.cx, |window, _| window.prose().clone());
    prose.update(&mut page.cx, |prose, _| prose.set_style(style));
}

#[test]
fn a_scroll_and_a_style_switch_before_the_next_frame_keep_the_row_scrolled_to() {
    let files = varied_scenes(3);
    // With a frame between the two events.
    let mut between = open(&files);
    scroll_without_a_frame(&mut between, -1_500.0);
    between.frame();
    switch_without_a_frame(&mut between, ParagraphStyle::BookIndent);
    between.frame();
    let expected = first_shown(&between);
    assert!(expected.range.start > 0 || expected.block != Some(0));

    // With none: both events inside one draw.
    let mut together = open(&files);
    scroll_without_a_frame(&mut together, -1_500.0);
    switch_without_a_frame(&mut together, ParagraphStyle::BookIndent);
    together.frame();
    let shown = first_shown(&together);
    assert_eq!(
        (shown.scene, shown.block, shown.range.start),
        (expected.scene, expected.block, expected.range.start),
        "the first row on the screen"
    );
    assert!(
        (shown.y - expected.y).abs() < 0.5,
        "{} and {}",
        shown.y,
        expected.y
    );
}

#[test]
fn a_scroll_and_a_resize_before_the_next_frame_keep_the_row_scrolled_to() {
    let files = varied_scenes(3);
    let mut between = open(&files);
    scroll_without_a_frame(&mut between, -1_500.0);
    between.frame();
    between.resize(600.0, 700.0);
    let expected = first_shown(&between);

    let mut together = open(&files);
    scroll_without_a_frame(&mut together, -1_500.0);
    together.resize(600.0, 700.0);
    let shown = first_shown(&together);
    assert_eq!(
        (shown.scene, shown.block, shown.range.start),
        (expected.scene, expected.block, expected.range.start),
        "the first row on the screen"
    );
    assert!(
        (shown.y - expected.y).abs() < 0.5,
        "{} and {}",
        shown.y,
        expected.y
    );
}

/// Drags the left dock's edge, which is `width` from the rail, to make the
/// dock `to` wide.
fn drag_dock(page: &mut Page, width: f32, to: f32) {
    let rail = estel_workspace::shell::RAIL;
    page.with_window(|window, cx| {
        window.drag(
            gpui_kit::point(gpui_kit::px(rail + width), gpui_kit::px(300.0)),
            gpui_kit::point(gpui_kit::px(rail + to), gpui_kit::px(300.0)),
            cx,
        );
    });
    page.frame();
}

#[test]
fn dragging_the_dock_rewraps_the_page_and_keeps_the_caret_and_its_line_in_place() {
    let mut page = open(&varied_scenes(4));
    // A window 1000 px wide: with the dock at 380 the page is narrower than
    // its column, with the dock at 180 it is not.
    page.resize(960.0, 700.0);
    page.cx
        .dispatch_action(page.handle, estel_ui::ToggleLeftDock);
    page.frame();
    let anchor = scroll_to_a_row_partly_above_the_edge(&mut page);
    let (scene, block, at) = (anchor.scene, anchor.block.unwrap(), anchor.range.start);
    // The caret goes to the start of the first row on the screen.
    page.with_window(|window, cx| {
        window.click_at(
            "prose-editor",
            gpui_kit::point(gpui_kit::px(anchor.x + 1.0), gpui_kit::px(1.0)),
            cx,
        );
    });
    page.frame();
    let selection = |page: &Page| {
        page.view
            .read_with(&page.cx, |window, cx| window.prose().read(cx).selection())
    };
    let caret = selection(&page).expect("a caret");
    assert!(
        caret.head.byte >= at && caret.head.byte <= at + 2,
        "the caret is at the start of the row: {} against {at}",
        caret.head.byte
    );
    let rows_at =
        |page: &Page| -> Vec<String> { page.rows().into_iter().map(|row| row.3).collect() };
    drag_dock(&mut page, 244.0, 180.0);
    let narrow_dock = rows_at(&page);
    let line = row_holding(&page, scene, block, at);
    for (from, to) in [(180.0, 380.0), (380.0, 180.0)] {
        drag_dock(&mut page, from, to);
        let width = page.view.read_with(&page.cx, |window, _| {
            window.layout().left_dock.unwrap().width
        });
        assert_eq!(width, to);
        if to == 380.0 {
            assert_ne!(
                rows_at(&page),
                narrow_dock,
                "a wider dock wraps the page anew"
            );
        }
        assert_eq!(
            selection(&page),
            Some(caret),
            "the caret keeps its place in the text"
        );
        let now = row_holding(&page, scene, block, at);
        assert!(
            (now.y - line.y).abs() < 0.5,
            "the caret's line was {} from the top and is {} with the dock at {to}",
            line.y,
            now.y
        );
    }
    assert_eq!(
        rows_at(&page),
        narrow_dock,
        "back at 180 the rows are as they were"
    );
}
