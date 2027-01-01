//! Where the backdrop's parts stand and what they show, in device pixels
//! at a scale of 1.25.

use estel_ui::theme::{Color, Theme, ThemeName, Token};
use estel_workspace::WorkspaceSession;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{AppContext, TestAppContext, VisualTestContext, px, size};

use crate::{Settings, Win, open};

const SCALE: f32 = 1.25;

fn device(cx: &mut TestAppContext, win: &Win, id: &str) -> (f32, f32, f32, f32) {
    cx.update_window(win.handle, |_, window, cx| {
        window.render_frame(cx);
        let b = window.find(id.to_owned()).bounds();
        (
            f32::from(b.origin.x) * SCALE,
            f32::from(b.origin.y) * SCALE,
            f32::from(b.size.width) * SCALE,
            f32::from(b.size.height) * SCALE,
        )
    })
    .unwrap()
}

fn near(got: f32, want: f32, what: &str) {
    assert!(
        (got - want * SCALE).abs() <= 1.0,
        "{what}: {got} device px, not {}",
        want * SCALE
    );
}

async fn first_page(cx: &mut TestAppContext, theme: ThemeName) -> (Win, Settings) {
    let settings = Settings::new();
    cx.update(|cx| cx.set_reduce_motion(true));
    let win = open(cx, WorkspaceSession::empty(), &settings, theme).await;
    let visual = &mut VisualTestContext::from_window(win.handle, cx);
    visual.simulate_resize(size(px(1440.0), px(900.0)));
    visual.simulate_scale_factor_change(SCALE);
    visual.run_until_parked();
    (win, settings)
}

#[gpui_kit::test]
async fn the_page_and_the_outline_stand_where_the_design_has_them(cx: &mut TestAppContext) {
    for theme in [
        ThemeName::SlateDark,
        ThemeName::WarmLight,
        ThemeName::SepiaDark,
    ] {
        let (win, _settings) = first_page(cx, theme).await;
        let area = device(cx, &win, "window-content");
        let page = device(cx, &win, "backdrop-page");
        near(page.0 - area.0, 56.0, "page left");
        near(page.1 - area.1, 132.0, "page top");
        near(page.2, 330.0, "page width");
        near(page.3, 476.0, "page height");
        let outline = device(cx, &win, "backdrop-outline");
        near(
            area.0 + area.2 - (outline.0 + outline.2),
            74.0,
            "outline right",
        );
        near(outline.1 - area.1, 196.0, "outline top");
        near(outline.2, 280.0, "outline width");
        near(outline.3, 240.0, "outline of seven lines");
        for at in 0..7 {
            let line = device(cx, &win, &format!("backdrop-line-{at}"));
            near(line.0 - outline.0, 1.0 + 6.0, &format!("line {at} left"));
            near(
                line.1 - outline.1,
                1.0 + 44.0 + 26.0 * at as f32,
                &format!("line {at} top"),
            );
            near(line.2, 280.0 - 2.0 - 12.0, &format!("line {at} width"));
            near(line.3, 24.0, &format!("line {at} height"));
        }
        for (at, height) in [4.0, 5.0, 10.0, 6.0, 5.0, 13.0].into_iter().enumerate() {
            let bar = device(cx, &win, &format!("backdrop-bar-{}", at + 1));
            near(bar.2, 3.0, "bar width");
            near(bar.3, height, &format!("bar of chapter {}", at + 1));
        }
        let veil = device(cx, &win, "backdrop-veil");
        let column = device(cx, &win, "launcher-column");
        near(column.0 - veil.0, 64.0, "veil left");
        near(column.1 - veil.1, 64.0, "veil top");
        near(veil.2 - column.2, 128.0, "veil width");
        near(veil.3 - column.3, 128.0, "veil height");
        close_window(cx, &win);
    }
}

#[gpui_kit::test]
async fn the_names_are_underlined_under_their_own_words(cx: &mut TestAppContext) {
    let (win, _settings) = first_page(cx, ThemeName::SlateDark).await;
    let page = device(cx, &win, "backdrop-page");
    let mut seen = Vec::new();
    for at in 0..3 {
        let name = device(cx, &win, &format!("backdrop-name-{at}"));
        assert!(name.0 > page.0 + 30.0 * SCALE, "inside the column");
        assert!(name.0 + name.2 <= page.0 + page.2 - 30.0 * SCALE + 1.0);
        assert!(name.2 > 30.0 * SCALE, "a whole name: {name:?}");
        near(name.3, 1.5, "dots 1.5 px high");
        seen.push(name.1);
    }
    assert!(
        seen[0] <= seen[1] && seen[1] < seen[2],
        "in reading order: {seen:?}"
    );
}

