//! The program's `config.yaml`, as one window holds it, and the folders the
//! program keeps its settings and logs in. Every write of the file goes
//! through [`ConfigFile::change`]: the window's place, the folder of the last
//! new project and the writer's Global Defaults.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use estel_io::config::{self, GlobalConfig, WindowPlace, keep_damaged_copy};
use estel_io::settings::{Key, SettingsMap, Value};

/// The program's `config.yaml` as this window last read or wrote it.
#[derive(Clone)]
pub struct ConfigFile {
    path: PathBuf,
    config: GlobalConfig,
    /// The file was there but could not be read. It stays as it is until
    /// the first write, which keeps a copy of it beside it first.
    damaged: bool,
}

/// A change of the config, made again on the file as it is each time.
type Edit = Arc<dyn Fn(&mut GlobalConfig) + Send + Sync>;

/// The changes of each config file that no write has reached yet, from
/// every window of the program: each later write makes them again, so they
/// hold for the run, and the first write that works clears them.
static UNWRITTEN: Mutex<BTreeMap<PathBuf, Vec<Edit>>> = Mutex::new(BTreeMap::new());

/// How the launcher's choice of view is written.
const TILES: &str = "tiles";
const ROWS: &str = "rows";

impl ConfigFile {
    /// Reads the file at `path`. One that cannot be read is named on
    /// standard error, and Estel starts with the defaults.
    pub fn read(path: PathBuf) -> Self {
        let (config, damaged) = match GlobalConfig::read(&path) {
            config::Read::Readable(config) => (config, false),
            config::Read::Missing => (GlobalConfig::default(), false),
            config::Read::Unreadable(reason) => {
                eprintln!(
                    "estel: {reason}; Estel starts with its defaults and keeps a copy of {} before it writes a new one",
                    path.display()
                );
                (GlobalConfig::default(), true)
            }
        };
        Self {
            path,
            config,
            damaged,
        }
    }

    /// The window's saved size and place, when there are any.
    pub fn window(&self) -> Option<&WindowPlace> {
        self.config.window.as_ref()
    }

    /// The folder the last new project was made in, when one is kept.
    pub fn last_parent_folder(&self) -> Option<&Path> {
        self.config.last_parent_folder.as_deref()
    }

    /// The Global Defaults the writer changed.
    pub fn settings(&self) -> Option<&SettingsMap> {
        self.config.settings.as_ref()
    }

    /// The ids of the commands last run from the Command Palette.
    pub fn recent_commands(&self) -> Option<&[String]> {
        self.config.recent_commands.as_deref()
    }

    /// Writes `list` as the commands last run from the palette. A failure
    /// is named on standard error only; the list holds for the session.
    pub(crate) fn remember_commands(&mut self, list: Vec<String>) {
        if let Err(error) = self.change(move |config| config.recent_commands = Some(list.clone())) {
            eprintln!("estel: {error}");
        }
    }

    /// Whether the launcher shows its recent projects as cover tiles.
    pub fn launcher_tiles(&self) -> bool {
        self.config.launcher_view_mode.as_deref() == Some(TILES)
    }

    /// Keeps how the launcher shows its recent projects. A failure is named
    /// on standard error only; the choice holds for the session.
    pub(crate) fn set_launcher_tiles(&mut self, tiles: bool) {
        let mode = if tiles { TILES } else { ROWS };
        if let Err(error) =
            self.change(move |config| config.launcher_view_mode = Some(mode.to_owned()))
        {
            eprintln!("estel: {error}");
        }
    }

    /// Whether the launcher was shown before, and the place in the pool of
    /// the splash line it showed last.
    pub fn launch(&self) -> (Option<bool>, Option<i64>) {
        (
            self.config.first_launch_completed,
            self.config.last_splash_index,
        )
    }

    /// Notes that the launcher was shown, with `line` when it showed a line
    /// of the pool. A failure is named on standard error only.
    pub(crate) fn note_launch(&mut self, line: Option<usize>) {
        let result = self.change(move |config| {
            config.first_launch_completed = Some(true);
            if let Some(line) = line {
                config.last_splash_index = i64::try_from(line).ok();
            }
        });
        if let Err(error) = result {
            eprintln!("estel: {error}");
        }
    }

    /// The folder the file is in.
    pub(crate) fn folder(&self) -> Option<&std::path::Path> {
        self.path.parent()
    }

    /// The list of projects opened lately lives beside this file.
    pub(crate) fn recent_file(&self) -> PathBuf {
        self.path.with_file_name(estel_io::recent::FILE_NAME)
    }

