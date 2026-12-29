//! The openings of a page of chapters, arcs or the whole story, and the line
//! above every other scene: what they show, that they are never text, and
//! that showing them writes nothing.

use std::rc::Rc;

use estel_io::clipboard::MemoryClipboard;
use estel_ui::ClipboardGlobal;
use estel_ui::prose::typography::ParagraphStyle;
use estel_ui::theme::ThemeName;
use estel_workspace::WorkspaceSession;
use estel_workspace::outline::Scope;
use estel_workspace::tabs::Opening;
use gpui_kit::VisualTestContext;
use gpui_kit::test::TestWindowExt;

use super::caret::{head, head_row, key, scroll_top};
use super::page::Page;

const MANIFEST: &str = "title: The Long Road
manuscript:
  - id: arc_1
    label: Arc
    title: The Rust Road
    folder: manuscript/Road
    children:
      - id: ch_1
        label: Chapter
        title: The Gate
        folder: manuscript/Road/Gate
        children:
          - { id: s1, path: manuscript/Road/Gate/a.md }
  - id: arc_2
    label: Arc
    title: Deep Vaults
    folder: manuscript/Vaults
    children:
      - id: ch_2
        label: Chapter
        title: The Deep Vault
        folder: manuscript/Vaults/Deep
        children:
          - { id: s2, path: manuscript/Vaults/Deep/a.md }
          - { id: s3, path: manuscript/Vaults/Deep/b.md }
      - id: ch_3
        label: Chapter
        folder: manuscript/Vaults/Ash
        children:
          - { id: s4, path: manuscript/Vaults/Ash/a.md }
";

fn write(root: &std::path::Path, path: &str, text: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// A scene file with `paragraphs` paragraphs after its first line.
fn scene(id: &str, title: &str, first: &str, paragraphs: usize) -> String {
    let mut text = format!("---\nid: {id}\ntitle: {title}\n---\n\n{first}\n");
    for paragraph in 0..paragraphs {
        text.push_str(&format!(
            "\nParagraph {paragraph} of {title} goes on for long enough to wrap onto a \
             second row of the column at the size of the body text.\n"
        ));
    }
    text
}

fn story() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, ".story/manifest.yaml", MANIFEST);
    write(
        root,
        ".story/workspace.json",
        r#"{ "left_dock": { "open": false, "width": 244 } }"#,
    );
    write(
        root,
        "manuscript/Road/Gate/a.md",
        &scene("s1", "Before the Road", "Alpha one.", 12),
    );
    write(
        root,
        "manuscript/Vaults/Deep/a.md",
        &scene("s2", "Before the Seal", "Beta one.", 12),
    );
    write(
        root,
        "manuscript/Vaults/Deep/b.md",
        &scene("s3", "Inside the Vault", "Gamma one.", 12),
    );
    write(
        root,
        "manuscript/Vaults/Ash/a.md",
        &scene("s4", "Ash", "Delta one.", 12),
    );
    dir
}

fn open_story() -> Page {
    let folder = story();
    let (session, skipped) = WorkspaceSession::open_project(folder.path()).expect("a project");
    assert!(skipped.is_empty());
    Page::with_session(
        folder,
        session,
        ThemeName::SlateDark,
        ParagraphStyle::WebSerialBlock,
    )
}

fn show(page: &mut Page, scope: Scope) {
    let view = page.view.clone();
    let mut cx = VisualTestContext::from_window(page.handle, &page.cx);
    view.update_in(&mut cx, |main, window, cx| {
        main.open_scope(scope, Opening::Permanent, window, cx);
    });
    page.frame();
}

fn wheel(page: &mut Page, y: f32) {
    page.with_window(|window, cx| {
        window.scroll(
            "prose-editor",
            gpui_kit::ScrollDelta::Pixels(gpui_kit::point(gpui_kit::px(0.0), gpui_kit::px(y))),
            cx,
        );
    });
}

/// Every opening the page shows from its top to its end, in page order, and
/// every row of text, as the page is scrolled down a little at a time.
fn read_down(page: &mut Page) -> (Vec<String>, Vec<String>) {
    key(page, "ctrl-home");
    let (mut headings, mut rows) = (Vec::new(), Vec::new());
    loop {
        for (_, _, heading) in page.openings() {
            if !headings.contains(&heading) {
                headings.push(heading);
            }
        }
        for (_, _, _, row) in page.rows() {
            if !rows.contains(&row) {
                rows.push(row);
            }
        }
        let before = scroll_top(page);
        wheel(page, -200.0);
        if scroll_top(page) == before {
            break;
        }
    }
    (headings, rows)
}

