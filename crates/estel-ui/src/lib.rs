//! The Estel program: its window and the views inside it.

// GPUI's macros name the library `gpui`; this program reaches it as `gpui_kit`.
extern crate gpui_kit as gpui;

mod actions;
mod assets;
pub mod kit;
pub mod mark;
mod notice;
mod options;
pub mod overlays;
pub mod panes;
pub mod prose;
mod shell;
pub mod shown_text;
pub mod tab_strip;
pub mod theme;
pub mod title_bar;

use std::borrow::Cow;
use std::path::PathBuf;
use std::rc::Rc;

use estel_io::clipboard::{Clipboard, SystemClipboard};
use estel_io::config::{self, GlobalConfig, Rect, WindowPlace};
use estel_workspace::shell::{ShellLayout, ShellState, solve_shell_layout};
use estel_workspace::{Autosave, WorkspaceSession};
use gpui_kit::{
    AnyWindowHandle, App, AppContext, Bounds, Context, Entity, FocusHandle, Global,
    InteractiveElement, IntoElement, KeyBinding, ParentElement, QuitMode, Render, Styled, Task,
    TaskExt, Window, WindowBounds, div, point, px, size,
};
use prose::nav::Step;
use prose::typography::ParagraphStyle;
use prose::view::ProseView;
use title_bar::TitleBar;

pub use actions::{
    CloseTab, FocusFirstPane, FocusSecondPane, NextRecentTab, NextTab, PreviousRecentTab,
    PreviousTab, SplitPane, StripActivate, StripFirst, StripLast, StripLeave, StripNext,
    StripPrevious,
};
pub use actions::{
    CollapseMarker, CopySelection, CutSelection, DeleteBackward, DeleteForward, DeleteWordBackward,
    DeleteWordForward, FocusNextRegion, FocusPreviousRegion, IndentItem, InsertNewline,
    InsertSoftBreak, MoveCaret, OpenContextMenu, OutdentItem, Paste, PasteAsPlainText, Redo,
    SaveAll, SelectAll, SetParagraphStyle, SetTheme, StartChord, ToggleBold, ToggleItalic,
    ToggleLeftDock, ToggleMarkerNotes, ToggleStrike, Undo,
};
pub use notice::Notice;
pub use options::Options;
use theme::{ActiveTheme, Theme, ThemeName, Token};

/// The title the system shows for the main window.
pub const WINDOW_TITLE: &str = shown_text::ESTEL;

/// The family all interface text is set in.
pub const UI_FONT: &str = "Inter";

/// Where copied text goes. The program sets the clipboard of the system
/// before it opens its window; nothing else sets one, so a copy does nothing
/// where none is set, and a test that does not set a stand-in can never reach
/// the clipboard of the machine it runs on.
pub struct ClipboardGlobal(pub Rc<dyn Clipboard>);

impl Global for ClipboardGlobal {}

/// The key context of the page, in which the caret keys are bound.
const EDITOR_CONTEXT: &str = "ProseEditor";
const WINDOW_CONTEXT: &str = "EstelWindow";

/// The caret keys: each of the steps with its key, with and without Shift,
/// and the keys for select-all and copy. Nothing is bound for Escape, Tab,
/// cut, paste or kill-line.
fn bind_caret_keys(cx: &mut App) {
    const STEPS: [(&str, &str, Step); 14] = [
        ("left", "shift-left", Step::Left),
        ("right", "shift-right", Step::Right),
        ("ctrl-left", "ctrl-shift-left", Step::WordStart),
        ("ctrl-right", "ctrl-shift-right", Step::WordEnd),
        ("home", "shift-home", Step::RowStart),
        ("end", "shift-end", Step::RowEnd),
        ("ctrl-up", "ctrl-shift-up", Step::ParagraphUp),
        ("ctrl-down", "ctrl-shift-down", Step::ParagraphDown),
        ("up", "shift-up", Step::RowUp),
        ("down", "shift-down", Step::RowDown),
        ("pageup", "shift-pageup", Step::PageUp),
        ("pagedown", "shift-pagedown", Step::PageDown),
        ("ctrl-home", "ctrl-shift-home", Step::SceneOrPageStart),
        ("ctrl-end", "ctrl-shift-end", Step::SceneOrPageEnd),
    ];
    let mut bindings = Vec::with_capacity(2 * STEPS.len() + 2);
    for (key, shifted, step) in STEPS {
        bindings.push(KeyBinding::new(
            key,
            MoveCaret {
                step,
                extend: false,
            },
            Some(EDITOR_CONTEXT),
        ));
        bindings.push(KeyBinding::new(
            shifted,
            MoveCaret { step, extend: true },
            Some(EDITOR_CONTEXT),
        ));
    }
    bindings.push(KeyBinding::new("ctrl-a", SelectAll, Some(EDITOR_CONTEXT)));
    bindings.push(KeyBinding::new(
        "escape",
        CollapseMarker,
        Some(EDITOR_CONTEXT),
    ));
    bindings.push(KeyBinding::new(
        "shift-f10",
        OpenContextMenu,
        Some(EDITOR_CONTEXT),
    ));
    bindings.push(KeyBinding::new(
        "menu",
        OpenContextMenu,
        Some(EDITOR_CONTEXT),
    ));
    bindings.push(KeyBinding::new(
        "ctrl-c",
        CopySelection,
        Some(EDITOR_CONTEXT),
    ));
    cx.bind_keys(bindings);
}

