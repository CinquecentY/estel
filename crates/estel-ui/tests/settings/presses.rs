//! What a press reaches while something lies over the window: the open
//! font list takes every press inside it and a press outside it only closes
//! it; the dimmed backdrop closes Settings as `Esc` does.

use super::*;

/// Reads one of the two settings files of a window.
type FileOf = fn(&Win) -> Option<String>;

/// The lines of `text` that are not the key `name`.
fn without(text: Option<String>, name: &str) -> Vec<String> {
    text.unwrap_or_default()
        .lines()
        .filter(|line| !line.trim_start().starts_with(&format!("{name}:")))
        .map(str::to_owned)
        .collect()
}

fn font_list_open(cx: &mut TestAppContext, win: &Win) -> bool {
    win.view.read_with(cx, |main, _| {
        main.settings_panel()
            .is_some_and(|panel| panel.font_list.is_some())
    })
}

fn fonts_in_list(cx: &mut TestAppContext, win: &Win) -> usize {
    cx.update_window(win.handle, |_, window, cx| {
        window.render_frame(cx);
        (0usize..)
            .take_while(|index| window.try_find(("settings-font-row", *index)).is_some())
            .count()
    })
    .unwrap()
}

/// Brings row `index` of the open list into view.
fn show_row(cx: &mut TestAppContext, win: &Win, index: usize) {
    win.view.read_with(cx, |main, _| {
        if let Some(list) = main.settings_panel().and_then(|p| p.font_list.as_ref()) {
            list.scroll.scroll_to_item(index);
        }
    });
    draw(cx, win);
    draw(cx, win);
}

fn row_label(cx: &mut TestAppContext, win: &Win, index: usize) -> String {
    cx.update_window(win.handle, |_, window, cx| {
        window.render_frame(cx);
        window
            .find(("settings-font-row", index))
            .label()
            .unwrap()
            .to_string()
    })
    .unwrap()
}

/// A mouse press on any row of the open list chooses that font and
/// nothing else: the paragraph tile, the fields and the preview under it
/// stay as they were, in either scope, byte for byte.
#[gpui_kit::test]
async fn a_press_on_a_row_of_the_font_list_chooses_the_font_and_nothing_under_it(
    cx: &mut TestAppContext,
) {
    for scope in [Scope::Global, Scope::Story] {
        let chosen = "settings:\n  paragraph_style: book-indent\n";
        let (config, story) = match scope {
            Scope::Global => (chosen.to_owned(), "title: Kept\n".to_owned()),
            Scope::Story => (String::new(), format!("title: Kept\n{chosen}")),
        };
        let win = open(cx, &config, Some(&story)).await;
        press(cx, &win, "ctrl-,");
        if scope == Scope::Story {
            click(cx, &win, "settings-scope-story");
        }
        let (mine, other): (FileOf, FileOf) = match scope {
            Scope::Global => (config_file, story_file),
            Scope::Story => (story_file, config_file),
        };
        let mine_before = without(mine(&win), "prose_font");
        let other_before = other(&win);
        click(cx, &win, "settings-font");
        let count = fonts_in_list(cx, &win);
        assert!(count >= 3, "the bundled fonts at least");
        for index in 0..count {
            if !font_list_open(cx, &win) {
                click(cx, &win, "settings-font");
            }
            show_row(cx, &win, index);
            let font = row_label(cx, &win, index);
            cx.update_window(win.handle, |_, window, cx| {
                window.render_frame(cx);
                window.click(("settings-font-row", index), cx);
                window.render_frame(cx);
            })
            .unwrap();
            cx.run_until_parked();
            draw(cx, &win);
            assert!(!font_list_open(cx, &win), "{font}: the list closes");
            let effective = win
                .view
                .read_with(cx, |main, cx| main.effective_settings(cx));
            assert_eq!(effective.prose_font, font, "{scope:?}");
            assert_eq!(
                effective.paragraph_style,
                ParagraphKey::BookIndent,
                "{scope:?} {font}: the tile under the row is not pressed"
            );
            assert_eq!(
                without(mine(&win), "prose_font"),
                mine_before,
                "{scope:?} {font}: only the font changes"
            );
            assert_eq!(other(&win), other_before, "{scope:?} {font}");
        }
    }
}

/// `Space` on the open list chooses the highlighted font, as `Enter` does.
#[gpui_kit::test]
async fn space_on_the_open_font_list_chooses_the_highlighted_font(cx: &mut TestAppContext) {
    let win = open(cx, "", None).await;
    press(cx, &win, "ctrl-,");
    click(cx, &win, "settings-font");
    press(cx, &win, "down");
    press(cx, &win, "space");
    assert!(!font_list_open(cx, &win));
    assert_eq!(looks(cx, &win)[0].family.as_ref(), "Inter");
    assert!(config_file(&win).unwrap().contains("prose_font: Inter"));
    press(cx, &win, "space");
    assert!(font_list_open(cx, &win), "space opens it again");
}

/// A point of `id` at `(dx, dy)` from its top-left corner, in the window.
fn point_of(
    cx: &mut TestAppContext,
    win: &Win,
    id: &str,
    dx: f32,
    dy: f32,
) -> gpui_kit::Point<gpui_kit::Pixels> {
    let (x, y, _, _) = bounds_of(cx, win, id);
    gpui_kit::point(px(x + dx), px(y + dy))
}

fn click_at_point(cx: &mut TestAppContext, win: &Win, at: gpui_kit::Point<gpui_kit::Pixels>) {
    let mut visual = VisualTestContext::from_window(win.handle, cx);
    visual.simulate_click(at, gpui_kit::Modifiers::default());
    cx.run_until_parked();
    draw(cx, win);
}

