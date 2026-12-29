//! The crash journal: the unsaved text of each changed scene, kept in
//! `.story/recovery/` so that a program that stops loses nothing.
//!
//! - `live/<name>.json` holds the newest unsaved text of one scene while the
//!   program runs. It is written again as the scene changes and removed
//!   once the scene's file holds that text.
//! - At the next open, a live entry whose body differs from its file's is
//!   copied to a new `pending/` file that never replaces another one, and
//!   only then removed. A pending entry stays until the writer restores or
//!   discards it.
//! - A journal file this build cannot read is moved, byte for byte, into
//!   `corrupt/` and never deleted.
//!
//! Nothing here decides by a clock or a hash whether text may go: only a
//! live entry whose body equals its file's body, compared in full, is
//! removed without asking.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::frontmatter::split;
use crate::fs::{Reach, is_leftover_temp, reach};
use crate::gate::{GateError, WriteGate};
use crate::hash::hex16;
use crate::project::STORY_DIR;
use crate::text::normalize;

pub const LIVE: &str = "live";
pub const PENDING: &str = "pending";
pub const CORRUPT: &str = "corrupt";
const EXTENSION: &str = ".json";
/// The longest id that names its own file.
const LONGEST_NAME: usize = 64;

/// `.story/recovery` of the project in `root`.
pub fn recovery_dir(root: &Path) -> PathBuf {
    root.join(STORY_DIR).join("recovery")
}

/// One folder of the journal (`LIVE`, `PENDING`, `CORRUPT`, or `""` for
/// `.story/recovery` itself), when neither it nor any folder on the way to
/// it is a link. The only way the journal's functions reach their folders:
/// behind a link nothing is listed, read, written, moved or removed.
fn folder(root: &Path, gate: &WriteGate, name: &str) -> Result<PathBuf, GateError> {
    let recovery = recovery_dir(root);
    let folder = if name.is_empty() {
        recovery
    } else {
        recovery.join(name)
    };
    gate.check(&folder)?;
    if reach(root, &folder) == Reach::Outside {
        return Err(GateError::Outside { path: folder });
    }
    Ok(folder)
}

/// The name a scene's journal files start with: its id when the id is a
/// plain name (ASCII letters, digits, `_` and `-`, at most 64), otherwise
/// the hash of the id. The only place a journal file name is made from an
/// id, so two scenes never share one and no id ever becomes a path.
pub fn name_of(id: &str) -> String {
    let plain = !id.is_empty()
        && id.len() <= LONGEST_NAME
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    if plain {
        id.to_owned()
    } else {
        hex16(id.as_bytes())
    }
}

/// The live file of the scene `id`.
pub fn live_file(root: &Path, id: &str) -> PathBuf {
    recovery_dir(root)
        .join(LIVE)
        .join(format!("{}{EXTENSION}", name_of(id)))
}

/// One journal file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// The scene's id in the reading order.
    pub doc_id: String,
    /// The scene's file, from the project folder with `/`. Only compared
    /// with the project's own paths; never opened.
    pub path: String,
    /// When the text was written, for the name and the order shown only.
    pub written_at: String,
    /// The hash of the file's text the scene was read or last saved with.
    pub base_hash: String,
    /// The whole file as it would be saved.
    pub text: String,
    pub text_hash: String,
}

/// Why a journal file cannot be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Damage {
    NotText,
    /// Not JSON, or a field missing or of the wrong kind: also a file cut
    /// off while it was written.
    NotAnEntry,
    /// The text is not the text the file says it holds.
    HashMismatch,
    /// The file's name is not the name its id gives.
    WrongName,
}

impl Damage {
    /// The reason as a log line says it.
    pub fn reason(self) -> &'static str {
        match self {
            Damage::NotText => "not text",
            Damage::NotAnEntry => "cut off or not a recovery entry",
            Damage::HashMismatch => "its text does not match its hash",
            Damage::WrongName => "its name does not match its scene",
        }
    }
}

