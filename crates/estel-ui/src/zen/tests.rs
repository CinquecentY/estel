use super::*;

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

/// The chrome is whole before Zen Mode, gone 240 ms after it starts, and
/// whole again 160 ms after it ends, partly drawn between; at once under
/// reduced motion.
#[test]
fn the_chrome_fades_out_over_240_ms_and_in_over_160_ms() {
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
        let got = chrome_opacity(on.map(ms), back.map(ms), reduced);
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
