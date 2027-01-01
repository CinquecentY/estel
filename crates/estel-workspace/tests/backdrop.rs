//! What a clean close keeps of a scene for the launcher's backdrop: the
//! paragraphs that end with the caret's, at most 1,000 bytes.

use estel_core::{Block, BlockId, BlockKind};
use estel_workspace::backdrop::text_ending_at;

fn para(text: &str) -> Block {
    Block::new(BlockId(0), BlockKind::Paragraph, text)
}

fn escaped(text: &str, at: Vec<usize>) -> Block {
    para(text).with_escaped(at)
}

fn divider() -> Block {
    Block::new(BlockId(0), BlockKind::SceneDivider, "")
}

#[test]
fn the_text_is_whole_paragraphs_up_to_the_caret_and_cut_only_between_characters() {
    let a = |n: usize| "a".repeat(n);
    let family = "\u{1F469}\u{200D}\u{1F469}\u{200D}\u{1F467}";
    let cases: Vec<(&str, Vec<Block>, usize, String)> = vec![
        ("no block", vec![], 0, String::new()),
        (
            "one paragraph",
            vec![para("She ran.")],
            0,
            "She ran.".into(),
        ),
        (
            "many, none after the caret",
            vec![para("One."), para("Two."), para("Three."), para("Four.")],
            2,
            "One.\n\nTwo.\n\nThree.".into(),
        ),
        (
            "caret in the first",
            vec![para("a"), para("b")],
            0,
            "a".into(),
        ),
        (
            "exactly 1,000 bytes",
            vec![para(&a(500)), para(&"b".repeat(498))],
            1,
            format!("{}\n\n{}", a(500), "b".repeat(498)),
        ),
        (
            "1,001 bytes drops the earlier one",
            vec![para(&a(500)), para(&"b".repeat(499))],
            1,
            "b".repeat(499),
        ),
        (
            "a scene break and an empty paragraph are no paragraphs",
            vec![para("x"), divider(), para(""), para("y")],
            3,
            "x\n\ny".into(),
        ),
        (
            "caret on a scene break",
            vec![para("x"), divider()],
            1,
            "x".into(),
        ),
        (
            "a long caret paragraph drops all before it",
            vec![para("Before."), para(&"w".repeat(1500))],
            1,
            "w".repeat(1000),
        ),
        (
            "one very long word",
            vec![para(&"w".repeat(1500))],
            0,
            "w".repeat(1000),
        ),
        (
            "cut at the last space before the limit",
            vec![para(&"word ".repeat(300))],
            0,
            format!("{}word", "word ".repeat(199)),
        ),
        (
            "two-byte letters",
            vec![para(&format!("a{}", "é".repeat(600)))],
            0,
            format!("a{}", "é".repeat(499)),
        ),
        (
            "a marker across the limit is left out",
            vec![para(&format!("{} [TODO: fix the ferry]", a(990)))],
            0,
            a(990),
        ),
        (
            "a marker with no space before it",
            vec![para(&format!("{}[TODO]", a(996)))],
            0,
            a(996),
        ),
        (
            "escaped markers stay escaped",
            vec![escaped("See [TODO] and [RETCON] here.", vec![4])],
            0,
            "See \\[TODO] and [RETCON] here.".into(),
        ),
        (
            "an escaped marker across the limit is left out",
            vec![escaped(&format!("{}[TODO]", a(996)), vec![996])],
            0,
            a(996),
        ),
        (
            "another script",
            vec![para(&"語".repeat(400))],
            0,
            "語".repeat(333),
        ),
        (
            "emoji",
            vec![para(&family.repeat(60))],
            0,
            family.repeat(55),
        ),
        (
            "combining marks stay with their letter",
            vec![para(&"e\u{301}".repeat(400))],
            0,
            "e\u{301}".repeat(333),
        ),
    ];
    for (name, blocks, caret, expected) in cases {
        let text = text_ending_at(&blocks, caret);
        assert!(text.len() <= 1000, "{name}: {} bytes", text.len());
        assert_eq!(text, expected, "{name}");
    }
}

mod common;

use estel_io::recent::{Backdrop, Kind, OutlineLine, Snippet};
use estel_workspace::WorkspaceSession;
use gpui_kit::{AppContext, TestAppContext};

const NAMES: [&str; 10] = [
    "One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine", "Ten",
];

