//! Making a new scene, chapter or arc: where it goes in the reading order,
//! the names it takes on disk, and the writes that make it, in the order that
//! keeps a project whole when the program stops between two of them.
//!
//! Nothing here writes. [`plan`] gives the writes; whoever carries them out
//! passes each through its own write gate, in order, and stops at the first
//! that fails. The folder or the scene file comes first and the manifest
//! last, so a stop before the manifest leaves a file no entry names (the next
//! open lists it as an untracked file, or leaves it alone outside every
//! container), and never an entry without its file.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::frontmatter::{Frontmatter, SceneMeta};
use crate::fs::{Reach, reach};
use crate::manifest::{Container, Manifest, Node, SceneEntry};
use crate::paths::{Siblings, container_stem, safe_name};
use crate::project::{MANUSCRIPT_DIR, STORY_DIR, fresh_id, relative_path};

/// The most container levels above scenes.
pub const MOST_LEVELS: usize = 3;
/// The label words of the two kinds of container Estel makes.
pub const CHAPTER: &str = "Chapter";
pub const ARC: &str = "Arc";

/// What is made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Scene,
    Chapter,
    Arc,
}

/// Where the command came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Origin {
    /// The `+` of the dock's header, with the id of the selected row.
    Plus { selected: Option<String> },
    /// The menu of the container row with this id.
    Row(String),
}

/// Where a new node goes: inside the container at `parent` (a path of
/// child indices from the top; empty for the top level), at `index` among
/// its children. With `wrap`, an unnamed chapter is made there first and the
/// scene goes inside it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placement {
    pub parent: Vec<usize>,
    pub index: usize,
    pub wrap: bool,
}

/// Whether a container counts as an arc: its label says so, or, with
/// another label or none, it holds containers.
pub fn is_arc(container: &Container) -> bool {
    match container.label.as_deref().map(str::trim) {
        Some(label) if label.eq_ignore_ascii_case(CHAPTER) => false,
        Some(label) if label.eq_ignore_ascii_case(ARC) => true,
        _ => container
            .children
            .iter()
            .any(|child| matches!(child, Node::Container(_))),
    }
}

/// The path of the node with `id`, as child indices from the top.
pub fn path_of(manifest: &Manifest, id: &str) -> Option<Vec<usize>> {
    fn walk(nodes: &[Node], id: &str, path: &mut Vec<usize>) -> bool {
        for (index, node) in nodes.iter().enumerate() {
            path.push(index);
            let found = match node {
                Node::Scene(scene) => scene.id == id,
                Node::Container(container) => {
                    container.id == id || walk(&container.children, id, path)
                }
            };
            if found {
                return true;
            }
            path.pop();
        }
        false
    }
    let mut path = Vec::new();
    walk(&manifest.manuscript, id, &mut path).then_some(path)
}

/// The node at `path`.
pub fn node_at<'a>(manifest: &'a Manifest, path: &[usize]) -> Option<&'a Node> {
    let (first, rest) = path.split_first()?;
    let mut node = manifest.manuscript.get(*first)?;
    for index in rest {
        let Node::Container(container) = node else {
            return None;
        };
        node = container.children.get(*index)?;
    }
    Some(node)
}

fn container_at<'a>(manifest: &'a Manifest, path: &[usize]) -> Option<&'a Container> {
    match node_at(manifest, path)? {
        Node::Container(container) => Some(container),
        Node::Scene(_) => None,
    }
}

/// The children of the container at `path`, or the top level.
fn children<'a>(manifest: &'a Manifest, path: &[usize]) -> Option<&'a [Node]> {
    if path.is_empty() {
        return Some(&manifest.manuscript);
    }
    Some(&container_at(manifest, path)?.children)
}

fn children_mut<'a>(manifest: &'a mut Manifest, path: &[usize]) -> Option<&'a mut Vec<Node>> {
    let mut nodes = &mut manifest.manuscript;
    for index in path {
        match nodes.get_mut(*index)? {
            Node::Container(container) => nodes = &mut container.children,
            Node::Scene(_) => return None,
        }
    }
    Some(nodes)
}