/// The editing keys, and the key that saves. The page's own keys are in the
/// context of the editor; saving is in the window's, so it works wherever the
/// focus is in the window.
fn bind_edit_keys(cx: &mut App) {
    fn editor(key: &'static str, action: impl gpui_kit::Action) -> KeyBinding {
        KeyBinding::new(key, action, Some(EDITOR_CONTEXT))
    }
    cx.bind_keys([
        editor("enter", InsertNewline),
        editor("shift-enter", InsertSoftBreak),
        editor("backspace", DeleteBackward),
        editor("delete", DeleteForward),
        editor("ctrl-backspace", DeleteWordBackward),
        editor("ctrl-delete", DeleteWordForward),
        editor("tab", IndentItem),
        editor("shift-tab", OutdentItem),
        editor("ctrl-b", ToggleBold),
        editor("ctrl-i", ToggleItalic),
        editor("ctrl-shift-x", ToggleStrike),
        editor("ctrl-x", CutSelection),
        editor("ctrl-v", Paste),
        editor("ctrl-shift-v", PasteAsPlainText),
        editor("ctrl-z", Undo),
        editor("ctrl-y", Redo),
        editor("ctrl-shift-z", Redo),
        // `ctrl-k` has an action of its own, which does nothing, so that the
        // toolkit gives the first stroke of the chord its time limit.
        editor("ctrl-k", StartChord),
        editor("ctrl-k m", ToggleMarkerNotes),
        KeyBinding::new("ctrl-s", SaveAll, Some(WINDOW_CONTEXT)),
        // The shell's keys work wherever the focus is in the window.
        KeyBinding::new("ctrl-k", StartChord, Some(WINDOW_CONTEXT)),
        KeyBinding::new("ctrl-k b", ToggleLeftDock, Some(WINDOW_CONTEXT)),
        KeyBinding::new("f6", FocusNextRegion, Some(WINDOW_CONTEXT)),
        KeyBinding::new("shift-f6", FocusPreviousRegion, Some(WINDOW_CONTEXT)),
        KeyBinding::new("enter", ToggleLeftDock, Some(shell::RAIL_CONTEXT)),
        KeyBinding::new("space", ToggleLeftDock, Some(shell::RAIL_CONTEXT)),
    ]);
}

/// The main window: the scenes of the folder as one page of prose. A folder
/// without scenes shows the theme's background and nothing else.
///
/// The session and the page are entities of their own. The session holds the
/// documents and is only read while drawing; the page holds what is true of
/// one view of them (where it is scrolled to, what it measured).
pub struct MainWindow {
    session: Entity<WorkspaceSession>,
    /// The page of the active tab, or the last one shown when no tab is
    /// open.
    prose: Entity<ProseView>,
    /// The panes, their tabs and a page for every tab.
    pub panes: panes::Panes,
    focus: FocusHandle,
    /// A close was refused because changes could not be written. The next
    /// request closes the window anyway.
    close_refused: bool,
    /// Why the folder named on the command line did not open, shown in
    /// place of a page.
    notice: Option<Notice>,
    /// Saves changed scenes after a pause, for a window with a project.
    autosave: Option<Entity<Autosave>>,
    /// The bar across the top of the window.
    title_bar: Entity<TitleBar>,
    /// What the writer set for the shell: the left dock open or closed and
    /// its width. The layout never changes it.
    shell: ShellState,
    /// Where every region was put in the last frame.
    layout: ShellLayout,
    rail_focus: FocusHandle,
    dock_focus: FocusHandle,
    /// The window's tooltips.
    tooltips: Entity<gpui_kit::base::TooltipOverlay>,
    /// How far right of the pointer the dock's edge was when a drag took
    /// hold of it; `None` between drags.
    edge_grab: Option<f32>,
    /// The edge was dragged since it was last pressed.
    edge_dragged: bool,
    /// When the edge was last clicked, for a double-click.
    edge_click: Option<std::time::Instant>,
    /// Where the size and place of the window are kept, when they are.
    config: Option<ConfigFile>,
    /// The window's last size and place when not minimised or full screen.
    place: Option<WindowPlace>,
    /// How many frames the window has drawn, for the driver.
    #[cfg(feature = "driver")]
    frames: u64,
    /// The paragraph style the page is drawn in.
    style: ParagraphStyle,
    /// What floats over the window: the menu, the toast, the dialog.
    pub overlays: overlays::Overlays,
    /// The page's and the session's events, as the window listens to them.
    _page_watch: Vec<gpui_kit::Subscription>,
    /// Closes the project cleanly when the program quits without closing
    /// the window first.
    _on_quit: gpui_kit::Subscription,
    _bounds: gpui_kit::Subscription,
}

