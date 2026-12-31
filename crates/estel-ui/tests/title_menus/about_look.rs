//! About as the design draws it: its parts and sizes, centred, the version,
//! the licences in their order, and the fold over 160 ms.

use estel_ui::about::LICENCES;

use super::*;

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() <= 1.0 / 1.25 + 0.001
}

async fn about_at(cx: &mut TestAppContext, width: f32, height: f32) -> (Win, tempfile::TempDir) {
    let settings = Settings::default();
    let (win, dir) = open_project(cx, &settings).await;
    let visual = VisualTestContext::from_window(win.handle, cx);
    visual.simulate_resize(size(px(width), px(height)));
    VisualTestContext::from_window(win.handle, cx).simulate_scale_factor_change(1.25);
    draw(cx, &win);
    run_command(cx, &win, "about-estel");
    (win, dir)
}

/// The licences, as the design lists them once Harper and WordNet are out.
#[test]
fn the_licences_are_listed_estels_first_and_nothing_else() {
    assert_eq!(
        LICENCES,
        [
            ("GNU GPL 3.0 or later", "Estel"),
            (
                "SIL Open Font License 1.1",
                "Inter, Merriweather, JetBrains Mono, Fraunces"
            ),
            ("Apache License 2.0", "GPUI, GPUI Kit"),
            ("MIT License", "Phosphor Icons"),
        ]
    );
}

#[test]
fn the_version_is_the_programs() {
    let shown = estel_ui::shown_text::VERSION.replace(
        estel_ui::shown_text::VERSION_NUMBER,
        env!("CARGO_PKG_VERSION"),
    );
    assert_eq!(shown, "Version 0.5.0");
}

/// At both window sizes the card is 380 px wide and centred under the bar;
/// its header and rows are 40 px, the mark 64 px; Licences is closed.
#[gpui_kit::test]
async fn about_is_centred_with_the_designs_sizes(cx: &mut TestAppContext) {
    for (width, height) in [(1024.0, 680.0), (1440.0, 810.0)] {
        let (win, _dir) = about_at(cx, width, height).await;
        let card = place(cx, &win, "about").unwrap();
        assert!(near(card.2, 380.0), "{width}: {card:?}");
        assert!(
            near(card.0 + card.2 / 2.0, width / 2.0),
            "{width}: {card:?}"
        );
        let middle = 36.0 + (height - 36.0) / 2.0;
        assert!(
            (card.1 + card.3 / 2.0 - middle).abs() <= 1.0,
            "{width}: {card:?}"
        );
        for (id, tall) in [
            ("about-header", 40.0),
            ("about-licences", 40.0),
            ("about-log-folder", 40.0),
            ("about-mark", 64.0),
            ("about-close", 28.0),
        ] {
            let at = place(cx, &win, id).unwrap();
            assert!(near(at.3, tall), "{width}: {id} {at:?}");
        }
        let licences = place(cx, &win, "about-licences").unwrap();
        let log = place(cx, &win, "about-log-folder").unwrap();
        assert!(
            near(log.1, licences.1 + licences.3),
            "closed: the log row follows"
        );
        let open = win
            .view
            .read_with(cx, |main, _| main.about().unwrap().licences_open());
        assert!(!open);
    }
}

/// Licences opens by height over 160 ms and folds back the same way; under
/// reduced motion it opens and closes at once.
#[gpui_kit::test]
async fn licences_open_and_close_over_160_ms_or_at_once(cx: &mut TestAppContext) {
    for reduced in [false, true] {
        cx.update(|cx| cx.set_reduce_motion(reduced));
        let (win, _dir) = about_at(cx, 1440.0, 900.0).await;
        let height = |cx: &mut TestAppContext| place(cx, &win, "about").unwrap().3;
        let closed = height(cx);
        click(cx, &win, "about-licences");
        let mut seen = vec![height(cx)];
        for _ in 0..2 {
            wait(cx, &win, 80);
            seen.push(height(cx));
        }
        let full = seen[2];
        assert!(
            full > closed + 100.0,
            "reduced {reduced}: {closed} then {seen:?}"
        );
        if reduced {
            assert!(seen.iter().all(|h| near(*h, full)), "at once: {seen:?}");
        } else {
            assert!(seen[0] < seen[1] && seen[1] < full, "by height: {seen:?}");
        }
        wait(cx, &win, 200);
        click(cx, &win, "about-licences");
        let mut back = vec![height(cx)];
        for _ in 0..2 {
            wait(cx, &win, 80);
            back.push(height(cx));
        }
        assert!(
            near(back[2], closed),
            "reduced {reduced}: back to {closed}: {back:?}"
        );
        if reduced {
            assert!(back.iter().all(|h| near(*h, closed)), "at once: {back:?}");
        } else {
            assert!(
                back[0] > back[1] && back[1] > back[2],
                "folds back: {back:?}"
            );
        }
    }
}

/// The mark in About is the full drawing of the petals; the bar's 16 px
/// mark is the three bars.
#[gpui_kit::test]
async fn about_draws_the_petals_and_the_bar_the_three_bars(cx: &mut TestAppContext) {
    let (win, _dir) = about_at(cx, 1440.0, 900.0).await;
    let mark = place(cx, &win, "about-mark").unwrap();
    assert!(near(mark.2, 64.0) && near(mark.3, 64.0), "{mark:?}");
    use estel_assets::mark::{Drawing, drawing_for};
    assert!(
        matches!(drawing_for(mark.2), Drawing::Petals),
        "About draws the petals"
    );
    let bar = place(cx, &win, "title-bar-wordmark").unwrap();
    assert!(
        matches!(drawing_for(16.0), Drawing::Bars16),
        "the bar's mark: {bar:?}"
    );
}
