//! Lumora Convert engine.
//!
//! Every conversion goes through one shared document model: a reader turns a
//! source file into a [`model::Document`] (or a [`model::Workbook`]) and a
//! writer turns it into the target, so a new format needs one reader or one
//! writer, not one converter per pair.
//!
//! The engine never opens a network connection. References to remote files
//! inside a document are left out, and files on disk are only followed next
//! to the document that names them.

mod convert;
mod error;
pub mod model;
mod office;
mod output;
mod pdf;
mod read;
mod write;

pub use convert::{CancelToken, Converter, inspect};
pub use error::{Error, Result};
