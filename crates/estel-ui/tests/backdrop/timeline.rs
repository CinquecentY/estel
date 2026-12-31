//! The backdrop's sixteen seconds: what moves when, and how long the
//! launcher may wait before it draws again.

use estel_ui::launcher::backdrop::{LAYER, LOOP, STILL_AT, Wait, line, moment, next_change};

const MS: f32 = 0.001;

fn near(got: f32, want: f32, what: &str) {
    assert!((got - want).abs() < 0.01, "{what}: {got}, not {want}");
}

#[test]
fn the_loop_is_sixteen_seconds_under_a_layer_of_62_percent_and_stops_at_12_5() {
    assert_eq!(LOOP, 16.0);
    assert_eq!(LAYER, 0.62);
    assert_eq!(STILL_AT, 12.5);
}

#[test]
fn the_panels_fade_in_over_350_ms_and_out_from_13_6_to_14_6_s() {
    let table = [
        (0.0, 0.0),
        (0.175, 0.5),
        (0.35 - MS, 1.0),
        (0.35 + MS, 1.0),
        (8.0, 1.0),
        (13.6 - MS, 1.0),
        (13.6 + MS, 1.0),
        (14.1, 0.5),
        (14.6 + MS, 0.0),
        (15.9, 0.0),
    ];
    for fallback in [true, false] {
        for (t, want) in table {
            near(moment(t, fallback).panels, want, &format!("panels at {t}"));
        }
    }
}

#[test]
fn each_outline_line_slides_in_from_eight_px_left_450_ms_after_the_one_above() {
    for index in 0..8 {
        let start = 0.4 + 0.45 * index as f32;
        let (shown, shift) = line(start - MS, index);
        assert_eq!((shown, shift), (0.0, -8.0), "line {index} before it starts");
        let (shown, shift) = line(start + 0.4 + MS, index);
        assert_eq!((shown, shift), (1.0, 0.0), "line {index} once in");
        let (shown, shift) = line(start + 0.2, index);
        assert!(shown > 0.5 && shown < 1.0, "ease-out: {shown}");
        assert!(shift > -4.0 && shift < 0.0, "ease-out: {shift}");
    }
}

#[test]
fn the_first_four_quotes_turn_one_after_another_and_the_dash_after_them() {
    let table = [
        (1.7 - MS, 0, false),
        (1.7 + MS, 1, false),
        (1.86 - MS, 1, false),
        (1.86 + MS, 2, false),
        (2.02 + MS, 3, false),
        (2.18 - MS, 3, false),
        (2.18 + MS, 4, false),
        (4.2 - MS, 4, false),
        (4.2 + MS, 4, true),
        (STILL_AT, 4, true),
    ];
    for (t, quotes, dash) in table {
        let at = moment(t, false);
        assert_eq!(
            (at.quotes, at.dash),
            (quotes, dash),
            "a project's page at {t}"
        );
        let at = moment(t, true);
        assert_eq!(
            (at.quotes, at.dash),
            (quotes, false),
            "the first page at {t} has no dash"
        );
    }
}

#[test]
fn only_the_first_page_underlines_its_three_names() {
    let table = [
        (3.2 - MS, [0.0, 0.0, 0.0]),
        (3.9 + MS, [1.0, 0.0, 0.0]),
        (4.1 - MS, [1.0, 0.0, 0.0]),
        (4.8 + MS, [1.0, 1.0, 0.0]),
        (5.0 - MS, [1.0, 1.0, 0.0]),
        (5.7 + MS, [1.0, 1.0, 1.0]),
        (STILL_AT, [1.0, 1.0, 1.0]),
    ];
    for (t, want) in table {
        assert_eq!(moment(t, true).underlines, want, "first page at {t}");
        assert_eq!(moment(t, false).underlines, [0.0; 3], "a project at {t}");
    }
    let half = moment(3.55, true).underlines[0];
    assert!(half > 0.5 && half < 1.0, "ease-out: {half}");
}

#[test]
fn a_projects_pin_rises_at_5_3_s_and_opens_at_5_9_s() {
    let table = [
        (5.3 - MS, 0.0, false),
        (5.5 + MS, 1.0, false),
        (5.9 - MS, 1.0, false),
        (5.9 + MS, 1.0, true),
        (STILL_AT, 1.0, true),
    ];
    for (t, rise, opens) in table {
        let at = moment(t, false);
        assert_eq!((at.pin, at.pin_opens), (rise, opens), "a project at {t}");
        let at = moment(t, true);
        assert_eq!(
            (at.pin, at.pin_opens),
            (0.0, false),
            "the first page at {t}"
        );
    }
}

#[test]
fn the_current_line_lights_at_9_1_s_on_a_project_and_6_4_s_on_the_first_page() {
    for (fallback, start) in [(false, 9.1), (true, 6.4)] {
        assert_eq!(moment(start - MS, fallback).lit, 0.0);
        let half = moment(start + 0.15, fallback).lit;
        assert!(half > 0.5 && half < 1.0, "ease-out: {half}");
        assert_eq!(moment(start + 0.3 + MS, fallback).lit, 1.0);
    }
}

#[test]
fn the_launcher_draws_every_frame_only_while_something_moves() {
    let project = [
        (0.1, Wait::Now),
        (0.36, Wait::For(0.04)),
        (0.5, Wait::Now),
        (1.0, Wait::Now),
        (1.3, Wait::For(0.4)),
        (1.69, Wait::For(0.01)),
        (2.5, Wait::For(1.7)),
        (4.15, Wait::For(0.05)),
        (4.3, Wait::For(1.0)),
        (5.4, Wait::Now),
        (5.6, Wait::For(0.3)),
        (6.0, Wait::Now),
        (7.0, Wait::For(2.1)),
        (9.2, Wait::Now),
        (10.0, Wait::For(3.6)),
        (14.0, Wait::Now),
        (15.0, Wait::For(1.0)),
    ];
    for (t, want) in project {
        assert_close(next_change(t, 2, false), want, &format!("project at {t}"));
    }
    let first = [
        (2.5, Wait::Now),
        (3.95, Wait::For(0.15)),
        (3.5, Wait::Now),
        (4.0, Wait::For(0.1)),
        (5.8, Wait::For(0.6)),
        (6.5, Wait::Now),
        (7.0, Wait::For(6.6)),
    ];
    for (t, want) in first {
        assert_close(next_change(t, 7, true), want, &format!("first page at {t}"));
    }
}

fn assert_close(got: Wait, want: Wait, what: &str) {
    match (got, want) {
        (Wait::Now, Wait::Now) => {}
        (Wait::For(got), Wait::For(want)) if (got - want).abs() < 0.002 => {}
        (got, want) => panic!("{what}: {got:?}, not {want:?}"),
    }
}
