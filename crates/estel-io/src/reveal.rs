//! Show in Folder: the system's file manager at a folder. The path is
//! handed over as one argument of its own, never through a shell.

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
    let (program, args) = command(path);
    let mut child = std::process::Command::new(program).args(args).spawn()?;
    // The file manager may outlive the call; its end is collected aside.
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

    #[test]
    fn a_relative_path_never_reads_as_an_option() {
        let (_, args) = command(Path::new("-rf"));
        let last = args.last().unwrap();
        assert!(Path::new(last).is_absolute());
        assert!(Path::new(last).ends_with("-rf"));
    }
}