/// `token` of `theme` seen through the backdrop's 62 % over the
/// launcher's own colour, `alpha` of it laid on.
fn through_layer(theme: ThemeName, token: Token, alpha: f32) -> gpui_kit::Background {
    let t = Theme::new(theme);
    let under = t.color(Token::BgSidebar);
    let over = t.color(token);
    let mix = |u: u8, o: u8| (f32::from(u) + (f32::from(o) - f32::from(u)) * 0.62).round() as u8;
    let seen = Color {
        red: mix(under.red, over.red),
        green: mix(under.green, over.green),
        blue: mix(under.blue, over.blue),
        alpha: over.alpha * alpha,
    };
    gpui_kit::fill(
        gpui_kit::Bounds::default(),
        gpui_kit::Hsla::from(seen.rgba()),
    )
    .background
}

/// The fills drawn inside the backdrop's page and outline.
fn fills(cx: &mut TestAppContext, win: &Win) -> Vec<gpui_kit::Background> {
    let page = device(cx, win, "backdrop-page");
    let outline = device(cx, win, "backdrop-outline");
    cx.update_window(win.handle, |_, window, _| {
        window
            .painted_quads()
            .into_iter()
            .filter(|quad| {
                let (x, y) = (quad.bounds.origin.x.0, quad.bounds.origin.y.0);
                [page, outline]
                    .iter()
                    .any(|b| x >= b.0 - 1.0 && y >= b.1 - 1.0 && x < b.0 + b.2 && y < b.1 + b.3)
            })
            .map(|quad| quad.background)
            .collect()
    })
    .unwrap()
}

#[gpui_kit::test]
async fn every_part_of_the_backdrop_is_drawn_through_one_layer_of_62_percent(
    cx: &mut TestAppContext,
) {
    use Token::*;
    for theme in [
        ThemeName::SlateDark,
        ThemeName::WarmLight,
        ThemeName::SepiaDark,
    ] {
        // A project's page at rest: its fill, the lit line, the bars, the
        // pin's head and its note.
        let (win, settings) = with_snippet(cx, theme).await;
        let drawn = fills(cx, &win);
        for (what, token, alpha) in [
            ("page", BgCanvas, 1.0),
            ("lit line", BgActive, 1.0),
            ("bar", TextMuted, 0.5),
            ("lit bar", AccentPrimary, 0.8),
            ("pin head", MarkerTodo, 1.0),
        ] {
            assert!(
                drawn.contains(&through_layer(theme, token, alpha)),
                "{theme:?}: the {what} is not drawn at 62 %"
            );
        }
        close_window(cx, &win);
        drop(settings);

        // The first page: its dotted names.
        let (win, _settings) = first_page(cx, theme).await;
        let drawn = fills(cx, &win);
        for (what, token) in [("person", CanonCharacter), ("place", CanonLocation)] {
            assert!(
                drawn.contains(&through_layer(theme, token, 0.75)),
                "{theme:?}: the {what}'s dots are not drawn at 62 %"
            );
        }
        close_window(cx, &win);
    }
}

fn close_window(cx: &mut TestAppContext, win: &Win) {
    cx.update_window(win.handle, |_, window, _| window.remove_window())
        .unwrap();
    cx.run_until_parked();
    cx.update(|cx| cx.remove_global::<estel_ui::launcher::splash::Splash>());
}

/// A launcher whose list's first entry keeps a page with a pin.
async fn with_snippet(cx: &mut TestAppContext, theme: ThemeName) -> (Win, Settings) {
    use estel_io::recent::{Backdrop, Kind, OutlineLine};
    let settings = Settings::new();
    let mut list = estel_io::recent::touched(
        Vec::new(),
        std::path::Path::new("C:/stories/Glass"),
        "Glass Meridian",
        None,
        "2026-12-30T12:00:00Z".into(),
    );
    let line = |kind, title: &str, words, current| OutlineLine {
        kind,
        title: title.into(),
        words,
        current,
    };
    list[0].backdrop = Some(Backdrop {
        scene: "The Harbour".into(),
        text: "The harbour was quiet. [TODO: name the bridge] She ran.".into(),
        outline: vec![
            line(Kind::Chapter, "Arrival", 5200, false),
            line(Kind::Scene, "The Ridge", 1200, false),
            line(Kind::Scene, "The Harbour", 2100, true),
        ],
    });
    estel_io::recent::write(&settings.list_file(), &list).unwrap();
    cx.update(|cx| cx.set_reduce_motion(true));
    let win = open(cx, WorkspaceSession::empty(), &settings, theme).await;
    let visual = &mut VisualTestContext::from_window(win.handle, cx);
    visual.simulate_scale_factor_change(SCALE);
    visual.run_until_parked();
    (win, settings)
}
