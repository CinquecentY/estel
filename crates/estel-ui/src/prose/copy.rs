//! The text of a selection, as it goes to the clipboard.

use super::nav::{Page, Pos};
use super::scene_break::MARK;

/// What the selection from `start` to `end`, in the order of the page, holds
/// as plain text: the text as the writer sees it, without marks or list
/// markers; blocks and scenes one blank line apart, with no line between
/// scenes and no scene title; a raw block as its source; a scene break as the
/// mark it is drawn as. A selection that holds nothing gives nothing.
pub fn selected_text(page: &dyn Page, start: Pos, end: Pos) -> String {
    if start.order() >= end.order() {
        return String::new();
    }
    let mut parts: Vec<String> = Vec::new();
    for scene in start.scene..=end.scene.min(page.scene_count().saturating_sub(1)) {
        for block in 0..page.block_count(scene) {
            let here = (scene, block);
            if here < (start.scene, start.block) || here > (end.scene, end.block) {
                continue;
            }
            if page.is_break(scene, block) {
                // A break has one place; it is selected when the selection
                // reaches past it.
                let place = (scene, block, 0);
                if place >= start.order() && place < end.order() {
                    parts.push(MARK.to_owned());
                }
                continue;
            }
            let text = page.text(scene, block);
            let from = if here == (start.scene, start.block) {
                start.byte
            } else {
                0
            };
            let to = if here == (end.scene, end.block) {
                end.byte
            } else {
                text.len()
            };
            if let Some(part) = text.get(from..to.max(from))
                && !part.is_empty()
            {
                parts.push(part.to_owned());
            }
        }
    }
    parts.join("\n\n")
}