impl Entry {
    /// An entry for the scene `doc_id` holding `text`, written now.
    pub fn new(doc_id: &str, path: &str, text: String, base_hash: String) -> Self {
        Self {
            doc_id: doc_id.to_owned(),
            path: path.to_owned(),
            written_at: jiff::Timestamp::now().to_string(),
            base_hash,
            text_hash: hex16(text.as_bytes()),
            text,
        }
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("an entry of plain strings always serializes")
    }

    /// Reads the journal file named `file_name` from its bytes.
    pub fn parse(file_name: &str, bytes: &[u8]) -> Result<Self, Damage> {
        let text = std::str::from_utf8(bytes).map_err(|_| Damage::NotText)?;
        let entry: Entry = serde_json::from_str(text).map_err(|_| Damage::NotAnEntry)?;
        if entry.written_at.parse::<jiff::Timestamp>().is_err() {
            return Err(Damage::NotAnEntry);
        }
        if hex16(entry.text.as_bytes()) != entry.text_hash {
            return Err(Damage::HashMismatch);
        }
        if stem_of_file(file_name) != Some(name_of(&entry.doc_id).as_str()) {
            return Err(Damage::WrongName);
        }
        Ok(entry)
    }

    /// The body of the entry's text.
    pub fn body(&self) -> String {
        body_of(&self.text)
    }

    /// The name of the entry's pending file; `round` above 1 adds `-round`
    /// for a name already taken by another text.
    pub fn pending_name(&self, round: u32) -> String {
        let time = self
            .written_at
            .parse::<jiff::Timestamp>()
            .map(|time| time.strftime("%Y%m%dT%H%M%SZ").to_string())
            .unwrap_or_else(|_| "0".to_owned());
        let hash8 = &self.text_hash[..8.min(self.text_hash.len())];
        let more = if round > 1 {
            format!("-{round}")
        } else {
            String::new()
        };
        format!("{}_{time}_{hash8}{more}{EXTENSION}", name_of(&self.doc_id))
    }
}

/// The scene name a journal file's name starts with: `<name>.json` for a
/// live file, `<name>_<time>_<hash8>[-n].json` for a pending one.
fn stem_of_file(file_name: &str) -> Option<&str> {
    let stem = file_name.strip_suffix(EXTENSION)?;
    let mut parts = stem.rsplitn(3, '_');
    let (last, time, name) = (parts.next()?, parts.next(), parts.next());
    match (time, name) {
        (Some(time), Some(name))
            if time.ends_with('Z')
                && last.len() >= 8
                && last[..8].bytes().all(|b| b.is_ascii_hexdigit()) =>
        {
            Some(name)
        }
        _ => Some(stem),
    }
}

/// The body of a scene file's text: after its front matter, line ends made
/// plain, without the blank lines before the first text. A text whose front
/// matter cannot be read is all body.
pub fn body_of(text: &str) -> String {
    let text = normalize(text);
    let body = match split(&text) {
        Ok(parts) => parts.body,
        Err(_) => &text,
    };
    body.trim_start_matches('\n').to_owned()
}

/// A scene of the project as promotion needs it.
#[derive(Debug, Clone)]
pub struct SceneOnDisk {
    pub id: String,
    /// From the project folder, with `/`.
    pub path: String,
    /// The file's text, when it could be read.
    pub file: Option<String>,
}

/// A pending entry offered to the writer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offered {
    pub file: PathBuf,
    pub entry: Entry,
}

/// A journal file that could not be read and was moved aside.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Quarantined {
    pub from: PathBuf,
    /// Where it went; `None` when it could not be moved and stays.
    pub to: Option<PathBuf>,
    pub damage: Damage,
    /// The scene name its file name starts with.
    pub name: String,
}

/// What the journal held at open.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Promotion {
    /// Every pending entry, the newest first, ties by file name.
    pub offered: Vec<Offered>,
    pub damaged: Vec<Quarantined>,
}

