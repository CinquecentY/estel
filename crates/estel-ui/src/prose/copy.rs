//! The text of a selection, as it goes to the clipboard.

use super::nav::{Page, Pos};
use super::scene_break::MARK;

/// What the selection from `start` to `end`, in the order of the page, holds
/// as plain text: the text as the writer sees it, without marks or list
/// markers; one blank line for every block boundary and every scene boundary
/// inside the selection, whether or not anything of the block beyond the
/// boundary is selected; no scene title; a raw block as its source; a scene
/// break as the mark it is drawn as. A selection with equal ends holds
/// nothing.
pub fn selected_text(page: &dyn Page, start: Pos, end: Pos) -> String {
    if start.order() >= end.order() {
        return String::new();
    }
    let mut parts: Vec<&str> = Vec::new();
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
                let selected = place >= start.order() && place < end.order();
                parts.push(if selected { MARK } else { "" });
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
            parts.push(text.get(from..to.max(from)).unwrap_or(""));
        }
    }
    parts.join("\n\n")
}