/// The program's `config.yaml` as it was read when the window opened.
pub struct ConfigFile {
    path: PathBuf,
    config: GlobalConfig,
    /// False when the file was there but could not be read: it is then
    /// never written over.
    writable: bool,
}

impl ConfigFile {
    /// Reads the file at `path`. One that cannot be read is named on
    /// standard error and kept from being written.
    pub fn read(path: PathBuf) -> Self {
        let (config, writable) = match GlobalConfig::read(&path) {
            config::Read::Readable(config) => (config, true),
            config::Read::Missing => (GlobalConfig::default(), true),
            config::Read::Unreadable(reason) => {
                eprintln!(
                    "estel: {reason}; the window opens at its first size and {} is left as it is",
                    path.display()
                );
                (GlobalConfig::default(), false)
            }
        };
        Self {
            path,
            config,
            writable,
        }
    }

    /// The window's saved size and place, when there are any.
    pub fn window(&self) -> Option<&WindowPlace> {
        self.config.window.as_ref()
    }

    /// Writes `place` into the file, keeping every other key. Nothing is
    /// written into a file that could not be read.
    fn save(&mut self, place: &WindowPlace) {
        if !self.writable {
            return;
        }
        let extra = self
            .config
            .window
            .take()
            .map(|old| old.extra)
            .unwrap_or_default();
        self.config.window = Some(WindowPlace {
            extra,
            ..place.clone()
        });
        if let Err(error) = self.config.write(&self.path) {
            eprintln!("estel: {error}");
        }
    }
}

impl MainWindow {
    /// Ends what an input method is composing, then writes every scene that
    /// changed. Whatever could not be written is named on standard error and
    /// stays changed. True when everything is written.
    fn save_changes(&mut self, cx: &mut Context<Self>) -> bool {
        let pages: Vec<_> = self.panes.views().map(|(_, page)| page.clone()).collect();
        for page in pages {
            page.update(cx, |prose, cx| prose.settle_composition(cx));
        }
        let failed = self.session.update(cx, |session, _| session.save_dirty());
        for (_, error) in &failed {
            eprintln!("estel: {error}");
        }
        if failed.is_empty() {
            self.close_refused = false;
        }
        failed.is_empty()
    }

    /// Whether the window may close: it saves first. If that fails the close
    /// is refused once, so the writer can see the message and try again, and
    /// the next request closes the window.
    ///
    /// Closing writes the changed scenes, then where the page was, and
    /// only when the window really closes lets go of the project's lock.
    fn may_close(&mut self, cx: &mut Context<Self>) -> bool {
        let saved = self.save_changes(cx);
        self.write_page(cx);
        let closes = saved || self.close_refused;
        if closes {
            self.save_place();
            self.session.update(cx, |session, _| session.release());
        } else {
            self.close_refused = true;
        }
        closes
    }

    /// Writes the tabs and where each page is into the project's session
    /// file.
    fn write_page(&mut self, cx: &mut Context<Self>) {
        self.write_tabs(cx);
    }

    /// The program quits: what can be saved is saved, the page is written
    /// and the lock let go of.
    fn quit(&mut self, cx: &mut Context<Self>) {
        if self.session.read(cx).is_released() {
            return;
        }
        self.save_changes(cx);
        self.write_page(cx);
        self.save_place();
        self.session.update(cx, |session, _| session.release());
    }

    /// Notes the window's size and place, unless it is minimised or full
    /// screen; the system reports the normal size of a minimised window.
    fn track_place(&mut self, window: &Window) {
        let (bounds, maximized) = match window.window_bounds() {
            WindowBounds::Windowed(bounds) => (bounds, false),
            WindowBounds::Maximized(bounds) => (bounds, true),
            WindowBounds::Fullscreen(_) => return,
        };
        let place = WindowPlace::new(
            f32::from(bounds.origin.x),
            f32::from(bounds.origin.y),
            f32::from(bounds.size.width),
            f32::from(bounds.size.height),
            maximized,
        );
        if place.is_real() {
            self.place = Some(place);
        }
    }

    /// Writes the last size and place into the config file, when the window
    /// keeps one.
    fn save_place(&mut self) {
        if let (Some(file), Some(place)) = (self.config.as_mut(), self.place.as_ref()) {
            file.save(place);
        }
    }

    /// How many frames the window has drawn since it opened.
    #[cfg(feature = "driver")]
    pub fn frames(&self) -> u64 {
        self.frames
    }

