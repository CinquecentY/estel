//! One typed character: it goes in as ordinary typing, and when a rule of
//! Smart Typography or a live Markdown trigger applies, the conversion that
//! follows is a step of its own. The rules are in `estel-core`; this decides
//! whether the text that arrived is one ordinary typed character, asks them,
//! and hands the edits to the session one after the other.

use std::time::Instant;

use estel_core::edit::{Selection as Core, Typing, type_char};
use estel_workspace::{DocSelection, Intent, Stamp};
use gpui_kit::Context;

use super::caret::Pending;
use super::edit::{cursor_of, place_of, point_of};
use super::view::ProseView;

impl ProseView {
    /// Whether Smart Typography is on.
    pub fn smart_typography(&self) -> bool {
        self.look.smart_typography
    }

    /// Turns Smart Typography on or off. Nothing in the program does this yet
    /// (its switch comes with the settings); the tests of the rules do.
    #[doc(hidden)]
    pub fn set_smart_typography(&mut self, on: bool) {
        self.look.smart_typography = on;
    }

    /// `c` arrives as one ordinary typed character: no composition, no
    /// replacement range. Returns whether the page took it; when it did not,
    /// the caller types it as any other text.
    pub(super) fn type_character(&mut self, c: char, cx: &mut Context<Self>) -> bool {
        if self.composition.is_some() {
            return false;
        }
        self.leave_marker_before_key(cx);
        let Some(selection) = self.caret.selection else {
            return false;
        };
        if selection.anchor.doc != selection.head.doc {
            return false;
        }
        let doc = selection.head.doc;
        let flags = self.pending_flags();
        let typing = Typing {
            smart: self.look.smart_typography,
            dash: self.dash,
        };
        self.begin_action(cx);
        let stamp = Stamp {
            origin: Some(cx.entity_id()),
            now: Instant::now(),
        };
        let mut carried = self.carry_editing(cx);
        let done = self.session.update(cx, |session, cx| {
            let (mut typed, before) = {
                let blocks = &session.store().get(doc)?.doc.blocks;
                let anchor = point_of(blocks, &selection.anchor)?;
                let head = point_of(blocks, &selection.head)?;
                let before = DocSelection {
                    doc,
                    anchor: cursor_of(blocks, anchor),
                    head: cursor_of(blocks, head),
                };
                (
                    type_char(blocks, Core { anchor, head }, c, flags, &typing)?,
                    before,
                )
            };
            let (after, whole) = apply_in_turn(typed.edits.len(), before, |index, before| {
                let intent = if index == 0 && typed.literal {
                    Intent::Typing
                } else {
                    Intent::Atomic
                };
                if let Some(carried) = carried.as_mut() {
                    carried.through(&typed.edits[index].change);
                }
                session
                    .apply_edit(doc, typed.edits[index].clone(), intent, before, stamp, cx)
                    .ok()
            })?;
            if !whole {
                typed.pending = None;
                typed.dash = None;
            }
            Some((after, typed))
        });
        let Some((after, typed)) = done else {
            return false;
        };
        self.follow_marker(carried, cx);
        self.caret.pending = typed.pending.map(|flags| Pending {
            place: place_of(doc, after.head),
            flags,
        });
        self.dash = typed.dash;
        self.put_caret(after, cx);
        if c == ']' {
            self.open_marker_just_closed(cx);
        }
        true
    }
}

/// Puts `count` edits in one after the other, each from where the one before
/// left the selection. `None` when the first does not go in: nothing changed
/// and the character may be typed as any other text. When a later one does not
/// go in, the ones before it stand, so the result is still `Some` (the
/// character is in the page and must not be typed again) and the flag is
/// false.
fn apply_in_turn<S: Copy>(
    count: usize,
    start: S,
    mut apply: impl FnMut(usize, S) -> Option<S>,
) -> Option<(S, bool)> {
    let mut at = start;
    for index in 0..count {
        match apply(index, at) {
            Some(next) => at = next,
            None if index == 0 => return None,
            None => return Some((at, false)),
        }
    }
    Some((at, true))
}

#[cfg(test)]
mod tests {
    use super::apply_in_turn;

    #[test]
    fn a_character_already_in_the_page_is_never_reported_as_not_taken() {
        let mut seen = Vec::new();
        let done = apply_in_turn(3, 0, |index, at| {
            seen.push((index, at));
            (index < 2).then_some(at + 1)
        });
        assert_eq!(done, Some((2, false)));
        assert_eq!(seen, [(0, 0), (1, 1), (2, 2)]);
    }

    #[test]
    fn only_a_first_edit_that_fails_leaves_the_character_to_the_caller() {
        assert_eq!(apply_in_turn(2, 0, |_, _| None::<i32>), None);
        assert_eq!(apply_in_turn(2, 0, |_, at| Some(at + 1)), Some((2, true)));
        assert_eq!(apply_in_turn(0, 5, |_, at| Some(at)), Some((5, true)));
    }
}