fn label(page: &Page, scope: &Scope) -> String {
    page.view
        .read_with(&page.cx, |main, cx| main.session().read(cx).label_of(scope))
}

#[test]
fn the_whole_story_opens_with_its_title_then_each_arc_and_chapter() {
    let mut page = open_story();
    show(&mut page, Scope::Manuscript);
    let (headings, rows) = read_down(&mut page);
    assert_eq!(
        headings,
        [
            "The Long Road",
            "Arc I: The Rust Road",
            "Chapter 1: The Gate",
            "Arc II: Deep Vaults",
            "Chapter 2: The Deep Vault",
            "Chapter 3",
        ]
    );
    // The scene after another of its chapter has its line, named as the
    // tree names it; a scene under an opening has none.
    let second = label(&page, &Scope::Scene("s3".into()));
    assert!(second.starts_with("02. "), "{second}");
    assert!(rows.contains(&second));
    for first in ["s1", "s2", "s4"] {
        assert!(!rows.contains(&label(&page, &Scope::Scene(first.into()))));
    }
}

#[test]
fn an_arc_page_shows_its_chapters_and_a_chapter_page_its_own_and_a_scene_none() {
    let mut page = open_story();
    show(&mut page, Scope::Container("arc_2".into()));
    assert_eq!(
        read_down(&mut page).0,
        ["Chapter 2: The Deep Vault", "Chapter 3"],
        "one arc on the page: no opening of its own"
    );
    show(&mut page, Scope::Container("ch_2".into()));
    assert_eq!(read_down(&mut page).0, ["Chapter 2: The Deep Vault"]);
    show(&mut page, Scope::Scene("s3".into()));
    let (headings, rows) = read_down(&mut page);
    assert!(headings.is_empty());
    assert_eq!(rows[0], "Gamma one.");
}

#[test]
fn an_opening_is_a_heading_for_a_screen_reader_and_never_part_of_the_text() {
    let mut page = open_story();
    show(&mut page, Scope::Manuscript);
    key(&mut page, "ctrl-home");
    let headings = page.with_window(|window, _| {
        (0..3usize)
            .filter_map(|index| window.try_find(("opening", index)))
            .count()
    });
    assert!(
        headings >= 2,
        "the openings at the top are nodes of their own"
    );
    let text = page.rows_text();
    for shown in [
        "The Long Road",
        "The Rust Road",
        "The Gate",
        "ARC",
        "CHAPTER",
    ] {
        assert!(!text.contains(shown), "{shown} in the editor's text");
    }
}

#[test]
fn the_caret_and_the_keys_never_enter_an_opening_and_copying_takes_only_scene_text() {
    let mut page = open_story();
    let clipboard = Rc::new(MemoryClipboard::new());
    let shared = clipboard.clone();
    page.cx.update(|cx| cx.set_global(ClipboardGlobal(shared)));
    show(&mut page, Scope::Manuscript);
    key(&mut page, "ctrl-end ctrl-home");
    assert_eq!(head(&page), (0, 0, 0));
    assert_eq!(
        scroll_top(&page),
        0.0,
        "the top of the page, its opening in full"
    );
    key(&mut page, "up");
    assert_eq!(head(&page), (0, 0, 0));
    // Down to the second scene and back over the openings between them.
    key(&mut page, "ctrl-down");
    while head(&page).0 == 0 {
        key(&mut page, "down");
    }
    assert_eq!(head(&page), (1, 0, 0), "the first place below the openings");
    let below = head_row(&page).expect("the caret's row shows").0;
    key(&mut page, "left");
    assert_eq!(
        head(&page).0,
        0,
        "one step back is the end of the scene above"
    );
    let (above, height) = head_row(&page).expect("the caret's row shows");
    // The second arc's and chapter's openings stand between the two places.
    let between: Vec<String> = page
        .openings()
        .into_iter()
        .filter(|(top, box_height, _)| *top >= above + height && top + box_height <= below)
        .map(|(_, _, heading)| heading)
        .collect();
    assert!(
        between
            .iter()
            .any(|heading| heading == "Chapter 2: The Deep Vault"),
        "{between:?}"
    );
    key(&mut page, "ctrl-home ctrl-a ctrl-a ctrl-c");
    let copied = clipboard.last().expect("a copy").text;
    assert!(copied.starts_with("Alpha one."), "{copied:.40}");
    for shown in ["The Long Road", "The Rust Road", "The Gate", "Chapter 3"] {
        assert!(!copied.contains(shown), "{shown} was copied");
    }
}