/// The scene an entry belongs to: by id first, then by its path.
pub fn scene_of<'a>(entry: &Entry, scenes: &'a [SceneOnDisk]) -> Option<&'a SceneOnDisk> {
    scenes
        .iter()
        .find(|scene| scene.id == entry.doc_id)
        .or_else(|| scenes.iter().find(|scene| scene.path == entry.path))
}

/// Turns what a stopped program left in `live/` into pending entries, moves
/// damaged files to `corrupt/`, and lists the pending entries. Runs at open,
/// with the project's lock held. Behind a link nothing is read.
pub fn promote(root: &Path, gate: &WriteGate, scenes: &[SceneOnDisk]) -> Promotion {
    promote_with(root, gate, scenes, |scene| scene.file.clone())
}

/// [`promote`], with the text of a scene's file read by `read` only when an
/// entry asks for it.
pub fn promote_with(
    root: &Path,
    gate: &WriteGate,
    scenes: &[SceneOnDisk],
    read: impl Fn(&SceneOnDisk) -> Option<String>,
) -> Promotion {
    let mut promotion = Promotion::default();
    if folder(root, gate, "").is_err() || !recovery_dir(root).is_dir() {
        return promotion;
    }
    for (path, name) in entries_in(root, gate, LIVE) {
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) => {
                eprintln!("estel: {} could not be read: {error}", path.display());
                continue;
            }
        };
        let entry = match Entry::parse(&name, &bytes) {
            Ok(entry) => entry,
            Err(damage) => {
                promotion
                    .damaged
                    .push(quarantine(root, gate, &path, &name, damage));
                continue;
            }
        };
        let disk = scene_of(&entry, scenes)
            .and_then(&read)
            .map(|text| body_of(&text))
            .unwrap_or_default();
        let result = if disk == entry.body() {
            gate.remove(&path)
        } else {
            make_pending(root, gate, &entry).and_then(|()| gate.remove(&path))
        };
        if let Err(error) = result {
            eprintln!("estel: {error}");
        }
    }
    for (path, name) in entries_in(root, gate, PENDING) {
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) => {
                eprintln!("estel: {} could not be read: {error}", path.display());
                continue;
            }
        };
        match Entry::parse(&name, &bytes) {
            Ok(entry) => promotion.offered.push(Offered { file: path, entry }),
            Err(damage) => promotion
                .damaged
                .push(quarantine(root, gate, &path, &name, damage)),
        }
    }
    promotion.offered.sort_by(|a, b| {
        let time = |o: &Offered| o.entry.written_at.parse::<jiff::Timestamp>().ok();
        time(b).cmp(&time(a)).then_with(|| a.file.cmp(&b.file))
    });
    promotion
}

/// The journal files in the journal folder `name`, with their names:
/// `.json` files only. Leftover temporary files of a stopped write are
/// removed; every other file is left alone.
fn entries_in(root: &Path, gate: &WriteGate, name: &str) -> Vec<(PathBuf, String)> {
    let Ok(folder) = folder(root, gate, name) else {
        return Vec::new();
    };
    let Ok(listing) = std::fs::read_dir(&folder) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for item in listing.flatten() {
        let Ok(kind) = item.file_type() else {
            continue;
        };
        let Some(name) = item.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if !kind.is_file() {
            continue;
        }
        if is_leftover_temp(&name) {
            let _ = gate.remove(&item.path());
        } else if name.ends_with(EXTENSION) {
            found.push((item.path(), name));
        }
    }
    found.sort();
    found
}

/// Writes `entry` as a new pending file. Done when a pending file of its
/// name already holds the same text (a promotion stopped before it removed
/// its live entry); a name taken by another text gets `-2`, `-3`.
fn make_pending(root: &Path, gate: &WriteGate, entry: &Entry) -> Result<(), GateError> {
    let pending = folder(root, gate, PENDING)?;
    gate.make_folders(&pending)?;
    let json = entry.to_json();
    for round in 1.. {
        let target = pending.join(entry.pending_name(round));
        match std::fs::read(&target) {
            Ok(there) => {
                let name = entry.pending_name(round);
                if Entry::parse(&name, &there).is_ok_and(|twin| twin.text == entry.text) {
                    return Ok(());
                }
            }
            Err(_) => match gate.write_new(&target, &json) {
                Ok(()) => return Ok(()),
                Err(GateError::File(error)) if crate::fs::already_there(&error) => {}
                Err(error) => return Err(error),
            },
        }
    }
    unreachable!("the rounds never end")
}