    /// Makes `edit` to the config as the file holds it now, so that what
    /// another window wrote stays, and writes the whole file, keeping every
    /// key Estel does not know. The edit holds for the run whatever happens:
    /// until a write works, every later change of the file, by any window,
    /// makes it again.
    /// Over a file that could not be read, a copy of it is kept first; when
    /// that copy cannot be made, nothing is written and the damaged file
    /// stays where it is. The error says why nothing was written.
    pub fn change(
        &mut self,
        edit: impl Fn(&mut GlobalConfig) + Send + Sync + 'static,
    ) -> Result<(), String> {
        match GlobalConfig::read(&self.path) {
            config::Read::Readable(now) => {
                self.config = now;
                self.damaged = false;
            }
            config::Read::Missing => {}
            config::Read::Unreadable(_) => self.damaged = true,
        }
        let mut unwritten = UNWRITTEN.lock().unwrap_or_else(PoisonError::into_inner);
        let edits = unwritten.entry(self.path.clone()).or_default();
        edits.push(Arc::new(edit));
        for edit in edits.iter() {
            edit(&mut self.config);
        }
        if self.damaged {
            let copy = keep_damaged_copy(&self.path).map_err(|error| error.to_string())?;
            eprintln!(
                "estel: the config file that could not be read is kept as {}",
                copy.display()
            );
        }
        self.config
            .write(&self.path)
            .map_err(|error| error.to_string())?;
        edits.clear();
        self.damaged = false;
        Ok(())
    }

    /// Keeps `folder` as the place of the last new project. A failure is
    /// named on standard error only.
    pub(crate) fn set_last_parent_folder(&mut self, folder: &Path) {
        let folder = folder.to_path_buf();
        if let Err(error) =
            self.change(move |config| config.last_parent_folder = Some(folder.clone()))
        {
            eprintln!("estel: {error}");
        }
    }

    /// Writes `place` into the file, keeping the window's other keys. A
    /// failure is named on standard error only.
    pub(crate) fn save(&mut self, place: &WindowPlace) {
        let place = place.clone();
        let result = self.change(move |config| {
            let extra = config
                .window
                .take()
                .map(|old| old.extra)
                .unwrap_or_default();
            config.window = Some(WindowPlace {
                extra,
                ..place.clone()
            });
        });
        if let Err(error) = result {
            eprintln!("estel: {error}");
        }
    }

    /// Sets the Global Default `key` to `value` in the file as it is now; the
    /// other defaults stay as the file holds them. The change holds for this
    /// run even when it cannot be written; the caller tells the writer.
    pub(crate) fn save_setting(&mut self, key: Key, value: Value) -> Result<(), String> {
        self.change(move |config| {
            config
                .settings
                .get_or_insert_with(SettingsMap::default)
                .insert(key, value.clone())
        })
    }
}

/// The folder the program keeps its settings in, given the value of
/// `ESTEL_CONFIG_DIR`: the folder it names, in every build, when it names
/// one. Otherwise a build for the verification driver keeps none, so a test
/// run never reads or writes the real settings, and the program people use
/// keeps them in the system's folder.
pub(crate) fn config_folder(variable: Option<std::ffi::OsString>) -> Option<PathBuf> {
    if let Some(folder) = variable.filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(folder));
    }
    if cfg!(feature = "driver") {
        None
    } else {
        config::system_folder()
    }
}

/// The folder the program logs into, given the value of
/// `ESTEL_CONFIG_DIR`: `logs` in the folder it names, in every build, when
/// it names one. Otherwise a build for the verification driver logs
/// nothing, and the program people use logs into the system's folder.
pub(crate) fn log_folder(variable: Option<&std::ffi::OsStr>) -> Option<PathBuf> {
    if let Some(folder) = variable.filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(folder).join("logs"));
    }
    if cfg!(feature = "driver") {
        None
    } else {
        config::system_log_folder()
    }
}

/// The system's Documents folder, the first place offered for a new
/// project: known only to the program people use running with the real
/// settings, never to a driver build or a run whose settings are elsewhere.
pub(crate) fn documents_folder(variable: Option<&std::ffi::OsStr>) -> Option<PathBuf> {
    let redirected = variable.is_some_and(|v| !v.is_empty());
    if cfg!(feature = "driver") || redirected {
        return None;
    }
    config::documents_folder()
}
#[cfg(test)]
mod tests {
    use super::{ConfigFile, config_folder, documents_folder, log_folder};
    use estel_io::config::{self, GlobalConfig, Read, WindowPlace};
    use estel_io::settings::{Key, Value};

    #[derive(Debug, Clone, Copy)]
    enum Writer {
        Place,
        LastFolder,
        Settings,
    }