#[test]
fn a_click_on_an_opening_puts_the_caret_at_the_start_of_its_scene() {
    let mut page = open_story();
    show(&mut page, Scope::Container("arc_2".into()));
    key(&mut page, "ctrl-end");
    key(&mut page, "ctrl-home");
    page.with_window(|window, cx| window.click(("opening", 0usize), cx));
    assert_eq!(head(&page), (0, 0, 0));
    // The second chapter's opening, scrolled to.
    for _ in 0..100 {
        if page
            .openings()
            .iter()
            .any(|(_, _, heading)| heading == "Chapter 3")
        {
            break;
        }
        wheel(&mut page, -100.0);
    }
    let index = page
        .openings()
        .iter()
        .position(|(_, _, heading)| heading == "Chapter 3")
        .expect("the opening of the third chapter");
    page.with_window(|window, cx| window.click(("opening", index), cx));
    assert_eq!(head(&page), (2, 0, 0));
}

/// Every file of the project and its bytes, the session file and the lock
/// left out.
fn files(root: &std::path::Path) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                out.push((path.display().to_string(), Vec::new()));
                stack.push(path);
            } else if !path.ends_with("workspace.json") && !path.ends_with(".lock") {
                out.push((path.display().to_string(), std::fs::read(&path).unwrap()));
            }
        }
    }
    out.sort();
    out
}

#[test]
fn showing_every_kind_of_page_end_to_end_and_closing_it_writes_nothing() {
    let mut page = open_story();
    let before = files(page.folder.path());
    for scope in [
        Scope::Scene("s3".into()),
        Scope::Container("ch_2".into()),
        Scope::Container("arc_2".into()),
        Scope::Manuscript,
    ] {
        show(&mut page, scope.clone());
        let expected: &[&str] = match &scope {
            Scope::Scene(_) => &[],
            Scope::Container(id) if id == "ch_2" => &["Chapter 2: The Deep Vault"],
            Scope::Container(_) => &["Chapter 2: The Deep Vault", "Chapter 3"],
            Scope::Manuscript => &[
                "The Long Road",
                "Arc I: The Rust Road",
                "Chapter 1: The Gate",
                "Arc II: Deep Vaults",
                "Chapter 2: The Deep Vault",
                "Chapter 3",
            ],
        };
        assert_eq!(read_down(&mut page).0, expected, "{scope:?}");
        key(&mut page, "ctrl-end ctrl-home");
        key(&mut page, "ctrl-w");
        page.cx.run_until_parked();
        assert_eq!(files(page.folder.path()), before, "{scope:?}");
    }
}

const ONE_ARC: &str = "title: The Long Road
manuscript:
  - id: arc_1
    label: Arc
    title: The Rust Road
    folder: manuscript/Road
    children:
      - id: ch_1
        label: Chapter
        title: The Gate
        folder: manuscript/Road/Gate
        children:
          - { id: s1, path: manuscript/Road/Gate/a.md }
          - { id: s2, path: manuscript/Road/Gate/b.md }
";

