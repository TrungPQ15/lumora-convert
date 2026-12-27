//! Office Open XML packages: a ZIP of XML parts that point to each other.

use std::collections::HashMap;
use std::io::{Cursor, Read};

use convert_types::ErrorCode;
use roxmltree::{Document, Node};
use zip::ZipArchive;
use zip::result::ZipError;

use crate::error::{Error, Result};

/// Largest part that is unpacked, so a crafted file cannot fill the memory.
const MAX_PART_SIZE: u64 = 512 * 1024 * 1024;

/// Every Office file with a password is stored in this older container.
const COMPOUND_FILE: [u8; 8] = [0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1];

pub struct Package<'a> {
    archive: ZipArchive<Cursor<&'a [u8]>>,
}

/// Where a relationship points.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Part(String),
    External(String),
}

/// Whether a file that should be an Office Open XML package is locked with a
/// password.
pub fn is_encrypted_office(bytes: &[u8]) -> bool {
    bytes.starts_with(&COMPOUND_FILE)
}

impl<'a> Package<'a> {
    pub fn open(bytes: &'a [u8]) -> Result<Self> {
        if is_encrypted_office(bytes) {
            return Err(ErrorCode::Encrypted.into());
        }
        let archive = ZipArchive::new(Cursor::new(bytes)).map_err(Error::damaged)?;
        Ok(Self { archive })
    }

    /// The bytes of a part, or `None` when the package does not have it.
    pub fn part(&mut self, name: &str) -> Result<Option<Vec<u8>>> {
        let file = match self.archive.by_name(name) {
            Ok(file) => file,
            Err(ZipError::FileNotFound) => return Ok(None),
            Err(error) => return Err(Error::damaged(error)),
        };
        let mut data = Vec::new();
        // The declared size can lie, so the limit applies to what is read.
        let read = file
            .take(MAX_PART_SIZE + 1)
            .read_to_end(&mut data)
            .map_err(Error::damaged)?;
        if read as u64 > MAX_PART_SIZE {
            return Err(Error::new(ErrorCode::TooLarge, name));
        }
        Ok(Some(data))
    }

    pub fn text(&mut self, name: &str) -> Result<Option<String>> {
        Ok(self.part(name)?.map(|data| super::text::decode(&data)))
    }

    pub fn required_text(&mut self, name: &str) -> Result<String> {
        self.text(name)?
            .ok_or_else(|| Error::damaged(format!("{name} is missing")))
    }

    /// Relationships of a part, by id.
    pub fn relationships(&mut self, part: &str) -> Result<HashMap<String, Target>> {
        let (folder, name) = part.rsplit_once('/').unwrap_or(("", part));
        let Some(xml) = self.text(&format!("{folder}/_rels/{name}.rels"))? else {
            return Ok(HashMap::new());
        };
        let document = parse(&xml)?;
        Ok(document
            .root_element()
            .children()
            .filter_map(|node| {
                let id = node.attribute("Id")?.to_owned();
                let target = node.attribute("Target")?;
                let target = if node.attribute("TargetMode") == Some("External") {
                    Target::External(target.to_owned())
                } else {
                    Target::Part(resolve(folder, target))
                };
                Some((id, target))
            })
            .collect())
    }
}

pub fn parse(xml: &str) -> Result<Document<'_>> {
    Document::parse(xml).map_err(Error::damaged)
}

/// Resolve a target such as `../media/image1.png` against a part's folder.
fn resolve(folder: &str, target: &str) -> String {
    let base = if target.starts_with('/') { "" } else { folder };
    let mut parts: Vec<&str> = base.split('/').filter(|p| !p.is_empty()).collect();
    for part in target.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    parts.join("/")
}

/// Shortcuts for reading XML by local name; prefixes vary between producers.
pub trait NodeExt<'a, 'input> {
    fn is(&self, name: &str) -> bool;
    fn child(&self, name: &str) -> Option<Node<'a, 'input>>;
    /// An attribute by local name, whatever its namespace.
    fn attr(&self, name: &str) -> Option<&'a str>;
    /// The `val` attribute of a child element.
    fn child_val(&self, name: &str) -> Option<&'a str>;
    /// Whether an on/off child element is present and not switched off.
    fn flag(&self, name: &str) -> bool;
}

impl<'a, 'input> NodeExt<'a, 'input> for Node<'a, 'input> {
    fn is(&self, name: &str) -> bool {
        self.is_element() && self.tag_name().name() == name
    }

    fn child(&self, name: &str) -> Option<Node<'a, 'input>> {
        self.children().find(|node| node.is(name))
    }

    fn attr(&self, name: &str) -> Option<&'a str> {
        self.attributes()
            .find(|attribute| attribute.name() == name)
            .map(|attribute| attribute.value())
    }

    fn child_val(&self, name: &str) -> Option<&'a str> {
        self.child(name)?.attr("val")
    }

    fn flag(&self, name: &str) -> bool {
        self.child(name)
            .is_some_and(|node| !matches!(node.attr("val"), Some("0" | "false" | "none" | "off")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_relative_and_absolute_targets() {
        assert_eq!(resolve("ppt/slides", "../media/a.png"), "ppt/media/a.png");
        assert_eq!(resolve("word", "media/a.png"), "word/media/a.png");
        assert_eq!(resolve("word", "/word/media/a.png"), "word/media/a.png");
    }

    #[test]
    fn recognises_a_password() {
        let mut bytes = COMPOUND_FILE.to_vec();
        bytes.extend([0; 100]);
        assert_eq!(
            Package::open(&bytes).err().map(|e| e.code),
            Some(ErrorCode::Encrypted)
        );
    }
}
