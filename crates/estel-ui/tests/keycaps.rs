//! Keycaps as they are drawn: the size of a cap, the room between caps and
//! round the arrow of a chord, and what the group says aloud; and every
//! place that shows a shortcut: caps in tooltips and on the launcher's
//! rows, plain text in menus.

mod support;

use std::time::Duration;

use estel_workspace::WorkspaceSession;
use support::{Win, label, open as open_window, press, project, shows, with};

use estel_ui::keymap::{Platform, shown_keys};
use estel_ui::kit::keycap::{self, keycaps};
use estel_ui::theme::{Theme, ThemeName};
use gpui_kit::test::TestWindowExt;
use gpui_kit::{
    AnyWindowHandle, AppContext, Bounds, Context, ElementId, IntoElement, ParentElement, Pixels,
    Render, Role, Styled, TestAppContext, Window, div,
};

struct Caps {
    keys: &'static str,
    platform: Platform,
    theme: ThemeName,
}

impl Render for Caps {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let shown = shown_keys(self.keys, self.platform).expect("named keys");
        div().size_full().flex().items_start().child(keycaps(
            "caps",
            &shown,
            &Theme::new(self.theme),
        ))
    }
}

fn open(
    cx: &mut TestAppContext,
    keys: &'static str,
    platform: Platform,
    theme: ThemeName,
) -> AnyWindowHandle {
    cx.update(gpui_kit::init);
    cx.update(estel_ui::prepare_app);
    let window = cx.add_window(|_, _| Caps {
        keys,
        platform,
        theme,
    });
    cx.run_until_parked();
    window.into()
}

fn bounds(cx: &mut TestAppContext, window: AnyWindowHandle, id: ElementId) -> Bounds<Pixels> {
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.find(id).bounds()
    })
    .unwrap()
}

fn cap(index: u64) -> ElementId {
    ElementId::NamedInteger("caps-cap".into(), index)
}

fn arrow(index: u64) -> ElementId {
    ElementId::NamedInteger("caps-arrow".into(), index)
}

fn exists(cx: &mut TestAppContext, window: AnyWindowHandle, id: ElementId) -> bool {
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.try_find(id).is_some()
    })
    .unwrap()
}

#[gpui_kit::test]
async fn a_chord_shows_one_cap_per_key_3_px_apart_and_an_arrow_between_its_steps(
    cx: &mut TestAppContext,
) {
    for theme in [
        ThemeName::SlateDark,
        ThemeName::WarmLight,
        ThemeName::SepiaDark,
    ] {
        let window = open(cx, "ctrl-k b", Platform::WindowsLinux, theme);
        let [ctrl, k, b] = [0, 1, 2].map(|index| bounds(cx, window, cap(index)));
        let between = bounds(cx, window, arrow(0));
        for one in [ctrl, k, b] {
            assert_eq!(f32::from(one.size.height), keycap::CAP_HEIGHT);
            assert_eq!(one.origin.y, ctrl.origin.y);
        }
        // A single letter is square; a word is wider.
        assert_eq!(f32::from(k.size.width), keycap::CAP_MIN_WIDTH);
        assert_eq!(f32::from(b.size.width), keycap::CAP_MIN_WIDTH);
        assert!(f32::from(ctrl.size.width) > keycap::CAP_MIN_WIDTH);
        // Keys pressed together sit 3 px apart, with nothing between them.
        assert_eq!(f32::from(k.left() - ctrl.right()), keycap::CAP_GAP);
        // The arrow: 10 px, 4 px from each step and 1 px of its own margin.
        assert_eq!(f32::from(between.size.width), keycap::ARROW);
        assert_eq!(f32::from(between.left() - k.right()), 5.0);
        assert_eq!(f32::from(b.left() - between.right()), 5.0);
        // Three caps, one arrow, no other piece such as a plus sign.
        assert!(!exists(cx, window, cap(3)));
        assert!(!exists(cx, window, arrow(1)));
    }
}

#[gpui_kit::test]
async fn the_group_says_the_whole_shortcut_once(cx: &mut TestAppContext) {
    let cases = [
        ("ctrl-shift-b", Platform::WindowsLinux, "Control Shift B"),
        ("ctrl-k b", Platform::WindowsLinux, "Control K, then B"),
        ("shift-cmd-b", Platform::Mac, "Shift Command B"),
        ("escape", Platform::Mac, "Escape"),
    ];
    for (keys, platform, spoken) in cases {
        let window = open(cx, keys, platform, ThemeName::SlateDark);
        let (label, role) = cx
            .update_window(window, |_, window, cx| {
                window.render_frame(cx);
                let group = window.find("caps");
                (group.label().map(|l| l.to_string()), group.role())
            })
            .unwrap();
        assert_eq!(label.as_deref(), Some(spoken), "{keys}");
        assert_eq!(role, Some(Role::Image), "{keys}");
    }
}

#[gpui_kit::test]
async fn on_mac_the_modifiers_are_caps_of_the_same_height_in_their_order(cx: &mut TestAppContext) {
    let window = open(
        cx,
        "cmd-shift-alt-ctrl-b",
        Platform::Mac,
        ThemeName::SlateDark,
    );
    let caps = [0, 1, 2, 3, 4].map(|index| bounds(cx, window, cap(index)));
    for pair in caps.windows(2) {
        assert_eq!(f32::from(pair[0].size.height), keycap::CAP_HEIGHT);
        assert_eq!(f32::from(pair[1].left() - pair[0].right()), keycap::CAP_GAP);
    }
    assert!(!exists(cx, window, cap(5)));
}