/// While the list is open a press anywhere outside it only closes it:
/// the tile, the tab or the backdrop under the press stays as it was.
#[gpui_kit::test]
async fn a_press_outside_the_open_font_list_only_closes_it(cx: &mut TestAppContext) {
    let win = open(cx, "", Some("title: Kept\n")).await;
    press(cx, &win, "ctrl-,");
    let tile = point_of(cx, &win, "settings-paragraph-book-indent", 20.0, 20.0);
    let tab = point_of(cx, &win, "settings-scope-story", 10.0, 8.0);
    let sepia = point_of(cx, &win, "settings-theme-sepia-dark", 20.0, 20.0);
    let backdrop = point_of(cx, &win, "settings", 40.0, -12.0);
    click(cx, &win, "settings-font");
    let (x, y, w, h) = bounds_of(cx, &win, "settings-font-list");
    let outside = |at: &gpui_kit::Point<gpui_kit::Pixels>| {
        let (ax, ay) = (f32::from(at.x), f32::from(at.y));
        !(ax >= x && ax <= x + w && ay >= y && ay <= y + h)
    };
    let points: Vec<_> = [tile, tab, sepia, backdrop]
        .into_iter()
        .filter(outside)
        .collect();
    assert!(points.len() >= 3, "{points:?}");
    press(cx, &win, "escape");
    for at in points {
        click(cx, &win, "settings-font");
        assert!(font_list_open(cx, &win));
        click_at_point(cx, &win, at);
        assert!(!font_list_open(cx, &win), "{at:?}");
        assert!(is_open(cx, &win), "{at:?}: Settings stays");
        let (scope, settings) = win.view.read_with(cx, |main, cx| {
            (main.settings_scope(cx), main.effective_settings(cx))
        });
        assert_eq!(scope, Scope::Global, "{at:?}");
        assert_eq!(settings.paragraph_style, ParagraphKey::WebSerialBlock);
        assert_eq!(theme(cx), ThemeName::SlateDark);
    }
    assert_eq!(config_file(&win), None);
    assert_eq!(story_file(&win).as_deref(), Some("title: Kept\n"));
}

fn page_focused(cx: &mut TestAppContext, win: &Win) -> bool {
    cx.update_window(win.handle, |_, window, cx| {
        win.view
            .read(cx)
            .prose()
            .read(cx)
            .focus_handle()
            .is_focused(window)
    })
    .unwrap()
}

fn active_tab(cx: &mut TestAppContext, win: &Win) -> Option<Place> {
    win.view.read_with(cx, |main, _| {
        main.panes
            .workspace
            .active_tab()
            .map(|tab| tab.scope.clone())
    })
}

/// A press on the dimmed backdrop closes Settings as `Esc` does: the
/// number being typed is kept in the scope it was typed in, the focus goes
/// back to the page, and nothing under the backdrop is pressed.
#[gpui_kit::test]
async fn a_press_on_the_backdrop_closes_settings_as_escape_does(cx: &mut TestAppContext) {
    let win = open(cx, "", Some("title: Kept\n")).await;
    let tab = active_tab(cx, &win);
    let tree_row = estel_ui::tree::row_id(&Place::Scene("s2".into())).to_string();
    let over_tree = point_of(cx, &win, &tree_row, 30.0, 6.0);
    press(cx, &win, "ctrl-,");
    let above = point_of(cx, &win, "settings", 40.0, -12.0);
    for at in [above, over_tree] {
        if !is_open(cx, &win) {
            press(cx, &win, "ctrl-,");
        }
        click(cx, &win, "settings-scope-story");
        click(cx, &win, "settings-field-font_size");
        let field = win.view.read_with(cx, |main, _| {
            main.settings_panel()
                .and_then(|panel| panel.field(Key::FontSize).cloned())
                .unwrap()
        });
        cx.update_window(win.handle, |_, window, cx| {
            field.update(cx, |field, cx| field.set_value("24", window, cx));
        })
        .unwrap();
        click_at_point(cx, &win, at);
        assert!(!is_open(cx, &win), "{at:?}: Settings closes");
        cx.executor().advance_clock(Duration::from_millis(100));
        cx.run_until_parked();
        draw(cx, &win);
        assert!(
            page_focused(cx, &win),
            "{at:?}: the focus goes back to the page"
        );
        assert_eq!(active_tab(cx, &win), tab, "{at:?}: the tree is not pressed");
        assert_eq!(config_file(&win), None, "{at:?}");
        let story = story_file(&win).unwrap();
        assert!(story.contains("font_size: 24"), "{at:?}:\n{story}");
    }
}

/// The list belongs to the font field: when the focus leaves it, by `Tab`
/// or to the other scope, it closes, and `Enter` on the next control
/// presses that control and chooses no font.
#[gpui_kit::test]
async fn the_open_font_list_goes_with_the_focus(cx: &mut TestAppContext) {
    let win = open(cx, "", Some("title: Kept\n")).await;
    press(cx, &win, "ctrl-,");
    click(cx, &win, "settings-scope-story");
    click(cx, &win, "settings-font");
    press(cx, &win, "down");
    press(cx, &win, "shift-tab");
    assert!(!font_list_open(cx, &win));
    press(cx, &win, "enter");
    let effective = win
        .view
        .read_with(cx, |main, cx| main.effective_settings(cx));
    assert_eq!(effective.prose_font, "Merriweather");
    assert_eq!(config_file(&win), None);
    // The control before the field is the last theme tile.
    assert_eq!(
        story_file(&win).as_deref(),
        Some("title: Kept\nsettings:\n  theme: sepia-dark\n")
    );
}
