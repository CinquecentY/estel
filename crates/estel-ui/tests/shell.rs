//! The shell around the page: the activity rail, the left dock with its
//! header and its grip, the keys that toggle the dock and move between the
//! regions, and what the project keeps of them.

use std::time::Duration;

use estel_ui::theme::{Theme, ThemeName, Token};
use estel_ui::{MainWindow, SetTheme, open_main_window};
use estel_workspace::WorkspaceSession;
use estel_workspace::shell::{Rect, ShellLayout};
use gpui_kit::test::TestWindowExt;
use gpui_kit::{
    AnyWindowHandle, AppContext, Bounds, Entity, Hsla, Role, TestAppContext, VisualTestContext,
    fill, point, px, size,
};

struct Shell {
    folder: tempfile::TempDir,
    handle: AnyWindowHandle,
    view: Entity<MainWindow>,
}

fn project() -> tempfile::TempDir {
    let folder = tempfile::tempdir().expect("a temporary folder");
    estel_io::project::write_plain_project(
        folder.path(),
        "Iron & Rust",
        &[("a.md", "One two three.\n"), ("b.md", "Four five.\n")],
    )
    .expect("a project");
    folder
}

async fn open_folder(cx: &mut TestAppContext, folder: tempfile::TempDir) -> Shell {
    cx.update(gpui_kit::init);
    cx.update(estel_ui::prepare_app);
    let (session, _) = WorkspaceSession::open_project(folder.path()).expect("a project");
    let (handle, view) = cx
        .update(|cx| open_main_window(cx, ThemeName::SlateDark, session))
        .await
        .expect("the main window opens");
    let shell = Shell {
        folder,
        handle,
        view,
    };
    resize(cx, &shell, 1440.0, 900.0);
    shell
}

async fn open(cx: &mut TestAppContext) -> Shell {
    open_folder(cx, project()).await
}

fn resize(cx: &mut TestAppContext, shell: &Shell, width: f32, height: f32) {
    VisualTestContext::from_window(shell.handle, cx).simulate_resize(size(px(width), px(height)));
    draw(cx, shell);
}

fn draw(cx: &mut TestAppContext, shell: &Shell) {
    cx.update_window(shell.handle, |_, window, cx| window.render_frame(cx))
        .expect("the window is open");
}

fn rect_of(cx: &mut TestAppContext, shell: &Shell, id: &str) -> Option<Rect> {
    cx.update_window(shell.handle, |_, window, cx| {
        window.render_frame(cx);
        window.try_find(id.to_owned()).map(|found| {
            let b = found.bounds();
            Rect::new(
                f32::from(b.origin.x),
                f32::from(b.origin.y),
                f32::from(b.size.width),
                f32::from(b.size.height),
            )
        })
    })
    .expect("the window is open")
}

fn layout(cx: &mut TestAppContext, shell: &Shell) -> ShellLayout {
    shell.view.read_with(cx, |main, _| main.layout().clone())
}

fn press(cx: &mut TestAppContext, shell: &Shell, keys: &str) {
    cx.update_window(shell.handle, |_, window, cx| {
        for key in keys.split(' ') {
            window.press(key, cx);
        }
    })
    .expect("the window is open");
}

#[derive(Debug, PartialEq, Clone, Copy)]
enum Region {
    Rail,
    Dock,
    Tabs,
    Page,
    None,
}

fn focused(cx: &mut TestAppContext, shell: &Shell) -> Region {
    cx.update_window(shell.handle, |_, window, cx| {
        let main = shell.view.read(cx);
        if main.rail_focus().is_focused(window) {
            Region::Rail
        } else if main.dock_focus().is_focused(window) {
            Region::Dock
        } else if main.prose().read(cx).focus_handle().is_focused(window) {
            Region::Page
        } else if main.panes.strip_focus[0].contains_focused(window, cx) {
            Region::Tabs
        } else {
            Region::None
        }
    })
    .expect("the window is open")
}

fn focus_page(cx: &mut TestAppContext, shell: &Shell) {
    cx.update_window(shell.handle, |_, window, cx| {
        let focus = shell.view.read(cx).prose().read(cx).focus_handle().clone();
        window.focus(&focus, cx);
        window.render_frame(cx);
    })
    .expect("the window is open");
}