/// Moves the damaged journal file at `from` into `corrupt/`, byte for byte
/// and never over another file; a file of that name with the same bytes
/// means a move stopped halfway, and only `from` is removed.
fn quarantine(
    root: &Path,
    gate: &WriteGate,
    from: &Path,
    name: &str,
    damage: Damage,
) -> Quarantined {
    let stem = name.strip_suffix(EXTENSION).unwrap_or(name);
    let scene = stem_of_file(name).unwrap_or(stem).to_owned();
    let moved = (|| -> Result<PathBuf, GateError> {
        let corrupt = folder(root, gate, CORRUPT)?;
        gate.make_folders(&corrupt)?;
        let bytes = std::fs::read(from).map_err(|source| crate::fs::FileError::Read {
            path: from.to_path_buf(),
            source,
        })?;
        for round in 1u32.. {
            let target = if round == 1 {
                corrupt.join(name)
            } else {
                corrupt.join(format!("{stem} ({round}){EXTENSION}"))
            };
            match std::fs::read(&target) {
                // A move stopped halfway: only the original goes.
                Ok(there) if there == bytes => {
                    gate.remove(from)?;
                    return Ok(target);
                }
                Ok(_) => continue,
                Err(_) => match gate.link_new(from, &target) {
                    Ok(()) => {
                        gate.remove(from)?;
                        return Ok(target);
                    }
                    Err(GateError::File(error)) if crate::fs::already_there(&error) => continue,
                    Err(error) => return Err(error),
                },
            }
        }
        unreachable!("the rounds never end")
    })();
    let to = match moved {
        Ok(to) => Some(to),
        Err(error) => {
            eprintln!("estel: {error}");
            None
        }
    };
    Quarantined {
        from: from.to_path_buf(),
        to,
        damage,
        name: scene,
    }
}

/// Writes `entry` as the live file of its scene.
pub fn write_live(root: &Path, gate: &WriteGate, entry: &Entry) -> Result<(), GateError> {
    let live = folder(root, gate, LIVE)?;
    gate.make_folders(&live)?;
    gate.write(&live_file(root, &entry.doc_id), entry.to_json())
}

/// Removes the live file of the scene `id`.
pub fn clear_live(root: &Path, gate: &WriteGate, id: &str) -> Result<(), GateError> {
    folder(root, gate, LIVE)?;
    let file = live_file(root, id);
    if std::fs::symlink_metadata(&file).is_err() {
        return Ok(());
    }
    gate.remove(&file)
}

/// Removes one pending entry: Restore and Discard.
pub fn remove_pending(root: &Path, gate: &WriteGate, file: &Path) -> Result<(), GateError> {
    let pending = folder(root, gate, PENDING)?;
    if file.parent() != Some(pending.as_path()) {
        return Err(GateError::Outside {
            path: file.to_path_buf(),
        });
    }
    gate.remove(file)
}

/// The time of day of `when` on this computer's clock, as “18:51”.
pub fn clock(when: jiff::Timestamp) -> String {
    when.to_zoned_datetime(jiff::tz::TimeZone::system())
        .strftime("%H:%M")
        .to_string()
}

/// When an entry was written, on this computer's clock.
pub fn written_clock(entry: &Entry) -> Option<String> {
    entry.written_at.parse().ok().map(clock)
}

/// When the file at `path` was last written, on this computer's clock.
pub fn file_clock(path: &Path) -> Option<String> {
    let modified = std::fs::metadata(path).ok()?.modified().ok()?;
    jiff::Timestamp::try_from(modified).ok().map(clock)
}
