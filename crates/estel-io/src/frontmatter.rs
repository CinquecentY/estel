//! The YAML block at the top of a scene file.
//!
//! It is read only from line 1: the opening `---` is the first line of the
//! file and the first later line that is `---` closes it. Every key Estel does
//! not know is kept with its value, so a file written by a later version of
//! Estel loses nothing here.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::text::trim_blanks_end;

/// A file starts with a fence but its YAML block cannot be used. Such a file is
/// never rewritten.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum FrontmatterError {
    #[error("the opening `---` on line 1 has no closing `---`")]
    Unclosed,
    #[error("the frontmatter is not a YAML mapping: {0}")]
    Yaml(String),
}

/// The two parts of a scene file's text.
#[derive(Debug, PartialEq, Eq)]
pub struct Split<'a> {
    /// The text between the fences, or `None` when the file has no frontmatter.
    pub yaml: Option<&'a str>,
    /// Everything after the closing fence, or the whole text without one.
    pub body: &'a str,
}

/// A fence is a line that is `---`, with spaces and tabs allowed after it.
/// Other space characters belong to the text, so they make it no fence.
pub fn is_fence(line: &str) -> bool {
    trim_blanks_end(line) == "---"
}

/// Splits `text` (already normalized) at the frontmatter boundary.
pub fn split(text: &str) -> Result<Split<'_>, FrontmatterError> {
    let mut lines = text.split_inclusive('\n');
    let Some(first) = lines.next().filter(|line| is_fence(line)) else {
        return Ok(Split {
            yaml: None,
            body: text,
        });
    };
    let start = first.len();
    let mut end = start;
    for line in lines {
        if is_fence(line) {
            return Ok(Split {
                yaml: Some(&text[start..end]),
                body: &text[end + line.len()..],
            });
        }
        end += line.len();
    }
    Err(FrontmatterError::Unclosed)
}

/// The keys of a scene file's frontmatter. Estel types two of them; every other
/// key, including the ones reserved for later versions, passes through.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SceneMeta {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

/// A scene's frontmatter, with the text it was read from.
///
/// The YAML library can reorder keys and drop comments, so the original text
/// is written back as long as the keys have not changed.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Frontmatter {
    pub meta: SceneMeta,
    original: Option<(String, SceneMeta)>,
}

impl Frontmatter {
    /// A new block that was not read from a file.
    pub fn new(meta: SceneMeta) -> Self {
        Self {
            meta,
            original: None,
        }
    }

    /// Reads the text between the fences.
    pub fn parse(yaml: &str) -> Result<Self, FrontmatterError> {
        let meta: SceneMeta = serde_saphyr::from_str(yaml)
            .map_err(|error| FrontmatterError::Yaml(error.to_string()))?;
        Ok(Self {
            original: Some((yaml.to_owned(), meta.clone())),
            meta,
        })
    }

