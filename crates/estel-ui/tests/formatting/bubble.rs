//! The bubble: when it shows, and that its buttons do what the bar's
//! buttons and the keys do.

use super::*;

/// What a floating surface does to the bubble: each one takes the focus,
/// so the bubble hides while it is open and shows again once it closes.
#[derive(Debug, Clone, Copy)]
enum Surface {
    Palette,
    QuickOpen,
    Settings,
}

const SURFACES: [Surface; 3] = [Surface::Palette, Surface::QuickOpen, Surface::Settings];

fn open_surface(cx: &mut TestAppContext, win: &Win, surface: Surface) {
    match surface {
        Surface::Palette => press(cx, win, "ctrl-shift-p"),
        Surface::QuickOpen => press(cx, win, "ctrl-p"),
        Surface::Settings => press(cx, win, "ctrl-,"),
    }
}

/// The bubble shows over a selection of the focused page and hides for
/// `Esc`, for a caret, and while any floating surface holds the focus; the
/// selection stays through all of it.
#[gpui_kit::test]
async fn the_bubble_shows_over_a_selection_until_something_takes_it_away(cx: &mut TestAppContext) {
    let win = open(cx, Toolbar::Bubble, ONE_PANE).await;
    let page = pages(cx, &win)[0].clone();
    focus(cx, &win, &page);
    press(cx, &win, "ctrl-home shift-ctrl-right");
    assert!(shows(cx, &win, "format-bubble"), "over a selection");
    let selected = selection(cx, &win);
    // `Esc` hides it and leaves the selection; a second `Esc` clears it.
    press(cx, &win, "escape");
    assert!(!shows(cx, &win, "format-bubble"), "Esc hides it");
    assert_eq!(selection(cx, &win), selected, "Esc keeps the selection");
    press(cx, &win, "shift-ctrl-right");
    assert!(shows(cx, &win, "format-bubble"), "a new selection shows it");
    press(cx, &win, "escape escape");
    assert!(!shows(cx, &win, "format-bubble"));
    // The same selection made again after `Esc` and a caret elsewhere.
    press(cx, &win, "ctrl-home shift-ctrl-right");
    let selected = selection(cx, &win);
    press(cx, &win, "escape end");
    press(cx, &win, "ctrl-home shift-ctrl-right");
    assert_eq!(selection(cx, &win), selected);
    assert!(shows(cx, &win, "format-bubble"), "the same selection again");
    // The selection changed once and came back.
    press(cx, &win, "escape shift-right shift-left");
    assert_eq!(selection(cx, &win), selected);
    assert!(shows(cx, &win, "format-bubble"), "changed and back");
    for surface in SURFACES {
        open_surface(cx, &win, surface);
        assert!(!page_focused(cx, &win), "{surface:?} takes the focus");
        assert!(!shows(cx, &win, "format-bubble"), "{surface:?} hides it");
        press(cx, &win, "escape");
        settle(cx, &win);
        assert!(page_focused(cx, &win), "{surface:?} gives the focus back");
        assert_eq!(selection(cx, &win), selected, "{surface:?}");
        assert!(shows(cx, &win, "format-bubble"), "after {surface:?}");
    }
    // Typing over the selection leaves a caret: no bubble.
    type_in(cx, &win, "Omega");
    assert!(!shows(cx, &win, "format-bubble"), "a caret");
}

/// A selection over two scenes of the Full Manuscript gets no bubble.
/// With the focus in the Find field the bubble hides; `Esc` there gives
/// the page its focus back and the bubble comes back over the match.
#[gpui_kit::test]
async fn the_find_field_takes_the_bubble_away_and_esc_brings_it_back(cx: &mut TestAppContext) {
    let win = open(cx, Toolbar::Bubble, ONE_PANE).await;
    let page = pages(cx, &win)[0].clone();
    focus(cx, &win, &page);
    press(cx, &win, "ctrl-home shift-ctrl-right");
    assert!(shows(cx, &win, "format-bubble"));
    press(cx, &win, "ctrl-f");
    settle(cx, &win);
    assert!(shows(cx, &win, "find-strip"));
    assert!(
        !shows(cx, &win, "format-bubble"),
        "hidden while the field has the focus"
    );
    press(cx, &win, "escape");
    settle(cx, &win);
    assert!(page_focused(cx, &win));
    assert!(shows(cx, &win, "format-bubble"), "back over the match");
}

