//! No dimming: the page is drawn apart from the faded chrome, never inside
//! it, and draws what it drew outside Zen Mode.

use estel_ui::prose::frame::PaintItem;

use super::*;

/// The element path of the first drawn `id`, as names.
fn path_of(cx: &mut TestAppContext, win: &Win, id: &str) -> Vec<String> {
    let id = gpui_kit::SharedString::from(id.to_owned());
    with(cx, win, |window, _| {
        window
            .find(id)
            .path()
            .iter()
            .map(|part| format!("{part:?}"))
            .collect()
    })
}

/// What the page paints besides its glyphs: each mark's kind and ink.
fn inks(cx: &mut TestAppContext, win: &Win) -> Vec<String> {
    page(cx, win).read_with(cx, |page, _| {
        page.paint_items()
            .iter()
            .filter_map(|item| match item {
                PaintItem::Text { line, .. } => Some(format!("text {}", line.text)),
                PaintItem::Rect { color, .. } => Some(format!("rect {color:?}")),
                PaintItem::Fill { color, .. } => Some(format!("fill {color:?}")),
                _ => None,
            })
            .collect()
    })
}

#[gpui_kit::test]
async fn the_page_is_never_inside_the_faded_chrome_and_draws_as_before(cx: &mut TestAppContext) {
    let win = open(cx, Setup::default()).await;
    focus_page(cx, &win);
    press(cx, &win, "ctrl-home shift-ctrl-right");
    let outside = inks(cx, &win);
    let mut wrong = Vec::new();
    press(cx, &win, "ctrl-k z");
    for (moment, ms) in [("inside the fade", 120), ("in Zen Mode", 400)] {
        wait(cx, &win, ms);
        let page_path = path_of(cx, &win, "prose-editor");
        if page_path.iter().any(|part| part.contains("zen-chrome")) {
            wrong.push(format!("{moment}: the page is inside the faded chrome"));
        }
        if inks(cx, &win) != outside {
            wrong.push(format!("{moment}: the page draws otherwise"));
        }
    }
    // While the chrome fades, it is the faded layer that holds it.
    press(cx, &win, "ctrl-k z");
    wait(cx, &win, 60);
    let strip = path_of(cx, &win, "tab-strip");
    assert!(
        strip.iter().any(|part| part.contains("zen-chrome")),
        "{strip:?}"
    );
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    save(cx, &win);
}