    fn write_with(file: &mut ConfigFile, writer: Writer) -> Result<(), String> {
        match writer {
            Writer::Place => {
                file.save(&WindowPlace::new(1.0, 2.0, 1100.0, 700.0, false));
                Ok(())
            }
            Writer::LastFolder => {
                file.set_last_parent_folder(std::path::Path::new("stories"));
                Ok(())
            }
            Writer::Settings => file.save_setting(Key::FontSize, Value::Number(20.0)),
        }
    }

    /// The three writers of the file share one way of writing it: every
    /// unknown key is kept, a damaged file is copied once first, and no
    /// version key is ever written.
    #[test]
    fn every_writer_of_the_config_keeps_unknown_keys_and_copies_a_damaged_file_first() {
        let readable = "sky: blue\nsettings:\n  font_size: 18\n  kept: 1\n";
        let damaged = "sky: blue\nsettings:\n  theme: neon\n";
        for writer in [Writer::Place, Writer::LastFolder, Writer::Settings] {
            for start in [Some(readable), None, Some(damaged)] {
                let folder = tempfile::tempdir().unwrap();
                let path = folder.path().join(config::FILE_NAME);
                if let Some(text) = start {
                    std::fs::write(&path, text).unwrap();
                }
                let mut file = ConfigFile::read(path.clone());
                write_with(&mut file, writer).unwrap();
                write_with(&mut file, writer).unwrap();
                let Read::Readable(read) = GlobalConfig::read(&path) else {
                    panic!("{writer:?} {start:?}: the new file reads");
                };
                let text = std::fs::read_to_string(&path).unwrap();
                assert!(!text.contains("version"), "{text}");
                let copy = folder.path().join(config::DAMAGED_COPY);
                let copies = std::fs::read_dir(folder.path())
                    .unwrap()
                    .filter(|e| {
                        let name = e.as_ref().unwrap().file_name();
                        name.to_string_lossy().starts_with("config.damaged")
                    })
                    .count();
                match start {
                    Some(text) if text == readable => {
                        assert_eq!(read.extra["sky"], "blue");
                        let settings = read.settings.expect("kept");
                        assert_eq!(settings.extra["kept"], 1);
                        assert_eq!(copies, 0);
                    }
                    Some(_) => {
                        assert_eq!(std::fs::read_to_string(&copy).unwrap(), damaged);
                        assert_eq!(copies, 1, "{writer:?}: one copy for two writes");
                    }
                    None => assert_eq!(copies, 0),
                }
            }
        }
    }

