//! What a clean close keeps of a project for the launcher's backdrop.

use std::ops::Range;

use estel_core::marker::markers_in;
use estel_core::{Block, BlockKind, grapheme_starts};
use estel_io::recent::{Backdrop, Kind, OutlineLine, Snippet};

use crate::outline::{Scope, scene_name};
use crate::{DocId, WorkspaceSession};

/// The most bytes of text a backdrop keeps.
pub const TEXT_LIMIT: usize = 1000;

/// The most lines a backdrop's outline shows.
pub const OUTLINE_LINES: usize = 8;

impl WorkspaceSession {
    /// What the backdrop keeps of the scene of `doc` with the caret in its
    /// block `block`: its name, its text up to that block, and the outline
    /// around it. Keep when the scene has changes not saved, so that they
    /// never leave the project; Clear when there is no such scene.
    pub fn backdrop(&self, doc: DocId, block: usize) -> Snippet {
        let Some(open) = self.store().get(doc) else {
            return Snippet::Clear;
        };
        if open.is_dirty() {
            return Snippet::Keep;
        }
        let outline = open
            .scene_id
            .as_deref()
            .map(|id| self.outline_around(id))
            .unwrap_or_default();
        Snippet::Set(Backdrop {
            scene: scene_name(Some(&open.title())),
            text: text_ending_at(&open.doc.blocks, block),
            outline,
        })
    }

    /// The containers that hold `scene`, the outermost first, then the
    /// scenes beside it in its own container, as many as fit with it near
    /// the middle.
    fn outline_around(&self, scene: &str) -> Vec<OutlineLine> {
        let tree = self.outline();
        let mut containers = tree.containers_of(scene);
        containers.drain(..containers.len().saturating_sub(OUTLINE_LINES - 1));
        let mut lines: Vec<OutlineLine> = containers
            .into_iter()
            .map(|id| OutlineLine {
                kind: match tree.container(&id) {
                    Some(entry) if entry.roman => Kind::Arc,
                    _ => Kind::Chapter,
                },
                title: self.label_of(&Scope::Container(id.clone())),
                words: self.container_words(&id) as u64,
                current: false,
            })
            .collect();
        let group = tree.group_of(scene);
        let room = OUTLINE_LINES - lines.len();
        let at = group.iter().position(|id| id == scene).unwrap_or(0);
        let start = at
            .saturating_sub((room - 1) / 2)
            .min(group.len().saturating_sub(room));
        lines.extend(group.iter().skip(start).take(room).map(|id| OutlineLine {
            kind: Kind::Scene,
            title: self.label_of(&Scope::Scene(id.clone())),
            words: self.scene_words(id).unwrap_or(0) as u64,
            current: id == scene,
        }));
        lines
    }
}

/// The text of the paragraphs of `blocks` that end with the one at `caret`,
/// at most [`TEXT_LIMIT`] bytes, a blank line between two paragraphs. The
/// earliest paragraphs go first. A caret's paragraph longer than the limit
/// keeps its start, cut at the last blank before the limit, else between
/// two characters, and never inside a marker. Escaped markers keep their
/// backslash.
pub fn text_ending_at(blocks: &[Block], caret: usize) -> String {
    let Some(upto) = blocks.get(..=caret) else {
        return String::new();
    };
    let mut kept: Vec<String> = Vec::new();
    let mut length = 0;
    for block in upto.iter().rev().filter(|block| is_prose(block)) {
        let (text, markers) = written(block);
        if kept.is_empty() && text.len() > TEXT_LIMIT {
            kept.push(cut(&text, &markers));
            break;
        }
        let joined = length + if kept.is_empty() { 0 } else { 2 } + text.len();
        if joined > TEXT_LIMIT {
            break;
        }
        length = joined;
        kept.push(text);
    }
    kept.reverse();
    kept.join("\n\n")
}

fn is_prose(block: &Block) -> bool {
    !matches!(
        block.kind(),
        BlockKind::SceneDivider | BlockKind::RawPassthrough
    ) && !block.text().is_empty()
}

/// The block's text with a backslash before each escaped marker, and where
/// each marker lies in it, its backslash included.
fn written(block: &Block) -> (String, Vec<Range<usize>>) {
    let text = block.text();
    let escaped = block.escaped();
    let before = |at: usize| escaped.iter().filter(|&&each| each < at).count();
    let markers = markers_in(text)
        .into_iter()
        .map(|found| {
            found.range.start + before(found.range.start)..found.range.end + before(found.range.end)
        })
        .collect();
    let mut out = String::with_capacity(text.len() + escaped.len());
    let mut from = 0;
    for &at in escaped {
        out.push_str(&text[from..at]);
        out.push('\\');
        from = at;
    }
    out.push_str(&text[from..]);
    (out, markers)
}

fn cut(text: &str, markers: &[Range<usize>]) -> String {
    let blank = text
        .char_indices()
        .take_while(|&(at, _)| at <= TEXT_LIMIT)
        .filter(|(_, c)| c.is_whitespace())
        .last()
        .map(|(at, _)| at);
    let mut at = blank.unwrap_or_else(|| {
        grapheme_starts(text)
            .into_iter()
            .take_while(|&at| at <= TEXT_LIMIT)
            .last()
            .unwrap_or(0)
    });
    if let Some(marker) = markers.iter().find(|m| m.start < at && at < m.end) {
        at = marker.start;
    }
    text[..at].trim_end().to_owned()
}
