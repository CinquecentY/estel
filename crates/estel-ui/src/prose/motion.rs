//! The motion of marker pins: how a pin rises to the corner of its lifted
//! row and a note unrolls beside it, and how both go back.
//!
//! Everything here is a pure function of the time since a press, so a test
//! reads it at any moment without a window or a wait. The page's animations
//! are these and no others: the pin's rise and settle, the dip when it goes
//! back, and the note's reveal. They share one curve ([`ease_out`]) and the one
//! settling curve the pin's spring uses ([`settle`]); nothing else on the page
//! animates.
//!
//! The times are the design's, counted from the press:
//!
//! | | opening | closing |
//! | --- | --- | --- |
//! | row | lifted at the press | drops in one step when the note is back |
//! | bar and head | 14 px up to 4 px past the corner in 150 ms, back to it by 360 ms | at the corner until the drop, then down to 10 px in 140 ms and up to 14 px by 310 ms after the drop |
//! | note | unrolls over 240 ms from 60 ms | rolls back in 100 ms |

use std::collections::HashMap;
use std::time::{Duration, Instant};

use gpui_kit::base::Easing;

/// How tall the bar of a closed pin is.
pub const REST_BAR: f32 = 14.0;
/// How far above the corner an opening pin goes before it settles back.
pub const OVERSHOOT: f32 = 4.0;
/// How low the bar goes when a pin closes.
pub const DIP_FLOOR: f32 = 10.0;

/// An opening pin goes up to the overshoot in this long.
pub const RISE: Duration = Duration::from_millis(150);
/// And settles back to the corner in this long after that.
pub const SETTLE: Duration = Duration::from_millis(210);
/// The note starts to unroll this long after the press.
pub const NOTE_DELAY: Duration = Duration::from_millis(60);
/// A note unrolls in this long.
pub const NOTE_UNROLL: Duration = Duration::from_millis(240);
/// A whole note rolls back in this long; a partly unrolled one in a share of it.
pub const NOTE_ROLL_BACK: Duration = Duration::from_millis(100);
/// A closing pin goes down to the floor in this long after the drop.
pub const DIP_DOWN: Duration = Duration::from_millis(140);
/// And up to rest in this long after that.
pub const DIP_UP: Duration = Duration::from_millis(170);
/// When the bar and head of a closing pin start to move, from the moment the
/// row drops. The design has them start there; this is the one place to
/// change it.
pub const DIP_STARTS_AT_DROP: Duration = Duration::ZERO;
/// A pin that is not at the corner when it is told to close goes to it in
/// this long, before the row drops.
pub const TO_CORNER: Duration = Duration::from_millis(100);
/// Heights this close are the same height.
const SAME_HEIGHT: f32 = 0.01;

/// The control points of the curve of the page's motion: fast at the start,
/// slow at the end.
const EASE_OUT: [f32; 4] = [0.23, 1.0, 0.32, 1.0];
/// And of the curve the pin settles with: slow at both ends.
const SETTLE_CURVE: [f32; 4] = [0.37, 0.0, 0.63, 1.0];
/// All of a note, or all of a span of time.
const WHOLE: f32 = 1.0;

fn curve([x1, y1, x2, y2]: [f32; 4]) -> Easing {
    Easing::cubic_bezier(x1, y1, x2, y2).unwrap_or_default()
}

/// The curve of the page's motion: fast at the start, slow at the end.
pub fn ease_out() -> Easing {
    curve(EASE_OUT)
}

/// The curve the pin settles with: slow at both ends.
pub fn settle() -> Easing {
    curve(SETTLE_CURVE)
}

/// How a pin and its note look at one moment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    /// How tall the bar is, from its foot on the text.
    pub bar: f32,
    /// How much of the note is shown, from 0 (none) to 1 (all of it).
    pub reveal: f32,
    /// Whether the head stands at the offset it has when the pin is open.
    pub head_at_corner: bool,
}

impl Pose {
    /// A pin at rest, closed.
    pub const fn closed() -> Self {
        Self {
            bar: REST_BAR,
            reveal: 0.0,
            head_at_corner: false,
        }
    }

    /// A pin at rest, open, with its bar `corner` tall.
    pub const fn open(corner: f32) -> Self {
        Self {
            bar: corner,
            reveal: WHOLE,
            head_at_corner: true,
        }
    }
}

/// Where `t`, a time into a span of `length`, is in the span from 0 to 1.
fn share(t: Duration, length: Duration) -> f32 {
    if length.is_zero() {
        WHOLE
    } else {
        (t.as_secs_f32() / length.as_secs_f32()).clamp(0.0, WHOLE)
    }
}

fn mix(from: f32, to: f32, at: f32) -> f32 {
    from + (to - from) * at
}