#[gpui_kit::test]
async fn a_selection_over_two_scenes_gets_no_bubble(cx: &mut TestAppContext) {
    let win = open(cx, Toolbar::Bubble, TWO_PANES).await;
    let manuscript = pages(cx, &win)[1].clone();
    focus(cx, &win, &manuscript);
    press(cx, &win, "ctrl-home shift-ctrl-right");
    assert!(shows(cx, &win, "format-bubble"), "inside one scene");
    // The first press ends at the scene's end, the second at the page's.
    press(cx, &win, "ctrl-home shift-ctrl-end shift-ctrl-end");
    assert!(!shows(cx, &win, "format-bubble"), "over several scenes");
}

/// The bubble stands 8 px above the first selected line, centred on it, and
/// under the last line when there is no room above.
#[gpui_kit::test]
async fn the_bubble_stands_over_the_selection_or_under_it(cx: &mut TestAppContext) {
    let win = open(cx, Toolbar::Bubble, ONE_PANE).await;
    let page = pages(cx, &win)[0].clone();
    focus(cx, &win, &page);
    // A line far enough down that the bubble fits above it.
    press(cx, &win, "ctrl-end");
    for _ in 0..4 {
        press(cx, &win, "enter");
    }
    type_in(cx, &win, "Lower line.");
    press(cx, &win, "shift-home");
    let (bubble, page) = with(cx, &win, |window, _| {
        (
            window.find("format-bubble").bounds(),
            window.find("prose-editor").bounds(),
        )
    });
    assert_eq!(f32::from(bubble.size.width), 94.0);
    assert_eq!(f32::from(bubble.size.height), 34.0);
    assert!(page.contains(&bubble.origin), "inside the page");
    // The first line of the scene has no room above: under it.
    press(cx, &win, "ctrl-home shift-end");
    let under = with(cx, &win, |window, _| window.find("format-bubble").bounds());
    assert!(under.top() > page.top(), "under the line");
    assert!(page.contains(&under.origin));
}

/// Bold, italic and strikethrough from the bubble give what the bar and the
/// keys give; the selection and the focus stay on the page, and the button
/// shows pressed. Its tooltip names the key that is bound.
#[gpui_kit::test]
async fn the_bubble_buttons_do_what_the_bar_and_the_keys_do(cx: &mut TestAppContext) {
    let buttons = [
        ("format-text-b", "ctrl-b", "Bold", "Control B"),
        ("format-text-italic", "ctrl-i", "Italic", "Control I"),
        (
            "format-text-strikethrough",
            "ctrl-shift-x",
            "Strikethrough",
            "Control Shift X",
        ),
    ];
    for (index, (bar_button, key, name, keys)) in buttons.into_iter().enumerate() {
        let by_key = open(cx, Toolbar::Off, ONE_PANE).await;
        let page = pages(cx, &by_key)[0].clone();
        focus(cx, &by_key, &page);
        press(cx, &by_key, "ctrl-home shift-end");
        press(cx, &by_key, key);
        let keyed = markdown(cx, &by_key, "s1");

        let by_bar = open(cx, Toolbar::Bar, ONE_PANE).await;
        let page = pages(cx, &by_bar)[0].clone();
        focus(cx, &by_bar, &page);
        press(cx, &by_bar, "ctrl-home shift-end");
        click(cx, &by_bar, bar_button);
        assert_eq!(markdown(cx, &by_bar, "s1"), keyed, "{name}: the bar");

        let win = open(cx, Toolbar::Bubble, ONE_PANE).await;
        let page = pages(cx, &win)[0].clone();
        focus(cx, &win, &page);
        press(cx, &win, "ctrl-home shift-end");
        let before = selection(cx, &win);
        let original = markdown(cx, &win, "s1");
        with(cx, &win, |window, cx| window.hover(("bubble", index), cx));
        cx.executor().advance_clock(Duration::from_millis(550));
        assert_eq!(label(cx, &win, "tooltip-text"), name);
        assert_eq!(label(cx, &win, "tooltip-keys"), keys);
        click(cx, &win, ("bubble", index));
        assert_eq!(markdown(cx, &win, "s1"), keyed, "{name}: the bubble");
        assert_eq!(selection(cx, &win), before, "{name}: the selection stays");
        assert!(page_focused(cx, &win), "{name}: the page keeps the focus");
        let pressed = with(cx, &win, |window, _| {
            window.find(("bubble", index)).value().map(str::to_owned)
        });
        assert_eq!(pressed.as_deref(), Some("pressed"), "{name}");
        press(cx, &win, "ctrl-z");
        assert_eq!(markdown(cx, &win, "s1"), original, "{name}: one step back");
    }
}

