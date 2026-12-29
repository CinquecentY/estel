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
//! | row | lifted at the press | closes with the dip, from when the last note is back |
//! | bar and head | 14 px up to 4 px past the corner in 150 ms, back to it by 360 ms | stay as they are until the drop, then down to 10 px in 95 ms and up to 14 px by 210 ms after the drop |
//! | note | unrolls over 240 ms from 60 ms | rolls back in 100 ms |
//!
//! A whole note is back at 100 ms, so a close is over 310 ms after the press.
//!
//! The row drops once for the whole page, when the last note of the pins
//! that close is back, and every closing pin starts its dip then, on one
//! clock. A pin whose note is back earlier waits where it is; when no pin has
//! a note to roll back, the row drops at the press.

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
/// A closing pin goes down to the floor in this long after the drop, and the
/// lifted rows close over the same time.
pub const DIP_DOWN: Duration = Duration::from_millis(95);
/// And up to rest in this long after that.
pub const DIP_UP: Duration = Duration::from_millis(115);
/// When the bar and head of a closing pin start to move, from the moment the
/// row drops. The design has them start there; this is the one place to
/// change it.
pub const DIP_STARTS_AT_DROP: Duration = Duration::ZERO;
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
    /// When the row drops, for a closing pin: the moment the page's last note
    /// is back, which every closing pin shares.
    drop: Instant,
}

impl PinMotion {
    pub fn opening(from: Pose, started: Instant, corner: f32) -> Self {
        Self {
            from,
            started,
            opening: true,
            corner,
            drop: started,
        }
    }

    /// A pin that closes. Alone it drops its row when its own note is back;
    /// the page puts every closing pin on one drop ([`PinMotions::set_drop`]).
    pub fn closing(from: Pose, started: Instant, corner: f32) -> Self {
        let note = NOTE_ROLL_BACK.mul_f32(from.reveal.clamp(0.0, WHOLE));
        Self {
            from,
            started,
            opening: false,
            corner,
            drop: started + note,
        }
    }

    fn at_corner(&self) -> bool {
        self.from.head_at_corner && (self.from.bar - self.corner).abs() < SAME_HEIGHT
    }

    /// How long its note takes to roll back, for a closing pin.
    fn roll(&self) -> Duration {
        NOTE_ROLL_BACK.mul_f32(self.from.reveal.clamp(0.0, WHOLE))
    }