/// One pin's motion: from the pose it had at the press, towards the pose of
/// the state the press asked for.
#[derive(Debug, Clone, Copy)]
pub struct PinMotion {
    pub from: Pose,
    pub started: Instant,
    pub opening: bool,
    /// How tall the bar is at the corner of the lifted row, as it was when the
    /// motion began.
    pub corner: f32,
}

impl PinMotion {
    pub fn opening(from: Pose, started: Instant, corner: f32) -> Self {
        Self {
            from,
            started,
            opening: true,
            corner,
        }
    }

    pub fn closing(from: Pose, started: Instant, corner: f32) -> Self {
        Self {
            from,
            started,
            opening: false,
            corner,
        }
    }

    fn at_corner(&self) -> bool {
        self.from.head_at_corner && (self.from.bar - self.corner).abs() < SAME_HEIGHT
    }

    /// How long after the press the row drops when the pin is closing: when
    /// the note is back and the bar is at the corner.
    fn roll(&self) -> Duration {
        let note = NOTE_ROLL_BACK.mul_f32(self.from.reveal.clamp(0.0, WHOLE));
        let bar = if (self.from.bar - self.corner).abs() < SAME_HEIGHT {
            Duration::ZERO
        } else {
            TO_CORNER
        };
        note.max(bar)
    }

    /// When the row drops, for a closing pin.
    pub fn drop_at(&self) -> Option<Instant> {
        (!self.opening).then(|| self.started + self.roll())
    }

    /// When the motion is over.
    pub fn ends_at(&self) -> Instant {
        if self.opening {
            let bar = if self.at_corner() {
                Duration::ZERO
            } else {
                RISE + SETTLE
            };
            let delay = if self.at_corner() {
                Duration::ZERO
            } else {
                NOTE_DELAY
            };
            let note = if self.from.reveal >= WHOLE {
                Duration::ZERO
            } else {
                delay + NOTE_UNROLL
            };
            self.started + bar.max(note)
        } else {
            self.started + self.roll() + DIP_STARTS_AT_DROP + DIP_DOWN + DIP_UP
        }
    }

    pub fn finished(&self, now: Instant) -> bool {
        now >= self.ends_at()
    }

    /// The pose at `now`.
    pub fn pose(&self, now: Instant) -> Pose {
        let t = now.saturating_duration_since(self.started);
        if self.opening {
            self.opening_pose(t)
        } else {
            self.closing_pose(t)
        }
    }

    fn opening_pose(&self, t: Duration) -> Pose {
        let (out, back) = (ease_out(), settle());
        let corner = self.corner;
        let at_corner = self.at_corner();
        let bar = if at_corner {
            corner
        } else if t < RISE {
            mix(
                self.from.bar,
                corner + OVERSHOOT,
                out.sample(share(t, RISE)),
            )
        } else {
            mix(
                corner + OVERSHOOT,
                corner,
                back.sample(share(t - RISE, SETTLE)),
            )
        };
        let delay = if at_corner {
            Duration::ZERO
        } else {
            NOTE_DELAY
        };
        let reveal = mix(
            self.from.reveal,
            WHOLE,
            out.sample(share(t.saturating_sub(delay), NOTE_UNROLL)),
        );
        Pose {
            bar,
            reveal,
            head_at_corner: self.from.head_at_corner || t >= RISE,
        }
    }

    fn closing_pose(&self, t: Duration) -> Pose {
        let (out, back) = (ease_out(), settle());
        let roll = self.roll();
        if t < roll {
            let reveal = if self.from.reveal <= 0.0 {
                0.0
            } else {
                self.from.reveal
                    * (WHOLE - out.sample(share(t, NOTE_ROLL_BACK.mul_f32(self.from.reveal))))
            };
            return Pose {
                bar: mix(self.from.bar, self.corner, out.sample(share(t, roll))),
                reveal,
                head_at_corner: self.from.head_at_corner,
            };
        }
        let after = t - roll;
        let bar = match after.checked_sub(DIP_STARTS_AT_DROP) {
            None => self.corner,
            Some(dip) if dip < DIP_DOWN => {
                mix(self.corner, DIP_FLOOR, out.sample(share(dip, DIP_DOWN)))
            }
            Some(dip) => mix(
                DIP_FLOOR,
                REST_BAR,
                back.sample(share(dip - DIP_DOWN, DIP_UP)),
            ),
        };
        Pose {
            bar,
            reveal: 0.0,
            head_at_corner: false,
        }
    }
}

/// A pin of the page: the scene's place on the page, the block's index in the
/// scene and the pin's order among the markers of the block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PinKey {
    pub scene: usize,
    pub block: usize,
    pub ordinal: usize,
}

