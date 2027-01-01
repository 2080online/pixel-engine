//! The folders that a script can read and write. An empty list is no limit: the command line gives one only
//! with `--allow-all`.
//!
//! The check is on the real place of a path: `..` and symbolic links are followed first. A link that changes
//! between the check and the use of the file is not covered.

use std::path::{Component, Path, PathBuf};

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

    /// An error when the limit is on and the absolute path `path` is not in one of the folders.
    pub fn check(&self, call: &str, path: &Path) -> Result<(), String> {
        if self.folders.is_empty() {
            return Ok(());
        }
        if real_place(path).is_some_and(|real| self.folders.iter().any(|folder| real.starts_with(folder))) {
            return Ok(());
        }
        let list: Vec<String> = self.folders.iter().map(|folder| format!("\"{}\"", folder.display())).collect();
        Err(format!(
            "{call}: \"{}\" is outside the folders of this server. A script can read and write files in {} only.",
            path.display(),
            list.join(", ")
        ))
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
