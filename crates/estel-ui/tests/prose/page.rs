//! A window with a page in it, set up the way the program sets it up but over
//! the real text system, so what it lays out has real widths.

use estel_ui::prose::typography::ParagraphStyle;
use estel_ui::theme::ThemeName;
use estel_ui::{MainWindow, open_main_window_styled, prepare_app};
use estel_workspace::WorkspaceSession;
use gpui_kit::platform::current_platform;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{
    AnyWindowHandle, AppContext, Entity, Pixels, Size, TestAppContext, TestDispatcher,
    VisualTestContext, size,
};

pub struct Page {
    pub cx: TestAppContext,
    pub handle: AnyWindowHandle,
    pub view: Entity<MainWindow>,
    /// Kept so the scenes stay on disk while the window is open.
    pub folder: tempfile::TempDir,
}

/// The files of a folder, written to a new throwaway folder.
pub fn folder_of(files: &[(String, String)]) -> tempfile::TempDir {
    let folder = tempfile::tempdir().expect("a temporary folder");
    for (name, text) in files {
        std::fs::write(folder.path().join(name), text).expect("a file");
    }
    folder
}

impl Page {
    pub fn open(files: &[(String, String)], theme: ThemeName, style: ParagraphStyle) -> Self {
        let folder = folder_of(files);
        let (session, skipped) = WorkspaceSession::open_folder(folder.path()).expect("a folder");
        assert!(skipped.is_empty(), "every file of the fixture is a scene");
        Self::with_session(folder, session, theme, style)
    }

    pub fn with_session(
        folder: tempfile::TempDir,
        session: WorkspaceSession,
        theme: ThemeName,
        style: ParagraphStyle,
    ) -> Self {
        let cx = TestAppContext::build_with_text_system(
            TestDispatcher::new(0),
            Some("prose"),
            current_platform(false).text_system(),
        );
        cx.update(prepare_app);
        let task = cx.update(|cx| open_main_window_styled(cx, theme, style, session));
        let (handle, view) = cx
            .foreground_executor()
            .block_test(task)
            .expect("the main window opens");
        let mut page = Self {
            cx,
            handle,
            view,
            folder,
        };
        page.frame();
        page
    }

    /// Draws one frame.
    pub fn frame(&mut self) {
        self.cx
            .update_window(self.handle, |_, window, cx| window.render_frame(cx))
            .expect("the window is open");
    }

    /// Runs `body` on the window after a frame has been drawn, then draws
    /// another so the result is on screen.
    pub fn with_window<R>(
        &mut self,
        body: impl FnOnce(&mut gpui_kit::Window, &mut gpui_kit::App) -> R,
    ) -> R {
        self.cx
            .update_window(self.handle, |_, window, cx| {
                window.render_frame(cx);
                let result = body(window, cx);
                window.render_frame(cx);
                result
            })
            .expect("the window is open")
    }

    pub fn resize(&mut self, width: f32, height: f32) {
        let new: Size<Pixels> = size(Pixels::from(width), Pixels::from(height));
        VisualTestContext::from_window(self.handle, &self.cx).simulate_resize(new);
        self.frame();
    }

    /// The text of the rows of the last frame, one row to a line.
    pub fn rows_text(&self) -> String {
        self.view
            .read_with(&self.cx, |window, cx| window.prose().read(cx).rows_text())
    }

    /// The top and left of every row of the last frame, with its text.
    pub fn rows(&self) -> Vec<(f32, f32, f32, String)> {
        self.view.read_with(&self.cx, |window, cx| {
            let prose = window.prose().read(cx);
            let text = prose.rows_text();
            prose
                .rows()
                .iter()
                .zip(text.split('\n'))
                .map(|(row, text)| (row.x, row.y, row.height, text.to_owned()))
                .collect()
        })
    }
}