#[test]
fn the_page_holds_the_row_being_read_when_an_opening_above_it_comes_in() {
    let folder = story();
    write(folder.path(), ".story/manifest.yaml", ONE_ARC);
    write(
        folder.path(),
        "manuscript/Road/Gate/b.md",
        &scene("s2", "After the Gate", "Epsilon one.", 12),
    );
    let (session, _) = WorkspaceSession::open_project(folder.path()).expect("a project");
    let mut page = Page::with_session(
        folder,
        session,
        ThemeName::SlateDark,
        ParagraphStyle::WebSerialBlock,
    );
    show(&mut page, Scope::Manuscript);
    key(&mut page, "ctrl-home");
    assert_eq!(
        page.openings()
            .into_iter()
            .map(|(_, _, heading)| heading)
            .collect::<Vec<_>>(),
        ["The Long Road", "Chapter 1: The Gate"],
        "one arc: no arc opening"
    );
    // Down into the first scene, past its openings.
    for _ in 0..100 {
        if page
            .rows()
            .first()
            .is_some_and(|row| row.3.starts_with("Paragraph 4 of Before the Road"))
        {
            break;
        }
        wheel(&mut page, -20.0);
    }
    let first = page.rows()[0].clone();
    assert!(first.3.starts_with("Paragraph 4 of"), "{first:?}");
    // A second arc with a scene: now the first arc has an opening, above the
    // scene being read.
    page.view.update(&mut page.cx, |main, cx| {
        main.session().update(cx, |session, _| {
            let arc = session
                .create(
                    estel_io::creation::Kind::Arc,
                    &estel_io::creation::Origin::Plus { selected: None },
                    None,
                )
                .expect("a new arc");
            // An arc counts once it shows a scene.
            session
                .create(
                    estel_io::creation::Kind::Scene,
                    &estel_io::creation::Origin::Row(arc.id),
                    None,
                )
                .expect("a scene in it");
        });
        let docs = main.session().read(cx).docs_of(&Scope::Manuscript);
        main.prose()
            .clone()
            .update(cx, |prose, cx| prose.set_docs(&docs, cx));
    });
    page.frame();
    page.frame();
    let now = page.rows()[0].clone();
    assert_eq!(now.3, first.3, "the same row is first");
    assert!((now.1 - first.1).abs() < 0.5, "{now:?} and {first:?}");
    key(&mut page, "ctrl-end ctrl-home");
    assert!(
        page.openings()
            .iter()
            .any(|(_, _, heading)| heading == "Arc I: The Rust Road")
    );
}