    /// The bar across the top of the window.
    pub fn title_bar(&self) -> &Entity<TitleBar> {
        &self.title_bar
    }

    /// Why the folder did not open, when it did not.
    pub fn notice(&self) -> Option<&Notice> {
        self.notice.as_ref()
    }

    /// What saves the project after a pause, when the window has one.
    pub fn autosave(&self) -> Option<&Entity<Autosave>> {
        self.autosave.as_ref()
    }

    /// The documents of the folder the window shows.
    pub fn session(&self) -> &Entity<WorkspaceSession> {
        &self.session
    }

    /// The page of the active tab of the active pane (or the last one shown
    /// when no tab is open): what it drew last and how it is set.
    pub fn prose(&self) -> &Entity<ProseView> {
        &self.prose
    }

    fn has_page(&self, cx: &App) -> bool {
        !self.session.read(cx).store().ids().is_empty()
            && self.panes.workspace.active_tab().is_some()
    }

    /// Whether the window shows a project, and with it the shell.
    fn has_project(&self, cx: &App) -> bool {
        self.session.read(cx).folder().is_some()
    }

    /// What the writer set for the shell.
    pub fn shell(&self) -> &ShellState {
        &self.shell
    }

    /// Where every region was put in the last frame.
    pub fn layout(&self) -> &ShellLayout {
        &self.layout
    }

    /// The keyboard focus of the rail and of the left dock's body.
    pub fn rail_focus(&self) -> &FocusHandle {
        &self.rail_focus
    }

    pub fn dock_focus(&self) -> &FocusHandle {
        &self.dock_focus
    }

    /// Lays the shell out for a window `width` by `height` and gives the
    /// page its place.
    fn lay_out(&mut self, width: f32, height: f32, cx: &mut App) {
        self.shell.split = self.panes.workspace.panes().len() == 2;
        self.layout = solve_shell_layout(width, height, &self.shell);
        let panes = self.layout.panes.clone();
        self.place_pages(&panes, cx);
        self.place_toast(width, cx);
    }

    /// Opens or closes the left dock, at once. When it closes with the
    /// focus in it, the page takes the focus, its caret where it was.
    fn toggle_left_dock(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.has_project(cx) {
            return;
        }
        let closing = self.shell.left.open;
        if closing && self.dock_focus.contains_focused(window, cx) {
            self.focus_page(window, cx);
        }
        self.shell.left.open = !closing;
        cx.notify();
    }

    /// Gives the left dock `width`, already inside its limits.
    fn set_left_width(&mut self, width: f32, _: &mut Window, cx: &mut Context<Self>) {
        if self.shell.left.size != width {
            self.shell.left.size = width;
            cx.notify();
        }
    }

    /// The page takes the focus, or the window when there is no page.
    /// The page of the active pane takes the focus; the pane itself when
    /// it has no tab; the window when there is no project.
    pub(crate) fn focus_page(&self, window: &mut Window, cx: &mut App) {
        let pane = self.panes.workspace.active_pane();
        let focus = match self.panes.shown(pane) {
            Some(page) if self.has_page(cx) => page.read(cx).focus_handle().clone(),
            _ if self.has_project(cx) => self.panes.empty_focus.clone(),
            _ => self.focus.clone(),
        };
        window.focus(&focus, cx);
    }

    /// The regions the keyboard focus goes through, in order: the rail, the
    /// left dock when it is open, then each pane's tab strip and page (an
    /// empty pane is one stop), then the toast. Each is the area that holds
    /// the focus and what takes it.
    fn regions(&self, cx: &App) -> Vec<(FocusHandle, FocusHandle)> {
        let both = |focus: &FocusHandle| (focus.clone(), focus.clone());
        let mut regions = Vec::new();
        if self.has_project(cx) {
            regions.push(both(&self.rail_focus));
            if self.shell.left.open {
                regions.push(both(&self.dock_focus));
            }
            for (pane, p) in self.panes.workspace.panes().iter().enumerate() {
                match (p.active_tab(), self.panes.shown(pane)) {
                    (Some(tab), Some(page)) => {
                        if let Some(focus) = self.panes.tab_focus(tab.id) {
                            regions.push((self.panes.strip_focus[pane].clone(), focus.clone()));
                        }
                        regions.push(both(page.read(cx).focus_handle()));
                    }
                    _ => regions.push(both(&self.panes.empty_focus)),
                }
            }
        } else if self.has_page(cx) {
            regions.push(both(self.prose.read(cx).focus_handle()));
        }
        regions.extend(self.toast_stop(cx).map(|focus| both(&focus)));
        regions
    }