/// The nearest container at or above `path` (the node itself first) for
/// which `wanted` holds.
fn nearest(
    manifest: &Manifest,
    path: &[usize],
    wanted: impl Fn(&Container) -> bool,
) -> Option<Vec<usize>> {
    (1..=path.len())
        .rev()
        .map(|end| &path[..end])
        .find(|at| container_at(manifest, at).is_some_and(&wanted))
        .map(<[usize]>::to_vec)
}

/// The last container in reading order at or inside `path` (empty: the
/// whole manuscript) for which `wanted` holds.
fn last_inside(
    manifest: &Manifest,
    path: &[usize],
    wanted: &impl Fn(&Container) -> bool,
) -> Option<Vec<usize>> {
    fn walk(
        nodes: &[Node],
        at: &mut Vec<usize>,
        wanted: &impl Fn(&Container) -> bool,
        found: &mut Option<Vec<usize>>,
    ) {
        for (index, node) in nodes.iter().enumerate() {
            if let Node::Container(container) = node {
                at.push(index);
                if wanted(container) {
                    *found = Some(at.clone());
                }
                walk(&container.children, at, wanted, found);
                at.pop();
            }
        }
    }
    let mut found = None;
    let mut at = path.to_vec();
    walk(children(manifest, path)?, &mut at, wanted, &mut found);
    found
}

fn is_chapter(container: &Container) -> bool {
    !is_arc(container)
}

/// The end of the container at `path`.
fn at_end(manifest: &Manifest, path: Vec<usize>) -> Option<Placement> {
    let index = children(manifest, &path)?.len();
    Some(Placement {
        parent: path,
        index,
        wrap: false,
    })
}

/// Right after the node at `path`.
fn after(path: &[usize]) -> Placement {
    let (last, parent) = path.split_last().expect("a node has a place");
    Placement {
        parent: parent.to_vec(),
        index: last + 1,
        wrap: false,
    }
}

/// Where `kind` goes for `origin`, or `None` when that place is not
/// offered (a fourth container level) or the row is not a container.
pub fn place(manifest: &Manifest, kind: Kind, origin: &Origin) -> Option<Placement> {
    let selected = match origin {
        Origin::Plus { selected } => selected
            .as_deref()
            .and_then(|id| path_of(manifest, id))
            .filter(|path| node_at(manifest, path).is_some()),
        Origin::Row(id) => {
            let path = path_of(manifest, id)?;
            container_at(manifest, &path)?;
            Some(path)
        }
    };
    let placement = match kind {
        Kind::Scene => place_scene(manifest, selected.as_deref()),
        Kind::Chapter => place_chapter(manifest, selected.as_deref()),
        Kind::Arc => place_arc(manifest, selected.as_deref()),
    }?;
    // A container never makes a fourth level.
    let level = placement.parent.len() + 1;
    let container = kind != Kind::Scene || placement.wrap;
    (!container || level <= MOST_LEVELS).then_some(placement)
}

fn place_scene(manifest: &Manifest, selected: Option<&[usize]>) -> Option<Placement> {
    match selected.map(|path| (path, node_at(manifest, path))) {
        Some((path, Some(Node::Scene(_)))) => Some(after(path)),
        Some((path, Some(Node::Container(container)))) if is_chapter(container) => {
            at_end(manifest, path.to_vec())
        }
        Some((path, Some(Node::Container(_)))) => {
            let chapter = last_inside(manifest, path, &is_chapter).unwrap_or(path.to_vec());
            at_end(manifest, chapter)
        }
        _ => {
            let any = |_: &Container| true;
            match last_inside(manifest, &[], &is_chapter)
                .or_else(|| last_inside(manifest, &[], &any))
            {
                Some(container) => at_end(manifest, container),
                None => Some(Placement {
                    parent: Vec::new(),
                    index: manifest.manuscript.len(),
                    wrap: true,
                }),
            }
        }
    }
}

fn place_chapter(manifest: &Manifest, selected: Option<&[usize]>) -> Option<Placement> {
    if let Some(path) = selected {
        if let Some(Node::Container(container)) = node_at(manifest, path)
            && is_arc(container)
        {
            // From an arc's row, or with an arc selected: at its end.
            return at_end(manifest, path.to_vec());
        }
        if let Some(chapter) = nearest(manifest, path, is_chapter) {
            return Some(after(&chapter));
        }
        if let Some(arc) = nearest(manifest, path, is_arc) {
            return at_end(manifest, arc);
        }
    }
    match last_inside(manifest, &[], &is_arc) {
        Some(arc) => at_end(manifest, arc),
        None => at_end(manifest, Vec::new()),
    }
}

