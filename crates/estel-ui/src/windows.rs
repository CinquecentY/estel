//! Every main window of the program, and the one way a change made in one
//! window reaches the others.

use std::path::PathBuf;

use estel_workspace::WorkspaceSession;
use gpui_kit::{AnyWindowHandle, App, Context, Entity, Task, Window};

use crate::config_file::ConfigFile;
use crate::prose::typography::ParagraphStyle;
use crate::settings_state::Switches;
use crate::theme::ThemeName;
use crate::{MainWindow, Notice, opening, project_switch, window_settings};

/// Runs `body` on every main window: the one way a change made in one
/// window reaches the others.
pub(crate) fn every_window(
    cx: &mut App,
    body: impl Fn(&mut MainWindow, &mut Window, &mut Context<MainWindow>),
) {
    for (handle, main) in main_windows(cx) {
        // A window being dealt with now is left out: it has the change.
        let _ = handle.update(cx, |_, window, cx| {
            main.update(cx, |main, cx| body(main, window, cx))
        });
    }
}

/// Every main window open now, in the order the system keeps them.
pub fn main_windows(cx: &App) -> Vec<(AnyWindowHandle, Entity<MainWindow>)> {
    let root = |handle: AnyWindowHandle| handle.downcast::<gpui_kit::base::Root>();
    cx.windows()
        .into_iter()
        .filter_map(|handle| {
            let view = root(handle)?.read(cx).ok()?.view().clone();
            Some((handle, view.downcast::<MainWindow>().ok()?))
        })
        .collect()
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
    let switches = Switches {
        theme: Some(theme),
        paragraph_style: Some(style),
    };
    open_window_of(cx, switches, session, None, None, None)
}

/// Opens the main window holding `session`, at the size and place kept in
/// `config` and keeping them there when it closes.
pub fn open_main_window_keeping_place(
    cx: &mut App,
    theme: ThemeName,
    session: WorkspaceSession,
    config: ConfigFile,
) -> Task<gpui_kit::Result<(AnyWindowHandle, Entity<MainWindow>)>> {
    let switches = Switches {
        theme: Some(theme),
        paragraph_style: None,
    };
    open_window_of(cx, switches, session, None, Some(config), None)
}

/// Opens the main window with nothing in it but `notice`.
pub fn open_notice_window(
    cx: &mut App,
    theme: ThemeName,
    notice: Notice,
) -> Task<gpui_kit::Result<(AnyWindowHandle, Entity<MainWindow>)>> {
    let switches = Switches {
        theme: Some(theme),
        paragraph_style: None,
    };
    open_window_of(
        cx,
        switches,
        WorkspaceSession::empty(),
        Some(notice),
        None,
        None,
    )
}

/// Opens the main window holding `session`, with the Global Defaults of
/// `config` and no switch of the command line.
pub fn open_main_window_with_settings(
    cx: &mut App,
    session: WorkspaceSession,
    config: ConfigFile,
) -> Task<gpui_kit::Result<(AnyWindowHandle, Entity<MainWindow>)>> {
    open_window_of(cx, Switches::default(), session, None, Some(config), None)
}

pub(crate) fn open_window_of(
    cx: &mut App,
    switches: Switches,
    session: WorkspaceSession,
    notice: Option<Notice>,
    config: Option<ConfigFile>,
    documents: Option<PathBuf>,
) -> Task<gpui_kit::Result<(AnyWindowHandle, Entity<MainWindow>)>> {
    let global = config.as_ref().and_then(ConfigFile::settings);
    let settings = window_settings::WindowSettings::new(global, switches);
    let place = config.as_ref().and_then(|c| opening::opening_bounds(c, cx));
    let opener = project_switch::Opener {
        settings,
        config,
        documents,
        place,
    };
    crate::open_window_from(cx, opener, session, notice)
}
