//! An open project left alone draws nothing but the caret's blink.
//!
//! These tests count the page's own requests to be drawn again, on the test
//! clock: after each step they draw a frame only when one of the window's
//! views asked for one. They cannot see frames that the platform or the
//! driver draws by themselves. The counters exist in driver builds only.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::VisualTestContext;

use super::caret::{open, scenes};
use super::common::activate;
use super::page::Page;

const STEP: Duration = Duration::from_millis(10);
const MINUTE: Duration = Duration::from_secs(60);

/// Leaves the window alone for a minute of the test clock. Returns the frames
/// drawn and the caret's blink changes in that minute.
fn leave_alone(page: &mut Page) -> (u64, u64) {
    let asked = Rc::new(Cell::new(0_u64));
    let (prose, bar) = page.view.read_with(&page.cx, |main, _| {
        (main.prose().clone(), main.title_bar().clone())
    });
    let view = page.view.clone();
    let watches = page.cx.update(|cx| {
        [
            cx.observe(&view, {
                let asked = asked.clone();
                move |_, _| asked.set(asked.get() + 1)
            }),
            cx.observe(&prose, {
                let asked = asked.clone();
                move |_, _| asked.set(asked.get() + 1)
            }),
            cx.observe(&bar, {
                let asked = asked.clone();
                move |_, _| asked.set(asked.get() + 1)
            }),
        ]
    });
    let flips = |page: &Page| {
        page.view
            .read_with(&page.cx, |main, cx| main.prose().read(cx).blink_flips())
    };
    let before = flips(page);
    let mut frames = 0;
    let mut waited = Duration::ZERO;
    while waited < MINUTE {
        let seen = asked.get();
        page.cx.executor().advance_clock(STEP);
        page.cx.run_until_parked();
        if asked.get() != seen {
            page.frame();
            frames += 1;
        }
        waited += STEP;
    }
    drop(watches);
    (frames, flips(page) - before)
}

#[test]
fn with_the_caret_in_the_page_only_the_blink_draws_frames() {
    let mut page = open(&scenes());
    activate(&mut page);
    let (frames, blinks) = leave_alone(&mut page);
    assert!(
        blinks > 100,
        "the caret blinked through the minute: {blinks}"
    );
    assert!(
        frames.abs_diff(blinks) <= 1,
        "{frames} frames for {blinks} blinks"
    );
}

#[test]
fn with_the_focus_off_the_page_nothing_is_drawn() {
    let mut page = open(&scenes());
    activate(&mut page);
    page.with_window(|window, cx| window.blur(cx));
    page.cx.run_until_parked();
    page.frame();
    assert_eq!(leave_alone(&mut page), (0, 0));
}

#[test]
fn in_a_window_that_is_not_active_nothing_is_drawn() {
    let mut page = open(&scenes());
    activate(&mut page);
    VisualTestContext::from_window(page.handle, &page.cx).deactivate_window();
    page.cx.run_until_parked();
    page.frame();
    assert_eq!(leave_alone(&mut page), (0, 0));
}

#[test]
fn every_drawn_frame_is_counted() {
    let mut page = open(&scenes());
    let count = |page: &Page| page.view.read_with(&page.cx, |main, _| main.frames());
    let before = count(&page);
    page.frame();
    page.frame();
    assert_eq!(count(&page) - before, 2);
}
