//! The Markdown a scene is shown as is the body a save writes, and showing
//! it writes nothing and changes nothing.

mod common;

use common::{chapter, project, type_at_end};
use estel_workspace::DocId;
use gpui_kit::{AppContext, TestAppContext};

/// Every block form the editor writes, with marks, markers, an escape and a
/// scene break.
const BODY: &str = "# One\n\n## Two\n\n### Three\n\n> A quote with **bold**.\n\n- item\n- other\n\n1. first\n2. second\n\nSome *italic*, **bold**, ~~struck~~ and \\*escaped\\* words [TODO: fix this] and [RETCON: later].\n\n* * *\n\nLast line.\n";

fn with_header(id: &str) -> String {
    format!("---\nid: {id}\ntitle: Every Form\n---\n\n{BODY}")
}

fn body(text: &str) -> String {
    let body = estel_io::frontmatter::split(text).unwrap().body;
    body.trim_start_matches('\n').to_owned()
}

fn file_of(dir: &tempfile::TempDir, name: &str) -> std::path::PathBuf {
    chapter(dir.path()).join(name)
}

fn doc_named(session: &estel_workspace::WorkspaceSession, name: &str) -> DocId {
    *session
        .store()
        .ids()
        .iter()
        .find(|id| session.store().get(**id).unwrap().path.ends_with(name))
        .unwrap()
}

#[gpui_kit::test]
async fn the_shown_markdown_is_the_body_a_save_writes_and_showing_it_changes_nothing(
    cx: &mut TestAppContext,
) {
    let header = with_header("scn_0000000a");
    let empty = "---\nid: scn_0000000c\ntitle: Empty\n---\n";
    let scripts = "---\nid: scn_0000000d\n---\n\nShe wrote 東京 and Ελλάδα, then 🙂‍↔️ and 👩🏽‍💻.\n\nЖили-были *дед* и **баба**.\n";
    let stars = "---\nid: scn_0000000e\n---\n\nBefore.\n\n* * *\n\nAfter.\n";
    // With its id, a new scene that still needs one stamped, an empty
    // scene, other scripts and emoji, and a file whose break is `* * *`.
    let files = [
        ("a.md", header.as_str()),
        ("b.md", BODY),
        ("c.md", empty),
        ("d.md", scripts),
        ("e.md", stars),
    ];
    let (dir, session) = project(&files);
    let session = cx.new(|_| session);
    for (name, _) in files {
        let doc = session.read_with(cx, |s, _| doc_named(s, name));
        let path = file_of(&dir, name);
        // Unedited: the body of the file as it is on disk.
        let bytes = std::fs::read(&path).unwrap();
        let (shown, before) = session.read_with(cx, |s, _| {
            let open = s.store().get(doc).unwrap();
            (s.store().markdown(doc).unwrap(), open.doc.clone())
        });
        assert_eq!(
            shown,
            body(&String::from_utf8(bytes.clone()).unwrap()),
            "{name}"
        );
        if before.blocks.is_empty() {
            assert_eq!(shown, "", "{name}: an empty scene shows nothing");
            session.update(cx, |s, _| s.save(doc).unwrap());
            let saved = std::fs::read_to_string(&path).unwrap();
            assert_eq!(shown, body(&saved), "{name}");
            continue;
        }
        // Edited: the body the next save writes.
        type_at_end(&session, doc, " More.", cx);
        let (shown, edited, version) = session.read_with(cx, |s, _| {
            let open = s.store().get(doc).unwrap();
            (
                s.store().markdown(doc).unwrap(),
                open.doc.clone(),
                open.version,
            )
        });
        assert_ne!(edited, before, "{name}: the edit took");
        session.read_with(cx, |s, _| {
            let open = s.store().get(doc).unwrap();
            // Showing it twice stamps no id and changes nothing.
            assert_eq!(s.store().markdown(doc).unwrap(), shown);
            assert_eq!(open.doc, edited, "{name}");
            assert_eq!(open.version, version, "{name}");
            assert!(s.is_dirty(doc), "{name}: still unsaved");
        });
        assert_eq!(
            std::fs::read(&path).unwrap(),
            bytes,
            "{name}: nothing written"
        );
        session.update(cx, |s, _| s.save(doc).unwrap());
        let saved = std::fs::read_to_string(&path).unwrap();
        assert_eq!(shown, body(&saved), "{name}");
        assert!(shown.contains("More."), "{name}: {shown}");
    }
}
