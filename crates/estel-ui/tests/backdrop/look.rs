//! Where the backdrop's parts stand and what they show, in device pixels
//! at a scale of 1.25.

use estel_ui::theme::ThemeName;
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
        cx.update_window(win.handle, |_, window, _| window.remove_window())
            .unwrap();
        cx.run_until_parked();
        cx.update(|cx| cx.remove_global::<estel_ui::launcher::splash::Splash>());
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
