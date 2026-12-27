//! PDF files: text, headings, tables and pictures in reading order.
//!
//! A PDF stores where glyphs are drawn, not paragraphs, so the structure is
//! reconstructed. Pages without text (scans) have nothing to extract.

use convert_types::ErrorCode;
use pdf_oxide::PdfDocument;
use pdf_oxide::converters::ConversionOptions;

use super::markdown;
use crate::error::{Error, Result};
use crate::model::{Block, Document};

pub fn read(bytes: Vec<u8>) -> Result<Document> {
    let pdf = PdfDocument::from_bytes(bytes).map_err(Error::damaged)?;
    if pdf.is_encrypted() && !pdf.authenticate(b"").unwrap_or(false) {
        return Err(ErrorCode::Encrypted.into());
    }
    let options = ConversionOptions {
        include_images: true,
        embed_images: true,
        expand_ligatures: true,
        ..ConversionOptions::default()
    };
    let pages = pdf.page_count().map_err(Error::damaged)?;
    let mut blocks = Vec::new();
    let mut has_text = false;
    for page in 0..pages {
        let markdown = pdf.to_markdown(page, &options).map_err(Error::damaged)?;
        let content = markdown::parse(&markdown, None).blocks;
        has_text |= content
            .iter()
            .any(|block| !matches!(block, Block::Image(_) | Block::Rule));
        blocks.extend(content);
    }
    if !has_text {
        return Err(ErrorCode::NoText.into());
    }
    Ok(Document {
        title: None,
        landscape: false,
        blocks,
    })
}
