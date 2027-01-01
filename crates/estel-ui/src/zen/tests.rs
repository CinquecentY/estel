use super::*;

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

/// The chrome is whole before Zen Mode, gone 240 ms after it starts, and
/// whole again 160 ms after it ends, partly drawn between; at once under
/// reduced motion.
#[test]
fn the_chrome_fades_out_over_240_ms_and_in_over_160_ms() {
    // (since on, since back, reduced, opacity; between for -1), each fade
    // begun from the end of the other one.
    let table: [(Option<u64>, Option<u64>, bool, f32); 10] = [
        (None, None, false, 1.0),
        (Some(0), None, false, 1.0),
        (Some(120), None, false, -1.0),
        (Some(240), None, false, 0.0),
        (Some(1000), None, false, 0.0),
        (None, Some(0), false, 0.0),
        (None, Some(80), false, -1.0),
        (None, Some(160), false, 1.0),
        (Some(0), None, true, 0.0),
        (None, Some(0), true, 1.0),
    ];
    for (on, back, reduced, want) in table {
        let from = if on.is_some() { 1.0 } else { 0.0 };
        let got = chrome_opacity(on.map(ms), back.map(ms), from, reduced);
        if want < 0.0 {
            assert!(got > 0.0 && got < 1.0, "{on:?} {back:?}: {got} is between");
        } else {
            assert!(
                (got - want).abs() < 1e-4,
                "{on:?} {back:?} {reduced}: {got}, not {want}"
            );
        }
    }
    assert!(!grown(Some(ms(239)), false));
    assert!(grown(Some(ms(240)), false));
    assert!(grown(Some(ms(0)), true));
    assert!(!grown(None, true));
}

/// Entering half way through the chrome's coming back, or leaving half way
/// through its going, the new fade starts from the strength the chrome has
/// and goes on to its end without a jump.
#[test]
fn a_fade_begun_during_the_other_goes_on_from_where_the_chrome_is() {
    let coming_back = chrome_opacity(None, Some(ms(80)), 0.0, false);
    let going = chrome_opacity(Some(ms(120)), None, 1.0, false);
    assert!(coming_back > 0.0 && coming_back < 1.0 && going > 0.0 && going < 1.0);
    let entering = |since| chrome_opacity(Some(ms(since)), None, coming_back, false);
    let leaving = |since| chrome_opacity(None, Some(ms(since)), going, false);
    assert!((entering(0) - coming_back).abs() < 1e-6, "{}", entering(0));
    assert!((leaving(0) - going).abs() < 1e-6, "{}", leaving(0));
    assert!(entering(16) < coming_back && entering(240) == 0.0);
    assert!(leaving(16) > going && (leaving(160) - 1.0).abs() < 1e-6);
}

/// A fade asks for frames from its very first one, the chrome then whole
/// or gone, to its last; at rest and under reduced motion it asks none.
#[test]
fn a_fade_asks_for_every_frame_from_its_first_to_its_last() {
    let table: [(Option<u64>, Option<u64>, bool, bool); 9] = [
        (Some(0), None, false, true),
        (Some(239), None, false, true),
        (Some(240), None, false, false),
        (None, Some(0), false, true),
        (None, Some(159), false, true),
        (None, Some(160), false, false),
        (None, None, false, false),
        (Some(0), None, true, false),
        (None, Some(0), true, false),
    ];
    for (on, back, reduced, want) in table {
        assert_eq!(
            fading(on.map(ms), back.map(ms), reduced),
            want,
            "{on:?} {back:?} {reduced}"
        );
    }
}

/// The hint is whole for 3 s, fades over the next 600 ms, and is gone at
/// 3 s under reduced motion.
#[test]
fn the_hint_stays_three_seconds_then_fades_over_600_ms() {
    assert_eq!(hint_opacity(ms(0), false), 1.0);
    assert_eq!(hint_opacity(ms(2999), false), 1.0);
    let fading = hint_opacity(ms(3300), false);
    assert!(fading > 0.0 && fading < 1.0, "{fading}");
    assert_eq!(hint_opacity(ms(3600), false), 0.0);
    assert_eq!(hint_opacity(ms(2999), true), 1.0);
    assert_eq!(hint_opacity(ms(3000), true), 0.0);
}

/// Grown, the page reaches the window's top and bottom with room above as
/// high as its normal top and below as deep as the room under it; centring
/// adds half the page's height below.
#[test]
fn the_grown_page_has_room_for_exactly_what_it_grew_by() {
    let normal = Rect::new(284.0, 96.0, 1140.0, 780.0);
    assert_eq!(room(normal, 900.0, false, false), (normal, 0.0, 0.0));
    assert_eq!(room(normal, 900.0, false, true), (normal, 0.0, 390.0));
    assert_eq!(
        room(normal, 900.0, true, false),
        (Rect::new(284.0, 0.0, 1140.0, 900.0), 96.0, 24.0)
    );
    assert_eq!(
        room(normal, 900.0, true, true),
        (Rect::new(284.0, 0.0, 1140.0, 900.0), 96.0, 474.0)
    );
}

#[test]
fn zen_shows_a_failed_save_once_as_it_begins_and_once_per_new_failure() {
    // (Zen on, a failure stands, Zen begins now, failures seen, failures
    // now, the cue shows)
    let table = [
        (true, true, true, 0, 1, true),
        (true, true, true, 1, 1, true),
        (true, true, false, 1, 1, false),
        (true, true, false, 1, 2, true),
        (true, false, true, 0, 0, false),
        (true, false, false, 1, 2, false),
        (false, true, false, 1, 2, false),
        (false, true, true, 0, 1, false),
        (false, false, false, 0, 0, false),
    ];
    let wrong: Vec<String> = table
        .iter()
        .filter(|(zen, standing, entering, seen, now, shows)| {
            save_cue(*zen, *standing, *entering, *seen, *now) != *shows
        })
        .map(|row| format!("{row:?}"))
        .collect();
    assert!(wrong.is_empty(), "wrong: {}", wrong.join(", "));
}
