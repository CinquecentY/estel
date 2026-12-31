//! `config.yaml`, the settings that belong to the program rather than to a
//! project: the size and place of the window, where the last new project was
//! made, and the writer's Global Defaults.
//!
//! Every key Estel does not know is kept. A file that cannot be read is left
//! where it is until Estel first writes the file again; just before that
//! write, a copy of it is kept beside it ([`keep_damaged_copy`]).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::fs::{FileError, read_text, write_atomic, write_new};
use crate::manifest::Extra;
use crate::settings::SettingsMap;

/// The name of the file in the config folder.
pub const FILE_NAME: &str = "config.yaml";

/// The smallest window Estel opens or restores, in logical pixels.
pub const MIN_WIDTH: f32 = 1024.0;
pub const MIN_HEIGHT: f32 = 680.0;

/// The size of the window on a first start, before it is fitted to the screen.
pub const FIRST_WIDTH: f32 = 1440.0;
pub const FIRST_HEIGHT: f32 = 900.0;

/// The folder the system gives Estel for its settings, when it gives one.
pub fn system_folder() -> Option<PathBuf> {
    directories::ProjectDirs::from("", "", "Estel").map(|dirs| dirs.config_dir().to_path_buf())
}

/// The folder the program people use keeps its log in: `logs` in the
/// system's folder for the program's local data.
pub fn system_log_folder() -> Option<PathBuf> {
    directories::ProjectDirs::from("", "", "Estel").map(|dirs| dirs.data_local_dir().join("logs"))
}

/// The system's Documents folder, when it has one.
pub fn documents_folder() -> Option<PathBuf> {
    directories::UserDirs::new().and_then(|dirs| dirs.document_dir().map(Path::to_path_buf))
}

/// What `config.yaml` holds.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct GlobalConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window: Option<WindowPlace>,
    /// The folder the last new project was made in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_parent_folder: Option<PathBuf>,
    /// The Global Defaults the writer changed; a key not here has its
    /// default value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings: Option<SettingsMap>,
    /// The ids of the commands last run from the Command Palette, newest
    /// first; ids a build does not know stay in the list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recent_commands: Option<Vec<String>>,
    /// How the launcher shows recent projects: `tiles`, or rows for any
    /// other value. Kept as written, so a value a build does not know
    /// never makes the file unreadable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub launcher_view_mode: Option<String>,
    /// The place in the splash pool of the line the launcher showed last.
    /// A value that is not a whole number is none.
    #[serde(
        default,
        deserialize_with = "whole_or_none",
        skip_serializing_if = "Option::is_none"
    )]
    pub last_splash_index: Option<i64>,
    /// Whether the launcher has been shown once. A value that is not true
    /// or false is none.
    #[serde(
        default,
        deserialize_with = "yes_no_or_none",
        skip_serializing_if = "Option::is_none"
    )]
    pub first_launch_completed: Option<bool>,
    #[serde(flatten)]
    pub extra: Extra,
}

fn whole_or_none<'de, D: serde::Deserializer<'de>>(value: D) -> Result<Option<i64>, D::Error> {
    Ok(serde_json::Value::deserialize(value)?.as_i64())
}

fn yes_no_or_none<'de, D: serde::Deserializer<'de>>(value: D) -> Result<Option<bool>, D::Error> {
    Ok(serde_json::Value::deserialize(value)?.as_bool())
}

/// How many command ids `recent_commands` keeps.
pub const RECENT_KEPT: usize = 16;

/// `list` with `id` first, its earlier place removed, and at most
/// [`RECENT_KEPT`] ids.
pub fn remember(list: &[String], id: &str) -> Vec<String> {
    std::iter::once(id.to_owned())
        .chain(list.iter().filter(|each| *each != id).cloned())
        .take(RECENT_KEPT)
        .collect()
}

/// Where the window was and how big, in logical pixels on the screen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WindowPlace {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub maximized: bool,
    #[serde(flatten)]
    pub extra: Extra,
}

impl WindowPlace {
    /// A place with no other keys.
    pub fn new(x: f32, y: f32, width: f32, height: f32, maximized: bool) -> Self {
        Self {
            x,
            y,
            width,
            height,
            maximized,
            extra: Extra::new(),
        }
    }
}

