//! Every piece of wording the program itself shows or speaks, gathered in
//! one place so that a test can read it all: the notices, the window's name
//! and the spoken labels and tooltips of its controls. What the writer types,
//! the names of their folders and stories, file contents and lines written
//! to standard error are not the program's wording and are not here.
//!
//! A string the program shows and that is not listed here is not checked.

use std::path::PathBuf;

use estel_io::project::OpenError;

use crate::notice::Notice;

/// The program's own wording, as it is shown. Folder names in notices are
/// filled with a plain sample name.
pub fn all() -> Vec<String> {
    let folder = PathBuf::from("Sample");
    let errors = [
        OpenError::NotFound {
            path: folder.clone(),
        },
        OpenError::NotProject {
            path: folder.clone(),
        },
        OpenError::AlreadyOpen {
            path: folder.clone(),
        },
        OpenError::Unwritable {
            path: folder.clone(),
            source: std::io::Error::other("sample"),
        },
        OpenError::Damaged {
            file: folder.join(".story/manifest.yaml"),
            reason: "sample".into(),
        },
    ];
    let mut texts = Vec::new();
    for error in &errors {
        let notice = Notice::of(error);
        texts.push(notice.title);
        texts.push(notice.body);
    }
    texts.extend(
        [
            crate::WINDOW_TITLE,
            crate::title_bar::MINIMISE,
            crate::title_bar::MAXIMISE,
            crate::title_bar::RESTORE,
            crate::title_bar::CLOSE,
        ]
        .map(str::to_owned),
    );
    texts
}

#[cfg(test)]
mod tests {
    use super::all;

    #[test]
    fn the_programs_own_wording_uses_typographic_quotes_and_apostrophes() {
        let texts = all();
        assert!(texts.len() > 10, "{texts:?}");
        for text in texts {
            assert!(
                !text.contains(['\'', '"']),
                "straight quote or apostrophe in shown text: {text}"
            );
        }
    }
}