/// Other scripts and emoji keep every character through the bubble.
#[gpui_kit::test]
async fn other_scripts_and_emoji_keep_their_text_through_the_bubble(cx: &mut TestAppContext) {
    let win = open(cx, Toolbar::Bubble, ONE_PANE).await;
    let page = pages(cx, &win)[0].clone();
    focus(cx, &win, &page);
    let line = "日本語 😀 שלום नमस्ते";
    press(cx, &win, "ctrl-end enter");
    type_in(cx, &win, line);
    press(cx, &win, "shift-home");
    assert!(shows(cx, &win, "format-bubble"));
    click(cx, &win, ("bubble", 0usize));
    let text = markdown(cx, &win, "s1");
    assert!(text.contains(&format!("**{line}**")), "{text}");
    press(cx, &win, "ctrl-z");
    assert!(markdown(cx, &win, "s1").contains(line));
}

/// A key that takes the bubble away while the pointer rests on one of its
/// buttons takes the button's tooltip with it.
#[gpui_kit::test]
async fn the_tooltip_goes_with_the_bubble(cx: &mut TestAppContext) {
    let win = open(cx, Toolbar::Bubble, ONE_PANE).await;
    let page = pages(cx, &win)[0].clone();
    focus(cx, &win, &page);
    press(cx, &win, "ctrl-home shift-end");
    with(cx, &win, |window, cx| window.hover(("bubble", 0usize), cx));
    cx.executor().advance_clock(Duration::from_millis(550));
    assert!(shows(cx, &win, "tooltip-text"), "the tooltip shows");
    press(cx, &win, "end");
    assert!(!shows(cx, &win, "format-bubble"));
    assert!(!shows(cx, &win, "tooltip-text"), "the tooltip went with it");
}