/// The result of reading `config.yaml`. It is made once for each read of
/// the file, so its size does not matter.
#[derive(Debug)]
#[allow(clippy::large_enum_variant)]
pub enum Read {
    /// The file was read.
    Readable(GlobalConfig),
    /// There is no file yet.
    Missing,
    /// The file exists but is not a config Estel can read. It must be left
    /// as it is.
    Unreadable(String),
}

impl GlobalConfig {
    /// Reads `path`.
    pub fn read(path: &Path) -> Read {
        match std::fs::metadata(path) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Read::Missing,
            _ => {}
        }
        let text = match read_text(path) {
            Ok(text) => text,
            Err(error) => return Read::Unreadable(error.to_string()),
        };
        if text.trim().is_empty() {
            return Read::Readable(Self::default());
        }
        match serde_saphyr::from_str::<Self>(&text) {
            Ok(config) if config.window.as_ref().is_none_or(WindowPlace::is_real) => {
                Read::Readable(config)
            }
            Ok(_) => Read::Unreadable(format!(
                "{} holds a window that is not a rectangle",
                path.display()
            )),
            Err(error) => Read::Unreadable(format!("{}: {error}", path.display())),
        }
    }

    /// Writes the config to `path` in one step, making its folder first.
    pub fn write(&self, path: &Path) -> Result<(), FileError> {
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder).map_err(|source| FileError::Write {
                path: path.to_path_buf(),
                source,
            })?;
        }
        let text = serde_saphyr::to_string(self).map_err(|error| FileError::Write {
            path: path.to_path_buf(),
            source: std::io::Error::other(error.to_string()),
        })?;
        write_atomic(path, &text)
    }
}

/// The name of the first copy of a `config.yaml` that could not be read.
pub const DAMAGED_COPY: &str = "config.damaged.yaml";

/// The name of the `n`th copy: `config.damaged.yaml`, then
/// `config.damaged (2).yaml` and so on.
pub fn damaged_copy_name(n: u32) -> String {
    if n <= 1 {
        DAMAGED_COPY.to_owned()
    } else {
        format!("config.damaged ({n}).yaml")
    }
}

/// Keeps a copy of the file at `path`, which could not be read, beside it,
/// before Estel writes a new one there. The copy is a new file, never one
/// written over an earlier copy; when a copy with the same bytes is already
/// there no other is made. Returns the copy's path. When the file cannot be
/// read at all, or no copy can be made, nothing is made and the error says
/// why: the new file must not be written then.
pub fn keep_damaged_copy(path: &Path) -> Result<PathBuf, FileError> {
    let bytes = std::fs::read(path).map_err(|source| FileError::Read {
        path: path.to_path_buf(),
        source,
    })?;
    let folder = path.parent().unwrap_or(Path::new("."));
    for n in 1..=1000 {
        let copy = folder.join(damaged_copy_name(n));
        match std::fs::read(&copy) {
            Ok(existing) if existing == bytes => return Ok(copy),
            Ok(_) => continue,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                match write_new(&copy, &bytes) {
                    Ok(()) => return Ok(copy),
                    Err(error) if crate::fs::already_there(&error) => continue,
                    Err(error) => return Err(error),
                }
            }
            Err(_) => continue,
        }
    }
    Err(FileError::Write {
        path: folder.join(DAMAGED_COPY),
        source: std::io::Error::other("too many copies of a damaged config.yaml"),
    })
}

impl WindowPlace {
    /// Whether every number is finite and the size is above nothing.
    pub fn is_real(&self) -> bool {
        [self.x, self.y, self.width, self.height]
            .iter()
            .all(|n| n.is_finite())
            && self.width > 0.0
            && self.height > 0.0
    }
}

/// A rectangle on the screen, in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Rect {
    fn overlap(&self, other: &Rect) -> f32 {
        let width = (self.x + self.width).min(other.x + other.width) - self.x.max(other.x);
        let height = (self.y + self.height).min(other.y + other.height) - self.y.max(other.y);
        width.max(0.0) * height.max(0.0)
    }
}

