//! `.story/manifest.yaml`: the story's title and its reading order.
//!
//! Every key Estel does not know is kept with its value at every level, so a
//! later version of Estel loses nothing here. A manifest Estel cannot read is
//! damaged: it is never replaced or written over.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::paths::{BadPath, check_manuscript_path};

/// Keys a model does not know, with their values.
pub type Extra = BTreeMap<String, serde_json::Value>;

/// Why a manifest cannot be used. The file is left as it is.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum ManifestError {
    #[error("the file is empty")]
    Empty,
    #[error("the file is not a reading order: {0}")]
    Yaml(String),
    #[error("{path:?} is not a place inside the manuscript ({reason:?})")]
    Path { path: String, reason: BadPath },
}

/// The whole manifest.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    pub title: String,
    pub manuscript: Vec<Node>,
    #[serde(default)]
    pub chronology_order: Vec<serde_json::Value>,
    #[serde(flatten)]
    pub extra: Extra,
}

/// One entry of the reading order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Node {
    Scene(SceneEntry),
    Container(Container),
}

/// A scene: its id and the path of its file. Its title lives in the file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SceneEntry {
    pub id: String,
    pub path: String,
    #[serde(flatten)]
    pub extra: Extra,
}

/// An arc, a chapter or another level above scenes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Container {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub folder: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_number: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exclude_from_story: Option<bool>,
    /// An empty `children:` key reads as no children.
    #[serde(default, deserialize_with = "null_is_empty")]
    pub children: Vec<Node>,
    #[serde(flatten)]
    pub extra: Extra,
}

fn null_is_empty<'de, D>(deserializer: D) -> Result<Vec<Node>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(Option::<Vec<Node>>::deserialize(deserializer)?.unwrap_or_default())
}

impl Container {
    /// Whether the container counts as an arc, for where new nodes go and
    /// how it is numbered: its label is "Arc"; or its label is neither
    /// "Arc" nor "Chapter" (or it has none) and it holds containers. A
    /// container labelled "Chapter" is a chapter whatever it holds.
    pub fn is_arc(&self) -> bool {
        match self.label.as_deref().map(str::trim) {
            Some(label) if label.eq_ignore_ascii_case("chapter") => false,
            Some(label) if label.eq_ignore_ascii_case("arc") => true,
            _ => self
                .children
                .iter()
                .any(|child| matches!(child, Node::Container(_))),
        }
    }

    /// A new, empty container with every key a container has.
    pub fn new(id: String, label: &str, title: &str, folder: String) -> Self {
        Self {
            id,
            label: Some(label.to_owned()),
            title: Some(title.to_owned()),
            folder,
            auto_number: Some(true),
            exclude_from_story: Some(false),
            children: Vec::new(),
            extra: Extra::new(),
        }
    }
}

impl Manifest {
    /// Reads a manifest. Anything that is not a full reading order, and any
    /// path that would lead outside `manuscript/`, is an error.
    pub fn parse(text: &str) -> Result<Self, ManifestError> {
        if text.trim().is_empty() {
            return Err(ManifestError::Empty);
        }
        let manifest: Self =
            serde_saphyr::from_str(text).map_err(|error| ManifestError::Yaml(error.to_string()))?;
        let mut bad = None;
        manifest.visit(&mut |node| {
            let path = match node {
                Node::Scene(scene) => &scene.path,
                Node::Container(container) => &container.folder,
            };
            if bad.is_none()
                && let Err(reason) = check_manuscript_path(path)
            {
                bad = Some(ManifestError::Path {
                    path: path.clone(),
                    reason,
                });
            }
        });
        match bad {
            Some(error) => Err(error),
            None => Ok(manifest),
        }
    }

    /// The manifest as YAML.
    pub fn to_yaml(&self) -> Result<String, ManifestError> {
        serde_saphyr::to_string(self).map_err(|error| ManifestError::Yaml(error.to_string()))
    }