/// The tooltip of a bubble button lies on the side away from the selection:
/// above the bubble when the bubble is above the selection, below it when
/// the bubble is below; 4 px clear of the bubble's edge, never on the
/// selected rows, for each of the three buttons.
#[gpui_kit::test]
async fn the_bubble_s_tooltip_keeps_off_the_selection(cx: &mut TestAppContext) {
    let win = open(cx, Toolbar::Bubble, ONE_PANE).await;
    let page = pages(cx, &win)[0].clone();
    focus(cx, &win, &page);
    let check = |cx: &mut TestAppContext, win: &Win, above: bool| {
        let rows = selected_rows(cx, win, &page);
        assert!(!rows.is_empty());
        for index in 0..3usize {
            with(cx, win, |window, cx| window.hover("status-bar", cx));
            cx.executor().advance_clock(Duration::from_millis(600));
            with(cx, win, |window, cx| window.hover(("bubble", index), cx));
            cx.executor().advance_clock(Duration::from_millis(550));
            let (bubble, tip) = with(cx, win, |window, _| {
                (
                    window.find("format-bubble").bounds(),
                    window.find("tooltip").bounds(),
                )
            });
            let gap = if above {
                f32::from(bubble.top() - tip.bottom())
            } else {
                f32::from(tip.top() - bubble.bottom())
            };
            assert!(
                (gap - 4.0).abs() < 0.5,
                "button {index}, above={above}: {gap} px apart"
            );
            assert!(
                !tip.intersects(&bubble),
                "button {index}: the tooltip meets the bubble"
            );
            for row in &rows {
                assert!(
                    !tip.intersects(row),
                    "button {index}: the tooltip lies on the selection"
                );
            }
        }
    };
    // The first line has no room above: the bubble is under it.
    press(cx, &win, "ctrl-home shift-end");
    check(cx, &win, false);
    press(cx, &win, "ctrl-end");
    for _ in 0..4 {
        press(cx, &win, "enter");
    }
    type_in(cx, &win, "Lower line.");
    press(cx, &win, "shift-home");
    check(cx, &win, true);
}

/// The selected stretches of `page`, in the window.
fn selected_rows(
    cx: &mut TestAppContext,
    win: &Win,
    page: &Entity<estel_ui::prose::view::ProseView>,
) -> Vec<gpui_kit::Bounds<gpui_kit::Pixels>> {
    use estel_ui::prose::frame::PaintItem;
    let origin = with(cx, win, |window, _| {
        window.find("prose-editor").bounds().origin
    });
    page.read_with(cx, |page, _| {
        page.paint_items()
            .iter()
            .filter_map(|item| match item {
                PaintItem::Fill {
                    left,
                    top,
                    right,
                    bottom,
                    ..
                } => Some(gpui_kit::Bounds::from_corners(
                    origin + gpui_kit::point(gpui_kit::px(*left), gpui_kit::px(*top)),
                    origin + gpui_kit::point(gpui_kit::px(*right), gpui_kit::px(*bottom)),
                )),
                _ => None,
            })
            .collect()
    })
}

/// An input method composing while the bubble shows: the bubble hides, the
/// composition's own `Esc` is not taken by the bubble, and the text is what
/// the composition gives.
#[gpui_kit::test]
async fn a_composition_hides_the_bubble_and_keeps_its_text(cx: &mut TestAppContext) {
    use gpui_kit::ElementInputHandler;
    use gpui_kit::test::TestInput;
    let win = open(cx, Toolbar::Bubble, ONE_PANE).await;
    let page = pages(cx, &win)[0].clone();
    focus(cx, &win, &page);
    press(cx, &win, "ctrl-home shift-ctrl-right");
    assert!(shows(cx, &win, "format-bubble"));
    let compose = |cx: &mut TestAppContext, win: &Win, text: &str, done: bool| {
        let page = page.clone();
        let text = text.to_owned();
        with(cx, win, move |window, cx| {
            let bounds = window.find("prose-editor").bounds();
            let mut input = TestInput::new(ElementInputHandler::new(bounds, page), window);
            let end = text.encode_utf16().count();
            input.compose_text(None, &text, Some(end..end), cx);
            if done {
                input.unmark_text(cx);
            }
        });
    };
    compose(cx, &win, "\u{306b}", false);
    assert!(!shows(cx, &win, "format-bubble"), "composing hides it");
    // The composition's `Esc` goes to the page as before: no bubble comes
    // back, and the composed text stays.
    press(cx, &win, "escape");
    assert!(!shows(cx, &win, "format-bubble"));
    compose(cx, &win, "\u{306b}\u{307b}", true);
    let text = markdown(cx, &win, "s1");
    assert!(text.contains("\u{306b}\u{307b} one two."), "{text}");
}
