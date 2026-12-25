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
        self.smart_typography
    }

    /// Turns Smart Typography on or off. Nothing in the program does this yet
    /// (its switch comes with the settings); the tests of the rules do.
    #[doc(hidden)]
    pub fn set_smart_typography(&mut self, on: bool) {
        self.smart_typography = on;
    }

    /// `c` arrives as one ordinary typed character: no composition, no
    /// replacement range. Returns whether the page took it; when it did not,
    /// the caller types it as any other text.
    pub(super) fn type_character(&mut self, c: char, cx: &mut Context<Self>) -> bool {
        if self.composition.is_some() {
            return false;
        }
        let Some(selection) = self.caret.selection else {
            return false;
        };
        if selection.anchor.doc != selection.head.doc {
            return false;
        }
        let doc = selection.head.doc;
        let flags = self.pending_flags();
        let typing = Typing {
            smart: self.smart_typography,
            dash: self.dash,
        };
        self.begin_action(cx);
        self.dash = None;
        let stamp = Stamp {
            origin: Some(cx.entity_id()),
            now: Instant::now(),
        };
        let done = self.session.update(cx, |session, cx| {
            let (typed, mut before) = {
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
            let mut after = before;
            for (index, edit) in typed.edits.iter().cloned().enumerate() {
                let intent = if index == 0 && typed.literal {
                    Intent::Typing
                } else {
                    Intent::Atomic
                };
                after = session
                    .apply_edit(doc, edit, intent, before, stamp, cx)
                    .ok()?;
                before = after;
            }
            Some((after, typed))
        });
        let Some((after, typed)) = done else {
            return false;
        };
        self.caret.pending = typed.pending.map(|flags| Pending {
            place: place_of(doc, after.head),
            flags,
        });
        self.dash = typed.dash;
        self.put_caret(after, cx);
        true
    }
}
