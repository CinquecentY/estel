use std::collections::HashMap;

use estel_io::manifest::Manifest;

use super::*;
use crate::outline::{Outline, Scope};

const STORY: &str = "title: T
manuscript:
  - id: arc_1
    label: Arc
    title: The Rust Road
    folder: manuscript/A
    children:
      - id: ch_1
        label: Chapter
        title: The Gate
        folder: manuscript/A/C
        children:
          - { id: s1, path: manuscript/A/C/a.md }
  - id: arc_2
    label: Arc
    title: Deep Vaults
    folder: manuscript/B
    children:
      - id: ch_2
        label: Chapter
        title: The Deep Vault
        folder: manuscript/B/C
        children:
          - { id: s2, path: manuscript/B/C/a.md }
          - { id: s3, path: manuscript/B/C/b.md }
          - { id: s4, path: manuscript/B/C/c.md }
      - id: ch_3
        label: Chapter
        title: Ashfall
        folder: manuscript/B/D
  - { id: s5, path: manuscript/loose.md }
";

struct Story {
    outline: Outline,
    titles: HashMap<&'static str, &'static str>,
}

impl Story {
    fn new() -> Self {
        Self::with(&[
            ("s1", "Before the Road"),
            ("s2", "Before the Seal"),
            ("s3", "Inside the Vault"),
            ("s4", "The Relic Chamber"),
            ("s5", "Loose Leaf"),
        ])
    }

    fn with(titles: &[(&'static str, &'static str)]) -> Self {
        Self {
            outline: Outline::of(&Manifest::parse(STORY).unwrap()),
            titles: titles.iter().copied().collect(),
        }
    }

    /// A scene that is not open has no label.
    fn label(&self) -> impl Fn(&Scope) -> Option<String> + '_ {
        move |scope| match scope {
            Scope::Scene(id) => {
                let title = self.titles.get(id.as_str())?;
                Some(self.outline.label(scope, Some(title)))
            }
            _ => Some(self.outline.label(scope, None)),
        }
    }

    fn rows(&self, tree: &ManuscriptTree) -> Vec<Row> {
        tree.rows(self.outline.items(), self.label())
    }

    fn labels(&self, tree: &ManuscriptTree) -> Vec<String> {
        self.rows(tree)
            .iter()
            .map(|row| format!("{}{}", "  ".repeat(row.depth), row.label))
            .collect()
    }
}

#[test]
fn the_pinned_row_comes_first_then_the_reading_order_by_depth() {
    let story = Story::new();
    let tree = ManuscriptTree::default();
    assert_eq!(
        story.labels(&tree),
        [
            "Full Manuscript",
            "Arc I: The Rust Road",
            "  Chapter 1: The Gate",
            "    01. Before the Road",
            "Arc II: Deep Vaults",
            "  Chapter 2: The Deep Vault",
            "    01. Before the Seal",
            "    02. Inside the Vault",
            "    03. The Relic Chamber",
            "  Chapter 3: Ashfall",
            "01. Loose Leaf",
        ]
    );
    let rows = story.rows(&tree);
    assert!(rows[0].is_pinned());
    assert_eq!(rows[1].open, Some(true));
    assert_eq!(rows[3].open, None);
}

#[test]
fn a_folded_container_hides_its_rows_and_a_story_without_scenes_has_no_pinned_row() {
    let story = Story::new();
    let tree = ManuscriptTree::new(["arc_1".to_owned(), "ch_2".to_owned()]);
    assert_eq!(
        story.labels(&tree),
        [
            "Full Manuscript",
            "Arc I: The Rust Road",
            "Arc II: Deep Vaults",
            "  Chapter 2: The Deep Vault",
            "  Chapter 3: Ashfall",
            "01. Loose Leaf",
        ]
    );
    assert_eq!(story.rows(&tree)[1].open, Some(false));
    assert_eq!(tree.folds(), ["arc_1", "ch_2"]);
    let empty = Story::with(&[]);
    let rows = empty.rows(&tree);
    assert!(!rows.is_empty(), "containers show before the first scene");
    assert!(rows.iter().all(|row| !row.is_pinned()));
    assert!(
        rows.iter()
            .all(|row| matches!(row.scope, Scope::Container(_)))
    );
}

