//! The reading order as the story's surfaces name it: which scenes each arc
//! or chapter holds, how each is numbered, and the one label every surface
//! shows for it (a tab, and later the tree, the openings and the
//! breadcrumb).
//!
//! Numbers: a scene is numbered by its place among the scenes directly in its
//! own container, from 01, also directly under the manuscript. A container
//! shows its label word and a number: an arc (see `Container::is_arc`) in
//! Roman numbers among the containers with the same word, any other like a
//! chapter, in Arabic numbers through the whole story among the containers
//! with the same word. Turning numbers off and the rules for other kinds of
//! level come with reordering.

use std::collections::HashMap;

use estel_io::manifest::{Manifest, Node};

/// What the whole manuscript is called.
pub const FULL_MANUSCRIPT: &str = "Full Manuscript";
/// What a scene without a title is called.
pub const UNTITLED_SCENE: &str = "Untitled Scene";
/// The label word of a level above scenes that names none, by what it holds.
pub const CHAPTER: &str = "Chapter";
pub const ARC: &str = "Arc";

/// What a tab, a tree row or a page shows: one scene, the scenes of one
/// container, or the whole manuscript. Scenes and containers go by the ids
/// of the reading order.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Scope {
    Manuscript,
    Container(String),
    Scene(String),
}

/// One arc, chapter or other level above scenes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContainerEntry {
    /// The word it is called by: its own label, or by what it holds.
    pub word: String,
    pub title: Option<String>,
    pub number: usize,
    /// Numbered in Roman numerals: it holds containers.
    pub roman: bool,
    /// Every scene inside it, through the containers inside it, in reading
    /// order.
    pub scenes: Vec<String>,
}

/// One place in the reading order's shape.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item {
    Container { id: String, children: Vec<Item> },
    Scene(String),
}

/// The reading order's levels and numbers.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Outline {
    /// The reading order's shape, as the manifest lists it.
    items: Vec<Item>,
    containers: HashMap<String, ContainerEntry>,
    /// A scene's place among the scenes directly in its container.
    scene_numbers: HashMap<String, usize>,
    /// Every scene in reading order.
    order: Vec<String>,
    /// The container each scene stands directly in; `None` for the top.
    parents: HashMap<String, Option<String>>,
    /// The scenes directly in each container, and at the top under `None`.
    groups: HashMap<Option<String>, Vec<String>>,
}

impl Outline {
    /// The outline of `manifest`.
    pub fn of(manifest: &Manifest) -> Self {
        let mut outline = Self::default();
        let mut counters: HashMap<(String, bool), usize> = HashMap::new();
        let (order, items) = outline.walk(&manifest.manuscript, None, &mut counters);
        outline.items = items;
        outline.order = order;
        outline
    }

    /// The reading order's shape.
    pub fn items(&self) -> &[Item] {
        &self.items
    }

    /// Numbers the scenes directly in `nodes` and every container among
    /// them; returns every scene inside them in reading order, and their
    /// shape.
    fn walk(
        &mut self,
        nodes: &[Node],
        parent: Option<&str>,
        counters: &mut HashMap<(String, bool), usize>,
    ) -> (Vec<String>, Vec<Item>) {
        let mut all = Vec::new();
        let mut items = Vec::new();
        let mut scene_number = 0;
        for node in nodes {
            match node {
                Node::Scene(scene) => {
                    scene_number += 1;
                    self.scene_numbers.insert(scene.id.clone(), scene_number);
                    let parent = parent.map(str::to_owned);
                    self.parents.insert(scene.id.clone(), parent.clone());
                    self.groups
                        .entry(parent)
                        .or_default()
                        .push(scene.id.clone());
                    all.push(scene.id.clone());
                    items.push(Item::Scene(scene.id.clone()));
                }
                Node::Container(container) => {
                    // One rule says what an arc is, for numbering as for
                    // making new nodes.
                    let roman = container.is_arc();
                    let word = container
                        .label
                        .as_deref()
                        .map(str::trim)
                        .filter(|word| !word.is_empty())
                        .unwrap_or(if roman { ARC } else { CHAPTER })
                        .to_owned();
                    let count = counters.entry((word.clone(), roman)).or_default();
                    *count += 1;
                    let number = *count;
                    let (scenes, children) =
                        self.walk(&container.children, Some(&container.id), counters);
                    all.extend(scenes.iter().cloned());
                    items.push(Item::Container {
                        id: container.id.clone(),
                        children,
                    });
                    self.containers.insert(
                        container.id.clone(),
                        ContainerEntry {
                            word,
                            title: container.title.clone(),
                            number,
                            roman,
                            scenes,
                        },
                    );
                }
            }
        }
        (all, items)
    }

