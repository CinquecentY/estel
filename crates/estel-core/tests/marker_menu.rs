//! What a pin's right-click menu does to the text: keep a marker as plain
//! text, or delete it. Each is one change that touches only the marker.

use estel_core::edit;
use estel_core::{Block, SceneDoc};

fn scene(markdown: &str) -> SceneDoc {
    SceneDoc::parse(markdown).expect("a scene")
}

fn written(doc: &SceneDoc) -> String {
    doc.to_markdown().expect("written")
}

fn apply(doc: &mut SceneDoc, edit: edit::Edit) -> Vec<Block> {
    let before = doc.blocks.clone();
    edit.change.apply(&mut doc.blocks).expect("applies");
    before
}

const SOURCE: &str = "The vault [TODO: check the seal] was cold. Then [RETCON] again.\n";

#[test]
fn keeping_a_marker_as_text_writes_the_escape_and_reads_back_as_plain_text() {
    let mut doc = scene(SOURCE);
    let start = doc.blocks[0].text().find('[').expect("a marker");
    let edit = edit::keep_as_text(&doc.blocks, 0, start).expect("an edit");
    assert_eq!(edit.change.removed.len(), 1);
    assert_eq!(edit.change.inserted.len(), 1);
    let before = apply(&mut doc, edit.clone());
    assert_eq!(
        written(&doc),
        "The vault \\[TODO: check the seal] was cold. Then [RETCON] again.\n"
    );
    // The text the page shows is unchanged; only the marker stopped being one.
    assert_eq!(doc.blocks[0].text(), before[0].text());
    let markers = doc.blocks[0].markers();
    assert!(markers[0].escaped && !markers[1].escaped);
    // It reads back the same from the file.
    let again = scene(&written(&doc));
    assert_eq!(again.blocks[0].text(), doc.blocks[0].text());
    assert_eq!(again.blocks[0].escaped(), doc.blocks[0].escaped());
    assert_eq!(written(&again), written(&doc));
    edit.change.unapply(&mut doc.blocks).expect("unapplies");
    assert_eq!(written(&doc), SOURCE);
}

#[test]
fn deleting_a_marker_removes_exactly_its_brackets_and_what_is_between() {
    let mut doc = scene(SOURCE);
    let start = doc.blocks[0].text().find("[RETCON]").expect("a marker");
    let edit = edit::delete_marker(&doc.blocks, 0, start).expect("an edit");
    let _ = apply(&mut doc, edit.clone());
    assert_eq!(
        written(&doc),
        "The vault [TODO: check the seal] was cold. Then  again.\n"
    );
    edit.change.unapply(&mut doc.blocks).expect("unapplies");
    assert_eq!(written(&doc), SOURCE);

    let start = doc.blocks[0].text().find('[').expect("a marker");
    let edit = edit::delete_marker(&doc.blocks, 0, start).expect("an edit");
    let _ = apply(&mut doc, edit);
    assert_eq!(written(&doc), "The vault  was cold. Then [RETCON] again.\n");
}

#[test]
fn deleting_a_marker_keeps_the_bold_and_italic_around_it() {
    let source = "*Before [TODO] after* and **more**.\n";
    let mut doc = scene(source);
    let start = doc.blocks[0].text().find('[').expect("a marker");
    let edit = edit::delete_marker(&doc.blocks, 0, start).expect("an edit");
    let _ = apply(&mut doc, edit);
    assert_eq!(written(&doc), "*Before  after* and **more**.\n");
}

#[test]
fn neither_action_works_on_an_escaped_marker_or_on_plain_brackets() {
    let doc = scene("Kept \\[TODO] and [REDACTED] here.\n");
    let escaped = doc.blocks[0].text().find("[TODO]").expect("brackets");
    let plain = doc.blocks[0].text().find("[REDACTED]").expect("brackets");
    for start in [escaped, plain, 0, 999] {
        assert!(edit::keep_as_text(&doc.blocks, 0, start).is_none());
        assert!(edit::delete_marker(&doc.blocks, 0, start).is_none());
    }
    assert!(edit::keep_as_text(&doc.blocks, 7, escaped).is_none());
    assert!(edit::delete_marker(&doc.blocks, 7, escaped).is_none());
}
