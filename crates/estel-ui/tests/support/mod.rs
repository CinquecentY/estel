//! What more than one test file of the window needs.

use std::path::{Path, PathBuf};

/// Puts the permissions of a path back when dropped.
pub struct Restore(PathBuf, std::fs::Permissions);

impl Drop for Restore {
    fn drop(&mut self) {
        let _ = std::fs::set_permissions(&self.0, self.1.clone());
    }
}

/// Makes the system refuse to replace `file` until the guard drops; `None`
/// where it would not (Unix as root).
pub fn refuse_writes(file: &Path) -> Option<Restore> {
    #[cfg(windows)]
    {
        let old = std::fs::metadata(file).unwrap().permissions();
        let mut permissions = old.clone();
        permissions.set_readonly(true);
        std::fs::set_permissions(file, permissions).unwrap();
        Some(Restore(file.to_path_buf(), old))
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let folder = file.parent().unwrap();
        let old = std::fs::metadata(folder).unwrap().permissions();
        std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o555)).unwrap();
        let guard = Restore(folder.to_path_buf(), old);
        let probe = folder.join(".probe");
        if std::fs::write(&probe, "x").is_ok() {
            let _ = std::fs::remove_file(&probe);
            return None;
        }
        Some(guard)
    }
}