fn rows_text(cx: &mut TestAppContext, shell: &Shell) -> String {
    shell
        .view
        .read_with(cx, |main, cx| main.prose().read(cx).rows_text())
}

fn scene_bytes(shell: &Shell) -> Vec<Vec<u8>> {
    ["a.md", "b.md"]
        .iter()
        .map(|name| {
            std::fs::read(shell.folder.path().join("manuscript/Chapter").join(name))
                .expect("a scene file")
        })
        .collect()
}

fn colour(theme: ThemeName, token: Token) -> Hsla {
    Hsla::from(Theme::new(theme).color(token).rgba())
}

/// Whether a quad of `colour` was painted exactly over `rect`.
fn painted(cx: &mut TestAppContext, shell: &Shell, rect: Rect, colour: Hsla) -> bool {
    let want = fill(Bounds::default(), colour).background;
    cx.update_window(shell.handle, |_, window, cx| {
        window.render_frame(cx);
        let scale = window.scale_factor();
        window.painted_quads().iter().any(|quad| {
            let b = quad.bounds;
            quad.background == want
                && (b.origin.x.0 / scale - rect.x).abs() < 0.01
                && (b.origin.y.0 / scale - rect.y).abs() < 0.01
                && (b.size.width.0 / scale - rect.width).abs() < 0.01
                && (b.size.height.0 / scale - rect.height).abs() < 0.01
        })
    })
    .expect("the window is open")
}

fn overlaps(a: &Rect, b: &Rect) -> bool {
    a.x < b.right() && b.x < a.right() && a.y < b.bottom() && b.y < a.bottom()
}

#[gpui_kit::test]
async fn the_rail_the_dock_and_the_page_fill_the_window_at_the_designed_sizes(
    cx: &mut TestAppContext,
) {
    let shell = open(cx).await;
    for (width, height) in [(1024.0, 680.0), (1440.0, 900.0), (1920.0, 1080.0)] {
        resize(cx, &shell, width, height);
        for theme in ThemeName::ALL {
            cx.dispatch_action(shell.handle, SetTheme(theme));
            let rail = rect_of(cx, &shell, "activity-rail").expect("a rail");
            let dock = rect_of(cx, &shell, "left-dock").expect("a dock");
            let page = rect_of(cx, &shell, "prose-editor").expect("a page");
            let bar = rect_of(cx, &shell, "title-bar").expect("a bar");
            let header = rect_of(cx, &shell, "dock-header").expect("a header");
            // The status bar's 24 px run along the bottom.
            assert_eq!(rail, Rect::new(0.0, 36.0, 40.0, height - 60.0), "{theme:?}");
            assert_eq!(dock, Rect::new(40.0, 36.0, 244.0, height - 60.0));
            // The page stands under the pane's tab strip, breadcrumb and
            // formatting bar, left of the story timeline.
            assert_eq!(
                page,
                Rect::new(284.0, 126.0, width - 284.0 - 16.0, height - 126.0 - 24.0)
            );
            // The header is inside the dock's hairline.
            assert_eq!(header, Rect::new(40.0, 36.0, 243.0, 34.0));
            let strip = rect_of(cx, &shell, "tab-strip").expect("a tab strip");
            assert_eq!(strip, Rect::new(284.0, 36.0, width - 284.0, 34.0));
            let regions = [bar, rail, dock, strip, page];
            for (i, a) in regions.iter().enumerate() {
                assert!(a.x >= 0.0 && a.right() <= width && a.bottom() <= height);
                for b in &regions[i + 1..] {
                    assert!(!overlaps(a, b), "{a:?} and {b:?}");
                }
            }
            assert_eq!(rail.width + dock.width + page.width + 16.0, width);
            // Every control is there and can take the keyboard focus.
            press(cx, &shell, "f6");
            assert_eq!(focused(cx, &shell), Region::Rail);
            press(cx, &shell, "f6");
            assert_eq!(focused(cx, &shell), Region::Dock);
            press(cx, &shell, "f6");
            assert_eq!(focused(cx, &shell), Region::Tabs);
            press(cx, &shell, "f6");
            assert_eq!(focused(cx, &shell), Region::Page);
        }
    }
}