    /// Moves the keyboard focus to the next region, or with `back` to the
    /// one before, round the end.
    fn cycle_focus(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        let regions = self.regions(cx);
        if regions.is_empty() {
            return;
        }
        let count = regions.len();
        let current = regions
            .iter()
            .position(|(area, _)| area.contains_focused(window, cx));
        let next = match (current, back) {
            (Some(at), false) => (at + 1) % count,
            (Some(at), true) => (at + count - 1) % count,
            (None, false) => 0,
            (None, true) => count - 1,
        };
        if self.toast_stop(cx).as_ref() == Some(&regions[next].1) && current.is_some() {
            // The focus goes back here when the toast is done with it.
            self.overlays.toast_return = current.map(|at| regions[at].1.clone());
        }
        let pane = self.panes.workspace.panes().len();
        window.focus(&regions[next].1, cx);
        // The pane the focus went into is the active pane.
        if let Some(pane) = (0..pane).find(|&p| self.pane_has_focus(p, window, cx))
            && pane != self.panes.workspace.active_pane()
        {
            self.panes.workspace.focus_pane(pane);
            self.sync_pages(window, cx);
        }
        cx.notify();
    }
}

impl Render for MainWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(feature = "driver")]
        {
            self.frames += 1;
        }
        let has_page = self.has_page(cx);
        let has_project = self.has_project(cx);
        let viewport = window.viewport_size();
        self.lay_out(f32::from(viewport.width), f32::from(viewport.height), cx);
        let token = if has_page {
            Token::BgCanvas
        } else {
            Token::BgApp
        };
        let background = cx.global::<ActiveTheme>().0.color(token).rgba();
        let mut root = div()
            .key_context(WINDOW_CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, action: &SetTheme, _, cx| {
                this.close_menu(cx);
                cx.set_global(ActiveTheme(Theme::new(action.0)));
                cx.notify();
            }))
            .on_action(cx.listener(|this, action: &SetParagraphStyle, _, cx| {
                this.prose.update(cx, |prose, cx| {
                    prose.set_style(action.0);
                    cx.notify();
                });
            }))
            .on_action(cx.listener(|this, _: &SaveAll, _, cx| {
                this.save_changes(cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleLeftDock, window, cx| {
                this.toggle_left_dock(window, cx);
            }))
            .on_action(cx.listener(|this, _: &FocusNextRegion, window, cx| {
                this.cycle_focus(false, window, cx);
            }))
            .on_action(cx.listener(|this, _: &FocusPreviousRegion, window, cx| {
                this.cycle_focus(true, window, cx);
            }))
            .on_action(cx.listener(|this, _: &CloseTab, window, cx| {
                this.close_active_tab(window, cx);
            }))
            .on_action(cx.listener(|this, _: &NextRecentTab, window, cx| {
                this.walk_tabs(false, window, cx);
            }))
            .on_action(cx.listener(|this, _: &PreviousRecentTab, window, cx| {
                this.walk_tabs(true, window, cx);
            }))
            .on_action(cx.listener(|this, _: &NextTab, window, cx| {
                this.step_tabs(true, window, cx);
            }))
            .on_action(cx.listener(|this, _: &PreviousTab, window, cx| {
                this.step_tabs(false, window, cx);
            }))
            .on_action(cx.listener(|this, _: &FocusFirstPane, window, cx| {
                this.focus_pane_number(0, window, cx);
            }))
            .on_action(cx.listener(|this, _: &FocusSecondPane, window, cx| {
                this.focus_pane_number(1, window, cx);
            }))
            .on_action(cx.listener(|this, _: &SplitPane, window, cx| {
                this.split_pane(window, cx);
            }))
            // A walk through the last-used tabs ends when Ctrl is let go,
            // or with any other key.
            .on_modifiers_changed(cx.listener(
                |this, event: &gpui_kit::ModifiersChangedEvent, _, cx| {
                    if !event.modifiers.control {
                        this.end_tab_walk(cx);
                    }
                },
            ))
            .capture_key_down(cx.listener(|this, event: &gpui_kit::KeyDownEvent, _, cx| {
                if event.keystroke.key != "tab" {
                    this.end_tab_walk(cx);
                }
            }))
            .on_drag_move(cx.listener(Self::drag_edge))
            .on_mouse_up(
                gpui_kit::MouseButton::Left,
                cx.listener(|this, _, _, _| this.edge_grab = None),
            )
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .font_family(UI_FONT)
            .bg(background)
            .child(self.title_bar.clone());
        if has_project {
            let layout = self.layout.clone();
            let mut panes = Vec::new();
            for (index, rect) in layout.panes.iter().enumerate() {
                panes.push(self.pane(index, *rect, window, cx));
            }
            if let Some(second) = layout.panes.get(1) {
                let stacked = layout.split == estel_workspace::shell::Split::Stacked;
                panes.push(self.pane_line(*second, stacked, cx));
            }
            let content = div()
                .id("window-content")
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .children(panes);
            root = root
                .child(self.rail(layout.rail, window, cx))
                .child(content);
            if let Some(dock) = layout.left_dock {
                root = root
                    .child(self.left_dock(dock, window, cx))
                    .child(self.dock_edge(dock, cx));
            }
            root = root.child(self.tooltips.clone());
        } else {
            root = root.child(div().id("window-content").flex_1().min_h_0().w_full());
        }
        root = self.with_overlays(root, cx);
        root = root.children(frame_counter(self, cx));
        kit::chrome::with_resize_bands(root, window)
    }
}

