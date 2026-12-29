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