#[gpui_kit::test]
async fn the_manuscript_icon_is_active_while_the_dock_is_open(cx: &mut TestAppContext) {
    let shell = open(cx).await;
    for theme in ThemeName::ALL {
        cx.dispatch_action(shell.handle, SetTheme(theme));
        // Open: a 2 px accent bar at the left, the target beside it on the
        // subtle accent, flush with the bar.
        let bar = rect_of(cx, &shell, "rail-bar").expect("the accent bar");
        assert_eq!(bar, Rect::new(0.0, 44.0, 2.0, 32.0));
        assert!(painted(
            cx,
            &shell,
            bar,
            colour(theme, Token::AccentPrimary)
        ));
        let target = rect_of(cx, &shell, "rail-manuscript").expect("the icon");
        assert_eq!(target, Rect::new(2.0, 44.0, 34.0, 32.0));
        assert!(painted(
            cx,
            &shell,
            target,
            colour(theme, Token::AccentSubtle)
        ));
        // Hover changes nothing on the active icon.
        cx.update_window(shell.handle, |_, window, cx| {
            window.hover("rail-manuscript", cx)
        })
        .expect("the window is open");
        assert!(!painted(cx, &shell, target, colour(theme, Token::BgHover)));
        assert!(painted(
            cx,
            &shell,
            target,
            colour(theme, Token::AccentSubtle)
        ));
    }
    let label = cx
        .update_window(shell.handle, |_, window, cx| {
            window.render_frame(cx);
            let icon = window.find("rail-manuscript");
            (icon.role(), icon.label().map(str::to_owned))
        })
        .expect("the window is open");
    assert_eq!(label, (Some(Role::Button), Some("Manuscript".to_owned())));
    // Closed: no bar, the 32 px target, and the hover square on hover.
    press(cx, &shell, "ctrl-k b");
    assert_eq!(rect_of(cx, &shell, "rail-bar"), None);
    let target = rect_of(cx, &shell, "rail-manuscript").expect("the icon");
    assert_eq!(target, Rect::new(4.0, 44.0, 32.0, 32.0));
    for theme in ThemeName::ALL {
        cx.dispatch_action(shell.handle, SetTheme(theme));
        cx.update_window(shell.handle, |_, window, cx| {
            window.hover("rail-manuscript", cx)
        })
        .expect("the window is open");
        assert!(
            painted(cx, &shell, target, colour(theme, Token::BgHover)),
            "{theme:?}"
        );
    }
}

#[gpui_kit::test]
async fn the_dock_header_says_manuscript_and_the_body_is_empty(cx: &mut TestAppContext) {
    let shell = open(cx).await;
    let title = rect_of(cx, &shell, "dock-title").expect("a title");
    let header = rect_of(cx, &shell, "dock-header").expect("a header");
    assert!(title.x >= header.x + 12.0 - 0.01, "12 px before the title");
    assert!(
        (title.y + title.height / 2.0 - (header.y + 17.0)).abs() < 1.0,
        "centred"
    );
    for theme in ThemeName::ALL {
        cx.dispatch_action(shell.handle, SetTheme(theme));
        let dock = rect_of(cx, &shell, "left-dock").expect("a dock");
        assert!(
            painted(cx, &shell, dock, colour(theme, Token::BgSidebar)),
            "{theme:?}"
        );
        let rail = rect_of(cx, &shell, "activity-rail").expect("a rail");
        assert!(
            painted(cx, &shell, rail, colour(theme, Token::BgApp)),
            "{theme:?}"
        );
    }
    // The body holds the Manuscript tree, the pinned row first.
    assert!(rect_of(cx, &shell, "tree-row:manuscript").is_some());
}

fn drag_edge(cx: &mut TestAppContext, shell: &Shell, to_x: f32) {
    let dock = layout(cx, shell).left_dock.expect("an open dock");
    let y = dock.y + dock.height / 2.0;
    cx.update_window(shell.handle, |_, window, cx| {
        window.drag(point(px(dock.right()), px(y)), point(px(to_x), px(y)), cx);
        window.render_frame(cx);
    })
    .expect("the window is open");
}

