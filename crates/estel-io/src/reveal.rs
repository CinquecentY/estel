//! Show in Folder, and opening a folder or a file with the system's program
//! for it. The path is handed over as one argument of its own, never
//! through a shell.

use std::ffi::OsString;
use std::path::Path;

/// The program and its arguments that show `path` in this system's file
/// manager. A relative path is made absolute first, so no argument ever
/// starts with `-`.
pub fn command(path: &Path) -> (OsString, Vec<OsString>) {
    let path = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let path = path.into_os_string();
    #[cfg(windows)]
    return ("explorer.exe".into(), vec!["/select,".into(), path]);
    #[cfg(target_os = "macos")]
    return ("open".into(), vec!["-R".into(), path]);
    #[cfg(not(any(windows, target_os = "macos")))]
    return ("xdg-open".into(), vec![path]);
}

/// Shows `path` in the system's file manager.
pub fn reveal(path: &Path) -> std::io::Result<()> {
    spawn(command(path))
}

/// The program and its one argument that open `path` with the system's
/// program for it: a folder in the file manager, a file in its reader. A
/// relative path is made absolute first.
pub fn open_command(path: &Path) -> (OsString, Vec<OsString>) {
    let path = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let path = path.into_os_string();
    #[cfg(windows)]
    return ("explorer.exe".into(), vec![path]);
    #[cfg(target_os = "macos")]
    return ("open".into(), vec![path]);
    #[cfg(not(any(windows, target_os = "macos")))]
    return ("xdg-open".into(), vec![path]);
}

/// Opens `path` with the system's program for it.
pub fn open(path: &Path) -> std::io::Result<()> {
    spawn(open_command(path))
}

/// Starts `program` with `args` and collects its end aside: the program it
/// starts may outlive the call.
fn spawn((program, args): (OsString, Vec<OsString>)) -> std::io::Result<()> {
    let mut child = std::process::Command::new(program).args(args).spawn()?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_path_is_one_argument_of_its_own_whatever_it_holds() {
        let base = std::env::temp_dir();
        for name in [
            "Iron & Rust",
            "with \"quotes\" and 'single'",
            "a & b | c > d",
            "-starts-with-a-dash",
            "Ворон и ржавчина 鉄と錆",
        ] {
            let path = base.join(name);
            let (program, args) = command(&path);
            let last = args.last().unwrap();
            assert_eq!(last, path.as_os_str(), "{name}");
            assert!(!last.to_string_lossy().starts_with('-'));
            #[cfg(windows)]
            {
                assert_eq!(program, "explorer.exe");
                assert_eq!(args, [OsString::from("/select,"), path.into_os_string()]);
            }
            #[cfg(not(windows))]
            let _ = program;
        }
    }

    /// What each name must become: the system's opener with the path as
    /// its one and only argument, whatever the name holds.
    #[test]
    fn opening_hands_over_the_path_alone_and_never_selects() {
        let base = std::env::temp_dir();
        #[cfg(windows)]
        let opener = "explorer.exe";
        #[cfg(target_os = "macos")]
        let opener = "open";
        #[cfg(not(any(windows, target_os = "macos")))]
        let opener = "xdg-open";
        for name in [
            "Iron & Rust",
            "with \"quotes\" and 'single'",
            "a & b | c > d",
            "-starts-with-a-dash",
            "/select,C:\\elsewhere",
            "Estel licences.txt",
            "Ворон и ржавчина 鉄と錆",
        ] {
            let path = std::path::absolute(base.join(name)).unwrap();
            let (program, args) = open_command(&path);
            assert_eq!(program, opener, "{name}");
            assert_eq!(args, [path.into_os_string()], "{name}");
            assert!(!args[0].to_string_lossy().starts_with('-'), "{name}");
        }
    }

    #[test]
    fn opening_a_relative_path_hands_over_an_absolute_one() {
        let (_, args) = open_command(Path::new("-rf"));
        assert_eq!(args.len(), 1);
        assert!(Path::new(&args[0]).is_absolute());
        assert!(Path::new(&args[0]).ends_with("-rf"));
    }

    #[test]
    fn a_relative_path_never_reads_as_an_option() {
        let (_, args) = command(Path::new("-rf"));
        let last = args.last().unwrap();
        assert!(Path::new(last).is_absolute());
        assert!(Path::new(last).ends_with("-rf"));
    }
}