/// A key press that asked for a motion, until the next layout has the pins to
/// give it to.
#[derive(Debug, Clone)]
pub struct Press {
    pub at: Instant,
    pub opening: bool,
    /// The poses motions that were still running had at the press.
    pub was: HashMap<PinKey, Pose>,
}

/// The motions of the pins of the page.
#[derive(Debug, Default)]
pub struct PinMotions {
    motions: HashMap<PinKey, PinMotion>,
    drop_at: Option<Instant>,
}

impl PinMotions {
    pub fn get(&self, key: &PinKey) -> Option<&PinMotion> {
        self.motions.get(key)
    }

    pub fn insert(&mut self, key: PinKey, motion: PinMotion) {
        self.motions.insert(key, motion);
    }

    /// The poses of the motions at `now`.
    pub fn poses(&self, now: Instant) -> HashMap<PinKey, Pose> {
        self.motions
            .iter()
            .map(|(key, motion)| (*key, motion.pose(now)))
            .collect()
    }

    /// Forgets every motion.
    pub fn clear(&mut self) {
        self.motions.clear();
        self.drop_at = None;
    }

    /// Sets when the rows drop, when the motions close the pins: the last of
    /// their own drops, or `press` when there are none.
    pub fn set_drop(&mut self, press: Instant) {
        self.drop_at = self
            .motions
            .values()
            .filter_map(PinMotion::drop_at)
            .max()
            .or(Some(press));
    }

    /// Whether the rows are still lifted by a closing at `now`.
    pub fn lifted(&self, now: Instant) -> bool {
        self.drop_at.is_some_and(|at| now < at)
    }

    /// Forgets what is over at `now`, and gives whether any motion goes on.
    pub fn retire(&mut self, now: Instant) -> bool {
        self.motions.retain(|_, motion| !motion.finished(now));
        if self.drop_at.is_some_and(|at| now >= at) {
            self.drop_at = None;
        }
        !self.motions.is_empty() || self.drop_at.is_some()
    }

    pub fn is_empty(&self) -> bool {
        self.motions.is_empty()
    }

    /// How many motions are running.
    pub fn len(&self) -> usize {
        self.motions.len()
    }
}

