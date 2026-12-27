//! The key that opens every pin of the page, and the motions it starts.

use std::collections::HashMap;

use gpui_kit::Context;

use super::flow::SceneLayout;
use super::motion::{PinKey, PinMotion, PinMotions, Pose, Press};
use super::pins::corner_height;
use super::view::ProseView;

impl ProseView {
    /// Whether every pin of the page is open for its note.
    pub fn markers_expanded(&self) -> bool {
        self.markers_expanded
    }

    /// How many pins have a motion running. For tests.
    #[doc(hidden)]
    pub fn pin_motions(&self) -> usize {
        self.motions.len()
    }

    /// Whether the last frame asked for another one only to go on with a
    /// motion. For tests.
    #[doc(hidden)]
    pub fn animating(&self) -> bool {
        self.animating
    }

    /// How many lines the notes have shaped since the page opened. For tests.
    #[doc(hidden)]
    pub fn notes_shaped(&self) -> usize {
        self.notes.borrow().shaped()
    }

    /// How many notes and lines of notes the page keeps. For tests.
    #[doc(hidden)]
    pub fn notes_kept(&self) -> usize {
        self.notes.borrow().kept()
    }

    /// The key that opens the notes of every pin, or puts them away. It reads
    /// the system's wish for reduced motion first: with it the page is in its
    /// new state in the next frame. It touches nothing the writer wrote, the
    /// caret, the selection or a marker being edited.
    pub fn toggle_marker_notes(&mut self, cx: &mut Context<Self>) {
        gpui_kit::base::apply_system_reduce_motion(cx);
        let now = cx.background_executor().now();
        let opening = !self.markers_expanded;
        let was = self.motions.poses(now);
        // The lift goes on from where it is, which is all of it or none of
        // it when it is not sliding.
        let lift = self.motions.lift_now(now, self.markers_expanded);
        self.markers_expanded = opening;
        self.motions.clear();
        if !cx.reduce_motion() {
            self.motions.begin_lift(lift, now, opening);
        }
        self.press = if cx.reduce_motion() {
            None
        } else {
            Some(Press {
                at: now,
                opening,
                was,
            })
        };
        cx.notify();
    }
}

/// Ends the motion of a pin that is open for editing: it shows its source
/// and has no motion to play, and when it comes back it is at rest.
pub(super) fn end_editing_pins(motions: &mut PinMotions, layouts: &HashMap<usize, SceneLayout>) {
    if motions.is_empty() {
        return;
    }
    for (&slot, scene) in layouts {
        for (block, placed) in scene.blocks.iter().enumerate() {
            let mut ordinal = 0;
            for row in &placed.layout.rows {
                for pin in row
                    .pins
                    .iter()
                    .filter(|pin| pin.range.start >= row.range.start)
                {
                    if !pin.collapsed {
                        motions.end_pin(slot, block, ordinal);
                    }
                    ordinal += 1;
                }
            }
        }
    }
}

/// Gives the pins that are on the screen the motion the last key press
/// asked for, from the pose each had at the press. The pins are the ones
/// of the layout, which is lifted when the press opened or is closing; a
/// pin that is not on the screen shows the state the key chose when it
/// comes in.
pub(super) fn start_motions(
    press: Option<Press>,
    motions: &mut PinMotions,
    layouts: &HashMap<usize, SceneLayout>,
    visible: &[(usize, f32)],
    pane_height: f32,
) {
    let Some(press) = press else {
        return;
    };
    for &(slot, top) in visible {
        let Some(scene) = layouts.get(&slot) else {
            continue;
        };
        for (block, placed) in scene.blocks.iter().enumerate() {
            let mut ordinal = 0;
            for row in &placed.layout.rows {
                let first = ordinal;
                let starting: Vec<&super::layout::PinPlace> = row
                    .pins
                    .iter()
                    .filter(|pin| pin.range.start >= row.range.start)
                    .collect();
                ordinal += starting.len();
                let y = top + placed.y + row.y;
                if y + row.height <= 0.0 || y - row.lift >= pane_height {
                    continue;
                }
                for (nth, pin) in starting.iter().enumerate() {
                    if !pin.collapsed || pin.note.is_none() {
                        continue;
                    }
                    let key = PinKey {
                        scene: slot,
                        block,
                        ordinal: first + nth,
                        who: PinKey::who(pin.kind, &pin.range),
                    };
                    let corner = corner_height(row.height, row.size, row.full_lift);
                    let from = press.was.get(&key).copied().unwrap_or(if press.opening {
                        Pose::closed()
                    } else {
                        Pose::open(corner)
                    });
                    let motion = if press.opening {
                        PinMotion::opening(from, press.at, corner)
                    } else {
                        PinMotion::closing(from, press.at, corner)
                    };
                    motions.insert(key, motion);
                }
            }
        }
    }
    if !press.opening {
        motions.set_drop(press.at);
    }
}