    pub fn container(&self, id: &str) -> Option<&ContainerEntry> {
        self.containers.get(id)
    }

    /// Every scene in reading order.
    pub fn scenes(&self) -> &[String] {
        &self.order
    }

    /// The scenes standing directly in the same container as `scene` (or
    /// at the top with it), `scene` among them.
    pub fn group_of(&self, scene: &str) -> &[String] {
        self.parent_of(scene)
            .map_or(&[], |parent| self.group(parent))
    }

    /// The container `scene` stands directly in: `Some(None)` for the top.
    pub fn parent_of(&self, scene: &str) -> Option<&Option<String>> {
        self.parents.get(scene)
    }

    /// The scenes standing directly in the container `parent` (`None`: the
    /// top).
    pub fn group(&self, parent: &Option<String>) -> &[String] {
        self.groups.get(parent).map_or(&[], Vec::as_slice)
    }

    /// A scene's place among the scenes directly in its container.
    pub fn scene_number(&self, id: &str) -> Option<usize> {
        self.scene_numbers.get(id).copied()
    }

    /// Whether the reading order holds what `scope` names.
    pub fn holds(&self, scope: &Scope) -> bool {
        match scope {
            Scope::Manuscript => true,
            Scope::Container(id) => self.containers.contains_key(id),
            Scope::Scene(id) => self.scene_numbers.contains_key(id),
        }
    }

    /// The label of `scope`. `scene_title` is the scene's title as the page
    /// names it (the file's name when the file names none), when the scope
    /// is a scene that is open.
    pub fn label(&self, scope: &Scope, scene_title: Option<&str>) -> String {
        match scope {
            Scope::Manuscript => FULL_MANUSCRIPT.to_owned(),
            Scope::Container(id) => match self.containers.get(id) {
                Some(entry) => container_label(entry),
                None => CHAPTER.to_owned(),
            },
            Scope::Scene(id) => {
                let title = scene_title
                    .and_then(one_line)
                    .unwrap_or_else(|| UNTITLED_SCENE.to_owned());
                match self.scene_numbers.get(id) {
                    Some(number) => format!("{number:02}. {title}"),
                    None => title.to_owned(),
                }
            }
        }
    }
}

/// A title on one line: a line break or a tab counts as a space, and the
/// ends are trimmed. `None` for a title that is blank.
pub fn one_line(title: &str) -> Option<String> {
    let line = title.replace("\r\n", " ").replace(['\r', '\n', '\t'], " ");
    let line = line.trim();
    (!line.is_empty()).then(|| line.to_owned())
}

fn container_label(entry: &ContainerEntry) -> String {
    let number = if entry.roman {
        roman(entry.number)
    } else {
        entry.number.to_string()
    };
    let named = format!("{} {number}", entry.word);
    match entry.title.as_deref().and_then(one_line) {
        Some(title) => format!("{named}: {title}"),
        None => named,
    }
}