#[test]
fn the_openings_are_set_at_their_sizes_trackings_colours_and_distances() {
    use estel_ui::prose::frame::PaintItem;
    use estel_ui::theme::{Theme, Token};
    let mut page = open_story();
    show(&mut page, Scope::Manuscript);
    key(&mut page, "ctrl-end ctrl-home");
    let theme = Theme::new(ThemeName::SlateDark);
    let colour = |token| gpui_kit::Hsla::from(theme.color(token).rgba());
    let items = page.view.read_with(&page.cx, |main, cx| {
        main.prose().read(cx).paint_items().to_vec()
    });
    // Every line of an opening: its size, top, line height, tracking, colour
    // and left edge.
    let lines: Vec<(f32, f32, f32, f32, gpui_kit::Hsla, f32)> = items
        .iter()
        .filter_map(|item| match item {
            PaintItem::Glyphs {
                line,
                x,
                y,
                line_height,
                tracking,
                color,
            } => Some((
                f32::from(line.font_size),
                *y,
                *line_height,
                *tracking,
                *color,
                *x,
            )),
            _ => None,
        })
        .collect();
    let near =
        |a: f32, b: f32, what: &str| assert!((a - b).abs() < 0.01, "{what}: {a} against {b}");
    let story = lines
        .iter()
        .find(|line| line.0 == 64.0)
        .expect("the story title");
    let labels: Vec<_> = lines.iter().filter(|line| line.0 == 11.0).collect();
    let arc = lines
        .iter()
        .find(|line| line.0 == 44.0)
        .expect("an arc title");
    let chapter = lines
        .iter()
        .find(|line| line.0 == 30.0)
        .expect("a chapter title");
    // The story: 72 px below the padding, 64/1.1, tracked -0.015 em.
    near(story.1, 40.0 + 72.0, "story title top");
    near(story.2, 64.0 * 1.1, "story line height");
    near(story.3, 64.0 * -0.015, "story tracking");
    assert_eq!(story.4, colour(Token::TextPrimary));
    let story_bottom = story.1 + story.2;
    // The mark: 40 px, 18 px below the title, its top star in the brand
    // colour and the lower two in the text colour.
    let shapes: Vec<(f32, f32, gpui_kit::Hsla)> = items
        .iter()
        .filter_map(|item| match item {
            PaintItem::Shape { corners, color } => {
                let top = corners.iter().map(|c| c.1).fold(f32::MAX, f32::min);
                let bottom = corners.iter().map(|c| c.1).fold(f32::MIN, f32::max);
                Some((top, bottom, *color))
            }
            _ => None,
        })
        .collect();
    assert!(!shapes.is_empty(), "the mark is drawn");
    let mark_top = story_bottom + 18.0;
    assert!(
        shapes
            .iter()
            .all(|s| s.0 >= mark_top - 0.5 && s.1 <= mark_top + 40.5)
    );
    assert!(shapes.iter().any(|s| s.2 == colour(Token::Brand)));
    assert!(shapes.iter().any(|s| s.2 == colour(Token::TextPrimary)));
    // No label and no rule over the story.
    assert!(labels.iter().all(|label| label.1 > mark_top + 40.0));
    // The arc: 88 px above (the larger of the story's 72 below and the arc's
    // 88 above), the label 11/600, 0.14 em, muted, on a 16 px line with a
    // 1 px strong hairline 20 px clear of it each side, the title 44/1.15,
    // -0.01 em, 18 px below the label.
    let arc_label = labels[0];
    near(arc_label.1, mark_top + 40.0 + 88.0, "arc label top");
    near(arc_label.2, 16.0, "arc label line");
    near(arc_label.3, 11.0 * 0.14, "label tracking");
    assert_eq!(arc_label.4, colour(Token::TextMuted));
    let rules: Vec<(f32, f32, f32, f32)> = items
        .iter()
        .filter_map(|item| match item {
            PaintItem::Rect {
                x,
                y,
                width,
                height,
                color,
            } if *color == colour(Token::BorderStrong) && *y < arc.1 => {
                Some((*x, *y, *width, *height))
            }
            _ => None,
        })
        .collect();
    assert_eq!(rules.len(), 2, "{rules:?}");
    for rule in &rules {
        near(rule.3, 1.0, "rule width");
        near(rule.1, arc_label.1 + 7.5, "rule centred on the label line");
    }
    near(
        arc_label.5 - (rules[0].0 + rules[0].2),
        20.0,
        "clear left of the label",
    );
    near(arc.1, arc_label.1 + 16.0 + 18.0, "arc title top");
    near(arc.2, 44.0 * 1.15, "arc line height");
    near(arc.3, 44.0 * -0.01, "arc tracking");
    // The chapter: 72 px below the arc, label on its own line box, the title
    // 30/1.2, -0.01 em, 4 px under the label, left-aligned, the prose 22 px
    // below it.
    let chapter_label = labels[1];
    near(chapter_label.1, arc.1 + arc.2 + 72.0, "chapter label top");
    near(
        chapter.1,
        chapter_label.1 + chapter_label.2 + 4.0,
        "chapter title top",
    );
    near(chapter.2, 30.0 * 1.2, "chapter line height");
    near(chapter.3, 30.0 * -0.01, "chapter tracking");
    near(
        chapter.5,
        chapter_label.5,
        "the title starts where the label does",
    );
    let first_row = page.rows()[0].clone();
    near(first_row.0, chapter.5, "the column's left edge");
    near(
        first_row.1,
        chapter.1 + chapter.2 + 22.0,
        "prose below the title",
    );
    // The faces: the labels in Inter 600, in capitals; the titles in the
    // display serif at 400. A screen reader hears the label as written.
    let faces: Vec<(f32, String, gpui_kit::Font)> = page.with_window(|window, _| {
        items
            .iter()
            .filter_map(|item| match item {
                PaintItem::Glyphs { line, .. } => {
                    let id = line.runs.first()?.font_id;
                    let font = window.text_system().get_font_for_id(id)?;
                    Some((f32::from(line.font_size), line.text.to_string(), font))
                }
                _ => None,
            })
            .collect()
    });
    let labels: Vec<_> = faces.iter().filter(|face| face.0 == 11.0).collect();
    assert_eq!(
        labels
            .iter()
            .map(|face| face.1.as_str())
            .collect::<Vec<_>>(),
        ["ARC I", "CHAPTER 1"]
    );
    for label in &labels {
        assert_eq!(label.2.family.as_ref(), "Inter");
        assert_eq!(label.2.weight, gpui_kit::FontWeight(600.0));
    }
    let titles: Vec<_> = faces.iter().filter(|face| face.0 != 11.0).collect();
    assert!(titles.len() >= 3);
    for title in &titles {
        assert_eq!(title.2.family.as_ref(), "Fraunces 72pt", "{}", title.1);
        assert_eq!(title.2.weight, gpui_kit::FontWeight(400.0), "{}", title.1);
    }
    let headings: Vec<String> = page
        .openings()
        .into_iter()
        .map(|(_, _, heading)| heading)
        .collect();
    assert!(headings.contains(&"Arc I: The Rust Road".to_owned()));
    assert!(headings.contains(&"Chapter 1: The Gate".to_owned()));
}
