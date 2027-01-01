//! Typewriter centring in Zen Mode: its switch sits between Smart
//! typography and the autosave pause, and turns the setting on in the scope
//! the window shows.

use super::*;

#[gpui_kit::test]
async fn the_typewriter_switch_sits_after_smart_typography_and_writes_its_scope(
    cx: &mut TestAppContext,
) {
    let win = open(cx, "", None).await;
    press(cx, &win, "ctrl-,");
    click(cx, &win, "settings-category-editor");
    assert_eq!(
        label_of(cx, &win, "settings-typewriter").as_deref(),
        Some(shown::TYPEWRITER_CENTRING)
    );
    let top = |cx: &mut TestAppContext, id| bounds_of(cx, &win, id).1;
    let (smart, typewriter, autosave) = (
        top(cx, "settings-smart"),
        top(cx, "settings-typewriter"),
        top(cx, "settings-number-autosave_delay"),
    );
    assert!(
        smart < typewriter && typewriter < autosave,
        "{smart} {typewriter} {autosave}"
    );
    click(cx, &win, "settings-typewriter");
    let on = |cx: &mut TestAppContext| {
        win.view.read_with(cx, |main, cx| {
            main.effective_settings(cx).typewriter_centering
        })
    };
    assert!(on(cx));
    assert!(
        config_file(&win)
            .unwrap()
            .contains("typewriter_centering: true")
    );
    click(cx, &win, "settings-typewriter");
    assert!(!on(cx));
    click(cx, &win, "settings-scope-story");
    click(cx, &win, "settings-typewriter");
    assert!(on(cx));
    assert!(
        story_file(&win)
            .unwrap()
            .contains("typewriter_centering: true")
    );
    assert!(shows(cx, &win, "settings-dot-typewriter_centering"));
}

/// Another program holds the settings file past the repeat: the switch
/// still says the settings could not be saved.
#[cfg(windows)]
#[gpui_kit::test]
async fn a_switch_whose_write_is_held_off_says_it_could_not_be_saved(cx: &mut TestAppContext) {
    use std::os::windows::fs::OpenOptionsExt;
    let win = open(cx, "settings:\n  font_size: 18\n", None).await;
    press(cx, &win, "ctrl-,");
    click(cx, &win, "settings-category-editor");
    let config = win.settings.path().join("config.yaml");
    let held = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(&config)
        .unwrap();
    click(cx, &win, "settings-typewriter");
    let said = toast(cx, &win);
    drop(held);
    assert_eq!(said.as_deref(), Some(shown::COULDNT_SAVE_SETTINGS));
}