#[test]
fn a_scene_bar_is_its_length_against_the_longest_of_its_group() {
    assert_eq!(scene_bar(1000, 1000, 1.0), Some(14.0));
    assert_eq!(scene_bar(500, 1000, 1.0), Some(7.0));
    assert_eq!(scene_bar(0, 1000, 1.0), None);
    // Never under 3 px for a scene that has words.
    assert_eq!(scene_bar(1, 1000, 1.0), Some(3.0));
    // An only scene, or the longest, has the full height.
    assert_eq!(scene_bar(3, 3, 1.0), Some(14.0));
    assert_eq!(scene_bar(3, 3, 2.0), Some(14.0));
    // At 125 % 14 px is 17.5 device px: the tallest bar is 17 of them.
    assert_eq!(scene_bar(3, 3, 1.25), Some(17.0 / 1.25));
    // On whole device pixels: 14 * 1/3 = 4.67 px is 5.83 device px at 125 %,
    // so 6 device px.
    assert_eq!(scene_bar(1, 3, 1.25), Some(6.0 / 1.25));
    assert_eq!(scene_bar(1, 3, 2.0), Some(4.5));
    // The floor is itself on device pixels.
    assert_eq!(scene_bar(1, 1000, 1.25), Some(4.0 / 1.25));
}

#[test]
fn the_least_bar_is_never_under_3_px_at_any_scale() {
    for scale in [1.0_f32, 1.1, 1.25, 1.4, 1.5, 1.75, 2.0] {
        let least = scene_bar(1, 100_000, scale).unwrap();
        assert!(least >= 3.0 - 1e-4, "{scale}: {least}");
        let device = least * scale;
        assert!((device - device.round()).abs() < 1e-3, "{scale}: {device}");
        // No more than one device pixel over.
        assert!(device - 3.0 * scale < 1.0, "{scale}: {device}");
        let most = scene_bar(5, 5, scale).unwrap();
        assert!(most <= 14.0 + 1e-4, "{scale}: {most}");
    }
}

#[test]
fn bars_are_worked_out_once_per_container_however_many_scenes_it_holds() {
    let mut yaml =
        String::from("title: T\nmanuscript:\n  - id: c\n    folder: manuscript/C\n    children:\n");
    for n in 0..1200 {
        yaml.push_str(&format!(
            "      - {{ id: s{n}, path: manuscript/C/{n}.md }}\n"
        ));
    }
    let outline = Outline::of(&Manifest::parse(&yaml).unwrap());
    let tree = ManuscriptTree::default();
    let rows = tree.rows(outline.items(), |scope| match scope {
        Scope::Scene(id) => Some(id.clone()),
        _ => Some(String::new()),
    });
    let mut counted = 0;
    let bars = super::bars(
        &rows,
        &outline,
        |id| {
            counted += 1;
            id.len()
        },
        1.0,
    );
    assert_eq!(bars.len(), 1200);
    assert_eq!(counted, 1200, "each scene counted once");
}

#[test]
fn a_scene_that_is_not_open_has_no_row_and_the_others_keep_their_numbers() {
    let story = Story::with(&[("s1", "A"), ("s2", "B"), ("s4", "D"), ("s5", "E")]);
    let labels = story.labels(&ManuscriptTree::default());
    assert!(labels.contains(&"    01. B".to_owned()));
    assert!(labels.contains(&"    03. D".to_owned()));
    assert!(!labels.iter().any(|label| label.contains("02.")));
}

