//! What the window says when a folder could not be opened: two plain lines,
//! no buttons. Nothing in the folder was changed.

use std::path::Path;

use estel_io::project::OpenError;
use gpui_kit::{FontWeight, InteractiveElement, IntoElement, ParentElement, Styled, div, px};

use crate::theme::{Theme, Token};

/// The sizes of the two lines and the space between them, in pixels.
const TITLE_SIZE: f32 = 15.0;
const BODY_SIZE: f32 = 13.0;
const GAP: f32 = 8.0;

/// A heading and one sentence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub title: String,
    pub body: String,
}

impl Notice {
    /// The words for a folder that did not open.
    pub fn of(error: &OpenError) -> Self {
        let (title, body) = match error {
            OpenError::NotFound { path } => ("Folder not found".to_owned(), path.display().to_string()),
            OpenError::NotProject { path } => (
                "This folder isn’t an Estel project".to_owned(),
                format!(
                    "“{}” has no story in it. Start a new project, or choose another folder.",
                    folder_name(path)
                ),
            ),
            OpenError::AlreadyOpen { path } => (
                "This project is already open".to_owned(),
                format!("“{}” is open in another Estel window.", folder_name(path)),
            ),
            OpenError::Damaged { .. } => (
                "This story can’t be opened".to_owned(),
                "Its reading order can’t be read. The file .story/manifest.yaml was left untouched."
                    .to_owned(),
            ),
            OpenError::Unwritable { .. } => (
                "This story can’t be opened".to_owned(),
                "Its folder can’t be written to. Nothing was changed.".to_owned(),
            ),
        };
        Self { title, body }
    }

    /// The two lines, in the middle of the window.
    pub fn render(&self, theme: &Theme) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(GAP))
            .child(
                div()
                    .id("notice-title")
                    .text_size(px(TITLE_SIZE))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.color(Token::TextPrimary).rgba())
                    .child(self.title.clone()),
            )
            .child(
                div()
                    .id("notice-body")
                    .text_size(px(BODY_SIZE))
                    .text_color(theme.color(Token::TextSecondary).rgba())
                    .child(self.body.clone()),
            )
    }
}

/// The last part of a folder's path, as the writer named it.
fn folder_name(path: &Path) -> String {
    let named = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned());
    named
        .or_else(|| {
            let full = std::fs::canonicalize(path).ok()?;
            Some(full.file_name()?.to_string_lossy().into_owned())
        })
        .unwrap_or_else(|| path.display().to_string())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    #[test]
    fn each_kind_of_failure_has_its_words() {
        let path = PathBuf::from("stories").join("Iron Road");
        let notice = Notice::of(&OpenError::NotProject { path: path.clone() });
        assert_eq!(notice.title, "This folder isn’t an Estel project");
        assert_eq!(
            notice.body,
            "“Iron Road” has no story in it. Start a new project, or choose another folder."
        );
        let notice = Notice::of(&OpenError::AlreadyOpen { path: path.clone() });
        assert_eq!(notice.title, "This project is already open");
        assert_eq!(notice.body, "“Iron Road” is open in another Estel window.");
        let notice = Notice::of(&OpenError::NotFound { path: path.clone() });
        assert_eq!(notice.title, "Folder not found");
        assert_eq!(notice.body, path.display().to_string());
        let notice = Notice::of(&OpenError::Damaged {
            file: path.join(".story/manifest.yaml"),
            reason: "x".into(),
        });
        assert_eq!(notice.title, "This story can’t be opened");
        assert!(notice.body.starts_with("Its reading order can’t be read."));
        assert!(notice.body.contains(".story/manifest.yaml"));
        let notice = Notice::of(&OpenError::Unwritable {
            path,
            source: std::io::Error::other("x"),
        });
        assert_eq!(
            notice.body,
            "Its folder can’t be written to. Nothing was changed."
        );
    }
}