/// A node only the driver reads: how many frames the window has drawn and
/// how often the caret has blinked, as "frames N; blinks M".
#[cfg(feature = "driver")]
fn frame_counter(main: &MainWindow, cx: &App) -> Option<gpui_kit::AnyElement> {
    use gpui_kit::{StatefulInteractiveElement, TestSupportExt};
    let blinks: u64 = main
        .panes
        .views()
        .map(|(_, page)| page.read(cx).blink_flips())
        .sum();
    Some(
        div()
            .id("frame-counter")
            .role(gpui_kit::Role::Label)
            .aria_label("frames")
            .aria_value(format!("frames {}; blinks {blinks}", main.frames))
            .absolute()
            .size_0()
            .test_support()
            .into_any_element(),
    )
}

#[cfg(not(feature = "driver"))]
fn frame_counter(_: &MainWindow, _: &App) -> Option<gpui_kit::AnyElement> {
    None
}

/// Opens the main window in `theme` and the Web-Serial Block paragraph style,
/// holding `session`.
pub fn open_main_window(
    cx: &mut App,
    theme: ThemeName,
    session: WorkspaceSession,
) -> Task<gpui_kit::Result<(AnyWindowHandle, Entity<MainWindow>)>> {
    open_main_window_styled(cx, theme, ParagraphStyle::default(), session)
}

/// Opens the main window in `theme` and `style`, holding `session`.
pub fn open_main_window_styled(
    cx: &mut App,
    theme: ThemeName,
    style: ParagraphStyle,
    session: WorkspaceSession,
) -> Task<gpui_kit::Result<(AnyWindowHandle, Entity<MainWindow>)>> {
    open_window_of(cx, theme, style, session, None, None)
}

/// Opens the main window holding `session`, at the size and place kept in
/// `config` and keeping them there when it closes.
pub fn open_main_window_keeping_place(
    cx: &mut App,
    theme: ThemeName,
    session: WorkspaceSession,
    config: ConfigFile,
) -> Task<gpui_kit::Result<(AnyWindowHandle, Entity<MainWindow>)>> {
    open_window_of(
        cx,
        theme,
        ParagraphStyle::default(),
        session,
        None,
        Some(config),
    )
}

/// Opens the main window with nothing in it but `notice`.
pub fn open_notice_window(
    cx: &mut App,
    theme: ThemeName,
    notice: Notice,
) -> Task<gpui_kit::Result<(AnyWindowHandle, Entity<MainWindow>)>> {
    open_window_of(
        cx,
        theme,
        ParagraphStyle::default(),
        WorkspaceSession::empty(),
        Some(notice),
        None,
    )
}

/// The visible area of each present display, and of the primary one.
fn display_areas(cx: &App) -> (Vec<Rect>, Option<Rect>) {
    let rect = |bounds: Bounds<gpui_kit::Pixels>| Rect {
        x: f32::from(bounds.origin.x),
        y: f32::from(bounds.origin.y),
        width: f32::from(bounds.size.width),
        height: f32::from(bounds.size.height),
    };
    let all = cx
        .displays()
        .iter()
        .map(|display| rect(display.visible_bounds()))
        .collect();
    let primary = cx
        .primary_display()
        .map(|display| rect(display.visible_bounds()));
    (all, primary)
}

/// Where the window opens, from what `config` kept, on the displays there
/// are now.
fn opening_bounds(config: &ConfigFile, cx: &App) -> Option<WindowBounds> {
    let (displays, primary) = display_areas(cx);
    let primary = primary.or_else(|| displays.first().copied())?;
    let saved = config.window();
    let rect = config::place_on(saved, &displays, primary);
    let bounds = Bounds::new(
        point(px(rect.x), px(rect.y)),
        size(px(rect.width), px(rect.height)),
    );
    Some(
        if saved.is_some_and(|place| place.maximized && place.is_real()) {
            WindowBounds::Maximized(bounds)
        } else {
            WindowBounds::Windowed(bounds)
        },
    )
}