/// `number` in Roman numerals; 0 is "0".
pub fn roman(mut number: usize) -> String {
    if number == 0 {
        return "0".to_owned();
    }
    const PARTS: [(usize, &str); 13] = [
        (1000, "M"),
        (900, "CM"),
        (500, "D"),
        (400, "CD"),
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ];
    let mut out = String::new();
    for (value, letters) in PARTS {
        while number >= value {
            out.push_str(letters);
            number -= value;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest(yaml: &str) -> Manifest {
        Manifest::parse(yaml).unwrap()
    }

    const TWO_ARCS: &str = "title: T
manuscript:
  - id: arc_1
    label: Arc
    title: The Road
    folder: manuscript/Arc
    children:
      - id: ch_1
        label: Chapter
        title: The Gate
        folder: manuscript/Arc/Chapter
        children:
          - { id: s1, path: manuscript/Arc/Chapter/a.md }
          - { id: s2, path: manuscript/Arc/Chapter/b.md }
      - id: ch_2
        label: Chapter
        folder: manuscript/Arc/Chapter (2)
        children:
          - { id: s3, path: manuscript/Arc/Chapter (2)/c.md }
  - id: arc_2
    label: Arc
    folder: manuscript/Arc (2)
    children:
      - id: ch_3
        label: Chapter
        title: Deep Vault
        folder: manuscript/Arc (2)/Chapter
        children:
          - { id: s4, path: manuscript/Arc (2)/Chapter/d.md }
";

    #[test]
    fn chapters_count_through_the_whole_story_across_arcs_and_arcs_in_roman() {
        let outline = Outline::of(&manifest(TWO_ARCS));
        let label = |id: &str| outline.label(&Scope::Container(id.into()), None);
        assert_eq!(label("arc_1"), "Arc I: The Road");
        assert_eq!(label("arc_2"), "Arc II");
        assert_eq!(label("ch_1"), "Chapter 1: The Gate");
        assert_eq!(label("ch_2"), "Chapter 2");
        assert_eq!(label("ch_3"), "Chapter 3: Deep Vault");
        assert_eq!(
            outline.container("arc_1").unwrap().scenes,
            ["s1", "s2", "s3"]
        );
    }

    #[test]
    fn scenes_count_from_01_in_each_container_and_an_untitled_one_is_named_so() {
        let outline = Outline::of(&manifest(TWO_ARCS));
        let scene = |id: &str, title| outline.label(&Scope::Scene(id.into()), title);
        assert_eq!(
            scene("s1", Some("Inside the Vault")),
            "01. Inside the Vault"
        );
        assert_eq!(scene("s2", Some("Out")), "02. Out");
        assert_eq!(scene("s3", Some("Again")), "01. Again");
        assert_eq!(scene("s4", None), "01. Untitled Scene");
        assert_eq!(scene("s4", Some("  ")), "01. Untitled Scene");
        assert_eq!(outline.label(&Scope::Manuscript, None), "Full Manuscript");
    }

    #[test]
    fn a_story_without_arcs_numbers_its_chapters_and_its_loose_scenes() {
        let outline = Outline::of(&manifest(
            "title: T
manuscript:
  - { id: s0, path: manuscript/p.md }
  - id: c1
    folder: manuscript/One
    children:
      - { id: s1, path: manuscript/One/a.md }
  - { id: s9, path: manuscript/q.md }
  - id: c2
    label: Chapter
    title: Two
    folder: manuscript/Two
",
        ));
        assert_eq!(
            outline.label(&Scope::Container("c1".into()), None),
            "Chapter 1"
        );
        assert_eq!(
            outline.label(&Scope::Container("c2".into()), None),
            "Chapter 2: Two"
        );
        assert_eq!(
            outline.label(&Scope::Scene("s0".into()), Some("P")),
            "01. P"
        );
        assert_eq!(
            outline.label(&Scope::Scene("s9".into()), Some("Q")),
            "02. Q"
        );
        assert_eq!(
            outline.label(&Scope::Scene("s1".into()), Some("A")),
            "01. A"
        );
    }

    #[test]
    fn other_label_words_count_by_what_they_hold_among_the_same_word() {
        let outline = Outline::of(&manifest(
            "title: T
manuscript:
  - id: p1
    label: Part
    folder: manuscript/P
    children:
      - id: e1
        label: Episode
        folder: manuscript/P/E
      - id: e2
        label: Episode
        folder: manuscript/P/E2
  - id: p2
    label: Part
    folder: manuscript/P2
    children:
      - id: e3
        label: Episode
        folder: manuscript/P2/E
",
        ));
        let label = |id: &str| outline.label(&Scope::Container(id.into()), None);
        assert_eq!(label("p1"), "Part I");
        assert_eq!(label("p2"), "Part II");
        assert_eq!(label("e3"), "Episode 3");
    }

    #[test]
    fn a_title_with_line_breaks_or_tabs_is_shown_on_one_line() {
        let outline = Outline::of(&manifest(
            "title: T
manuscript:
  - id: c1
    label: Chapter
    title: \"The\\r\\nDeep\\tVault\\n\"
    folder: manuscript/One
    children:
      - { id: s1, path: manuscript/One/a.md }
",
        ));
        assert_eq!(
            outline.label(&Scope::Container("c1".into()), None),
            "Chapter 1: The Deep Vault"
        );
        assert_eq!(
            outline.label(&Scope::Scene("s1".into()), Some("Two\nLines")),
            "01. Two Lines"
        );
    }

    #[test]
    fn an_arc_is_numbered_in_roman_also_while_it_is_empty() {
        let outline = Outline::of(&manifest(
            "title: T
manuscript:
  - id: a1
    label: Arc
    folder: manuscript/A
  - id: a2
    label: Arc
    folder: manuscript/B
    children:
      - id: c1
        label: Chapter
        folder: manuscript/B/C
",
        ));
        assert_eq!(outline.label(&Scope::Container("a1".into()), None), "Arc I");
        assert_eq!(
            outline.label(&Scope::Container("a2".into()), None),
            "Arc II"
        );
    }

    #[test]
    fn a_container_labelled_chapter_counts_as_a_chapter_whatever_it_holds() {
        let outline = Outline::of(&manifest(
            "title: T
manuscript:
  - id: c1
    label: Chapter
    folder: manuscript/C1
    children:
      - id: inner
        label: Chapter
        folder: manuscript/C1/I
  - id: c2
    label: Chapter
    folder: manuscript/C2
",
        ));
        assert_eq!(
            outline.label(&Scope::Container("c1".into()), None),
            "Chapter 1"
        );
        assert_eq!(
            outline.label(&Scope::Container("inner".into()), None),
            "Chapter 2"
        );
        assert_eq!(
            outline.label(&Scope::Container("c2".into()), None),
            "Chapter 3"
        );
    }

    #[test]
    fn scenes_are_grouped_by_the_container_they_stand_directly_in() {
        let outline = Outline::of(&manifest(TWO_ARCS));
        assert_eq!(outline.scenes(), ["s1", "s2", "s3", "s4"]);
        assert_eq!(outline.group_of("s2"), ["s1", "s2"]);
        assert_eq!(outline.group_of("s3"), ["s3"]);
        assert!(outline.group_of("gone").is_empty());
    }

    #[test]
    fn roman_numerals_go_at_least_to_thirty_nine() {
        let expected = [
            "I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X", "XI", "XII", "XIII",
            "XIV", "XV", "XVI", "XVII", "XVIII", "XIX", "XX", "XXI", "XXII", "XXIII", "XXIV",
            "XXV", "XXVI", "XXVII", "XXVIII", "XXIX", "XXX", "XXXI", "XXXII", "XXXIII", "XXXIV",
            "XXXV", "XXXVI", "XXXVII", "XXXVIII", "XXXIX",
        ];
        for (index, letters) in expected.iter().enumerate() {
            assert_eq!(roman(index + 1), *letters);
        }
        assert_eq!(roman(1994), "MCMXCIV");
    }

    #[test]
    fn the_words_use_no_straight_quotes() {
        for word in [FULL_MANUSCRIPT, UNTITLED_SCENE, CHAPTER, ARC] {
            assert!(!word.contains(['\'', '"']));
        }
    }

    #[test]
    fn the_outline_holds_what_the_reading_order_lists() {
        let outline = Outline::of(&manifest(TWO_ARCS));
        assert!(outline.holds(&Scope::Manuscript));
        assert!(outline.holds(&Scope::Container("ch_2".into())));
        assert!(outline.holds(&Scope::Scene("s4".into())));
        assert!(!outline.holds(&Scope::Scene("gone".into())));
        assert!(!outline.holds(&Scope::Container("gone".into())));
    }
}
