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

/// Each action on the marker at `start` of block `index`: the file it writes
/// reads back to what the page shows, and writes the same again.
fn round_trip(source: &str, index: usize, find: &str, keep: bool) -> String {
    let mut doc = scene(source);
    let start = doc.blocks[index].text().find(find).expect("the marker");
    let edit = if keep {
        edit::keep_as_text(&doc.blocks, index, start)
    } else {
        edit::delete_marker(&doc.blocks, index, start)
    }
    .expect("an edit");
    let before: Vec<Block> = doc.blocks.clone();
    let _ = apply(&mut doc, edit.clone());
    let file = written(&doc);
    let again = scene(&file);
    assert_eq!(again.blocks.len(), doc.blocks.len(), "{file:?}");
    for (read, shown) in again.blocks.iter().zip(&doc.blocks) {
        assert_eq!(read.kind(), shown.kind(), "{file:?}");
        assert_eq!(read.text(), shown.text(), "{file:?}");
        assert_eq!(read.marks(), shown.marks(), "{file:?}");
        assert_eq!(read.escaped(), shown.escaped(), "{file:?}");
    }
    assert_eq!(written(&again), file, "a second save writes the same");
    // Only the marker's block changed.
    for (index_now, (now, was)) in doc.blocks.iter().zip(&before).enumerate() {
        if index_now != index {
            assert_eq!(now.text(), was.text());
        }
    }
    edit.change.unapply(&mut doc.blocks).expect("unapplies");
    assert_eq!(doc.blocks, before);
    file
}

#[test]
fn a_marker_alone_in_bold_or_italic_reloads_as_the_page_shows_it() {
    for keep in [false, true] {
        let file = round_trip("A **[TODO]** b.\n", 0, "[TODO]", keep);
        assert!(!file.contains("****"), "{file:?}");
        let file = round_trip("A *[TODO: x]* b.\n", 0, "[TODO", keep);
        assert!(!file.contains("**"), "{file:?}");
    }
    assert_eq!(
        round_trip("A **[TODO]** b.\n", 0, "[TODO]", false),
        "A  b.\n"
    );
    assert_eq!(
        round_trip("A *[TODO: x]* b.\n", 0, "[TODO", false),
        "A  b.\n"
    );
}

#[test]
fn two_markers_side_by_side_change_one_at_a_time() {
    assert_eq!(
        round_trip("a [TODO][RETCON] b\n", 0, "[RETCON]", false),
        "a [TODO] b\n"
    );
    assert_eq!(
        round_trip("a [TODO][RETCON] b\n", 0, "[TODO]", true),
        // The writer escapes the `]` too, so the two never read as a link.
        "a \\[TODO\\][RETCON] b\n"
    );
}

#[test]
fn a_marker_in_a_list_item_or_a_quote_keeps_its_block() {
    assert_eq!(
        round_trip("- one [TODO] two\n- three\n", 0, "[TODO]", false),
        "- one  two\n- three\n"
    );
    assert_eq!(
        round_trip("- one [TODO] two\n- three\n", 0, "[TODO]", true),
        "- one \\[TODO] two\n- three\n"
    );
    assert_eq!(
        round_trip("> said [RETCON: no] so\n", 0, "[RETCON", false),
        "> said  so\n"
    );
    assert_eq!(
        round_trip("> said [RETCON: no] so\n", 0, "[RETCON", true),
        "> said \\[RETCON: no] so\n"
    );
}

#[test]
fn a_marker_next_to_an_escaped_one_leaves_the_escaped_one_as_it_is() {
    let source = "x \\[TODO][TODO] y\n";
    let doc = scene(source);
    let live = doc.blocks[0]
        .markers()
        .into_iter()
        .find(|marker| !marker.escaped)
        .expect("a live marker")
        .found
        .range
        .start;
    let text = doc.blocks[0].text().to_owned();
    let find = &text[live..];
    assert_eq!(round_trip(source, 0, find, false), "x \\[TODO] y\n");
    assert_eq!(
        round_trip(source, 0, find, true),
        "x \\[TODO\\]\\[TODO] y\n"
    );
}
