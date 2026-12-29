//! The kept word counts follow every change, undo and redo, and always equal
//! a count of the text by the one rule; markers never count.

mod common;

use common::{project, type_at_end};
use estel_workspace::WorkspaceSession;
use gpui_kit::{AppContext, TestAppContext};

fn recount(session: &WorkspaceSession) -> usize {
    session
        .store()
        .ids()
        .iter()
        .map(|doc| estel_core::paste::words_of(&session.store().get(*doc).unwrap().doc.blocks))
        .sum()
}

/// A count that shares nothing with the app's: the words of each scene's
/// text as written to disk, past its front matter, with every bracketed
/// note taken out first. Plain test prose only: words of letters and
/// digits between blanks.
fn counted_apart(session: &WorkspaceSession) -> usize {
    session
        .outline()
        .scenes()
        .iter()
        .filter_map(|id| session.store().of_scene(id))
        .map(|doc| {
            let text = session.store().get(doc).unwrap().doc.to_markdown().unwrap();
            let body = match text.strip_prefix("---") {
                Some(rest) => &rest[rest.find("\n---").map_or(0, |at| at + 4)..],
                None => text.as_str(),
            };
            let mut plain = String::new();
            let mut depth = 0usize;
            for ch in body.chars() {
                match ch {
                    '[' => depth += 1,
                    ']' => depth = depth.saturating_sub(1),
                    _ if depth == 0 => plain.push(ch),
                    _ => {}
                }
            }
            plain
                .split_whitespace()
                .filter(|word| word.chars().any(char::is_alphanumeric))
                .count()
        })
        .sum()
}

#[gpui_kit::test]
async fn the_kept_total_equals_a_count_made_apart_through_scenes_a_new_one_and_a_day_label(
    cx: &mut TestAppContext,
) {
    let (_dir, session) = project(&[
        ("a.md", "---\nid: scn_0000000a\n---\n\nOne two three.\n"),
        (
            "b.md",
            "---\nid: scn_0000000b\n---\n\nFour [TODO: not here] five.\n",
        ),
        ("c.md", "---\nid: scn_0000000c\n---\n\nSix.\n"),
    ]);
    let docs = session.store().ids().to_vec();
    let session = cx.new(|_| session);
    let check = |cx: &TestAppContext, what: &str| {
        session.read_with(cx, |s, _| {
            assert_eq!(s.manuscript_words(), counted_apart(s), "{what}");
        });
    };
    check(cx, "opened");
    type_at_end(&session, docs[0], " seven eight", cx);
    check(cx, "first scene");
    type_at_end(&session, docs[2], " nine [RETCON: no] ten eleven", cx);
    check(cx, "third scene");
    type_at_end(&session, docs[1], " twelve", cx);
    check(cx, "second scene");
    session.update(cx, |s, cx| s.undo(&docs, None, cx));
    check(cx, "undo");
    let made = session.update(cx, |s, _| {
        s.create(
            estel_io::creation::Kind::Scene,
            &estel_io::creation::Origin::Plus { selected: None },
            Some("Fresh"),
        )
        .unwrap()
    });
    check(cx, "a new scene");
    assert!(made.doc.is_some(), "the new scene is open");
    type_at_end(&session, docs[2], " thirteen fourteen", cx);
    check(cx, "typing after the new scene");
    session
        .update(cx, |s, _| s.set_chronology(docs[0], Some("Day 3")))
        .unwrap();
    check(cx, "a day label");
    type_at_end(&session, docs[0], " fifteen", cx);
    check(cx, "after the day label");
    session.read_with(cx, |s, _| assert_eq!(s.manuscript_words(), 14));
}

#[gpui_kit::test]
async fn kept_counts_equal_a_recount_through_edits_undo_and_redo(cx: &mut TestAppContext) {
    let (_dir, session) = project(&[
        (
            "a.md",
            "One two three.\n\nFour [TODO: not counted here] five.\n",
        ),
        ("b.md", "Six.\n"),
    ]);
    let doc = session.store().ids()[0];
    let session = cx.new(|_| session);
    let words =
        |cx: &TestAppContext| session.read_with(cx, |s, _| (s.manuscript_words(), recount(s)));
    assert_eq!(words(cx), (6, 6));
    type_at_end(&session, doc, " seven eight", cx);
    assert_eq!(words(cx), (8, 8));
    type_at_end(&session, doc, " [TODO: five words of note here]", cx);
    assert_eq!(words(cx), (8, 8));
    let visible = vec![doc];
    session.update(cx, |s, cx| s.undo(&visible, None, cx));
    assert_eq!(words(cx), (8, 8));
    session.update(cx, |s, cx| s.undo(&visible, None, cx));
    assert_eq!(words(cx), (6, 6));
    session.update(cx, |s, cx| s.redo(&visible, None, cx));
    assert_eq!(words(cx), (8, 8));
    session.read_with(cx, |s, _| {
        let (name, id) = s.holder(doc).unwrap();
        assert_eq!(name, "Chapter 1");
        assert_eq!(s.container_words(&id), 8);
        assert_eq!(s.breadcrumb(doc), ["Chapter 1", "01. a"]);
    });
}