    /// The text to put between the fences: empty for a block with no keys,
    /// otherwise lines that end with a newline.
    pub fn to_yaml(&self) -> Result<String, FrontmatterError> {
        let mut yaml = match &self.original {
            Some((text, meta)) if *meta == self.meta => text.clone(),
            _ if self.meta == SceneMeta::default() => String::new(),
            _ => serde_saphyr::to_string(&self.meta)
                .map_err(|error| FrontmatterError::Yaml(error.to_string()))?,
        };
        if !yaml.is_empty() && !yaml.ends_with('\n') {
            yaml.push('\n');
        }
        Ok(yaml)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{Frontmatter, FrontmatterError, SceneMeta, split};

    #[test]
    fn a_file_whose_first_line_is_not_a_fence_is_all_prose() {
        for text in [
            "Once upon a time.\n---\nid: x\n---\n",
            "\n---\nid: x\n---\nbody\n",
            "",
            "----\nid: x\n---\n",
        ] {
            let parts = split(text).unwrap();
            assert_eq!(parts.yaml, None, "{text:?}");
            assert_eq!(parts.body, text);
        }
    }

    #[test]
    fn only_spaces_and_tabs_may_follow_a_fence() {
        for text in ["---\u{a0}\nid: x\n---\n", "---\u{2003}\nid: x\n---\n"] {
            let parts = split(text).unwrap();
            assert_eq!(parts.yaml, None, "{text:?}");
            assert_eq!(parts.body, text);
        }
        let parts = split("---\nid: a\n---\u{a0}\nbody\n---\n");
        assert_eq!(parts.unwrap().yaml, Some("id: a\n---\u{a0}\nbody\n"));
    }

    #[test]
    fn the_first_later_fence_closes_the_block_and_a_second_one_is_body() {
        let parts = split("---\nid: a\n---\nText\n\n---\n\nMore\n").unwrap();
        assert_eq!(parts.yaml, Some("id: a\n"));
        assert_eq!(parts.body, "Text\n\n---\n\nMore\n");
    }

    #[test]
    fn blanks_after_a_fence_are_allowed() {
        let parts = split("---  \nid: a\n--- \t\nbody").unwrap();
        assert_eq!(parts.yaml, Some("id: a\n"));
        assert_eq!(parts.body, "body");
    }

    #[test]
    fn an_empty_block_is_a_block() {
        let parts = split("---\n---\ntext\n").unwrap();
        assert_eq!(parts.yaml, Some(""));
        assert_eq!(parts.body, "text\n");
    }

    #[test]
    fn a_closing_fence_without_a_final_newline_ends_the_file() {
        let parts = split("---\nid: a\n---").unwrap();
        assert_eq!(parts.yaml, Some("id: a\n"));
        assert_eq!(parts.body, "");
    }

    #[test]
    fn an_opening_fence_without_a_closing_fence_is_damaged() {
        assert_eq!(split("---\nid: a\nText\n"), Err(FrontmatterError::Unclosed));
    }

    #[test]
    fn yaml_that_is_not_a_mapping_is_damaged() {
        assert!(matches!(
            Frontmatter::parse("- a\n- b\n"),
            Err(FrontmatterError::Yaml(_))
        ));
        assert!(matches!(
            Frontmatter::parse("just words\n"),
            Err(FrontmatterError::Yaml(_))
        ));
    }

    #[test]
    fn a_block_with_nothing_but_comments_is_empty() {
        let block = Frontmatter::parse("# nothing here\n").unwrap();
        assert_eq!(block.meta, SceneMeta::default());
    }

    #[test]
    fn unknown_keys_of_every_value_type_survive() {
        let source = "id: s1\n\
            title: \"Who is Sera?\"\n\
            text: plain\n\
            quoted_number: \"12\"\n\
            whole: 3\n\
            fraction: 1.5\n\
            flag: true\n\
            nothing: null\n\
            date_like: \"2024-01-05\"\n\
            list:\n- a\n- 2\n- false\n\
            map:\n  inner:\n    deep: [1, 2]\n";
        let read = Frontmatter::parse(source).unwrap();
        let mut changed = read.clone();
        changed.meta.title = Some("Changed".into());
        let written = changed.to_yaml().unwrap();
        let again = Frontmatter::parse(&written).unwrap();
        assert_eq!(again.meta.title.as_deref(), Some("Changed"));
        assert_eq!(again.meta.id.as_deref(), Some("s1"));
        assert_eq!(again.meta.extra, read.meta.extra);
        assert_eq!(again.meta.extra["quoted_number"], json!("12"));
        assert_eq!(again.meta.extra["whole"], json!(3));
        assert_eq!(again.meta.extra["nothing"], json!(null));
        assert_eq!(again.meta.extra["map"], json!({"inner": {"deep": [1, 2]}}));
    }

    #[test]
    fn frontmatter_that_did_not_change_is_written_back_as_it_was() {
        let source = "title:   'Odd   spacing'   # a comment\nid: s1\nz_last: 1\na_first: 2\n";
        let block = Frontmatter::parse(source).unwrap();
        assert_eq!(block.to_yaml().unwrap(), source);
    }

    #[test]
    fn a_missing_final_newline_is_added_to_the_block() {
        let block = Frontmatter::parse("id: s1").unwrap();
        assert_eq!(block.to_yaml().unwrap(), "id: s1\n");
    }

    #[test]
    fn a_block_with_no_keys_is_written_empty() {
        assert_eq!(
            Frontmatter::new(SceneMeta::default()).to_yaml().unwrap(),
            ""
        );
    }

    #[test]
    fn a_new_block_writes_known_keys_first_and_leaves_absent_ones_out() {
        let mut meta = SceneMeta {
            title: Some("A title".into()),
            ..SceneMeta::default()
        };
        meta.extra.insert("pov".into(), json!("Mara"));
        let yaml = Frontmatter::new(meta).to_yaml().unwrap();
        assert_eq!(yaml, "title: A title\npov: Mara\n");
    }
}
