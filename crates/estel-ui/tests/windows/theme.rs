//! Each window shows its own theme. The theme is read while a window draws;
//! a key that lays the page out between frames uses the theme of the page's
//! own last frame, never the theme of the window drawn after it.

use estel_ui::prose::nav::Step;
use estel_ui::prose::view::ProseView;
use estel_ui::theme::{ActiveTheme, ThemeName};
use gpui_kit::{AppContext, Keystroke, TestAppContext};

use crate::{Settings, Win, draw, open, project_titled, session};

/// The theme the program holds now.
fn shown(cx: &mut TestAppContext) -> ThemeName {
    cx.update(|cx| cx.global::<ActiveTheme>().0.name())
}

/// How many layouts the window's page has made.
fn made(cx: &mut TestAppContext, win: &Win) -> usize {
    win.view
        .read_with(cx, |main, cx| main.prose().read(cx).layouts_made())
}

/// A key the window takes between its frames: nothing is drawn before it.
fn key_between_frames(cx: &mut TestAppContext, win: &Win, key: &'static str) {
    let key = Keystroke::parse(key).unwrap();
    cx.update_window(win.handle, |_, window, cx| {
        window.dispatch_keystroke(key, cx)
    })
    .unwrap();
}

/// Two windows, with the same theme and with two themes: A draws, B draws,
/// a caret key goes to A, A draws. A's key and A's frame lay the page out
/// for A's theme only, and each frame shows its own window's theme.
#[gpui_kit::test]
async fn a_key_between_frames_lays_the_page_out_in_its_own_theme(cx: &mut TestAppContext) {
    for (a_theme, b_theme) in [
        (ThemeName::SlateDark, ThemeName::SlateDark),
        (ThemeName::SlateDark, ThemeName::WarmLight),
        (ThemeName::WarmLight, ThemeName::SepiaDark),
        (ThemeName::SepiaDark, ThemeName::SlateDark),
    ] {
        let case = format!("A {a_theme:?}, B {b_theme:?}");
        let settings = Settings::new();
        let first = project_titled("First", "Alpha beta gamma.");
        let second = project_titled("Second", "Delta epsilon.");
        let a = open(cx, session(first.path()), &settings, a_theme).await;
        let b = open(cx, session(second.path()), &settings, b_theme).await;
        // A window that is due a frame draws before it takes a key, and the
        // first key from the keyboard makes it due one; after this key A
        // takes the next without drawing.
        key_between_frames(cx, &a, "end");
        draw(cx, &a);
        assert_eq!(shown(cx), a_theme, "{case}: A's frame shows A's theme");
        draw(cx, &b);
        assert_eq!(shown(cx), b_theme, "{case}: B's frame shows B's theme");
        let before = made(cx, &a);
        let caret = |cx: &mut TestAppContext| {
            a.view
                .read_with(cx, |main, cx| main.prose().read(cx).selection())
        };
        let from = caret(cx);
        key_between_frames(cx, &a, "home");
        assert!(from.is_some(), "{case}: the page has a caret");
        assert_ne!(caret(cx), from, "{case}: the key moved the caret");
        assert_eq!(
            made(cx, &a),
            before,
            "{case}: a caret key between frames lays nothing out again"
        );
        draw(cx, &a);
        assert_eq!(shown(cx), a_theme, "{case}: A's next frame shows A's theme");
        assert_eq!(
            made(cx, &a),
            before,
            "{case}: A's next frame finds its layouts where it left them"
        );
    }
}

/// A page that has not drawn yet lays nothing out for a key: it has no
/// frame, so no theme of its own, and takes none from another window.
#[gpui_kit::test]
async fn a_page_that_has_not_drawn_takes_no_other_window_s_theme(cx: &mut TestAppContext) {
    let settings = Settings::new();
    let first = project_titled("First", "Alpha beta gamma.");
    let second = project_titled("Second", "Delta epsilon.");
    let a = open(cx, session(first.path()), &settings, ThemeName::WarmLight).await;
    let b = open(cx, session(second.path()), &settings, ThemeName::SepiaDark).await;
    draw(cx, &b);
    let (session, look) = a.view.read_with(cx, |main, cx| {
        (main.session().clone(), main.prose().read(cx).look().clone())
    });
    let fresh = cx.update(|cx| cx.new(|cx| ProseView::new(cx, session, look)));
    cx.update(|cx| fresh.update(cx, |page, cx| page.move_caret(Step::Right, false, cx)));
    assert_eq!(
        cx.update(|cx| fresh.read(cx).layouts_made()),
        0,
        "a page with no frame lays nothing out"
    );
    draw(cx, &a);
    assert_eq!(shown(cx), ThemeName::WarmLight);
}

/// Two windows left alone for a minute of the test clock, each with its own
/// theme, drawn whenever they ask: the window in front draws only for its
/// caret's blink, and the other draws nothing, so one window's frame never
/// makes the other draw.
#[cfg(feature = "driver")]
#[gpui_kit::test]
async fn two_windows_at_rest_draw_only_the_caret_s_blink(cx: &mut TestAppContext) {
    use std::time::Duration;

    for (back_theme, front_theme) in [
        (ThemeName::SlateDark, ThemeName::SlateDark),
        (ThemeName::WarmLight, ThemeName::SepiaDark),
    ] {
        let case = format!("back {back_theme:?}, front {front_theme:?}");
        let settings = Settings::new();
        let first = project_titled("First", "Alpha beta gamma.");
        let second = project_titled("Second", "Delta epsilon.");
        let back = open(cx, session(first.path()), &settings, back_theme).await;
        let front = open(cx, session(second.path()), &settings, front_theme).await;
        draw(cx, &back);
        draw(cx, &front);
        cx.run_until_parked();
        let flips = |cx: &mut TestAppContext, win: &Win| {
            win.view
                .read_with(cx, |main, cx| main.prose().read(cx).blink_flips())
        };
        let frames =
            |cx: &mut TestAppContext, win: &Win| win.view.read_with(cx, |main, _| main.frames());
        let (back_frames, front_frames) = (frames(cx, &back), frames(cx, &front));
        let (back_flips, front_flips) = (flips(cx, &back), flips(cx, &front));
        for _ in 0..6000 {
            cx.executor().advance_clock(Duration::from_millis(10));
            cx.run_until_parked();
        }
        let blinks = flips(cx, &front) - front_flips;
        let drawn = frames(cx, &front) - front_frames;
        assert!(blinks > 100, "{case}: the front caret blinked: {blinks}");
        assert!(
            drawn.abs_diff(blinks) <= 1,
            "{case}: {drawn} frames for {blinks} blinks"
        );
        assert_eq!(flips(cx, &back), back_flips, "{case}: the back caret rests");
        assert_eq!(
            frames(cx, &back) - back_frames,
            0,
            "{case}: the back window draws nothing"
        );
    }
}
