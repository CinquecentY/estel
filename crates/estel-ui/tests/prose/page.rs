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

/// How far below the top of the window the page starts: the title bar, the
/// tab strip, the breadcrumb and the formatting bar are above it. The page
/// tests size the window so that the page itself has the size they ask for,
/// and read what is painted from the page's own corner.
pub const PANE_TOP: f32 = estel_ui::title_bar::HEIGHT
    + estel_ui::panes::STRIP
    + estel_ui::page_bars::BREADCRUMB
    + estel_ui::page_bars::FORMAT_BAR;
/// What lies below the page and right of it: the status bar and the story
/// timeline.
pub const PANE_BELOW: f32 = estel_workspace::shell::STATUS_BAR;
pub const PANE_RIGHT: f32 = estel_ui::prose::timeline::TIMELINE;
/// How far right of the window's left edge the page starts: the rail is to
/// the left of it. The page tests close the left dock, so that a narrow page
/// does not narrow the dock too.
pub const PANE_LEFT: f32 = estel_workspace::shell::RAIL;

pub struct Page {
    pub cx: TestAppContext,
    pub handle: AnyWindowHandle,
    pub view: Entity<MainWindow>,
    /// Kept so the scenes stay on disk while the window is open.
    pub folder: tempfile::TempDir,
}

/// A project of one chapter holding `files`, in a new throwaway folder, last
/// closed with the left dock closed. The project lists them in name order
/// when it opens.
pub fn project_of(files: &[(String, String)]) -> tempfile::TempDir {
    let folder = tempfile::tempdir().expect("a temporary folder");
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(name, text)| (name.as_str(), text.as_str()))
        .collect();
    estel_io::project::write_plain_project(folder.path(), "Test", &files).expect("a project");
    std::fs::write(
        folder.path().join(".story").join("workspace.json"),
        r#"{ "left_dock": { "open": false, "width": 244 } }"#,
    )
    .expect("a session file");
    folder
}

/// The file of the scene `name` in a project made by [`project_of`].
pub fn scene_file(folder: &std::path::Path, name: &str) -> std::path::PathBuf {
    folder.join("manuscript").join("Chapter").join(name)
}

/// The text of a scene file without the frontmatter its first edited save
/// gives a file that had none (its id and its file name as title).
pub fn without_stamp(text: String) -> String {
    let Some(rest) = text.strip_prefix("---\nid: scn_") else {
        return text;
    };
    let Some((block, body)) = rest.split_once("\n---\n\n") else {
        return text;
    };
    let lines: Vec<&str> = block.lines().collect();
    if lines.len() == 2 && lines[1].starts_with("title: ") {
        body.to_owned()
    } else {
        text
    }
}

impl Page {
    /// The file of the scene `name`.
    pub fn scene_file(&self, name: &str) -> std::path::PathBuf {
        scene_file(self.folder.path(), name)
    }

    /// The saved text of the scene `name`, without the frontmatter a first
    /// edited save added.
    pub fn saved(&self, name: &str) -> std::io::Result<String> {
        std::fs::read_to_string(self.scene_file(name)).map(without_stamp)
    }

    pub fn open(files: &[(String, String)], theme: ThemeName, style: ParagraphStyle) -> Self {
        let folder = project_of(files);
        let (session, skipped) = WorkspaceSession::open_project(folder.path()).expect("a project");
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
        let opened = page
            .cx
            .update_window(page.handle, |_, window, _| window.viewport_size())
            .expect("the window is open");
        page.resize(f32::from(opened.width), f32::from(opened.height));
        page
    }

    /// Presses `Ctrl+S` and waits until the save has settled: written, and
    /// its answer taken in.
    pub fn save(&mut self) {
        self.with_window(|window, cx| window.press("ctrl-s", cx));
        self.settle_saves();
    }

    /// Waits until every write asked for is made and the window has taken
    /// the answers to its saves.
    pub fn settle_saves(&mut self) {
        self.view.read_with(&self.cx, |main, cx| {
            main.session().read(cx).wait_for_writes();
        });
        self.cx
            .executor()
            .advance_clock(estel_workspace::SAVE_LOOK_EVERY);
        self.cx.run_until_parked();
        self.frame();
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

    /// Makes the page `width` by `height`; the window is as much taller as
    /// the bars above and below it are high, and as much wider as the rail
    /// and the story timeline are.
    pub fn resize(&mut self, width: f32, height: f32) {
        let new: Size<Pixels> = size(
            Pixels::from(width + PANE_LEFT + PANE_RIGHT),
            Pixels::from(height + PANE_TOP + PANE_BELOW),
        );
        VisualTestContext::from_window(self.handle, &self.cx).simulate_resize(new);
        self.frame();
    }

    /// The text of the rows of the last frame, one row to a line.
    pub fn rows_text(&self) -> String {
        self.view
            .read_with(&self.cx, |window, cx| window.prose().read(cx).rows_text())
    }

    /// The openings of the last frame: the top and height of each one's box,
    /// with what a screen reader hears for it.
    pub fn openings(&self) -> Vec<(f32, f32, String)> {
        self.view.read_with(&self.cx, |window, cx| {
            window
                .prose()
                .read(cx)
                .opening_geometry()
                .iter()
                .map(|opening| (opening.y, opening.height, opening.heading.clone()))
                .collect()
        })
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