const SCENE: (&str, &str) = ("a.md", "---\nid: s1\n---\n\nSome words.\n");

async fn project_window(cx: &mut TestAppContext) -> (Win, tempfile::TempDir) {
    let dir = project(&[SCENE]);
    let (session, _) = WorkspaceSession::open_project(dir.path()).unwrap();
    let win = open_window(cx, session, ThemeName::SlateDark).await;
    (win, dir)
}

#[gpui_kit::test]
async fn a_formatting_button_s_tooltip_shows_its_name_then_its_keys_as_caps(
    cx: &mut TestAppContext,
) {
    let (win, _dir) = project_window(cx).await;
    for (button, name, spoken) in [
        ("format-text-b", "Bold", "Control B"),
        ("format-text-italic", "Italic", "Control I"),
        (
            "format-text-strikethrough",
            "Strikethrough",
            "Control Shift X",
        ),
    ] {
        with(cx, &win, |window, cx| window.hover(button, cx));
        cx.executor().advance_clock(Duration::from_millis(550));
        assert_eq!(label(cx, &win, "tooltip-text").as_deref(), Some(name));
        assert_eq!(label(cx, &win, "tooltip-keys").as_deref(), Some(spoken));
        let (text, keys) = with(cx, &win, |window, _| {
            (
                window.find("tooltip-text").bounds(),
                window.find("tooltip-keys").bounds(),
            )
        });
        // The caps stand 10 px after the name.
        assert_eq!(f32::from(keys.left() - text.right()), 10.0);
        with(cx, &win, |window, cx| window.hover("status-bar", cx));
    }
    cx.update(|cx| cx.set_global(Platform::Mac));
    with(cx, &win, |window, cx| window.hover("format-text-b", cx));
    cx.executor().advance_clock(Duration::from_millis(550));
    assert_eq!(
        label(cx, &win, "tooltip-keys").as_deref(),
        Some("Command B")
    );
}

fn named(name: String, index: u64) -> ElementId {
    ElementId::NamedInteger(name.into(), index)
}

/// The group of the one menu row that shows a shortcut.
fn menu_shortcut(cx: &mut TestAppContext, win: &Win) -> String {
    with(cx, win, |window, _| {
        (0..8)
            .map(|row| format!("menu-keys-{row}"))
            .find(|id| window.try_find(id.clone()).is_some())
            .expect("a row with a shortcut")
    })
}

#[gpui_kit::test]
async fn the_tab_menu_writes_close_s_key_as_plain_text_and_on_mac_as_symbols(
    cx: &mut TestAppContext,
) {
    let (win, _dir) = project_window(cx).await;
    let tab = win
        .view
        .read_with(cx, |main, _| main.panes.workspace.panes()[0].tabs()[0].id);
    let tab: ElementId = ("tab", tab.0 as usize).into();
    with(cx, &win, |window, cx| window.right_click(tab.clone(), cx));
    let id = menu_shortcut(cx, &win);
    // Plain text (its words are checked with the menu's rows): no caps and
    // no symbols.
    assert!(!shows(cx, &win, named(format!("{id}-cap"), 0)));
    assert!(!shows(cx, &win, named(format!("{id}-symbol"), 0)));
    press(cx, &win, "escape");

    cx.update(|cx| cx.set_global(Platform::Mac));
    with(cx, &win, |window, cx| window.right_click(tab, cx));
    let id = menu_shortcut(cx, &win);
    let symbol = with(cx, &win, |window, _| {
        window.find(named(format!("{id}-symbol"), 0)).bounds()
    });
    assert_eq!(f32::from(symbol.size.width), keycap::SYMBOL);
    assert!(!shows(cx, &win, named(format!("{id}-symbol"), 1)));
    assert!(!shows(cx, &win, named(format!("{id}-cap"), 0)));
}

#[gpui_kit::test]
async fn the_launcher_s_four_actions_show_their_keys_as_caps_at_the_row_s_right_edge(
    cx: &mut TestAppContext,
) {
    let win = open_window(cx, WorkspaceSession::empty(), ThemeName::SlateDark).await;
    for (row, keys, spoken) in [
        (
            "launcher-new-project",
            "launcher-new-project-keys",
            "Control N",
        ),
        (
            "launcher-open-folder",
            "launcher-open-folder-keys",
            "Control O",
        ),
        (
            "launcher-palette",
            "launcher-palette-keys",
            "Control Shift P",
        ),
        (
            "launcher-settings",
            "launcher-settings-keys",
            "Control Comma",
        ),
    ] {
        assert_eq!(label(cx, &win, keys).as_deref(), Some(spoken));
        let (row_box, keys_box) = with(cx, &win, |window, _| {
            (window.find(row).bounds(), window.find(keys).bounds())
        });
        // Against the row's right padding, centred in the row.
        assert_eq!(f32::from(row_box.right() - keys_box.right()), 12.0);
        assert_eq!(
            f32::from(keys_box.center().y),
            f32::from(row_box.center().y)
        );
        // The row still says only its name.
        assert!(label(cx, &win, row).is_some_and(|name| !name.contains("Control")));
    }
    // The caps are no stop of their own: Tab goes from row to row.
    let focus = |main: &estel_ui::MainWindow| main.launcher_focus().open_folder.clone();
    press(cx, &win, "tab");
    assert!(support::focused(cx, &win, focus));

    cx.update(|cx| cx.set_global(Platform::Mac));
    assert_eq!(
        label(cx, &win, "launcher-new-project-keys").as_deref(),
        Some("Command N")
    );
}