fn open_window_of(
    cx: &mut App,
    theme: ThemeName,
    style: ParagraphStyle,
    session: WorkspaceSession,
    notice: Option<Notice>,
    config: Option<ConfigFile>,
) -> Task<gpui_kit::Result<(AnyWindowHandle, Entity<MainWindow>)>> {
    cx.set_global(ActiveTheme(Theme::new(theme)));
    let bounds = config
        .as_ref()
        .and_then(|config| opening_bounds(config, cx));
    gpui_kit::open_window(
        kit::chrome::window_options(WINDOW_TITLE, bounds),
        cx,
        move |window, cx| {
            let view = cx.new(|cx| {
                let parts = page_parts(session, style, window, cx);
                let main = cx.entity().downgrade();
                // The bar's own close button, where the window draws its own
                // frame: the same steps as a close the system asks for.
                let close: title_bar::CloseWindow = Rc::new(move |window, cx| {
                    let closes = main
                        .update(cx, |main: &mut MainWindow, cx| main.may_close(cx))
                        .unwrap_or(true);
                    if closes {
                        window.remove_window();
                    }
                });
                let shell = parts.shell;
                let mut main = MainWindow {
                    session: parts.session,
                    prose: parts.prose,
                    panes: parts.panes,
                    focus: cx.focus_handle(),
                    close_refused: false,
                    notice: None,
                    autosave: parts.autosave,
                    title_bar: cx.new(|_| TitleBar::new(parts.title, close)),
                    shell,
                    layout: solve_shell_layout(0.0, 0.0, &shell),
                    rail_focus: cx.focus_handle(),
                    dock_focus: cx.focus_handle(),
                    tooltips: kit::tooltip::layer(cx),
                    edge_grab: None,
                    edge_dragged: false,
                    edge_click: None,
                    config,
                    place: None,
                    #[cfg(feature = "driver")]
                    frames: 0,
                    style,
                    overlays: overlays::Overlays::new(window, cx),
                    _page_watch: Vec::new(),
                    _on_quit: cx.on_app_quit(|this: &mut MainWindow, cx| {
                        this.quit(cx);
                        std::future::ready(())
                    }),
                    _bounds: cx.observe_window_bounds(window, |this, window, cx| {
                        this.track_place(window);
                        // A menu belongs to the window as it was.
                        this.close_menu(cx);
                    }),
                };
                main.track_place(window);
                main.watch_page(window, cx);
                match notice {
                    Some(notice) => main.show_dialog(notice, window, cx),
                    None => main.focus_page(window, cx),
                }
                main
            });
            let closing = view.clone();
            window.on_window_should_close(cx, move |_, cx| {
                closing.update(cx, |main: &mut MainWindow, cx| main.may_close(cx))
            });
            view
        },
    )
}

/// What a window needs to show a session: the session and its page, the
/// autosave of a project, the shell the project kept and its title.
pub(crate) struct PageParts {
    session: Entity<WorkspaceSession>,
    prose: Entity<ProseView>,
    panes: panes::Panes,
    autosave: Option<Entity<Autosave>>,
    shell: ShellState,
    title: Option<gpui_kit::SharedString>,
}

/// Makes the page of `session` in `style`, where it was when the project
/// closed.
pub(crate) fn page_parts(
    session: WorkspaceSession,
    style: ParagraphStyle,
    window: &mut Window,
    cx: &mut App,
) -> PageParts {
    let (workspace, pages) = session.restored_tabs();
    let shell = session.restored_shell();
    let has_project = session.folder().is_some();
    let title = session.title().map(|title| title.to_owned().into());
    let session = cx.new(|_| session);
    let panes = panes::Panes::new(workspace, &pages, &session, style, window, cx);
    let prose = match panes.shown(panes.workspace.active_pane()) {
        Some(page) => page.clone(),
        None => {
            let page = cx.new(|cx| ProseView::new(cx, session.clone(), style));
            page.update(cx, |page, cx| page.attach(window, cx));
            page
        }
    };
    let autosave = has_project.then(|| {
        let pages = panes.pages.clone();
        cx.new(|cx| {
            Autosave::new(
                session.clone(),
                move |cx| {
                    pages
                        .borrow()
                        .iter()
                        .filter_map(|page| page.upgrade())
                        .any(|page| page.read(cx).composing())
                },
                cx,
            )
        })
    });
    PageParts {
        session,
        prose,
        panes,
        autosave,
        shell,
        title,
    }
}

/// Makes the bundled fonts available to every window.
pub fn install_fonts(cx: &App) {
    let fonts = estel_assets::FONTS
        .iter()
        .map(|font| Cow::Borrowed(font.bytes))
        .collect();
    cx.text_system()
        .add_fonts(fonts)
        .expect("the bundled fonts are valid TrueType files");
}

/// Keys for the theme, paragraph style and save actions. Only a build for the verification
/// driver has them; the program people use binds nothing.
#[cfg(feature = "driver")]
fn bind_driver_chords(cx: &mut App) {
    use gpui_kit::KeyBinding;
    cx.bind_keys([
        KeyBinding::new("ctrl-shift-f1", SetTheme(ThemeName::SlateDark), None),
        KeyBinding::new("ctrl-shift-f2", SetTheme(ThemeName::WarmLight), None),
        KeyBinding::new("ctrl-shift-f3", SetTheme(ThemeName::SepiaDark), None),
        KeyBinding::new("ctrl-shift-f4", SaveAll, None),
        KeyBinding::new(
            "ctrl-shift-f5",
            SetParagraphStyle(ParagraphStyle::WebSerialBlock),
            None,
        ),
        KeyBinding::new(
            "ctrl-shift-f6",
            SetParagraphStyle(ParagraphStyle::BookIndent),
            None,
        ),
    ]);
}

