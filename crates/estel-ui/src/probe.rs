//! Times kept only in a build for the verification driver: how long each key
//! took from its arrival to the end of the frame that shows what it did, and
//! how long each frame took from the start of the window's render to the end
//! of its paint, and how long the palette's matcher took for each query.
//! The driver reads them from one node, and clears them with Ctrl+Shift+F7.

use std::cell::RefCell;
use std::time::Instant;

use gpui_kit::{
    AnyElement, InteractiveElement, IntoElement, Keystroke, ParentElement, Role,
    StatefulInteractiveElement, Styled, TestSupportExt, canvas, div,
};

/// The width of one step of a count, in milliseconds, and how many steps
/// there are; a longer time counts in the last step and in the longest.
const STEP_MS: f32 = 0.01;
const STEPS: usize = 20_000;

/// How many times fell into each step, and the longest exactly.
struct Counts {
    steps: Vec<u32>,
    count: u32,
    longest: f32,
}

impl Default for Counts {
    fn default() -> Self {
        Self {
            steps: vec![0; STEPS],
            count: 0,
            longest: 0.0,
        }
    }
}

impl Counts {
    fn add(&mut self, millis: f32) {
        let step = ((millis / STEP_MS) as usize).min(STEPS - 1);
        self.steps[step] += 1;
        self.count += 1;
        self.longest = self.longest.max(millis);
    }

    /// The time below which `share` of the times fall, to the step.
    fn at(&self, share: f32) -> f32 {
        let rank = ((self.count as f32 * share).ceil() as u32).max(1);
        let mut seen = 0;
        for (step, &n) in self.steps.iter().enumerate() {
            seen += n;
            if seen >= rank {
                return (step + 1) as f32 * STEP_MS;
            }
        }
        self.longest
    }

    fn reading(&self) -> String {
        if self.count == 0 {
            return "0".to_owned();
        }
        format!(
            "{} median {:.2} p95 {:.2} max {:.3}",
            self.count,
            self.at(0.5),
            self.at(0.95),
            self.longest
        )
    }
}

/// When `main` began, for the time to the first frame.
static STARTED: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();

/// The program began.
pub fn program_began() {
    let _ = STARTED.set(Instant::now());
}

#[derive(Default)]
struct Probe {
    /// From `main` to the end of the first frame's paint.
    first_frame: Option<f32>,
    /// Keys that arrived since the last frame ended.
    waiting: Vec<Instant>,
    frame_start: Option<Instant>,
    keys: Counts,
    frames: Counts,
    matcher: Counts,
}

thread_local! {
    static PROBE: RefCell<Probe> = RefCell::new(Probe::default());
}

fn millis(from: Instant, to: Instant) -> f32 {
    to.duration_since(from).as_secs_f32() * 1000.0
}

/// A key reached the window. Ctrl+Shift+F7 clears the times instead.
pub fn key_arrived(keystroke: &Keystroke) {
    let clear = keystroke.key == "f7"
        && keystroke.modifiers.control
        && keystroke.modifiers.shift
        && !keystroke.modifiers.alt;
    PROBE.with(|probe| {
        let probe = &mut *probe.borrow_mut();
        if clear {
            *probe = Probe {
                first_frame: probe.first_frame,
                ..Probe::default()
            };
        } else {
            probe.waiting.push(Instant::now());
        }
    });
}

/// The palette's matcher ranked a query in `took`.
pub fn matched(took: std::time::Duration) {
    PROBE.with(|probe| probe.borrow_mut().matcher.add(took.as_secs_f32() * 1000.0));
}

/// The window began to render a frame.
pub fn frame_began() {
    PROBE.with(|probe| probe.borrow_mut().frame_start = Some(Instant::now()));
}

/// The window finished painting a frame: every key that arrived before it
/// is shown by it.
fn frame_ended() {
    let now = Instant::now();
    PROBE.with(|probe| {
        let probe = &mut *probe.borrow_mut();
        if let Some(start) = probe.frame_start.take() {
            probe.frames.add(millis(start, now));
        }
        if probe.first_frame.is_none()
            && let Some(began) = STARTED.get()
        {
            probe.first_frame = Some(millis(*began, now));
        }
        for key in std::mem::take(&mut probe.waiting) {
            probe.keys.add(millis(key, now));
        }
    });
}

/// "keys N median M p95 P max X; frames …; first frame F; matcher …", in
/// milliseconds.
fn reading() -> String {
    PROBE.with(|probe| {
        let probe = probe.borrow();
        format!(
            "keys {}; frames {}; first frame {:.1}; matcher {}",
            probe.keys.reading(),
            probe.frames.reading(),
            probe.first_frame.unwrap_or(0.0),
            probe.matcher.reading()
        )
    })
}

/// The node the driver reads the times from, painted last so that its paint
/// ends the frame.
pub fn node() -> AnyElement {
    div()
        .id("probe")
        .role(Role::Label)
        .aria_label("probe")
        .aria_value(reading())
        .absolute()
        .size_0()
        .child(canvas(|_, _, _| {}, |_, _, _, _| frame_ended()).size_0())
        .test_support()
        .into_any_element()
}

/// A node only the driver reads: how many frames the window has drawn and
/// how often the caret has blinked, as "frames N; blinks M".
pub(crate) fn frame_counter(main: &crate::MainWindow, cx: &gpui_kit::App) -> AnyElement {
    let blinks: u64 = main
        .panes
        .views()
        .map(|(_, page)| page.read(cx).blink_flips())
        .sum();
    div()
        .id("frame-counter")
        .role(gpui_kit::Role::Label)
        .aria_label("frames")
        .aria_value(format!("frames {}; blinks {blinks}", main.frames))
        .absolute()
        .size_0()
        .test_support()
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use gpui_kit::Keystroke;

    #[test]
    fn a_key_counts_until_the_end_of_the_next_frame_and_the_chord_clears() {
        let key = Keystroke::parse("a").unwrap();
        super::key_arrived(&key);
        super::frame_began();
        super::frame_ended();
        let reading = super::reading();
        assert!(reading.starts_with("keys 1 median "), "{reading}");
        assert!(reading.contains("; frames 1 median "), "{reading}");
        // A frame without a key adds a frame and no key.
        super::frame_began();
        super::frame_ended();
        assert!(super::reading().contains("; frames 2 median "));
        super::key_arrived(&Keystroke::parse("ctrl-shift-f7").unwrap());
        assert!(super::reading().starts_with("keys 0; frames 0; first frame "));
    }

    #[test]
    fn the_counts_give_the_median_and_the_longest() {
        let mut counts = super::Counts::default();
        for millis in [1.0, 2.0, 3.0, 4.0, 150.0] {
            counts.add(millis);
        }
        assert!((counts.at(0.5) - 3.01).abs() < 0.001, "{}", counts.at(0.5));
        assert_eq!(counts.longest, 150.0);
        assert!(counts.reading().starts_with("5 median 3.01"));
    }
}
