//! A number being typed belongs to the scope and the field it was typed in:
//! switching the scope ends it there, and nothing that follows writes it
//! into the other scope.

use super::*;

#[derive(Clone, Copy, Debug)]
enum Then {
    Tab,
    Tile,
    Field,
    Escape,
    Close,
}

/// The number typed into each field: inside its limits and unlike its
/// default.
const TYPED: [(Key, &str); 4] = [
    (Key::FontSize, "24"),
    (Key::LineHeight, "2"),
    (Key::ColumnWidth, "80"),
    (Key::AutosaveDelay, "12"),
];

fn other(scope: Scope) -> Scope {
    match scope {
        Scope::Global => Scope::Story,
        Scope::Story => Scope::Global,
    }
}

fn tab_of(scope: Scope) -> &'static str {
    match scope {
        Scope::Global => "settings-scope-global",
        Scope::Story => "settings-scope-story",
    }
}

fn file_of(win: &Win, scope: Scope) -> Option<String> {
    match scope {
        Scope::Global => config_file(win),
        Scope::Story => story_file(win),
    }
}

fn shown_in_field(cx: &mut TestAppContext, win: &Win, key: Key) -> String {
    win.view.read_with(cx, |main, cx| {
        main.settings_panel()
            .and_then(|panel| panel.field(key))
            .map(|field| field.read(cx).value().to_string())
            .unwrap()
    })
}

/// Every number field, with and without `Enter`, from either scope to the
/// other, and whatever the writer does next: the number lands in the scope
/// it was typed in only, and the other file holds no trace of it.
#[gpui_kit::test]
async fn a_number_typed_in_one_scope_is_never_written_into_the_other(cx: &mut TestAppContext) {
    let story_before = "title: Kept\n";
    for (key, typed) in TYPED {
        for enter in [true, false] {
            for from in [Scope::Story, Scope::Global] {
                for then in [
                    Then::Tab,
                    Then::Tile,
                    Then::Field,
                    Then::Escape,
                    Then::Close,
                ] {
                    let case = format!("{key:?} enter={enter} from={from:?} then={then:?}");
                    let win = open(cx, "", Some(story_before)).await;
                    press(cx, &win, "ctrl-,");
                    let editor = key == Key::AutosaveDelay;
                    if editor {
                        click(cx, &win, "settings-category-editor");
                    }
                    click(cx, &win, tab_of(from));
                    click(cx, &win, estel_ui::settings_window::form::field_id(key));
                    let field = win.view.read_with(cx, |main, _| {
                        main.settings_panel()
                            .and_then(|panel| panel.field(key).cloned())
                            .unwrap()
                    });
                    cx.update_window(win.handle, |_, window, cx| {
                        field.update(cx, |field, cx| field.set_value(typed, window, cx));
                    })
                    .unwrap();
                    if enter {
                        press(cx, &win, "enter");
                    }
                    let to = other(from);
                    let to_before = file_of(&win, to);
                    click(cx, &win, tab_of(to));
                    let expected = match to {
                        Scope::Global => key.format(key.range().unwrap().default),
                        Scope::Story => typed.to_owned(),
                    };
                    assert_eq!(shown_in_field(cx, &win, key), expected, "{case}");
                    let tile_key = if editor {
                        "smart_typography"
                    } else {
                        "paragraph_style"
                    };
                    match then {
                        Then::Tab => press(cx, &win, "tab"),
                        Then::Tile if editor => click(cx, &win, "settings-smart"),
                        Then::Tile => click(cx, &win, "settings-paragraph-book-indent"),
                        Then::Field => {
                            let next = match key {
                                Key::FontSize => Key::LineHeight,
                                Key::AutosaveDelay => Key::AutosaveDelay,
                                _ => Key::FontSize,
                            };
                            click(cx, &win, estel_ui::settings_window::form::field_id(next));
                        }
                        Then::Escape => press(cx, &win, "escape"),
                        Then::Close => click(cx, &win, "settings-close"),
                    }
                    // Whatever is still open closes, as the writer leaves.
                    while is_open(cx, &win) {
                        press(cx, &win, "escape");
                    }
                    cx.executor().advance_clock(Duration::from_millis(100));
                    cx.run_until_parked();
                    draw(cx, &win);
                    let line = format!("{}: {typed}\n", key.name());
                    let mine = file_of(&win, from).unwrap_or_default();
                    assert_eq!(mine.matches(&line).count(), 1, "{case}:\n{mine}");
                    let theirs = file_of(&win, to);
                    match then {
                        Then::Tile => {
                            let theirs = theirs.unwrap_or_default();
                            assert!(!theirs.contains(key.name()), "{case}:\n{theirs}");
                            assert!(theirs.contains(tile_key), "{case}:\n{theirs}");
                        }
                        _ => assert_eq!(theirs, to_before, "{case}"),
                    }
                }
            }
        }
    }
}
