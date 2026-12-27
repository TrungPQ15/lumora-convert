//! Types shared by the engine, the desktop shell and the interface.
//!
//! This crate has no logic that touches files, so it also compiles to
//! WebAssembly: the interface and the engine can never disagree about a
//! format, an option or an event.

mod format;

pub use format::{Family, Format};

use serde::{Deserialize, Serialize};

/// A file the user added, as the engine sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceFile {
    /// Absolute path.
    pub path: String,
    pub name: String,
    /// The folder that holds the file.
    pub folder: String,
    pub size: u64,
    /// `None` when the type is not supported.
    pub format: Option<Format>,
}

/// One file to convert. `id` is chosen by the caller and comes back in events.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Job {
    pub id: u32,
    pub path: String,
}

/// Paper used when a document has no page size of its own.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Paper {
    #[default]
    A4,
    Letter,
}

/// How to convert a batch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Options {
    pub target: Format,
    /// Where results go; `None` saves each one next to its source.
    pub output_dir: Option<String>,
    /// Join every result into one PDF, in list order. Only for a PDF target.
    pub merge: bool,
    /// Use LibreOffice, when it is installed, for Office documents.
    pub use_office: bool,
    pub paper: Paper,
}

impl Options {
    #[must_use]
    pub fn new(target: Format) -> Self {
        Self {
            target,
            output_dir: None,
            merge: false,
            use_office: true,
            paper: Paper::default(),
        }
    }
}

/// What produced a result.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Engine {
    BuiltIn,
    LibreOffice,
}

/// Why a file could not be converted. The interface translates each code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    /// The source type cannot become the target type.
    Unsupported,
    /// The file is already in the target format.
    SameFormat,
    /// The file is missing or cannot be opened.
    ReadFailed,
    /// The content is damaged or not what the extension says.
    Damaged,
    /// The file needs a password.
    Encrypted,
    /// A PDF without selectable text, such as a scan.
    NoText,
    /// There is nothing to convert.
    Empty,
    /// More content than a page layout can hold.
    TooLarge,
    /// Only LibreOffice can read this older format, and it is not available.
    OfficeNeeded,
    /// LibreOffice could not convert the file.
    OfficeFailed,
    /// The result could not be saved.
    WriteFailed,
    /// Nothing was merged because at least one file failed.
    MergeIncomplete,
    Cancelled,
    /// A bug: the conversion stopped unexpectedly.
    Internal,
}

impl ErrorCode {
    pub const ALL: [Self; 14] = [
        Self::Unsupported,
        Self::SameFormat,
        Self::ReadFailed,
        Self::Damaged,
        Self::Encrypted,
        Self::NoText,
        Self::Empty,
        Self::TooLarge,
        Self::OfficeNeeded,
        Self::OfficeFailed,
        Self::WriteFailed,
        Self::MergeIncomplete,
        Self::Cancelled,
        Self::Internal,
    ];

    /// The stable name used in events and translation keys.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unsupported => "unsupported",
            Self::SameFormat => "same_format",
            Self::ReadFailed => "read_failed",
            Self::Damaged => "damaged",
            Self::Encrypted => "encrypted",
            Self::NoText => "no_text",
            Self::Empty => "empty",
            Self::TooLarge => "too_large",
            Self::OfficeNeeded => "office_needed",
            Self::OfficeFailed => "office_failed",
            Self::WriteFailed => "write_failed",
            Self::MergeIncomplete => "merge_incomplete",
            Self::Cancelled => "cancelled",
            Self::Internal => "internal",
        }
    }
}

/// Progress of a batch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    Started {
        id: u32,
    },
    /// `outputs` is empty while a merge still has to join the results.
    Finished {
        id: u32,
        outputs: Vec<String>,
        engine: Engine,
    },
    Failed {
        id: u32,
        code: ErrorCode,
        detail: String,
    },
    Merged {
        output: String,
    },
    MergeFailed {
        code: ErrorCode,
        detail: String,
    },
}

/// Counts at the end of a batch.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Summary {
    pub converted: u32,
    pub failed: u32,
    pub cancelled: bool,
}

/// What this computer offers besides the built-in engine.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Capabilities {
    /// Path of LibreOffice, when it is installed.
    pub libreoffice: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_codes_serialise_to_their_names() {
        for code in ErrorCode::ALL {
            assert_eq!(
                serde_json::to_string(&code).unwrap(),
                format!("\"{}\"", code.as_str())
            );
        }
    }

    #[test]
    fn events_are_tagged() {
        let event = Event::Failed {
            id: 3,
            code: ErrorCode::NoText,
            detail: String::new(),
        };
        assert_eq!(
            serde_json::to_string(&event).unwrap(),
            r#"{"type":"failed","id":3,"code":"no_text","detail":""}"#
        );
    }
}