    /// When the row drops, for a closing pin.
    pub fn drop_at(&self) -> Option<Instant> {
        (!self.opening).then_some(self.drop)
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
            self.drop + DIP_STARTS_AT_DROP + DIP_DOWN + DIP_UP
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
        let drop = self.drop.saturating_duration_since(self.started);
        if t < drop {
            // The note rolls back; the bar and the head wait where they are.
            let roll = self.roll();
            let reveal = if roll.is_zero() {
                0.0
            } else {
                self.from.reveal * (WHOLE - out.sample(share(t, roll)))
            };
            return Pose {
                bar: self.from.bar,
                reveal,
                head_at_corner: self.from.head_at_corner,
            };
        }
        let bar = match (t - drop).checked_sub(DIP_STARTS_AT_DROP) {
            None => self.from.bar,
            Some(dip) if dip < DIP_DOWN => {
                mix(self.from.bar, DIP_FLOOR, out.sample(share(dip, DIP_DOWN)))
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
/// scene, the pin's order among the markers of the block, and what the pin
/// is (its kind and its place in the block's text). A motion belongs to the pin it was
/// started for: a pin that is another one now, by an edit that moved the
/// others along, finds no motion.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PinKey {
    pub scene: usize,
    pub block: usize,
    pub ordinal: usize,
    pub who: u64,
}

impl PinKey {
    /// What a pin is, as far as the key tells it from the others of its block:
    /// its kind and the bytes of the block its marker takes.
    pub fn who(kind: usize, range: &std::ops::Range<usize>) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        kind.hash(&mut hasher);
        range.hash(&mut hasher);
        hasher.finish()
    }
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

/// How the lift of the lifted rows goes from what it is to what the press
/// asked for: all of it, over the time the bar rises, or none of it, from the
/// moment the rows drop, over the time the bar dips.
#[derive(Debug, Clone, Copy)]
struct LiftRamp {
    from: f32,
    started: Instant,
    opening: bool,
    /// When the lift starts to shrink, for a closing press.
    drop: Instant,
}

impl LiftRamp {
    fn ends_at(&self) -> Instant {
        if self.opening {
            self.started + RISE
        } else {
            self.drop + DIP_DOWN
        }
    }

    /// How much of the lift there is at `now`, from 0 to 1.
    fn scale(&self, now: Instant) -> f32 {
        let out = ease_out();
        if self.opening {
            let t = now.saturating_duration_since(self.started);
            mix(self.from, WHOLE, out.sample(share(t, RISE)))
        } else {
            let t = now.saturating_duration_since(self.drop);
            mix(self.from, 0.0, out.sample(share(t, DIP_DOWN)))
        }
    }
}

/// The motions of the pins of the page.
#[derive(Debug, Default)]
pub struct PinMotions {
    motions: HashMap<PinKey, PinMotion>,
    drop_at: Option<Instant>,
    ramp: Option<LiftRamp>,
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
        self.ramp = None;
    }

    /// How much of the lift the rows have at `now`, from 0 to 1: the lift
    /// that is sliding, or all of it when it is not.
    pub fn lift_scale(&self, now: Instant) -> f32 {
        self.ramp.map_or(WHOLE, |ramp| ramp.scale(now))
    }

    /// How much of the lift the rows have at `now` when `open` says whether
    /// the page is open, for a press that takes the lift from there.
    pub fn lift_now(&self, now: Instant, open: bool) -> f32 {
        self.ramp
            .map_or(if open { WHOLE } else { 0.0 }, |ramp| ramp.scale(now))
    }

    /// Starts the lift sliding from `from` at the press at `started`. A
    /// closing lift holds until the notes are back: until the drop that
    /// [`Self::set_drop`] gives, which is by default the time a whole note
    /// takes to roll back.
    pub fn begin_lift(&mut self, from: f32, started: Instant, opening: bool) {
        self.ramp = Some(LiftRamp {
            from,
            started,
            opening,
            drop: started + NOTE_ROLL_BACK,
        });
    }

    /// Whether the lift is still sliding at `now`, which keeps the rows laid
    /// out lifted.
    pub fn sliding(&self, now: Instant) -> bool {
        self.ramp.is_some_and(|ramp| now < ramp.ends_at())
    }

    /// Sets when the rows drop, when the motions close the pins: the last of
    /// their own drops, or `press` when no pin has a note to roll back. Every
    /// closing pin then has that drop, and starts its dip there.
    pub fn set_drop(&mut self, press: Instant) {
        let drop = self
            .motions
            .values()
            .filter_map(PinMotion::drop_at)
            .max()
            .unwrap_or(press);
        for motion in self.motions.values_mut().filter(|m| !m.opening) {
            motion.drop = drop;
        }
        self.drop_at = Some(drop);
        if let Some(ramp) = self.ramp.as_mut().filter(|ramp| !ramp.opening) {
            ramp.drop = drop;
        }
    }

    /// Whether the rows are still lifted by a closing at `now`.
    pub fn lifted(&self, now: Instant) -> bool {
        self.drop_at.is_some_and(|at| now < at)
    }

    /// Forgets what is over at `now`, and gives whether any motion goes on.
    pub fn retire(&mut self, now: Instant) -> bool {
        self.motions.retain(|_, motion| !motion.finished(now));
        if self.motions.is_empty() || self.drop_at.is_some_and(|at| now >= at) {
            self.drop_at = None;
        }
        if !self.sliding(now) {
            self.ramp = None;
        }
        !self.motions.is_empty() || self.drop_at.is_some() || self.ramp.is_some()
    }

    /// Ends the motion of the pin at this place, whoever it was started for.
    pub fn end_pin(&mut self, scene: usize, block: usize, ordinal: usize) {
        self.motions
            .retain(|key, _| (key.scene, key.block, key.ordinal) != (scene, block, ordinal));
        self.forget_drop_when_empty();
    }

    /// Ends the motions of the pins of the blocks `blocks` of the scene.
    pub fn end_blocks(&mut self, scene: usize, blocks: std::ops::Range<usize>) {
        self.motions
            .retain(|key, _| key.scene != scene || !blocks.contains(&key.block));
        self.forget_drop_when_empty();
    }

    /// Ends the motions of every pin of the scene.
    pub fn end_scene(&mut self, scene: usize) {
        self.motions.retain(|key, _| key.scene != scene);
        self.forget_drop_when_empty();
    }

    fn forget_drop_when_empty(&mut self) {
        if self.motions.is_empty() {
            self.drop_at = None;
        }
    }

    /// How many motions are running.
    pub fn len(&self) -> usize {
        self.motions.len()
    }

    /// Whether no motion is running.
    pub fn is_empty(&self) -> bool {
        self.motions.is_empty()
    }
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
    fn the_lines_close_over_95_ms_from_the_drop() {
        let start = Instant::now();
        let mut motions = PinMotions::default();
        motions.begin_lift(WHOLE, start, false);
        // Lifted until the whole note is back at 100 ms.
        assert_eq!(motions.lift_scale(at(start, 100)), WHOLE);
        // Half way through a 95 ms ramp, not a longer one.
        let middle = 1.0 - ease_out().sample(47.0 / 95.0);
        let scale = motions.lift_scale(at(start, 147));
        assert!((scale - middle).abs() < 1e-4, "{scale} against {middle}");
        assert!(motions.sliding(at(start, 194)));
        assert!(!motions.sliding(at(start, 195)));
        assert_eq!(motions.lift_scale(at(start, 195)), 0.0);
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
        // Until then the bar stays at the corner.
        for ms in [0, 40, 99] {
            assert_eq!(pose(ms).bar, CORNER);
            assert!(pose(ms).head_at_corner);
        }
        // 95 ms after the drop it is at the floor; 210 ms after, at rest:
        // 310 ms from the press.
        assert!(near(pose(195).bar, DIP_FLOOR), "{:?}", pose(195));
        assert!(pose(150).bar > DIP_FLOOR && pose(150).bar < CORNER);
        assert!(pose(250).bar > DIP_FLOOR && pose(250).bar < REST_BAR);
        assert!(near(pose(310).bar, REST_BAR));
        assert!(!pose(100).head_at_corner);
        assert!(!motion.finished(at(start, 309)));
        assert!(motion.finished(at(start, 310)));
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
        assert!(near(motion.pose(at(start, 145)).bar, DIP_FLOOR));
        assert!(near(motion.pose(at(start, 260)).bar, REST_BAR));
        assert!(motion.finished(at(start, 260)));
    }

    #[test]
    fn closing_during_an_opening_keeps_the_height_until_the_drop_and_dips_from_it() {
        let start = Instant::now();
        // Pressed again 150 ms in, at the peak, 4 px past the corner, with the
        // note partly unrolled.
        let peak = PinMotion::opening(Pose::closed(), start, CORNER).pose(at(start, 150));
        assert!(peak.reveal > 0.0 && peak.reveal < 1.0);
        let closing = PinMotion::closing(peak, start, CORNER);
        let drop = closing.drop_at().expect("a closing pin drops");
        assert_eq!(
            drop,
            start + NOTE_ROLL_BACK.mul_f32(peak.reveal),
            "the drop waits for the note and for nothing else"
        );
        let before = drop.saturating_duration_since(start).as_millis() as u64;
        for ms in [0, before / 2, before - 1] {
            assert_eq!(closing.pose(at(start, ms)).bar, peak.bar, "{ms}");
        }
        // After the drop it dips from that height, not from the corner.
        assert_eq!(closing.pose(drop).bar, peak.bar);
        let low = closing.pose(drop + DIP_DOWN);
        assert!(near(low.bar, DIP_FLOOR), "{low:?}");
        assert!(near(closing.pose(drop + DIP_DOWN + DIP_UP).bar, REST_BAR));
    }

    #[test]
    fn a_close_before_the_note_began_drops_at_the_press() {
        let start = Instant::now();
        // 30 ms into an opening the bar is on its way and the note is not out.
        let early = PinMotion::opening(Pose::closed(), start, CORNER).pose(at(start, 30));
        assert_eq!(early.reveal, 0.0);
        assert!(early.bar > REST_BAR);
        let pressed = at(start, 30);
        let closing = PinMotion::closing(early, pressed, CORNER);
        assert_eq!(closing.drop_at(), Some(pressed));
        assert_eq!(closing.pose(pressed).bar, early.bar);
        assert!(near(closing.pose(pressed + DIP_DOWN).bar, DIP_FLOOR));
        assert!(closing.finished(pressed + DIP_DOWN + DIP_UP));
    }

    #[test]
    fn closing_pins_share_one_drop_and_one_clock() {
        let start = Instant::now();
        let half = Pose {
            bar: CORNER,
            reveal: 0.5,
            head_at_corner: true,
        };
        let mut motions = PinMotions::default();
        let key = |ordinal| PinKey {
            scene: 0,
            block: 0,
            ordinal,
            who: 0,
        };
        motions.insert(
            key(0),
            PinMotion::closing(Pose::open(CORNER), start, CORNER),
        );
        motions.insert(key(1), PinMotion::closing(half, start, CORNER));
        motions.set_drop(start);
        let last = at(start, 100);
        for ordinal in [0, 1] {
            let motion = motions.get(&key(ordinal)).expect("a motion");
            assert_eq!(motion.drop_at(), Some(last));
            assert_eq!(motion.pose(at(start, 99)).bar, CORNER);
            assert_eq!(motion.pose(at(start, 99)).reveal.min(0.0), 0.0);
            assert!(near(motion.pose(at(start, 195)).bar, DIP_FLOOR));
        }
        // The one whose note was back at 50 ms waited at the corner.
        let early = motions.get(&key(1)).expect("a motion");
        assert_eq!(early.pose(at(start, 60)).bar, CORNER);
        assert_eq!(early.pose(at(start, 60)).reveal, 0.0);
        assert!(motions.lifted(at(start, 99)) && !motions.lifted(last));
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
        let low = closing.pose(at(start, 195));
        assert!(near(low.bar, DIP_FLOOR));
        let reopening = PinMotion::opening(low, at(start, 195), CORNER);
        assert!(near(reopening.pose(at(start, 195)).bar, DIP_FLOOR));
        assert_eq!(reopening.pose(at(start, 195)).reveal, 0.0);
        assert!(near(
            reopening.pose(at(start, 195 + 150)).bar,
            CORNER + OVERSHOOT
        ));
        assert!(near(reopening.pose(at(start, 195 + 360)).bar, CORNER));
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