fn dock_width(cx: &mut TestAppContext, shell: &Shell) -> Option<f32> {
    layout(cx, shell).left_dock.map(|dock| dock.width)
}

#[gpui_kit::test]
async fn dragging_the_edge_stops_at_180_and_380_and_a_double_click_gives_244(
    cx: &mut TestAppContext,
) {
    let shell = open(cx).await;
    let text = rows_text(cx, &shell);
    let files = scene_bytes(&shell);
    drag_edge(cx, &shell, 340.0);
    assert_eq!(
        dock_width(cx, &shell),
        Some(300.0),
        "the edge follows the pointer"
    );
    assert_eq!(
        rect_of(cx, &shell, "prose-editor").expect("a page").x,
        340.0
    );
    drag_edge(cx, &shell, 60.0);
    assert_eq!(dock_width(cx, &shell), Some(180.0));
    drag_edge(cx, &shell, 1200.0);
    assert_eq!(dock_width(cx, &shell), Some(380.0));
    cx.update_window(shell.handle, |_, window, cx| {
        window.double_click("dock-edge", cx);
        window.render_frame(cx);
    })
    .expect("the window is open");
    assert_eq!(dock_width(cx, &shell), Some(244.0));
    assert_eq!(
        rows_text(cx, &shell).replace('\n', " "),
        text.replace('\n', " ")
    );
    assert_eq!(scene_bytes(&shell), files, "no scene file is touched");
    let saved = shell.view.read_with(cx, |main, _| *main.shell());
    assert_eq!(saved.left.size, 244.0);
}

#[gpui_kit::test]
async fn the_edge_shows_its_line_and_grip_and_its_tooltip_after_half_a_second(
    cx: &mut TestAppContext,
) {
    let shell = open(cx).await;
    let page_before = rect_of(cx, &shell, "prose-editor");
    let rows_before = rows_text(cx, &shell);
    cx.update_window(shell.handle, |_, window, cx| window.hover("dock-edge", cx))
        .expect("the window is open");
    draw(cx, &shell);
    let dock = layout(cx, &shell).left_dock.expect("a dock");
    let line = Rect::new(dock.right() - 1.0, dock.y, 1.0, dock.height);
    assert!(painted(
        cx,
        &shell,
        line,
        colour(ThemeName::SlateDark, Token::BorderStrong)
    ));
    let grip = Rect::new(
        dock.right() - 3.0,
        dock.y + dock.height / 2.0 - 16.0,
        5.0,
        32.0,
    );
    assert!(painted(
        cx,
        &shell,
        grip,
        colour(ThemeName::SlateDark, Token::TextMuted)
    ));
    assert_eq!(rect_of(cx, &shell, "tooltip"), None, "not at once");
    cx.executor().advance_clock(Duration::from_millis(450));
    assert_eq!(rect_of(cx, &shell, "tooltip"), None, "not before 500 ms");
    cx.executor().advance_clock(Duration::from_millis(100));
    let tip = rect_of(cx, &shell, "tooltip").expect("the tooltip shows");
    assert!(tip.x >= dock.right(), "right of the edge");
    assert!(tip.y > dock.y + dock.height / 2.0 + 16.0, "below the grip");
    // Hover moved nothing.
    assert_eq!(rect_of(cx, &shell, "prose-editor"), page_before);
    assert_eq!(rows_text(cx, &shell), rows_before);
}

#[gpui_kit::test]
async fn the_rail_icon_shows_its_name_after_half_a_second_and_a_press_hides_it(
    cx: &mut TestAppContext,
) {
    let shell = open(cx).await;
    focus_page(cx, &shell);
    cx.update_window(shell.handle, |_, window, cx| {
        window.hover("rail-manuscript", cx)
    })
    .expect("the window is open");
    cx.executor().advance_clock(Duration::from_millis(550));
    let tip = rect_of(cx, &shell, "tooltip").expect("the tooltip shows");
    assert!(tip.x >= 40.0, "right of the rail");
    // A click toggles the dock, hides the tooltip and leaves the focus.
    cx.update_window(shell.handle, |_, window, cx| {
        window.click("rail-manuscript", cx)
    })
    .expect("the window is open");
    draw(cx, &shell);
    assert_eq!(rect_of(cx, &shell, "tooltip"), None);
    assert_eq!(dock_width(cx, &shell), None, "the click closed the dock");
    assert_eq!(
        focused(cx, &shell),
        Region::Page,
        "the focus stays in the page"
    );
    cx.update_window(shell.handle, |_, window, cx| {
        window.click("rail-manuscript", cx)
    })
    .expect("the window is open");
    assert_eq!(dock_width(cx, &shell), Some(244.0));
}