fn place_arc(manifest: &Manifest, selected: Option<&[usize]>) -> Option<Placement> {
    match selected.and_then(|path| nearest(manifest, path, is_arc)) {
        Some(arc) => Some(after(&arc)),
        None => at_end(manifest, Vec::new()),
    }
}

/// The kinds the menu of the container row `row` offers.
pub fn offered(manifest: &Manifest, row: &str) -> Vec<Kind> {
    [Kind::Scene, Kind::Chapter, Kind::Arc]
        .into_iter()
        .filter(|kind| place(manifest, *kind, &Origin::Row(row.to_owned())).is_some())
        .collect()
}

/// One write of a creation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Write {
    /// A new folder, never one that is there.
    Folder(PathBuf),
    /// A new file, never over one that is there.
    NewFile(PathBuf, String),
    /// A file replaced in one step: the manifest.
    Replace(PathBuf, String),
}

/// A creation worked out: its writes in order, and the manifest as it is
/// once they are all done.
#[derive(Debug, Clone, PartialEq)]
pub struct Creation {
    pub writes: Vec<Write>,
    pub manifest: Manifest,
    /// The id of the new scene or container.
    pub id: String,
    /// The id of the chapter made around a new scene in a project without
    /// containers.
    pub wrapper: Option<String>,
    /// The file of a new scene.
    pub scene_file: Option<PathBuf>,
}

/// Why a creation could not be worked out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlanError {
    /// That place is not offered.
    NoPlace,
    /// The target folder is reached through a link.
    Outside(PathBuf),
    /// The manifest could not be turned into text.
    Manifest(String),
}

/// The default words of each kind: what a scene is called without a
/// name, and the label word of a container.
fn label_of(kind: Kind) -> &'static str {
    match kind {
        Kind::Arc => ARC,
        _ => CHAPTER,
    }
}

/// A typed name as it is stored: one line, without white space at its ends.
/// `None` when nothing is left.
pub fn settled_name(typed: &str) -> Option<String> {
    let line = typed.replace("\r\n", " ").replace(['\r', '\n'], " ");
    let line = line.trim();
    (!line.is_empty()).then(|| line.to_owned())
}

/// Works out a creation of `kind` at `placement`, titled `title` (a
/// container with an empty title is unnamed). `used_ids` are ids in use
/// that the manifest does not list (the frontmatter ids of open scenes).
pub fn plan(
    root: &Path,
    manifest: &Manifest,
    placement: &Placement,
    kind: Kind,
    title: &str,
    used_ids: &HashSet<String>,
) -> Result<Creation, PlanError> {
    let mut ids: HashSet<String> = manifest.ids().into_iter().collect();
    ids.extend(used_ids.iter().cloned());
    let mut after = manifest.clone();
    let mut writes = Vec::new();

    let parent_folder = match placement.parent.as_slice() {
        [] => MANUSCRIPT_DIR.to_owned(),
        path => container_at(manifest, path)
            .ok_or(PlanError::NoPlace)?
            .folder
            .clone(),
    };
    let mut target_folder = parent_folder.clone();
    let mut parent = placement.parent.clone();
    let mut index = placement.index;
    let mut wrapper = None;

    if placement.wrap {
        let id = fresh_id("con", &ids);
        ids.insert(id.clone());
        let folder = claim_folder(root, manifest, &parent_folder, &container_stem("", CHAPTER))?;
        writes.push(Write::Folder(relative_path(root, &folder)));
        let chapter = Container::new(id.clone(), CHAPTER, "", folder.clone());
        children_mut(&mut after, &parent)
            .ok_or(PlanError::NoPlace)?
            .insert(index, Node::Container(chapter));
        parent.push(index);
        index = 0;
        target_folder = folder;
        wrapper = Some(id);
    }

    let (id, scene_file) = match kind {
        Kind::Scene => {
            let id = fresh_id("scn", &ids);
            let stem = safe_name(title);
            let name = claim_file(root, manifest, &target_folder, &stem)?;
            let path = format!("{target_folder}/{name}.md");
            let file = relative_path(root, &path);
            writes.push(Write::NewFile(file.clone(), scene_text(&id, title)?));
            children_mut(&mut after, &parent)
                .ok_or(PlanError::NoPlace)?
                .insert(
                    index,
                    Node::Scene(SceneEntry {
                        id: id.clone(),
                        path,
                        extra: Default::default(),
                    }),
                );
            (id, Some(file))
        }
        Kind::Chapter | Kind::Arc => {
            let id = fresh_id("con", &ids);
            let label = label_of(kind);
            let folder = claim_folder(
                root,
                manifest,
                &target_folder,
                &container_stem(title, label),
            )?;
            writes.push(Write::Folder(relative_path(root, &folder)));
            children_mut(&mut after, &parent)
                .ok_or(PlanError::NoPlace)?
                .insert(
                    index,
                    Node::Container(Container::new(id.clone(), label, title, folder)),
                );
            (id, None)
        }
    };
    let yaml = after
        .to_yaml()
        .map_err(|error| PlanError::Manifest(error.to_string()))?;
    writes.push(Write::Replace(
        root.join(STORY_DIR).join("manifest.yaml"),
        yaml,
    ));
    Ok(Creation {
        writes,
        manifest: after,
        id,
        wrapper,
        scene_file,
    })
}

