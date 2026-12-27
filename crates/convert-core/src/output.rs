//! Saving results without ever replacing a file.

use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};

/// The files one conversion writes. Unless [`Saver::finish`] is called, all of
/// them are removed again, so a failure leaves nothing half done behind.
pub struct Saver {
    folder: PathBuf,
    name: String,
    files: Vec<PathBuf>,
    folders: Vec<PathBuf>,
}

impl Saver {
    /// `name` is the result's file name without extension.
    pub fn new(folder: impl Into<PathBuf>, name: impl Into<String>) -> Self {
        Self {
            folder: folder.into(),
            name: name.into(),
            files: Vec::new(),
            folders: Vec::new(),
        }
    }

    /// Save `name.extension`, or `name-part.extension` when a source becomes
    /// several files. A number is added when the name is taken.
    pub fn save(&mut self, part: Option<&str>, extension: &str, data: &[u8]) -> Result<()> {
        fs::create_dir_all(&self.folder).map_err(Error::write)?;
        let name = part.map_or_else(
            || self.name.clone(),
            |part| format!("{}-{}", self.name, clean(part)),
        );
        let (path, file) = unused(&self.folder, &name, &format!(".{extension}"), |path| {
            OpenOptions::new().write(true).create_new(true).open(path)
        })?;
        self.files.push(path);
        write(file, data)
    }

    /// Create a folder for files that belong to the result, and return its
    /// name.
    pub fn folder(&mut self, part: &str) -> Result<String> {
        fs::create_dir_all(&self.folder).map_err(Error::write)?;
        let name = format!("{}-{part}", self.name);
        let (path, ()) = unused(&self.folder, &name, "", |path| fs::create_dir(path))?;
        let name = file_name(&path);
        self.folders.push(path);
        Ok(name)
    }

    /// Save a file in the folder made by [`Saver::folder`].
    pub fn save_inside(&mut self, name: &str, data: &[u8]) -> Result<()> {
        let folder = self
            .folders
            .last()
            .ok_or_else(|| Error::write("no folder"))?;
        let file = File::create_new(folder.join(name)).map_err(Error::write)?;
        write(file, data)
    }

    /// Keep the results and return their paths.
    pub fn finish(mut self) -> Vec<PathBuf> {
        self.folders.clear();
        std::mem::take(&mut self.files)
    }
}

impl Drop for Saver {
    fn drop(&mut self) {
        // Only what this conversion created is removed. If that fails there is
        // nothing left to try, and the original error matters more.
        for file in &self.files {
            let _ = fs::remove_file(file);
        }
        for folder in &self.folders {
            let _ = fs::remove_dir_all(folder);
        }
    }
}

fn write(mut file: File, data: &[u8]) -> Result<()> {
    file.write_all(data).map_err(Error::write)?;
    // Some network folders report a full disk only here.
    file.sync_all().map_err(Error::write)
}

/// Create `name` or the first free `name (n)`. Creating fails when the name is
/// taken, so two conversions can never pick the same one.
fn unused<T>(
    folder: &Path,
    name: &str,
    extension: &str,
    create: impl Fn(&Path) -> std::io::Result<T>,
) -> Result<(PathBuf, T)> {
    for number in 0..10_000 {
        let path = folder.join(if number == 0 {
            format!("{name}{extension}")
        } else {
            format!("{name} ({number}){extension}")
        });
        match create(&path) {
            Ok(created) => return Ok((path, created)),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            // Windows reports a folder of the same name as access denied.
            Err(_) if path.exists() => {}
            Err(error) => return Err(Error::write(error)),
        }
    }
    Err(Error::write("no free file name"))
}

/// Make text from a document, such as a sheet name, safe as part of a file
/// name on every system.
fn clean(part: &str) -> String {
    part.chars()
        .map(|c| {
            if c.is_control() || "<>:\"/\\|?*".contains(c) {
                '-'
            } else {
                c
            }
        })
        .take(60)
        .collect::<String>()
        .trim_matches([' ', '.'])
        .to_owned()
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(folder: &Path) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(folder)
            .unwrap()
            .map(|entry| file_name(&entry.unwrap().path()))
            .collect();
        names.sort();
        names
    }

    #[test]
    fn never_replaces_a_file() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join("a.pdf"), "original").unwrap();
        for _ in 0..2 {
            let mut saver = Saver::new(folder.path(), "a");
            saver.save(None, "pdf", b"new").unwrap();
            saver.finish();
        }
        assert_eq!(names(folder.path()), ["a (1).pdf", "a (2).pdf", "a.pdf"]);
        assert_eq!(
            fs::read_to_string(folder.path().join("a.pdf")).unwrap(),
            "original"
        );
    }

    #[test]
    fn a_failure_leaves_nothing_behind() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join("a.md"), "original").unwrap();
        fs::create_dir(folder.path().join("a-images")).unwrap();
        {
            let mut saver = Saver::new(folder.path(), "a");
            saver.save(None, "md", b"new").unwrap();
            assert_eq!(saver.folder("images").unwrap(), "a-images (1)");
            saver.save_inside("1.png", b"x").unwrap();
        }
        assert_eq!(names(folder.path()), ["a-images", "a.md"]);
    }

    #[test]
    fn part_names_stay_inside_the_folder() {
        assert_eq!(clean("../../Q1: a/b "), "-..-Q1- a-b");
        let folder = tempfile::tempdir().unwrap();
        let mut saver = Saver::new(folder.path(), "a");
        saver.save(Some("../x"), "csv", b"").unwrap();
        assert_eq!(saver.finish()[0].parent(), Some(folder.path()));
    }
}