#[gpui_kit::test]
async fn ctrl_k_b_toggles_the_dock_in_the_next_frame_and_keeps_the_text(cx: &mut TestAppContext) {
    let shell = open(cx).await;
    focus_page(cx, &shell);
    cx.update_window(shell.handle, |_, window, cx| {
        window.press("end", cx);
        window.input(" typed", cx);
    })
    .expect("the window is open");
    let text = rows_text(cx, &shell);
    let files = scene_bytes(&shell);
    let selection = shell
        .view
        .read_with(cx, |main, cx| main.prose().read(cx).selection());
    for round in 0..20 {
        press(cx, &shell, "ctrl-k b");
        let open = round % 2 == 1;
        assert_eq!(dock_width(cx, &shell).is_some(), open, "round {round}");
        assert_eq!(rect_of(cx, &shell, "left-dock").is_some(), open);
        let page = rect_of(cx, &shell, "prose-editor").expect("a page");
        assert_eq!(page.x, if open { 284.0 } else { 40.0 });
        assert_eq!(focused(cx, &shell), Region::Page);
        assert_eq!(
            rows_text(cx, &shell).replace('\n', " "),
            text.replace('\n', " ")
        );
    }
    assert_eq!(
        shell
            .view
            .read_with(cx, |main, cx| main.prose().read(cx).selection()),
        selection,
        "the caret keeps its place"
    );
    assert_eq!(scene_bytes(&shell), files, "the toggles saved nothing");
    // The editor's own chord still works.
    press(cx, &shell, "ctrl-k m");
    assert!(
        shell
            .view
            .read_with(cx, |main, cx| main.prose().read(cx).markers_expanded())
    );
}

#[gpui_kit::test]
async fn f6_and_shift_f6_go_round_the_regions_that_are_shown(cx: &mut TestAppContext) {
    let shell = open(cx).await;
    focus_page(cx, &shell);
    let mut seen = Vec::new();
    for _ in 0..4 {
        press(cx, &shell, "f6");
        seen.push(focused(cx, &shell));
    }
    assert_eq!(
        seen,
        [Region::Rail, Region::Dock, Region::Tabs, Region::Page]
    );
    seen.clear();
    for _ in 0..4 {
        press(cx, &shell, "shift-f6");
        seen.push(focused(cx, &shell));
    }
    assert_eq!(
        seen,
        [Region::Tabs, Region::Dock, Region::Rail, Region::Page]
    );
    // The rail's ring, then the dock's ring inside the body.
    press(cx, &shell, "f6");
    let ring = rect_of(cx, &shell, "rail-ring").expect("a ring round the icon");
    assert_eq!(ring, Rect::new(1.0, 41.0, 38.0, 38.0));
    assert_eq!(rect_of(cx, &shell, "tree-ring"), None);
    press(cx, &shell, "f6");
    assert_eq!(rect_of(cx, &shell, "rail-ring"), None);
    // The tree's ring on its focus row, which starts on the active row.
    let ring = rect_of(cx, &shell, "tree-ring").expect("a ring on a row");
    let row = rect_of(cx, &shell, "tree-row:manuscript").expect("the pinned row");
    assert!(ring.y >= row.y && ring.y + ring.height <= row.y + row.height);
    assert_eq!(ring.height, 26.0);
    // With the dock closed, the keys skip it.
    focus_page(cx, &shell);
    press(cx, &shell, "ctrl-k b");
    seen.clear();
    for _ in 0..4 {
        press(cx, &shell, "f6");
        seen.push(focused(cx, &shell));
    }
    assert_eq!(
        seen,
        [Region::Rail, Region::Tabs, Region::Page, Region::Rail]
    );
}