    /// Calls `f` on every entry, in reading order, a container before its
    /// children.
    pub fn visit(&self, f: &mut impl FnMut(&Node)) {
        fn walk(nodes: &[Node], f: &mut impl FnMut(&Node)) {
            for node in nodes {
                f(node);
                if let Node::Container(container) = node {
                    walk(&container.children, f);
                }
            }
        }
        walk(&self.manuscript, f);
    }

    /// The scenes in reading order.
    pub fn scenes(&self) -> Vec<&SceneEntry> {
        let mut scenes = Vec::new();
        fn walk<'a>(nodes: &'a [Node], into: &mut Vec<&'a SceneEntry>) {
            for node in nodes {
                match node {
                    Node::Scene(scene) => into.push(scene),
                    Node::Container(container) => walk(&container.children, into),
                }
            }
        }
        walk(&self.manuscript, &mut scenes);
        scenes
    }

    /// Every id the manifest uses, of containers and of scenes.
    pub fn ids(&self) -> Vec<String> {
        let mut ids = Vec::new();
        self.visit(&mut |node| {
            ids.push(match node {
                Node::Scene(scene) => scene.id.clone(),
                Node::Container(container) => container.id.clone(),
            });
        });
        ids
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const SAMPLE: &str = "\
title: Iron & Rust
manuscript:
  - id: con_3f9a1c2e
    label: Arc
    title: The Rust Road
    folder: manuscript/The Rust Road
    auto_number: true
    exclude_from_story: false
    colour_hint: amber
    children:
      - id: con_81b7d210
        label: Chapter
        title: \"\"
        folder: manuscript/The Rust Road/Chapter
        auto_number: true
        exclude_from_story: false
        children:
          - { id: scn_7be2c41a, path: manuscript/The Rust Road/Chapter/The Arrival.md, ai_exclude: true }
          - id: scn_00000001
            path: manuscript/The Rust Road/Chapter/Second.md
chronology_order: []
summaries_rev: 3
";

    #[test]
    fn the_reading_order_is_read_in_order() {
        let manifest = Manifest::parse(SAMPLE).unwrap();
        assert_eq!(manifest.title, "Iron & Rust");
        let paths: Vec<&str> = manifest.scenes().iter().map(|s| s.path.as_str()).collect();
        assert_eq!(
            paths,
            [
                "manuscript/The Rust Road/Chapter/The Arrival.md",
                "manuscript/The Rust Road/Chapter/Second.md"
            ]
        );
        assert_eq!(
            manifest.ids(),
            [
                "con_3f9a1c2e",
                "con_81b7d210",
                "scn_7be2c41a",
                "scn_00000001"
            ]
        );
    }

    #[test]
    fn unknown_keys_at_every_level_survive_a_write() {
        let manifest = Manifest::parse(SAMPLE).unwrap();
        let again = Manifest::parse(&manifest.to_yaml().unwrap()).unwrap();
        assert_eq!(again, manifest);
        assert_eq!(again.extra["summaries_rev"], json!(3));
        let Node::Container(arc) = &again.manuscript[0] else {
            panic!("an arc")
        };
        assert_eq!(arc.extra["colour_hint"], json!("amber"));
        let Node::Container(chapter) = &arc.children[0] else {
            panic!("a chapter")
        };
        assert_eq!(chapter.title.as_deref(), Some(""));
        let Node::Scene(scene) = &chapter.children[0] else {
            panic!("a scene")
        };
        assert_eq!(scene.extra["ai_exclude"], json!(true));
    }

    #[test]
    fn awkward_titles_and_paths_survive_a_write() {
        let mut manifest = Manifest::parse(SAMPLE).unwrap();
        manifest.title = "yes: \"no\" # 1984".into();
        let Node::Container(arc) = &mut manifest.manuscript[0] else {
            panic!()
        };
        arc.title = Some("- [x] *star* & 'quote'".into());
        arc.folder = "manuscript/Who Is Sera — “Run,” #2".into();
        let again = Manifest::parse(&manifest.to_yaml().unwrap()).unwrap();
        assert_eq!(again, manifest);
    }

    #[test]
    fn a_manifest_of_another_shape_is_damaged() {
        for text in [
            "",
            "   \n",
            "title: x\n",
            "manuscript: []\n",
            "- a\n- b\n",
            "title: [1, 2]\nmanuscript: []\n",
            "title: x\nmanuscript:\n  - { path: manuscript/a.md }\n",
            "title: x\nmanuscript:\n  - { id: con_1, label: Chapter, children: [] }\n",
            "title: x\nmanuscript:\n  - { id: scn_1, path: 3 }\n",
            "title: x\nmanuscript: {}\n",
            "title: x\nmanuscript: [\n",
        ] {
            assert!(Manifest::parse(text).is_err(), "{text:?}");
        }
    }

    #[test]
    fn a_path_that_leads_outside_the_manuscript_is_damaged() {
        for path in [
            "/etc/passwd",
            "C:/Users/a.md",
            "manuscript\\\\a.md",
            "manuscript/../../a.md",
            "notes/a.md",
            ".story/manifest.yaml",
        ] {
            let scene = format!("title: x\nmanuscript:\n  - {{ id: scn_1, path: \"{path}\" }}\n");
            assert!(
                matches!(Manifest::parse(&scene), Err(ManifestError::Path { .. })),
                "{scene}"
            );
            let folder = format!(
                "title: x\nmanuscript:\n  - {{ id: con_1, folder: \"{path}\", children: [] }}\n"
            );
            assert!(
                matches!(Manifest::parse(&folder), Err(ManifestError::Path { .. })),
                "{folder}"
            );
        }
    }

    #[test]
    fn an_empty_children_key_is_no_children() {
        let text = "title: x\nmanuscript:\n  - id: con_1\n    folder: manuscript/A\n    children:\n  - id: con_2\n    folder: manuscript/B\n";
        let manifest = Manifest::parse(text).unwrap();
        assert_eq!(manifest.manuscript.len(), 2);
        assert!(manifest.scenes().is_empty());
    }

    #[test]
    fn a_doubled_id_or_path_is_not_damage() {
        let text = "title: x\nmanuscript:\n  - { id: scn_1, path: manuscript/a.md }\n  - { id: scn_1, path: manuscript/a.md }\n";
        assert_eq!(Manifest::parse(text).unwrap().scenes().len(), 2);
    }

    #[test]
    fn an_arc_is_named_so_or_holds_containers_and_a_chapter_is_named_so() {
        let text = "title: x
manuscript:
  - { id: a, label: Arc, folder: manuscript/A }
  - { id: c, label: Chapter, folder: manuscript/C, children: [ { id: c2, folder: manuscript/C/D } ] }
  - { id: p, label: Part, folder: manuscript/P, children: [ { id: p2, folder: manuscript/P/Q } ] }
  - { id: e, label: Episode, folder: manuscript/E }
  - { id: none, folder: manuscript/N, children: [ { id: none2, folder: manuscript/N/M } ] }
";
        let manifest = Manifest::parse(text).unwrap();
        let arcs: Vec<bool> = manifest
            .manuscript
            .iter()
            .map(|node| matches!(node, Node::Container(c) if c.is_arc()))
            .collect();
        // An arc though empty; a chapter though it holds a container; a part
        // holding one; an episode holding none; no label, holding one.
        assert_eq!(arcs, [true, false, true, false, true]);
    }

    #[test]
    fn a_new_container_has_the_keys_of_the_format() {
        let container = Container::new("con_1".into(), "Chapter", "", "manuscript/Chapter".into());
        let yaml = serde_saphyr::to_string(&container).unwrap();
        for key in [
            "id:",
            "label:",
            "title:",
            "folder:",
            "auto_number:",
            "exclude_from_story:",
            "children:",
        ] {
            assert!(yaml.contains(key), "{yaml}");
        }
        assert!(!yaml.contains("version"));
    }
}
