//! Readers: from a file on disk to the document model.

mod docx;
mod html;
mod lists;
mod markdown;
mod package;
mod pdf;
mod picture;
mod pptx;
mod sheet;
mod text;

use std::fs;
use std::path::Path;

use convert_types::{ErrorCode, Family, Format};

use crate::error::{Error, Result};
use crate::model::{Block, Cell, Document, Inline, Table, Workbook};

pub use picture::decode as decode_picture;

#[cfg(test)]
pub fn parse_markdown(text: &str) -> Document {
    markdown::parse(text, None)
}

#[cfg(test)]
pub fn parse_docx(bytes: &[u8]) -> Result<Document> {
    docx::read(bytes)
}

/// Largest number of sheet cells laid out as pages. Beyond this a page layout
/// takes minutes and nobody reads it; XLSX and CSV targets have no limit.
const MAX_PAGE_CELLS: usize = 200_000;

/// Read any supported file, except those that need LibreOffice, as a document.
pub fn document(path: &Path, format: Format) -> Result<Document> {
    let document = match format {
        Format::Docx => docx::read(&bytes(path)?)?,
        Format::Pptx => pptx::read(&bytes(path)?)?,
        Format::Pdf => pdf::read(bytes(path)?)?,
        Format::Md => markdown::parse(&text::decode(&bytes(path)?), path.parent()),
        Format::Html => html::parse(&text::decode(&bytes(path)?), path.parent()),
        Format::Txt => text::parse(&text::decode(&bytes(path)?)),
        _ if format.family() == Family::Sheet => sheets_as_document(workbook(path, format)?)?,
        _ if format.family() == Family::Image => {
            let alt = stem(path);
            Document {
                title: None,
                landscape: false,
                blocks: vec![Block::Image(picture::load(&bytes(path)?, &alt)?.into())],
            }
        }
        _ => return Err(ErrorCode::OfficeNeeded.into()),
    };
    if document.is_empty() {
        return Err(ErrorCode::Empty.into());
    }
    Ok(document)
}

/// Read a spreadsheet, keeping numbers as numbers.
pub fn workbook(path: &Path, format: Format) -> Result<Workbook> {
    let workbook = match format {
        Format::Csv => sheet::parse_csv(&text::decode(&bytes(path)?), &stem(path))?,
        _ => sheet::read(&bytes(path)?)?,
    };
    if workbook.sheets.iter().all(|sheet| sheet.rows.is_empty()) {
        return Err(ErrorCode::Empty.into());
    }
    Ok(workbook)
}

pub fn bytes(path: &Path) -> Result<Vec<u8>> {
    let data = fs::read(path).map_err(|e| Error::new(ErrorCode::ReadFailed, e))?;
    if data.is_empty() {
        return Err(ErrorCode::Empty.into());
    }
    Ok(data)
}

fn stem(path: &Path) -> String {
    path.file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

/// Lay sheets out as titled tables. Hidden sheets stay hidden: a PDF must not
/// reveal what the spreadsheet does not show.
fn sheets_as_document(workbook: Workbook) -> Result<Document> {
    let visible: Vec<_> = workbook
        .sheets
        .into_iter()
        .filter(|sheet| !sheet.hidden && !sheet.rows.is_empty())
        .collect();
    let cells: usize = visible
        .iter()
        .flat_map(|sheet| &sheet.rows)
        .map(Vec::len)
        .sum();
    if cells > MAX_PAGE_CELLS {
        return Err(Error::new(
            ErrorCode::TooLarge,
            format!("{cells} cells, at most {MAX_PAGE_CELLS}"),
        ));
    }

    let titled = visible.len() > 1;
    let mut blocks = Vec::new();
    for sheet in visible {
        if !blocks.is_empty() {
            blocks.push(Block::PageBreak);
        }
        if titled {
            blocks.push(Block::Heading {
                level: 1,
                content: vec![Inline::text(sheet.name)],
            });
        }
        let rows = sheet
            .rows
            .iter()
            .map(|row| {
                row.iter()
                    .map(|value| Cell::new(text::lines(&value.display())))
                    .collect()
            })
            .collect();
        blocks.push(Block::Table(Table { header: true, rows }));
    }
    Ok(Document {
        title: None,
        landscape: false,
        blocks,
    })
}