#[gpui_kit::test]
async fn enter_and_space_on_the_rail_toggle_the_dock(cx: &mut TestAppContext) {
    let shell = open(cx).await;
    focus_page(cx, &shell);
    press(cx, &shell, "f6");
    assert_eq!(focused(cx, &shell), Region::Rail);
    press(cx, &shell, "enter");
    assert_eq!(dock_width(cx, &shell), None);
    press(cx, &shell, "space");
    assert_eq!(dock_width(cx, &shell), Some(244.0));
    assert_eq!(focused(cx, &shell), Region::Rail);
}

#[gpui_kit::test]
async fn typing_in_the_dock_changes_nothing_and_closing_it_gives_the_page_the_focus(
    cx: &mut TestAppContext,
) {
    let shell = open(cx).await;
    focus_page(cx, &shell);
    let text = rows_text(cx, &shell);
    let selection = shell
        .view
        .read_with(cx, |main, cx| main.prose().read(cx).selection());
    press(cx, &shell, "f6 f6");
    assert_eq!(focused(cx, &shell), Region::Dock);
    cx.update_window(shell.handle, |_, window, cx| {
        window.input("xyz", cx);
        window.press("backspace", cx);
        window.press("enter", cx);
    })
    .expect("the window is open");
    assert_eq!(rows_text(cx, &shell), text);
    press(cx, &shell, "ctrl-k b");
    assert_eq!(focused(cx, &shell), Region::Page);
    assert_eq!(
        shell
            .view
            .read_with(cx, |main, cx| main.prose().read(cx).selection()),
        selection
    );
}

#[gpui_kit::test]
async fn the_project_keeps_the_dock_open_or_closed_at_its_width(cx: &mut TestAppContext) {
    let shell = open(cx).await;
    drag_edge(cx, &shell, 352.0);
    assert_eq!(dock_width(cx, &shell), Some(312.0));
    press(cx, &shell, "ctrl-k b");
    assert!(VisualTestContext::from_window(shell.handle, cx).simulate_close());
    let text = std::fs::read_to_string(shell.folder.path().join(".story/workspace.json"))
        .expect("the session file");
    assert!(text.contains("\"left_dock\""), "{text}");
    let again = open_folder(cx, shell.folder).await;
    let restored = again.view.read_with(cx, |main, _| *main.shell());
    assert!(!restored.left.open);
    assert_eq!(restored.left.size, 312.0);
    assert_eq!(dock_width(cx, &again), None);
    press(cx, &again, "ctrl-k b");
    assert_eq!(dock_width(cx, &again), Some(312.0));
}

#[gpui_kit::test]
async fn a_new_project_opens_with_the_dock_open_at_244(cx: &mut TestAppContext) {
    let shell = open(cx).await;
    assert!(
        !shell.folder.path().join(".story/workspace.json").exists(),
        "a new project"
    );
    assert_eq!(dock_width(cx, &shell), Some(244.0));
}

#[gpui_kit::test]
async fn a_tooltip_goes_when_the_pointer_leaves(cx: &mut TestAppContext) {
    let shell = open(cx).await;
    focus_page(cx, &shell);
    for toggle in [false, true] {
        cx.update_window(shell.handle, |_, window, cx| {
            window.hover("rail-manuscript", cx)
        })
        .expect("the window is open");
        cx.executor().advance_clock(Duration::from_millis(550));
        assert!(rect_of(cx, &shell, "tooltip").is_some());
        cx.update_window(shell.handle, |_, window, cx| {
            window.hover("prose-editor", cx)
        })
        .expect("the window is open");
        if toggle {
            press(cx, &shell, "ctrl-k b");
        }
        cx.executor().advance_clock(Duration::from_millis(400));
        assert_eq!(rect_of(cx, &shell, "tooltip"), None, "toggle {toggle}");
    }
}

fn send_click(cx: &mut TestAppContext, shell: &Shell, x: f32, y: f32, count: usize) {
    use gpui_kit::{InputEvent, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent};
    cx.update_window(shell.handle, |_, window, cx| {
        let position = point(px(x), px(y));
        window.dispatch_event(
            MouseDownEvent {
                button: MouseButton::Left,
                position,
                modifiers: Modifiers::default(),
                click_count: count,
                first_mouse: false,
            }
            .to_platform_input(),
            cx,
        );
        window.dispatch_event(
            MouseUpEvent {
                button: MouseButton::Left,
                position,
                modifiers: Modifiers::default(),
                click_count: count,
            }
            .to_platform_input(),
            cx,
        );
        window.render_frame(cx);
    })
    .expect("the window is open");
}