    /// The file changed under the window after it read it: damaged, its
    /// bytes are kept in a copy before a new file is written; gone, the
    /// window's settings in memory are written with the new one.
    #[test]
    fn a_file_damaged_or_gone_after_the_window_read_it() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(config::FILE_NAME);
        std::fs::write(&path, "settings:\n  font_size: 18\n").unwrap();
        let mut file = ConfigFile::read(path.clone());
        std::fs::write(&path, "settings: [\n").unwrap();
        file.save_setting(Key::ColumnWidth, Value::Number(60.0))
            .unwrap();
        let copy = folder.path().join(config::DAMAGED_COPY);
        assert_eq!(std::fs::read_to_string(copy).unwrap(), "settings: [\n");
        std::fs::remove_file(&path).unwrap();
        file.save_setting(Key::AutosaveDelay, Value::Number(7.0))
            .unwrap();
        let Read::Readable(read) = GlobalConfig::read(&path) else {
            panic!("the new file reads");
        };
        let settings = read.settings.expect("written");
        for (key, value) in [
            (Key::FontSize, 18.0),
            (Key::ColumnWidth, 60.0),
            (Key::AutosaveDelay, 7.0),
        ] {
            assert_eq!(settings.get(key), Some(&Value::Number(value)), "{key:?}");
        }
    }

    #[test]
    fn a_damaged_config_that_cannot_be_copied_is_left_and_nothing_is_written() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(config::FILE_NAME);
        std::fs::write(&path, "settings: [\n").unwrap();
        let mut file = ConfigFile::read(path.clone());
        // Every name a copy could take is a folder.
        for n in 1..=1000 {
            std::fs::create_dir(folder.path().join(config::damaged_copy_name(n))).unwrap();
        }
        assert!(
            file.save_setting(Key::ColumnWidth, Value::Number(60.0))
                .is_err()
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "settings: [\n");
        // The change holds for this run.
        assert_eq!(
            file.settings().and_then(|s| s.get(Key::ColumnWidth)),
            Some(&Value::Number(60.0))
        );
    }

    #[test]
    fn a_named_settings_folder_is_used_in_every_build() {
        assert_eq!(
            config_folder(Some("elsewhere".into())),
            Some(std::path::PathBuf::from("elsewhere"))
        );
        assert_eq!(
            log_folder(Some(std::ffi::OsStr::new("elsewhere"))),
            Some(std::path::Path::new("elsewhere").join("logs"))
        );
        // Settings kept elsewhere never lead to the real Documents folder.
        assert_eq!(
            documents_folder(Some(std::ffi::OsStr::new("elsewhere"))),
            None
        );
    }

    #[cfg(feature = "driver")]
    #[test]
    fn a_driver_build_without_the_variable_keeps_no_settings_and_knows_no_documents() {
        assert_eq!(config_folder(None), None);
        assert_eq!(config_folder(Some("".into())), None);
        assert_eq!(documents_folder(None), None);
        assert_eq!(log_folder(None), None);
        assert_eq!(log_folder(Some(std::ffi::OsStr::new(""))), None);
    }

    #[cfg(not(feature = "driver"))]
    #[test]
    fn the_program_people_use_without_the_variable_keeps_settings_in_the_system_folder() {
        let system = estel_io::config::system_folder();
        assert_eq!(config_folder(None), system);
        assert_eq!(config_folder(Some("".into())), system);
        let logs = estel_io::config::system_log_folder();
        assert_eq!(log_folder(None), logs);
    }

    /// What each writer of the file changes, and how to see it on disk.
    #[derive(Debug, Clone, Copy, PartialEq)]
    enum Part {
        Place,
        LauncherView,
        Splash,
        LastFolder,
        Settings,
        Commands,
    }

    const PARTS: [Part; 6] = [
        Part::Place,
        Part::LauncherView,
        Part::Splash,
        Part::LastFolder,
        Part::Settings,
        Part::Commands,
    ];

    fn change_part(file: &mut ConfigFile, part: Part) {
        match part {
            Part::Place => file.save(&WindowPlace::new(5.0, 6.0, 1200.0, 800.0, false)),
            Part::LauncherView => file.set_launcher_tiles(true),
            Part::Splash => file.note_launch(Some(4)),
            Part::LastFolder => file.set_last_parent_folder(std::path::Path::new("books")),
            Part::Settings => file
                .save_setting(Key::FontSize, Value::Number(21.0))
                .unwrap(),
            Part::Commands => file.remember_commands(vec!["zen".into()]),
        }
    }

    fn holds(config: &GlobalConfig, part: Part) -> bool {
        match part {
            Part::Place => config.window.as_ref().is_some_and(|w| w.width == 1200.0),
            Part::LauncherView => config.launcher_view_mode.as_deref() == Some("tiles"),
            Part::Splash => config.last_splash_index == Some(4),
            Part::LastFolder => config.last_parent_folder.is_some(),
            Part::Settings => config
                .settings
                .as_ref()
                .is_some_and(|s| s.get(Key::FontSize) == Some(&Value::Number(21.0))),
            Part::Commands => config.recent_commands.is_some(),
        }
    }

    /// Two windows hold the file each; whatever each changes, in either
    /// order, both changes are on disk, from a readable, missing or damaged
    /// file, and a damaged file is copied once.
    #[test]
    fn two_windows_writing_the_config_keep_each_other_s_changes() {
        for start in [Some("sky: blue\n"), None, Some("settings: [\n")] {
            for first in PARTS {
                for second in PARTS {
                    let folder = tempfile::tempdir().unwrap();
                    let path = folder.path().join(config::FILE_NAME);
                    if let Some(text) = start {
                        std::fs::write(&path, text).unwrap();
                    }
                    let mut one = ConfigFile::read(path.clone());
                    let mut two = ConfigFile::read(path.clone());
                    change_part(&mut one, first);
                    change_part(&mut two, second);
                    let Read::Readable(read) = GlobalConfig::read(&path) else {
                        panic!("{start:?} {first:?} {second:?}: the file reads");
                    };
                    let case = format!("{start:?} {first:?} then {second:?}");
                    assert!(holds(&read, first), "{case}: the first change");
                    assert!(holds(&read, second), "{case}: the second change");
                    for other in PARTS {
                        if other != first && other != second {
                            assert!(!holds(&read, other), "{case}: {other:?} untouched");
                        }
                    }
                    if start == Some("sky: blue\n") {
                        assert_eq!(read.extra["sky"], "blue", "{case}");
                    }
                    let copies = std::fs::read_dir(folder.path())
                        .unwrap()
                        .filter(|e| {
                            let name = e.as_ref().unwrap().file_name();
                            name.to_string_lossy().starts_with("config.damaged")
                        })
                        .count();
                    let damaged = start == Some("settings: [\n");
                    assert_eq!(copies, usize::from(damaged), "{case}: copies");
                }
            }
        }
    }
}