/// Where the window opens: `saved` (the last place, if any) on one of
/// `displays` (the visible area of each present display); `primary` is the
/// visible area of the primary display. A saved place goes onto the display
/// it overlaps most, or onto the primary display when it overlaps none. Its
/// size is cut to that display, then raised to the minimum, so the minimum
/// wins on a display smaller than it; then it is moved to lie inside the
/// display, with its corner at the display's corner when it is still larger.
/// Without a saved place the window is the first size, fitted to the primary
/// display and centred on it.
pub fn place_on(saved: Option<&WindowPlace>, displays: &[Rect], primary: Rect) -> Rect {
    let Some(saved) = saved.filter(|place| place.is_real()) else {
        let width = FIRST_WIDTH.min(primary.width).max(MIN_WIDTH);
        let height = FIRST_HEIGHT.min(primary.height).max(MIN_HEIGHT);
        return Rect {
            x: primary.x + ((primary.width - width) / 2.0).max(0.0),
            y: primary.y + ((primary.height - height) / 2.0).max(0.0),
            width,
            height,
        };
    };
    let as_saved = Rect {
        x: saved.x,
        y: saved.y,
        width: saved.width,
        height: saved.height,
    };
    let display = displays
        .iter()
        .map(|display| (as_saved.overlap(display), *display))
        .filter(|(overlap, _)| *overlap > 0.0)
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map_or(primary, |(_, display)| display);
    let wanted = Rect {
        width: saved.width.min(display.width).max(MIN_WIDTH),
        height: saved.height.min(display.height).max(MIN_HEIGHT),
        ..as_saved
    };
    let fit = |start: f32, length: f32, area_start: f32, area_length: f32| {
        start.min(area_start + area_length - length).max(area_start)
    };
    Rect {
        x: fit(wanted.x, wanted.width, display.x, display.width),
        y: fit(wanted.y, wanted.height, display.y, display.height),
        ..wanted
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_launch_keys_read_leniently_and_never_damage_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.yaml");
        for (text, index, done) in [
            (
                "last_splash_index: 7\nfirst_launch_completed: true\n",
                Some(7),
                Some(true),
            ),
            (
                "last_splash_index: -3\nfirst_launch_completed: false\n",
                Some(-3),
                Some(false),
            ),
            (
                "last_splash_index: seven\nfirst_launch_completed: 3\n",
                None,
                None,
            ),
            (
                "last_splash_index: [1]\nfirst_launch_completed: {a: 1}\n",
                None,
                None,
            ),
            ("last_splash_index: 2.5\n", None, None),
            ("future_key: 1\n", None, None),
        ] {
            std::fs::write(&path, text).unwrap();
            let Read::Readable(config) = GlobalConfig::read(&path) else {
                panic!("readable: {text}");
            };
            assert_eq!(config.last_splash_index, index, "{text}");
            assert_eq!(config.first_launch_completed, done, "{text}");
        }
        std::fs::write(&path, "future_key: 1\n").unwrap();
        let Read::Readable(mut config) = GlobalConfig::read(&path) else {
            panic!("readable");
        };
        config.last_splash_index = Some(4);
        config.first_launch_completed = Some(true);
        config.write(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        for line in [
            "future_key: 1",
            "last_splash_index: 4",
            "first_launch_completed: true",
        ] {
            assert!(text.contains(line), "{text}");
        }
    }

    #[test]
    fn recent_commands_round_trip_beside_keys_estel_does_not_know() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.yaml");
        std::fs::write(
            &path,
            "future_key: 3\nrecent_commands:\n  - save-now\n  - from-a-later-build\n",
        )
        .unwrap();
        let Read::Readable(mut config) = GlobalConfig::read(&path) else {
            panic!("readable");
        };
        assert_eq!(
            config.recent_commands.as_deref(),
            Some(&["save-now".to_owned(), "from-a-later-build".to_owned()][..])
        );
        config.recent_commands = Some(remember(
            config.recent_commands.as_deref().unwrap_or_default(),
            "bold",
        ));
        config.write(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("future_key: 3"), "{text}");
        let Read::Readable(again) = GlobalConfig::read(&path) else {
            panic!("readable");
        };
        assert_eq!(
            again.recent_commands.unwrap(),
            ["bold", "save-now", "from-a-later-build"]
        );
    }

    #[test]
    fn recent_commands_that_are_not_a_list_of_names_damage_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.yaml");
        for text in [
            "recent_commands: 5\n",
            "recent_commands:\n  save: now\n",
            "recent_commands:\n  - save-now\n  - [1, 2]\n",
        ] {
            std::fs::write(&path, text).unwrap();
            assert!(
                matches!(GlobalConfig::read(&path), Read::Unreadable(_)),
                "{text}"
            );
        }
    }

    #[test]
    fn remembering_a_command_puts_it_first_once_and_keeps_sixteen() {
        let list: Vec<String> = (0..20).map(|n| format!("c{n}")).collect();
        let kept = remember(&list, "c5");
        assert_eq!(kept.len(), RECENT_KEPT);
        assert_eq!(kept[0], "c5");
        assert_eq!(kept.iter().filter(|id| *id == "c5").count(), 1);
        assert_eq!(kept[1], "c0");
        assert_eq!(remember(&[], "save-now"), ["save-now"]);
        let unknown = vec!["later-build".to_owned()];
        assert_eq!(remember(&unknown, "bold"), ["bold", "later-build"]);
    }

    const SCREEN: Rect = Rect {
        x: 0.0,
        y: 0.0,
        width: 1920.0,
        height: 1040.0,
    };
    const RIGHT: Rect = Rect {
        x: 1920.0,
        y: 0.0,
        width: 2560.0,
        height: 1400.0,
    };

    fn place(x: f32, y: f32, width: f32, height: f32) -> WindowPlace {
        WindowPlace::new(x, y, width, height, false)
    }

    #[test]
    fn a_first_start_is_1440_by_900_in_the_middle_of_the_primary_display() {
        let rect = place_on(None, &[SCREEN], SCREEN);
        assert_eq!(
            rect,
            Rect {
                x: 240.0,
                y: 70.0,
                width: 1440.0,
                height: 900.0
            }
        );
    }

    #[test]
    fn a_first_start_on_a_small_display_shrinks_but_not_below_the_minimum() {
        let laptop = Rect {
            x: 0.0,
            y: 0.0,
            width: 1280.0,
            height: 760.0,
        };
        let rect = place_on(None, &[laptop], laptop);
        assert_eq!((rect.width, rect.height), (1280.0, 760.0));
        let tiny = Rect {
            x: 0.0,
            y: 0.0,
            width: 800.0,
            height: 600.0,
        };
        let rect = place_on(None, &[tiny], tiny);
        assert_eq!(
            (rect.x, rect.y, rect.width, rect.height),
            (0.0, 0.0, 1024.0, 680.0)
        );
    }

    #[test]
    fn a_place_that_fits_comes_back_exactly() {
        let saved = place(100.0, 50.0, 1200.0, 800.0);
        let rect = place_on(Some(&saved), &[SCREEN, RIGHT], SCREEN);
        assert_eq!(
            (rect.x, rect.y, rect.width, rect.height),
            (100.0, 50.0, 1200.0, 800.0)
        );
        let saved = place(2000.0, 100.0, 1600.0, 1000.0);
        let rect = place_on(Some(&saved), &[SCREEN, RIGHT], SCREEN);
        assert_eq!((rect.x, rect.y), (2000.0, 100.0));
    }

    #[test]
    fn a_place_on_a_display_that_is_gone_moves_onto_the_primary_display() {
        let saved = place(2400.0, 300.0, 1200.0, 800.0);
        let rect = place_on(Some(&saved), &[SCREEN], SCREEN);
        assert_eq!(
            (rect.x, rect.y, rect.width, rect.height),
            (720.0, 240.0, 1200.0, 800.0)
        );
    }

    #[test]
    fn a_place_half_off_the_display_is_moved_inside_it() {
        let saved = place(-300.0, 600.0, 1200.0, 800.0);
        let rect = place_on(Some(&saved), &[SCREEN], SCREEN);
        assert_eq!((rect.x, rect.y), (0.0, 240.0));
    }

    #[test]
    fn a_saved_size_below_the_minimum_grows_to_it() {
        let saved = place(10.0, 10.0, 300.0, 200.0);
        let rect = place_on(Some(&saved), &[SCREEN], SCREEN);
        assert_eq!((rect.width, rect.height), (1024.0, 680.0));
    }

    #[test]
    fn on_a_display_smaller_than_the_minimum_the_minimum_wins_at_the_corner() {
        let small = Rect {
            x: 0.0,
            y: 0.0,
            width: 900.0,
            height: 600.0,
        };
        let saved = place(50.0, 50.0, 1000.0, 700.0);
        let rect = place_on(Some(&saved), &[small], small);
        assert_eq!(
            (rect.x, rect.y, rect.width, rect.height),
            (0.0, 0.0, 1024.0, 680.0)
        );
    }

    #[test]
    fn a_saved_window_larger_than_its_display_shrinks_to_fit_it() {
        let saved = place(100.0, 100.0, 3000.0, 1800.0);
        let rect = place_on(Some(&saved), &[SCREEN], SCREEN);
        assert_eq!(
            (rect.x, rect.y, rect.width, rect.height),
            (0.0, 0.0, 1920.0, 1040.0)
        );
    }

    #[test]
    fn a_saved_window_too_tall_only_shrinks_its_height_and_keeps_its_x() {
        let saved = place(100.0, 100.0, 1200.0, 1800.0);
        let rect = place_on(Some(&saved), &[SCREEN], SCREEN);
        assert_eq!(
            (rect.x, rect.y, rect.width, rect.height),
            (100.0, 0.0, 1200.0, 1040.0)
        );
    }

    #[test]
    fn a_second_display_left_of_the_primary_keeps_its_places() {
        let left = Rect {
            x: -1920.0,
            y: 0.0,
            width: 1920.0,
            height: 1080.0,
        };
        let saved = place(-1500.0, 100.0, 1200.0, 800.0);
        let rect = place_on(Some(&saved), &[SCREEN, left], SCREEN);
        assert_eq!(
            (rect.x, rect.y, rect.width, rect.height),
            (-1500.0, 100.0, 1200.0, 800.0)
        );
        // Half off its left edge, it moves inside that display.
        let saved = place(-2300.0, 100.0, 1200.0, 800.0);
        let rect = place_on(Some(&saved), &[SCREEN, left], SCREEN);
        assert_eq!((rect.x, rect.y), (-1920.0, 100.0));
    }

    #[test]
    fn a_saved_window_as_large_as_its_display_keeps_its_size() {
        let saved = place(0.0, 0.0, 1920.0, 1040.0);
        let rect = place_on(Some(&saved), &[SCREEN], SCREEN);
        assert_eq!(
            (rect.x, rect.y, rect.width, rect.height),
            (0.0, 0.0, 1920.0, 1040.0)
        );
    }

    #[test]
    fn a_place_that_is_not_a_rectangle_counts_as_none() {
        let saved = place(f32::NAN, 0.0, 1200.0, 800.0);
        assert_eq!(
            place_on(Some(&saved), &[SCREEN], SCREEN),
            place_on(None, &[SCREEN], SCREEN)
        );
    }

    #[test]
    fn the_window_and_every_unknown_key_survive_a_write() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("nested").join(FILE_NAME);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "theme: sepia-dark\nwindow:\n  x: 1\n  y: 2\n  width: 1300\n  height: 700\n  maximized: true\n  snapped: left\n").unwrap();
        let Read::Readable(mut config) = GlobalConfig::read(&path) else {
            panic!("the file reads");
        };
        let window = config.window.as_mut().expect("a window");
        assert_eq!(
            (window.x, window.y, window.width, window.height),
            (1.0, 2.0, 1300.0, 700.0)
        );
        assert!(window.maximized);
        (window.x, window.y, window.width, window.height) = (5.0, 6.0, 1400.0, 900.0);
        window.maximized = false;
        config.write(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("theme: sepia-dark"), "{text}");
        let Read::Readable(again) = GlobalConfig::read(&path) else {
            panic!("the file reads");
        };
        let window = again.window.expect("a window");
        assert_eq!(
            (window.x, window.y, window.width, window.height),
            (5.0, 6.0, 1400.0, 900.0)
        );
        assert_eq!(window.extra["snapped"], serde_json::json!("left"));
        assert_eq!(again.extra["theme"], serde_json::json!("sepia-dark"));
        assert!(!text.contains("version"));
    }

    #[test]
    fn a_missing_file_is_missing_and_a_write_makes_its_folder() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("Estel").join("config").join(FILE_NAME);
        assert!(matches!(GlobalConfig::read(&path), Read::Missing));
        let config = GlobalConfig {
            window: Some(place(1.0, 2.0, 1100.0, 700.0)),
            ..GlobalConfig::default()
        };
        config.write(&path).unwrap();
        assert!(matches!(GlobalConfig::read(&path), Read::Readable(read) if read == config));
    }

    #[test]
    fn a_file_that_is_not_a_config_is_unreadable() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(FILE_NAME);
        for text in [
            "window: [1, 2]\n",
            "- a list\n",
            "window:\n  x: 1\n  y: 2\n  width: wide\n  height: 3\n  maximized: false\n",
            "window:\n  x: 1\n  y: 2\n  width: -5\n  height: 3\n  maximized: false\n",
        ] {
            std::fs::write(&path, text).unwrap();
            assert!(
                matches!(GlobalConfig::read(&path), Read::Unreadable(_)),
                "{text}"
            );
        }
        std::fs::write(&path, [0xff_u8, 0xfe]).unwrap();
        assert!(matches!(GlobalConfig::read(&path), Read::Unreadable(_)));
    }

    #[test]
    fn the_settings_and_their_unknown_keys_survive_a_write_with_no_version_key() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(FILE_NAME);
        std::fs::write(
            &path,
            "settings:\n  font_size: 40\n  sky: blue\n  formatting_toolbar: off\nother: 1\n",
        )
        .unwrap();
        let Read::Readable(config) = GlobalConfig::read(&path) else {
            panic!("a number out of range does not damage the file");
        };
        let settings = config.settings.clone().expect("settings");
        assert_eq!(
            settings.get(crate::settings::Key::FontSize),
            Some(&crate::settings::Value::Number(28.0))
        );
        config.write(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        for kept in [
            "font_size: 28",
            "sky: blue",
            "formatting_toolbar: \"off\"",
            "other: 1",
        ] {
            assert!(text.contains(kept), "{kept} in {text}");
        }
        assert!(!text.contains("version"), "{text}");
    }

    #[test]
    fn a_setting_of_the_wrong_kind_makes_the_whole_file_unreadable() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(FILE_NAME);
        for text in [
            "settings:\n  theme: neon\n",
            "settings:\n  font_size: big\n",
            "settings:\n  font_size: .nan\n",
            "settings: [1]\n",
            "window:\n  x: 1\n  y: 2\n  width: 1100\n  height: 700\n  maximized: false\nsettings:\n  smart_typography: maybe\n",
        ] {
            std::fs::write(&path, text).unwrap();
            assert!(
                matches!(GlobalConfig::read(&path), Read::Unreadable(_)),
                "{text}"
            );
        }
    }

    #[test]
    fn a_damaged_file_is_copied_once_beside_itself_and_never_over_an_earlier_copy() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(FILE_NAME);
        std::fs::write(&path, "settings: [first]\n").unwrap();
        let first = keep_damaged_copy(&path).unwrap();
        assert_eq!(first, folder.path().join("config.damaged.yaml"));
        // The same bytes again: no second copy.
        assert_eq!(keep_damaged_copy(&path).unwrap(), first);
        // Other damaged bytes: the next free name; the first copy stays.
        std::fs::write(&path, "settings: [second]\n").unwrap();
        let second = keep_damaged_copy(&path).unwrap();
        assert_eq!(second, folder.path().join("config.damaged (2).yaml"));
        assert_eq!(
            std::fs::read_to_string(&first).unwrap(),
            "settings: [first]\n"
        );
        assert_eq!(
            std::fs::read_to_string(&second).unwrap(),
            "settings: [second]\n"
        );
        // The damaged file itself is never touched by the copy.
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "settings: [second]\n"
        );
        // A file that cannot be read makes no copy.
        let gone = folder.path().join("missing").join(FILE_NAME);
        assert!(keep_damaged_copy(&gone).is_err());
    }

    #[test]
    fn the_system_folder_ends_in_estels_own_folder() {
        let folder = system_folder().expect("a home folder");
        let text = folder.to_string_lossy().to_lowercase();
        assert!(text.contains("estel"), "{text}");
    }
}