/// Whether the rows are lifted at `now` for a closing motion: until the drop.
pub fn lifted_until(motion: &PinMotion, now: Instant) -> bool {
    motion.drop_at().is_some_and(|at| now < at)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CORNER: f32 = 33.39;

    fn at(start: Instant, millis: u64) -> Instant {
        start + Duration::from_millis(millis)
    }

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.05
    }

    #[test]
    fn opening_follows_the_design_at_each_time() {
        let start = Instant::now();
        let motion = PinMotion::opening(Pose::closed(), start, CORNER);
        let pose = |ms| motion.pose(at(start, ms));
        assert_eq!(pose(0).bar, REST_BAR);
        assert_eq!(pose(0).reveal, 0.0);
        assert!(!pose(0).head_at_corner);
        // The note has not started to unroll at 60 ms, and the bar is on its way.
        assert_eq!(pose(60).reveal, 0.0);
        assert!(pose(60).bar > REST_BAR && pose(60).bar < CORNER + OVERSHOOT);
        // At the peak: 4 px past the corner, head stepped.
        assert!(near(pose(150).bar, CORNER + OVERSHOOT), "{:?}", pose(150));
        assert!(pose(150).head_at_corner);
        // 300 ms: settling, the note almost whole.
        assert!(pose(300).bar < CORNER + OVERSHOOT && pose(300).bar > CORNER);
        assert!(pose(300).reveal > 0.9 && pose(300).reveal <= 1.0);
        // 360 ms: at rest.
        assert!(near(pose(360).bar, CORNER));
        assert_eq!(pose(300).reveal.max(pose(360).reveal), pose(360).reveal);
        assert!(near(pose(360).reveal, 1.0));
        assert!(motion.finished(at(start, 360)));
        assert!(!motion.finished(at(start, 359)));
    }

    #[test]
    fn opening_never_moves_backwards_before_the_peak() {
        let start = Instant::now();
        let motion = PinMotion::opening(Pose::closed(), start, CORNER);
        let mut last = 0.0;
        for ms in 0..=150 {
            let bar = motion.pose(at(start, ms)).bar;
            assert!(bar >= last);
            last = bar;
        }
    }

    #[test]
    fn closing_from_open_follows_the_design() {
        let start = Instant::now();
        let motion = PinMotion::closing(Pose::open(CORNER), start, CORNER);
        let pose = |ms| motion.pose(at(start, ms));
        // At the press the note is whole and the bar at the corner.
        assert_eq!(pose(0).reveal, 1.0);
        assert_eq!(pose(0).bar, CORNER);
        // The note is back at 100 ms, and the row drops then.
        assert_eq!(pose(100).reveal, 0.0);
        assert_eq!(motion.drop_at(), Some(at(start, 100)));
        assert!(lifted_until(&motion, at(start, 99)));
        assert!(!lifted_until(&motion, at(start, 100)));
        // Until then the bar stays at the corner.
        for ms in [0, 40, 99] {
            assert_eq!(pose(ms).bar, CORNER);
            assert!(pose(ms).head_at_corner);
        }
        // 140 ms after the drop it is at the floor; 310 ms after, at rest.
        assert!(near(pose(240).bar, DIP_FLOOR), "{:?}", pose(240));
        assert!(near(pose(410).bar, REST_BAR));
        assert!(!pose(100).head_at_corner);
        assert!(!motion.finished(at(start, 409)));
        assert!(motion.finished(at(start, 410)));
    }

    #[test]
    fn closing_a_partly_open_note_takes_its_share_of_the_time() {
        let start = Instant::now();
        let half = Pose {
            bar: CORNER,
            reveal: 0.5,
            head_at_corner: true,
        };
        let motion = PinMotion::closing(half, start, CORNER);
        assert_eq!(motion.drop_at(), Some(at(start, 50)));
        assert_eq!(motion.pose(at(start, 50)).reveal, 0.0);
        assert!(motion.pose(at(start, 20)).reveal < 0.5);
        assert!(near(motion.pose(at(start, 360)).bar, REST_BAR));
        assert!(motion.finished(at(start, 360)));
    }

    #[test]
    fn closing_during_an_opening_goes_on_to_the_corner_without_overshoot() {
        let start = Instant::now();
        // Pressed again 150 ms in, at the peak, 4 px past the corner.
        let peak = PinMotion::opening(Pose::closed(), start, CORNER).pose(at(start, 150));
        let closing = PinMotion::closing(peak, start, CORNER);
        let mut last = peak.bar;
        for ms in 0..=100 {
            let bar = closing.pose(at(start, ms)).bar;
            assert!(bar <= last + 0.001 && bar >= CORNER - 0.001, "{bar}");
            last = bar;
        }
        assert!(near(closing.pose(at(start, 100)).bar, CORNER));
        // The row drops at 100 ms (the bar needs its time to reach the corner).
        assert_eq!(closing.drop_at(), Some(at(start, 100)));
    }

    #[test]
    fn opening_before_the_drop_keeps_the_bar_at_the_corner() {
        let start = Instant::now();
        let closing = PinMotion::closing(Pose::open(CORNER), start, CORNER);
        let pose = closing.pose(at(start, 40));
        assert!(pose.reveal > 0.0 && pose.reveal < 1.0);
        let reopening = PinMotion::opening(pose, at(start, 40), CORNER);
        for ms in [40, 60, 100, 200, 280] {
            let now = reopening.pose(at(start, ms));
            assert_eq!(now.bar, CORNER, "{ms}");
            assert!(now.head_at_corner);
        }
        // The note unrolls again from the reveal it had, at once.
        assert!(reopening.pose(at(start, 60)).reveal > pose.reveal);
        assert!(reopening.pose(at(start, 40)).reveal == pose.reveal);
        assert!(near(reopening.pose(at(start, 280)).reveal, 1.0));
    }

    #[test]
    fn opening_after_the_drop_rises_from_the_height_it_has() {
        let start = Instant::now();
        let closing = PinMotion::closing(Pose::open(CORNER), start, CORNER);
        let low = closing.pose(at(start, 240));
        assert!(near(low.bar, DIP_FLOOR));
        let reopening = PinMotion::opening(low, at(start, 240), CORNER);
        assert!(near(reopening.pose(at(start, 240)).bar, DIP_FLOOR));
        assert_eq!(reopening.pose(at(start, 240)).reveal, 0.0);
        assert!(near(
            reopening.pose(at(start, 240 + 150)).bar,
            CORNER + OVERSHOOT
        ));
        assert!(near(reopening.pose(at(start, 240 + 360)).bar, CORNER));
    }

    #[test]
    fn a_whole_open_note_has_nothing_left_to_play() {
        let start = Instant::now();
        let motion = PinMotion::opening(Pose::open(CORNER), start, CORNER);
        assert!(motion.finished(start));
        assert_eq!(motion.pose(start), Pose::open(CORNER));
    }

    #[test]
    fn the_curves_start_and_end_where_they_should() {
        assert!(ease_out().sample(0.5) > 0.9);
        assert!((settle().sample(0.5) - 0.5).abs() < 0.01);
        for easing in [ease_out(), settle()] {
            assert_eq!(easing.sample(0.0), 0.0);
            assert!((easing.sample(1.0) - 1.0).abs() < 1e-5);
        }
    }
}
