//! Which arcs count for the arc openings, on every kind of page: one arc
//! that counts, or none, means no arc opening.

use estel_io::manifest::Manifest;
use estel_workspace::outline::{OpeningKind, Outline, Scope};

/// Arc I holds Part I and Part II; Arc II holds a chapter.
const STORY: &str = "title: T
manuscript:
  - id: arc_a
    label: Arc
    folder: manuscript/A
    children:
      - id: part_x
        label: Part
        folder: manuscript/A/X
        children:
          - id: ch_x
            label: Chapter
            folder: manuscript/A/X/C
            children:
              - { id: s1, path: manuscript/A/X/C/a.md }
      - id: part_y
        label: Part
        folder: manuscript/A/Y
        children:
          - id: ch_y
            label: Chapter
            folder: manuscript/A/Y/C
            children:
              - { id: s2, path: manuscript/A/Y/C/a.md }
  - id: arc_b
    label: Arc
    folder: manuscript/B
    children:
      - id: ch_b
        label: Chapter
        folder: manuscript/B/C
        children:
          - { id: s3, path: manuscript/B/C/a.md }
  - id: arc_e
    label: Arc
    folder: manuscript/E
    children: []
";

fn page(name: &str) -> Scope {
    match name {
        "manuscript" => Scope::Manuscript,
        scene if scene.starts_with('s') => Scope::Scene(scene.to_owned()),
        container => Scope::Container(container.to_owned()),
    }
}

/// The arc openings the page shows above each scene it shows, as
/// `scene: label, label`.
fn arc_openings(outline: &Outline, scope: &Scope, hidden: &[&str]) -> Vec<String> {
    ["s1", "s2", "s3"]
        .into_iter()
        .filter(|scene| !hidden.contains(scene))
        .filter_map(|scene| {
            let arcs: Vec<String> = outline
                .openings_above(scope, scene, |id| !hidden.contains(&id))
                .into_iter()
                .filter(|opening| opening.kind == OpeningKind::Arc)
                .map(|opening| opening.label)
                .collect();
            (!arcs.is_empty()).then(|| format!("{scene}: {}", arcs.join(", ")))
        })
        .collect()
}

#[test]
fn arc_openings_show_only_where_two_arcs_count_on_every_kind_of_page() {
    let outline = Outline::of(&Manifest::parse(STORY).unwrap());
    // Page, hidden scenes, how many arcs count (up to two), the openings.
    let table: &[(&str, &[&str], usize, &[&str])] = &[
        // Full Manuscript: every arc with a scene counts.
        (
            "manuscript",
            &[],
            2,
            &["s1: Arc I, Part I", "s2: Part II", "s3: Arc II"],
        ),
        // A nested arc and the arc that holds it are two.
        ("manuscript", &["s2", "s3"], 2, &["s1: Arc I, Part I"]),
        // Only Arc II shows: the others' scenes are hidden.
        ("manuscript", &["s1", "s2"], 1, &[]),
        // Nothing shows at all.
        ("manuscript", &["s1", "s2", "s3"], 0, &[]),
        // An arc's own page: the arcs inside it count, not the arc itself.
        ("arc_a", &[], 2, &["s1: Arc I, Part I", "s2: Part II"]),
        ("arc_a", &["s2"], 1, &[]),
        ("arc_a", &["s1"], 1, &[]),
        ("arc_a", &["s1", "s2"], 0, &[]),
        // An arc of chapters only, and an inner arc.
        ("arc_b", &[], 0, &[]),
        ("part_x", &[], 0, &[]),
        // An arc with nothing in it, a chapter's page and a scene's page.
        ("arc_e", &[], 0, &[]),
        ("ch_x", &[], 0, &[]),
        ("ch_b", &[], 0, &[]),
        ("s1", &[], 0, &[]),
        ("s3", &[], 0, &[]),
    ];
    for (name, hidden, counting, expected) in table {
        let scope = page(name);
        let shown = |id: &str| !hidden.contains(&id);
        assert_eq!(
            outline.arcs_counting(&scope, shown),
            *counting,
            "{name} without {hidden:?}"
        );
        assert_eq!(
            arc_openings(&outline, &scope, hidden),
            *expected,
            "{name} without {hidden:?}"
        );
    }
}
