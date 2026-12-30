//! The caret's blink: when it runs, what a key does to it, and that it costs
//! no layout.

use std::rc::Rc;
use std::time::Duration;

use estel_ui::prose::typography::Typography;
use gpui_kit::VisualTestContext;

use super::caret::{key, open, scenes};
use super::common::activate;
use super::page::Page;

const T: Typography = Typography::STANDARD;

fn phase() -> Duration {
    Duration::from_millis(T.caret_phase_millis())
}

fn shown(page: &Page) -> bool {
    page.view
        .read_with(&page.cx, |window, cx| window.prose().read(cx).caret_shown())
}

fn wait(page: &mut Page, by: Duration) {
    page.cx.executor().advance_clock(by);
    page.cx.run_until_parked();
    page.frame();
}

fn ready() -> Page {
    let mut page = open(&scenes());
    activate(&mut page);
    page
}

#[test]
fn the_caret_shows_at_once_hides_after_half_a_period_and_shows_after_a_whole_one() {
    let mut page = ready();
    assert!(shown(&page));
    wait(&mut page, phase() - Duration::from_millis(1));
    assert!(shown(&page), "still shown just before half a period");
    wait(&mut page, Duration::from_millis(1));
    assert!(!shown(&page), "hidden at half a period");
    wait(&mut page, phase());
    assert!(shown(&page), "shown again after a whole period");
}

#[test]
fn a_key_shows_the_caret_and_starts_the_cycle_over() {
    let mut page = ready();
    wait(&mut page, phase());
    assert!(!shown(&page));
    key(&mut page, "right");
    assert!(shown(&page), "a key shows it at once");
    wait(&mut page, phase() - Duration::from_millis(10));
    assert!(shown(&page), "and it stays shown for a whole half period");
    wait(&mut page, Duration::from_millis(10));
    assert!(!shown(&page));
}

#[test]
fn the_page_has_no_caret_and_no_timer_without_the_focus() {
    let mut page = ready();
    page.with_window(|window, cx| window.blur(cx));
    page.frame();
    assert!(!shown(&page));
    for _ in 0..5 {
        wait(&mut page, phase());
        assert!(!shown(&page));
    }
}

#[test]
fn the_page_has_no_caret_and_no_timer_in_a_window_that_is_not_active() {
    let mut page = ready();
    assert!(shown(&page));
    VisualTestContext::from_window(page.handle, &page.cx).deactivate_window();
    page.frame();
    assert!(!shown(&page));
    wait(&mut page, phase());
    assert!(!shown(&page));
    activate(&mut page);
    assert!(shown(&page), "and it shows again when the window is back");
}

#[test]
fn the_blink_lays_nothing_out_again() {
    let mut page = ready();
    let kept = |page: &Page| -> Vec<Rc<estel_ui::prose::layout::BlockLayout>> {
        page.view.read_with(&page.cx, |window, cx| {
            window.prose().read(cx).cached_layouts()
        })
    };
    let before = kept(&page);
    assert!(!before.is_empty());
    for _ in 0..40 {
        wait(&mut page, phase());
    }
    let after = kept(&page);
    assert_eq!(before.len(), after.len());
    for layout in &before {
        assert!(
            after.iter().any(|kept| Rc::ptr_eq(kept, layout)),
            "a layout was made again"
        );
    }
}

#[test]
fn over_ten_seconds_the_caret_changes_once_every_phase_and_no_oftener() {
    let mut page = ready();
    let mut changes = 0;
    let mut last = shown(&page);
    let step = Duration::from_millis(10);
    for _ in 0..1000 {
        wait(&mut page, step);
        let now = shown(&page);
        if now != last {
            changes += 1;
            last = now;
        }
    }
    // Ten seconds at a change every 0.53 seconds.
    let expected = 10_000 / T.caret_phase_millis();
    assert_eq!(changes as u64, expected, "{changes} changes");
}

#[test]
fn losing_the_focus_hides_the_caret_and_keeps_the_selection_and_getting_it_back_shows_the_caret() {
    let mut page = ready();
    key(&mut page, "shift-right shift-right shift-right");
    let selection = |page: &Page| {
        page.view
            .read_with(&page.cx, |window, cx| window.prose().read(cx).selection())
    };
    let before = selection(&page);
    page.with_window(|window, cx| window.blur(cx));
    page.frame();
    assert!(!shown(&page));
    assert_eq!(selection(&page), before, "the selection stays for the fill");
    wait(&mut page, phase());
    // Traversal brings the focus back to the page from nowhere.
    page.with_window(|window, cx| gpui_kit::test::TestWindowExt::press(window, "tab", cx));
    assert!(shown(&page), "the caret is solid when the focus comes back");
    assert_eq!(selection(&page), before);
}
