//! The folders that a script can read and write. An empty list is no limit: the command line gives one only
//! with `--allow-all`.
//!
//! The check is on the real place of a path: `..` and symbolic links are followed first, in the order of the
//! path, as the system follows them. A link that changes between the check and the use of the file is not
//! covered.

use std::path::{Component, Path, PathBuf};

use crate::paths::shown;

#[derive(Clone, Debug, Default)]
pub struct Access {
    folders: Vec<PathBuf>,
}

impl Access {
    /// Each folder must be an absolute path of a folder that exists.
    pub fn new(folders: &[String]) -> Result<Access, String> {
        let mut real = Vec::new();
        for folder in folders {
            let path = Path::new(folder);
            if !path.is_absolute() {
                return Err(format!("the folder \"{folder}\" is not an absolute path"));
            }
            match std::fs::canonicalize(path) {
                Ok(found) if found.is_dir() => real.push(found),
                Ok(_) => return Err(format!("\"{folder}\" is not a folder")),
                Err(_) => return Err(format!("the folder \"{folder}\" does not exist")),
            }
        }
        Ok(Access { folders: real })
    }

    pub fn is_limited(&self) -> bool {
        !self.folders.is_empty()
    }

    /// An error when the limit is on and the absolute path `path` is not in one of the folders. On Windows,
    /// `path` comes from [`crate::paths::full`], which removes `..` as Windows does.
    pub fn check(&self, call: &str, path: &Path) -> Result<(), String> {
        if self.folders.is_empty() {
            return Ok(());
        }
        if !self.is_elsewhere(path) && real_place(path).is_some_and(|real| self.folders.iter().any(|folder| real.starts_with(folder))) {
            return Ok(());
        }
        let list: Vec<String> = self.folders.iter().map(|folder| format!("\"{}\"", shown(folder))).collect();
        Err(format!(
            "{call}: \"{}\" is outside the folders of this server. A script can read and write files in {} only.",
            shown(path),
            list.join(", ")
        ))
    }

    /// True for a path on another computer (`\\server\share`) when no folder is on that share. Such a path is
    /// refused before the system looks for its real place: to look, Windows connects to the computer that the
    /// path names and signs in to it as the user.
    #[cfg(windows)]
    fn is_elsewhere(&self, path: &Path) -> bool {
        share(path).is_some_and(|place| !self.folders.iter().any(|folder| share(folder).as_ref() == Some(&place)))
    }

    #[cfg(not(windows))]
    fn is_elsewhere(&self, _path: &Path) -> bool {
        false
    }
}

/// The start of a path that is not on a drive: the computer and its share, in small letters.
#[cfg(windows)]
fn share(path: &Path) -> Option<(std::ffi::OsString, std::ffi::OsString)> {
    use std::path::Prefix;
    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return None;
    };
    match prefix.kind() {
        Prefix::Disk(_) | Prefix::VerbatimDisk(_) => None,
        Prefix::UNC(server, share) | Prefix::VerbatimUNC(server, share) => Some((server.to_ascii_lowercase(), share.to_ascii_lowercase())),
        Prefix::DeviceNS(name) | Prefix::Verbatim(name) => Some((name.to_ascii_lowercase(), Default::default())),
    }
}

/// The path with `.` and `..` removed and each link followed. The part that does not exist yet stays as it is.
/// `None`: the place cannot be known, for example a link to a file that does not exist.
fn real_place(path: &Path) -> Option<PathBuf> {
    let mut plain = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                // `link/..` is the folder above the place that the link leads to, not the folder of the link.
                if let Ok(real) = std::fs::canonicalize(&plain) {
                    plain = real;
                }
                plain.pop();
            }
            other => plain.push(other),
        }
    }
    let mut rest: Vec<std::ffi::OsString> = Vec::new();
    let mut here = plain;
    loop {
        if let Ok(real) = std::fs::canonicalize(&here) {
            return Some(rest.iter().rev().fold(real, |path, name| path.join(name)));
        }
        // It is there and it has no real place: a link to nothing, or a folder that cannot be read.
        if std::fs::symlink_metadata(&here).is_ok() {
            return None;
        }
        rest.push(here.file_name()?.to_os_string());
        if !here.pop() {
            return None;
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    /// A look for the real place of such a path would sign in to the other computer as the user.
    #[test]
    fn a_path_on_another_computer_is_refused_before_a_look_at_it() {
        let on = |folder: &str| Access {
            folders: vec![PathBuf::from(folder)],
        };
        let drive = on(r"\\?\C:\art");
        for path in [
            r"\\server\share\a.png",
            r"\\?\UNC\server\share\a.png",
            r"\\.\UNC\server\share\a.png",
            r"\\?\GLOBALROOT\Device\Mup\server\share\a.png",
        ] {
            assert!(drive.is_elsewhere(Path::new(path)), "{path}");
        }
        assert!(!drive.is_elsewhere(Path::new(r"C:\other\a.png")));
        assert!(!drive.is_elsewhere(Path::new(r"\\?\C:\art\a.png")));
        let share = on(r"\\?\UNC\server\share\art");
        assert!(!share.is_elsewhere(Path::new(r"\\SERVER\Share\art\a.png")));
        assert!(share.is_elsewhere(Path::new(r"\\server\other\a.png")));
    }
}
