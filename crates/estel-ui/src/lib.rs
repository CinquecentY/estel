//! The Estel program: its window and the views inside it.

use std::borrow::Cow;

use gpui_kit::{
    AnyWindowHandle, App, AppContext, Context, Entity, IntoElement, QuitMode, Render, Task,
    TaskExt, TitlebarOptions, Window, WindowOptions, div,
};

/// The title the system shows for the main window.
pub const WINDOW_TITLE: &str = "Estel";

/// The main window's content. It is empty for now.
pub struct MainWindow;

impl Render for MainWindow {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

/// Opens the main window.
pub fn open_main_window(
    cx: &mut App,
) -> Task<gpui_kit::Result<(AnyWindowHandle, Entity<MainWindow>)>> {
    gpui_kit::open_window(
        WindowOptions {
            titlebar: Some(TitlebarOptions {
                title: Some(WINDOW_TITLE.into()),
                ..Default::default()
            }),
            ..Default::default()
        },
        cx,
        |_, cx| cx.new(|_| MainWindow),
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

/// Starts the program and returns when the last window has closed.
pub fn run() {
    gpui_kit::application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(|cx| {
            gpui_kit::init(cx);
            install_fonts(cx);
            open_main_window(cx).detach_and_log_err(cx);
        });
}
