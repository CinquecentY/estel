//! The Estel program: its window and the views inside it.

// GPUI's macros name the library `gpui`; this program reaches it as `gpui_kit`.
extern crate gpui_kit as gpui;

mod actions;
mod assets;
mod notice;
mod options;
pub mod prose;
pub mod theme;

use std::borrow::Cow;
use std::rc::Rc;

use estel_io::clipboard::{Clipboard, SystemClipboard};
use estel_workspace::{Autosave, WorkspaceSession};
use gpui_kit::{
    AnyWindowHandle, App, AppContext, Context, Entity, FocusHandle, Global, InteractiveElement,
    IntoElement, KeyBinding, ParentElement, QuitMode, Render, Styled, Task, TaskExt,
    TitlebarOptions, Window, WindowOptions, div,
};
use prose::nav::Step;
use prose::typography::ParagraphStyle;
use prose::view::ProseView;

pub use actions::{
    CollapseMarker, CopySelection, CutSelection, DeleteBackward, DeleteForward, DeleteWordBackward,
    DeleteWordForward, IndentItem, InsertNewline, InsertSoftBreak, MoveCaret, OutdentItem, Paste,
    PasteAsPlainText, Redo, SaveAll, SelectAll, SetParagraphStyle, SetTheme, StartChord,
    ToggleBold, ToggleItalic, ToggleMarkerNotes, ToggleStrike, Undo,
};
pub use notice::Notice;
pub use options::Options;
use theme::{ActiveTheme, Theme, ThemeName, Token};

/// The title the system shows for the main window.
pub const WINDOW_TITLE: &str = "Estel";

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
    prose: Entity<ProseView>,
    focus: FocusHandle,
    /// A close was refused because changes could not be written. The next
    /// request closes the window anyway.
    close_refused: bool,
    /// Why the folder named on the command line did not open, shown in
    /// place of a page.
    notice: Option<Notice>,
    /// Saves changed scenes after a pause, for a window with a project.
    autosave: Option<Entity<Autosave>>,
    /// Closes the project cleanly when the program quits without closing
    /// the window first.
    _on_quit: gpui_kit::Subscription,
}

impl MainWindow {
    /// Ends what an input method is composing, then writes every scene that
    /// changed. Whatever could not be written is named on standard error and
    /// stays changed. True when everything is written.
    fn save_changes(&mut self, cx: &mut Context<Self>) -> bool {
        self.prose
            .update(cx, |prose, cx| prose.settle_composition(cx));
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
            self.session.update(cx, |session, _| session.release());
        } else {
            self.close_refused = true;
        }
        closes
    }

    /// Writes where the page is into the project's session file.
    fn write_page(&mut self, cx: &mut Context<Self>) {
        let page = self.prose.read(cx).page_state(cx);
        if let Err(error) = self.session.read(cx).write_page(page) {
            eprintln!("estel: {error}");
        }
    }

    /// The program quits: what can be saved is saved, the page is written
    /// and the lock let go of.
    fn quit(&mut self, cx: &mut Context<Self>) {
        if self.session.read(cx).is_released() {
            return;
        }
        self.save_changes(cx);
        self.write_page(cx);
        self.session.update(cx, |session, _| session.release());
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

    /// The page: what it drew last and how it is set.
    pub fn prose(&self) -> &Entity<ProseView> {
        &self.prose
    }

    fn has_page(&self, cx: &App) -> bool {
        !self.session.read(cx).store().ids().is_empty()
    }
}

impl Render for MainWindow {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let has_page = self.has_page(cx);
        let token = if has_page {
            Token::BgCanvas
        } else {
            Token::BgApp
        };
        let background = cx.global::<ActiveTheme>().0.color(token).rgba();
        let mut root = div()
            .key_context(WINDOW_CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|_, action: &SetTheme, _, cx| {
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
            .size_full()
            .font_family(UI_FONT)
            .bg(background);
        if has_page {
            root = root.child(self.prose.clone());
        } else if let Some(notice) = &self.notice {
            let theme = &cx.global::<ActiveTheme>().0;
            root = root.child(notice.render(theme));
        }
        root
    }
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
    open_window_of(cx, theme, style, session, None)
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
    )
}

fn open_window_of(
    cx: &mut App,
    theme: ThemeName,
    style: ParagraphStyle,
    session: WorkspaceSession,
    notice: Option<Notice>,
) -> Task<gpui_kit::Result<(AnyWindowHandle, Entity<MainWindow>)>> {
    cx.set_global(ActiveTheme(Theme::new(theme)));
    gpui_kit::open_window(
        WindowOptions {
            titlebar: Some(TitlebarOptions {
                title: Some(WINDOW_TITLE.into()),
                ..Default::default()
            }),
            ..Default::default()
        },
        cx,
        move |window, cx| {
            let restored = session.restored_page();
            let has_project = session.folder().is_some();
            let session = cx.new(|_| session);
            let prose = cx.new(|cx| ProseView::new(cx, session.clone(), style));
            prose.update(cx, |prose, cx| {
                prose.attach(window, cx);
                prose.restore_page(restored, cx);
            });
            let autosave = has_project.then(|| {
                let page = prose.clone();
                cx.new(|cx| Autosave::new(session.clone(), move |cx| page.read(cx).composing(), cx))
            });
            let view = cx.new(|cx| MainWindow {
                session,
                prose,
                focus: cx.focus_handle(),
                close_refused: false,
                notice,
                autosave,
                _on_quit: cx.on_app_quit(|this: &mut MainWindow, cx| {
                    this.quit(cx);
                    std::future::ready(())
                }),
            });
            let focus = {
                let window_view = view.read(cx);
                if window_view.has_page(cx) {
                    window_view.prose.read(cx).focus_handle().clone()
                } else {
                    window_view.focus.clone()
                }
            };
            window.focus(&focus, cx);
            let closing = view.clone();
            window.on_window_should_close(cx, move |_, cx| {
                closing.update(cx, |main, cx| main.may_close(cx))
            });
            view
        },
    )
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
    #[cfg(feature = "driver")]
    bind_driver_chords(cx);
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
            match opened {
                Ok(session) => {
                    open_main_window_styled(cx, options.theme, options.paragraph_style, session)
                }
                Err(notice) => open_notice_window(cx, options.theme, notice),
            }
            .detach_and_log_err(cx);
        });
}