/// Everything the program sets up before its first window: the toolkit, the
/// bundled fonts and, in a build for the verification driver only, the keys.
pub fn prepare_app(cx: &mut App) {
    gpui_kit::init(cx);
    install_fonts(cx);
    bind_caret_keys(cx);
    bind_edit_keys(cx);
    kit::menu::bind_keys(cx);
    kit::toast::bind_keys(cx);
    tab_strip::bind_keys(cx, WINDOW_CONTEXT);
    #[cfg(feature = "driver")]
    bind_driver_chords(cx);
}

/// The folder the program keeps its settings in, given the value of
/// `ESTEL_CONFIG_DIR`. A build for the verification driver uses only that
/// folder, and none at all when it is not set, so a test run never reads or
/// writes the real settings. The program people use ignores the variable.
fn config_folder(variable: Option<std::ffi::OsString>) -> Option<PathBuf> {
    #[cfg(feature = "driver")]
    {
        variable.filter(|v| !v.is_empty()).map(PathBuf::from)
    }
    #[cfg(not(feature = "driver"))]
    {
        let _ = variable;
        config::system_folder()
    }
}

/// Opens the project in `folder`, or says why it does not open. Nothing in
/// a folder that does not open is changed.
pub(crate) fn open_project_folder(folder: &std::path::Path) -> Result<WorkspaceSession, Notice> {
    match WorkspaceSession::open_project(folder) {
        Ok((session, skipped)) => {
            for file in skipped {
                eprintln!("estel: {}", file.reason);
            }
            Ok(session)
        }
        Err(error) => {
            eprintln!("estel: {error}");
            Err(Notice::of(&error))
        }
    }
}

/// What the window opens: the project named on the command line, or a
/// fresh copy of the sample scenes as a small project in the system's
/// temporary folder. A folder that does not open is named in a notice and
/// left as it is.
fn open_project(options: &Options) -> Result<WorkspaceSession, Notice> {
    let opened = match &options.folder {
        Some(folder) => WorkspaceSession::open_project(folder),
        None => WorkspaceSession::open_sample().map(|(session, folder, skipped)| {
            eprintln!("estel: the sample story is in {}", folder.display());
            (session, skipped)
        }),
    };
    match opened {
        Ok((session, skipped)) => {
            for file in skipped {
                eprintln!("estel: {}", file.reason);
            }
            Ok(session)
        }
        Err(error) => {
            eprintln!("estel: {error}");
            Err(Notice::of(&error))
        }
    }
}

/// Starts the program and returns when the last window has closed.
pub fn run() {
    let options = Options::parse(std::env::args().skip(1));
    for problem in &options.problems {
        eprintln!("estel: {problem}");
    }
    let opened = open_project(&options);
    gpui_kit::application()
        .with_assets(assets::EstelAssets)
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx| {
            prepare_app(cx);
            match SystemClipboard::new() {
                Ok(clipboard) => cx.set_global(ClipboardGlobal(Rc::new(clipboard))),
                Err(error) => eprintln!("estel: {error}"),
            }
            let config = config_folder(std::env::var_os("ESTEL_CONFIG_DIR"))
                .map(|folder| ConfigFile::read(folder.join(config::FILE_NAME)));
            match opened {
                Ok(session) => open_window_of(
                    cx,
                    options.theme,
                    options.paragraph_style,
                    session,
                    None,
                    config,
                ),
                Err(notice) => open_window_of(
                    cx,
                    options.theme,
                    ParagraphStyle::default(),
                    WorkspaceSession::empty(),
                    Some(notice),
                    config,
                ),
            }
            .detach_and_log_err(cx);
        });
}

#[cfg(test)]
mod tests {
    use super::config_folder;

    #[cfg(feature = "driver")]
    #[test]
    fn a_driver_build_keeps_settings_only_where_the_variable_says() {
        assert_eq!(config_folder(None), None);
        assert_eq!(config_folder(Some("".into())), None);
        assert_eq!(
            config_folder(Some("elsewhere".into())),
            Some(std::path::PathBuf::from("elsewhere"))
        );
    }

    #[cfg(not(feature = "driver"))]
    #[test]
    fn the_program_people_use_keeps_settings_in_the_system_folder_whatever_the_variable() {
        let system = estel_io::config::system_folder();
        assert_eq!(config_folder(None), system);
        assert_eq!(config_folder(Some("elsewhere".into())), system);
    }
}