#[test]
fn up_and_down_move_the_focus_row_inside_the_list() {
    let story = Story::new();
    let mut tree = ManuscriptTree::default();
    let rows = story.rows(&tree);
    assert_eq!(tree.step(&rows, 1), Moved::Focus);
    assert_eq!(tree.focus(), Some(&Scope::Manuscript));
    tree.step(&rows, 1);
    assert_eq!(tree.focus(), Some(&Scope::Container("arc_1".into())));
    assert_eq!(tree.step(&rows, -5), Moved::Focus);
    assert_eq!(tree.focus(), Some(&Scope::Manuscript));
    assert_eq!(tree.step(&rows, -1), Moved::Nothing);
    tree.to_end(&rows, true);
    assert_eq!(tree.focus(), Some(&Scope::Scene("s5".into())));
    assert_eq!(tree.step(&rows, 1), Moved::Nothing);
    tree.step(&rows, -100);
    assert_eq!(tree.focus(), Some(&Scope::Manuscript));
    tree.step(&rows, 4);
    assert_eq!(tree.focus_index(&rows), Some(4));
    tree.to_end(&rows, false);
    assert_eq!(tree.focus_index(&rows), Some(0));
}

#[test]
fn right_opens_or_steps_in_and_left_folds_or_steps_out() {
    let story = Story::new();
    let mut tree = ManuscriptTree::new(["ch_2".to_owned()]);
    tree.set_focus(Some(Scope::Container("ch_2".into())));
    let rows = story.rows(&tree);
    assert_eq!(tree.right(&rows), Moved::Fold);
    assert!(tree.is_open("ch_2"));
    let rows = story.rows(&tree);
    assert_eq!(tree.right(&rows), Moved::Focus);
    assert_eq!(tree.focus(), Some(&Scope::Scene("s2".into())));
    // On a scene Right does nothing; Left steps to its chapter.
    assert_eq!(tree.right(&rows), Moved::Nothing);
    assert_eq!(tree.left(&rows), Moved::Focus);
    assert_eq!(tree.focus(), Some(&Scope::Container("ch_2".into())));
    assert_eq!(tree.left(&rows), Moved::Fold);
    assert!(!tree.is_open("ch_2"));
    let rows = story.rows(&tree);
    assert_eq!(tree.left(&rows), Moved::Focus);
    assert_eq!(tree.focus(), Some(&Scope::Container("arc_2".into())));
    // An arc at the top: Left folds it, then nothing.
    assert_eq!(tree.left(&rows), Moved::Fold);
    let rows = story.rows(&tree);
    assert_eq!(tree.left(&rows), Moved::Nothing);
    // An open container with nothing inside: Right does nothing.
    tree.set_focus(Some(Scope::Container("ch_3".into())));
    tree.toggle("arc_2");
    let rows = story.rows(&tree);
    assert_eq!(tree.right(&rows), Moved::Nothing);
    // The pinned row: neither key does anything.
    tree.set_focus(Some(Scope::Manuscript));
    assert_eq!(tree.right(&rows), Moved::Nothing);
    assert_eq!(tree.left(&rows), Moved::Nothing);
}

#[test]
fn a_focus_row_folded_away_moves_to_the_nearest_row_above_it() {
    let story = Story::new();
    let mut tree = ManuscriptTree::default();
    tree.set_focus(Some(Scope::Scene("s3".into())));
    let before = story.rows(&tree);
    tree.toggle("arc_2");
    let after = story.rows(&tree);
    tree.keep_focus(&before, &after);
    assert_eq!(tree.focus(), Some(&Scope::Container("arc_2".into())));
}