/// The text of a new scene file: its id and title, the blank line after
/// them, and no body, as a save of the empty scene writes it.
pub fn scene_text(id: &str, title: &str) -> Result<String, PlanError> {
    let yaml = Frontmatter::new(SceneMeta {
        id: Some(id.to_owned()),
        title: Some(title.to_owned()),
        ..SceneMeta::default()
    })
    .to_yaml()
    .map_err(|error| PlanError::Manifest(error.to_string()))?;
    Ok(format!("---\n{yaml}---\n\n"))
}

/// The names in the folder `folder` (a manifest path) on disk, and the
/// manifest's own names directly in it, for files when `files` (stems of
/// `.md` files) or for everything.
fn names_in(
    root: &Path,
    manifest: &Manifest,
    folder: &str,
    files: bool,
) -> Result<Siblings, PlanError> {
    let on_disk = relative_path(root, folder);
    let mut names: Vec<String> = Vec::new();
    match reach(root, &on_disk) {
        Reach::Outside => return Err(PlanError::Outside(on_disk)),
        Reach::Missing => {}
        Reach::Inside => {
            for entry in std::fs::read_dir(&on_disk).into_iter().flatten().flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if files {
                    if let Some(stem) = md_stem(&name) {
                        names.push(stem.to_owned());
                    }
                } else {
                    names.push(name);
                }
            }
        }
    }
    manifest.visit(&mut |node| {
        let path = match node {
            Node::Scene(scene) if files => &scene.path,
            Node::Container(container) if !files => &container.folder,
            _ => return,
        };
        if let Some((parent, name)) = path.rsplit_once('/')
            && parent == folder
        {
            let name = if files {
                md_stem(name).unwrap_or(name)
            } else {
                name
            };
            names.push(name.to_owned());
        }
    });
    Ok(Siblings::of(names.iter().map(String::as_str)))
}

fn md_stem(name: &str) -> Option<&str> {
    let (stem, extension) = name.rsplit_once('.')?;
    extension.eq_ignore_ascii_case("md").then_some(stem)
}

fn claim_file(
    root: &Path,
    manifest: &Manifest,
    folder: &str,
    stem: &str,
) -> Result<String, PlanError> {
    Ok(names_in(root, manifest, folder, true)?.claim(stem))
}

/// A folder path for a new container named `stem` inside `parent`.
fn claim_folder(
    root: &Path,
    manifest: &Manifest,
    parent: &str,
    stem: &str,
) -> Result<String, PlanError> {
    let name = names_in(root, manifest, parent, false)?.claim(stem);
    Ok(format!("{parent}/{name}"))
}

/// How many containers stand at or above the node with `id`: a container
/// at the top is at level 1.
pub fn level_of(manifest: &Manifest, id: &str) -> Option<usize> {
    let path = path_of(manifest, id)?;
    Some(
        (1..=path.len())
            .filter(|end| container_at(manifest, &path[..*end]).is_some())
            .count(),
    )
}

#[cfg(test)]
mod tests;