/// An arc holding a chapter of ten scenes (the n-th has n words) and one
/// scene of its own, then a chapter of two scenes outside any arc.
fn story() -> (tempfile::TempDir, WorkspaceSession) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let scene = |id: &str, title: &str, words: usize| {
        format!(
            "---\nid: {id}\ntitle: {title}\n---\n\n{}\n",
            vec!["w"; words].join(" ")
        )
    };
    let mut manifest = String::from(
        "title: Glass\nmanuscript:\n  - id: arc_1\n    label: Arc\n    title: Book One\n    folder: manuscript/Book\n    children:\n      - id: ch_1\n        label: Chapter\n        title: Arrival\n        folder: manuscript/Book/Arrival\n        children:\n",
    );
    for (n, name) in NAMES.iter().enumerate() {
        let id = format!("s{:02}", n + 1);
        manifest += &format!("          - {{ id: {id}, path: manuscript/Book/Arrival/{id}.md }}\n");
        common::write(
            root,
            &format!("manuscript/Book/Arrival/{id}.md"),
            &scene(&id, name, n + 1),
        );
    }
    manifest += "      - { id: s20, path: manuscript/Book/loose.md }\n";
    manifest += "  - id: ch_2\n    label: Chapter\n    title: Departure\n    folder: manuscript/Departure\n    children:\n";
    manifest += "      - { id: s30, path: manuscript/Departure/s30.md }\n";
    manifest += "      - { id: s31, path: manuscript/Departure/s31.md }\n";
    common::write(root, "manuscript/Book/loose.md", &scene("s20", "Loose", 4));
    common::write(
        root,
        "manuscript/Departure/s30.md",
        &scene("s30", "Leave", 2),
    );
    common::write(
        root,
        "manuscript/Departure/s31.md",
        &scene("s31", "Stay", 3),
    );
    common::write(root, ".story/manifest.yaml", &manifest);
    let (session, skipped) = WorkspaceSession::open_project(root).unwrap();
    assert!(skipped.is_empty());
    (dir, session)
}

fn arc() -> OutlineLine {
    line(Kind::Arc, "Arc I: Book One", 59)
}

fn line(kind: Kind, title: &str, words: u64) -> OutlineLine {
    OutlineLine {
        kind,
        title: title.into(),
        words,
        current: false,
    }
}

fn scenes(range: std::ops::RangeInclusive<usize>, current: usize) -> Vec<OutlineLine> {
    range
        .map(|n| OutlineLine {
            current: n == current,
            ..line(Kind::Scene, &format!("{n:02}. {}", NAMES[n - 1]), n as u64)
        })
        .collect()
}

fn set(session: &WorkspaceSession, scene: &str) -> Backdrop {
    let doc = session.store().of_scene(scene).unwrap();
    match session.backdrop(doc, 0) {
        Snippet::Set(backdrop) => backdrop,
        other => panic!("{scene}: {other:?}"),
    }
}

#[test]
fn the_outline_holds_the_containers_above_and_at_most_eight_lines() {
    let (_dir, session) = story();
    let chapter = line(Kind::Chapter, "Chapter 1: Arrival", 55);

    let middle = set(&session, "s05");
    assert_eq!(middle.scene, "Five");
    assert_eq!(middle.text, "w w w w w");
    let mut expected = vec![arc(), chapter.clone()];
    expected.extend(scenes(3..=8, 5));
    assert_eq!(middle.outline, expected, "a scene in the middle of ten");

    let last = set(&session, "s10");
    let mut expected = vec![arc(), chapter];
    expected.extend(scenes(5..=10, 10));
    assert_eq!(last.outline, expected, "the last of ten");

    let loose = set(&session, "s20");
    assert_eq!(
        loose.outline,
        vec![
            arc(),
            OutlineLine {
                current: true,
                ..line(Kind::Scene, "01. Loose", 4)
            }
        ],
        "a scene directly in an arc"
    );

    let leave = set(&session, "s30");
    assert_eq!(
        leave.outline,
        vec![
            line(Kind::Chapter, "Chapter 2: Departure", 5),
            OutlineLine {
                current: true,
                ..line(Kind::Scene, "01. Leave", 2)
            },
            line(Kind::Scene, "02. Stay", 3),
        ],
        "a chapter outside any arc"
    );
}

#[gpui_kit::test]
async fn an_unsaved_scene_keeps_the_old_backdrop(cx: &mut TestAppContext) {
    let (_dir, session) = story();
    let doc = session.store().of_scene("s05").unwrap();
    let session = cx.new(|_| session);
    common::type_at_end(&session, doc, " more", cx);
    session.read_with(cx, |session, _| {
        assert_eq!(session.backdrop(doc, 0), Snippet::Keep);
    });
}