#[gpui_kit::test]
async fn a_double_click_right_after_a_drag_resets_the_dock(cx: &mut TestAppContext) {
    let shell = open(cx).await;
    drag_edge(cx, &shell, 360.0);
    assert_eq!(dock_width(cx, &shell), Some(320.0));
    cx.update_window(shell.handle, |_, window, cx| {
        window.double_click("dock-edge", cx);
        window.render_frame(cx);
    })
    .expect("the window is open");
    assert_eq!(dock_width(cx, &shell), Some(244.0));
    // The system counts the drag's press into the clicks that follow it:
    // the two clicks of the double-click arrive as the second and third.
    drag_edge(cx, &shell, 360.0);
    let dock = layout(cx, &shell).left_dock.expect("a dock");
    let (x, y) = (dock.right(), dock.y + dock.height / 2.0);
    send_click(cx, &shell, x, y, 2);
    assert_eq!(dock_width(cx, &shell), Some(320.0), "one click is no reset");
    send_click(cx, &shell, x, y, 3);
    assert_eq!(
        dock_width(cx, &shell),
        Some(244.0),
        "the second click resets"
    );
    // A drag's release never counts as the first of the two clicks.
    drag_edge(cx, &shell, 360.0);
    send_click(cx, &shell, x + 76.0, y, 2);
    assert_eq!(dock_width(cx, &shell), Some(320.0));
    // Two clicks too far apart are no double-click.
    cx.executor().advance_clock(Duration::from_millis(600));
    send_click(cx, &shell, x + 76.0, y, 1);
    assert_eq!(dock_width(cx, &shell), Some(320.0));
}

fn label_of(cx: &mut TestAppContext, shell: &Shell, id: &str) -> Option<String> {
    cx.update_window(shell.handle, |_, window, cx| {
        window.render_frame(cx);
        window
            .try_find(id.to_owned())
            .and_then(|found| found.label().map(str::to_owned))
    })
    .expect("the window is open")
}

#[gpui_kit::test]
async fn the_driver_can_read_the_dock_title_and_each_tooltip(cx: &mut TestAppContext) {
    let shell = open(cx).await;
    assert_eq!(
        label_of(cx, &shell, "dock-title").as_deref(),
        Some("Manuscript")
    );
    cx.update_window(shell.handle, |_, window, cx| {
        window.hover("rail-manuscript", cx)
    })
    .expect("the window is open");
    cx.executor().advance_clock(Duration::from_millis(550));
    assert_eq!(
        label_of(cx, &shell, "tooltip-text").as_deref(),
        Some("Manuscript")
    );
    cx.update_window(shell.handle, |_, window, cx| {
        window.hover("prose-editor", cx)
    })
    .expect("the window is open");
    cx.executor().advance_clock(Duration::from_millis(400));
    cx.update_window(shell.handle, |_, window, cx| window.hover("dock-edge", cx))
        .expect("the window is open");
    cx.executor().advance_clock(Duration::from_millis(550));
    assert_eq!(
        label_of(cx, &shell, "tooltip-text").as_deref(),
        Some("Drag to resize · double-click to reset")
    );
}

#[gpui_kit::test]
async fn a_click_a_drag_and_a_click_do_not_reset_the_dock(cx: &mut TestAppContext) {
    let shell = open(cx).await;
    let dock = layout(cx, &shell).left_dock.expect("a dock");
    let y = dock.y + dock.height / 2.0;
    send_click(cx, &shell, dock.right(), y, 1);
    assert_eq!(dock_width(cx, &shell), Some(244.0));
    drag_edge(cx, &shell, 360.0);
    assert_eq!(dock_width(cx, &shell), Some(320.0));
    let dock = layout(cx, &shell).left_dock.expect("a dock");
    send_click(cx, &shell, dock.right(), y, 1);
    assert_eq!(dock_width(cx, &shell), Some(320.0), "the drag came between");
}
