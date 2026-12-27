//! Writers: from the document model to the bytes of a file.

mod docx;
mod html;
mod image;
mod markdown;
mod page;
mod sheet;
mod text;

pub use docx::write as docx;
pub use html::write as html;
pub use image::{encode as encode_picture, picture};
pub use markdown::write as markdown;
pub use page::write as pdf;
pub use sheet::{csv, xlsx};
pub use text::write as text;

use crate::model::{Block, Document};

/// Tables with more columns than this turn the page to landscape.
const PORTRAIT_COLUMNS: usize = 7;

fn is_landscape(document: &Document) -> bool {
    document.landscape
        || document
            .blocks
            .iter()
            .any(|block| matches!(block, Block::Table(table) if table.columns() > PORTRAIT_COLUMNS))
}

/// Text that is safe inside XML and HTML. Control characters are dropped,
/// because XML 1.0 cannot contain them even when escaped.
fn escape(text: &str) -> String {
    let mut result = String::with_capacity(text.len() + 8);
    for character in text.chars() {
        match character {
            '&' => result.push_str("&amp;"),
            '<' => result.push_str("&lt;"),
            '>' => result.push_str("&gt;"),
            '"' => result.push_str("&quot;"),
            '\t' | '\n' | '\r' => result.push(character),
            '\u{fffe}' | '\u{ffff}' => {}
            character if character.is_control() => {}
            character => result.push(character),
        }
    }
    result
}

/// Whether any part of a document holds a picture.
pub fn has_pictures(document: &Document) -> bool {
    fn any(blocks: &[Block]) -> bool {
        blocks.iter().any(|block| match block {
            Block::Image(_) => true,
            Block::Quote(blocks) => any(blocks),
            Block::List { items, .. } => items.iter().any(|item| any(item)),
            _ => false,
        })
    }
    any(&document.blocks)
}