#[test]
fn the_filter_keeps_matching_rows_and_opens_their_containers_for_the_time_being() {
    let story = Story::new();
    let mut tree = ManuscriptTree::new(["arc_2".to_owned(), "ch_2".to_owned()]);
    tree.start_filter();
    tree.set_query(story.outline.items(), "INSIDE", story.label());
    assert_eq!(
        story.labels(&tree),
        [
            "Full Manuscript",
            "Arc II: Deep Vaults",
            "  Chapter 2: The Deep Vault",
            "    02. Inside the Vault",
        ]
    );
    // The folds to keep are still the writer's own.
    assert_eq!(tree.folds(), ["arc_2", "ch_2"]);
    // A fold changed now is for the time being.
    tree.toggle("ch_2");
    assert_eq!(story.labels(&tree).len(), 3);
    tree.clear_filter();
    assert!(!tree.filtering());
    assert_eq!(tree.folds(), ["arc_2", "ch_2"]);
    assert_eq!(
        story.labels(&tree),
        [
            "Full Manuscript",
            "Arc I: The Rust Road",
            "  Chapter 1: The Gate",
            "    01. Before the Road",
            "Arc II: Deep Vaults",
            "01. Loose Leaf",
        ]
    );
}

#[test]
fn the_filter_matches_the_label_as_shown_and_a_container_matching_itself_keeps_its_folds() {
    let story = Story::new();
    let mut tree = ManuscriptTree::new(["ch_3".to_owned(), "ch_1".to_owned()]);
    tree.start_filter();
    tree.set_query(story.outline.items(), "chapter", story.label());
    let labels = story.labels(&tree);
    assert!(labels.contains(&"  Chapter 1: The Gate".to_owned()));
    assert!(labels.contains(&"  Chapter 3: Ashfall".to_owned()));
    // Chapter 1 was folded before the filter and stays so; Chapter 2 was
    // open and shows its scenes.
    assert!(!labels.contains(&"    01. Before the Road".to_owned()));
    assert!(labels.contains(&"    02. Inside the Vault".to_owned()));
    assert!(!labels.contains(&"01. Loose Leaf".to_owned()));
    tree.set_query(story.outline.items(), "02.", story.label());
    assert_eq!(
        story.labels(&tree).last().unwrap(),
        "    02. Inside the Vault"
    );
}

#[test]
fn nothing_matching_leaves_the_pinned_row_and_an_emptied_filter_shows_every_row() {
    let story = Story::new();
    let mut tree = ManuscriptTree::new(["arc_1".to_owned()]);
    tree.start_filter();
    let rows = story.rows(&tree);
    assert!(!tree.no_matches(&rows));
    tree.set_query(story.outline.items(), "zzxq", story.label());
    let rows = story.rows(&tree);
    assert_eq!(story.labels(&tree), ["Full Manuscript"]);
    assert!(tree.no_matches(&rows));
    tree.set_query(story.outline.items(), "", story.label());
    assert_eq!(
        story.labels(&tree),
        story.labels(&ManuscriptTree::new(["arc_1".to_owned()]))
    );
    assert!(tree.filtering());
}

#[test]
fn a_retitle_during_the_filter_opens_a_container_that_now_holds_a_match_and_no_other() {
    let story = Story::new();
    let mut tree = ManuscriptTree::new(["arc_1".to_owned(), "ch_1".to_owned()]);
    tree.start_filter();
    tree.set_query(story.outline.items(), "vault", story.label());
    // The writer folds a holder for the time being.
    tree.toggle("ch_2");
    // The scene of Chapter 1 is retitled to match.
    let retitled = Story::with(&[
        ("s1", "The Vault Door"),
        ("s2", "Before the Seal"),
        ("s3", "Inside the Vault"),
        ("s4", "The Relic Chamber"),
        ("s5", "Loose Leaf"),
    ]);
    tree.labels_changed(retitled.outline.items(), retitled.label());
    let labels = retitled.labels(&tree);
    assert!(
        labels.contains(&"    01. The Vault Door".to_owned()),
        "{labels:?}"
    );
    assert!(
        !labels.contains(&"    02. Inside the Vault".to_owned()),
        "a fold made during the filter stays: {labels:?}"
    );
    // Once the filter closes the writer's own folds come back.
    tree.clear_filter();
    assert_eq!(tree.folds(), ["arc_1", "ch_1"]);
}
