//! Plain text in UTF-8.

use crate::model::{Block, Document, Table, plain_text};

pub fn write(document: &Document) -> Vec<u8> {
    let mut text = blocks(&document.blocks);
    text.push('\n');
    text.into_bytes()
}

fn blocks(content: &[Block]) -> String {
    content
        .iter()
        .map(block)
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}

fn block(block: &Block) -> String {
    match block {
        Block::Heading { content, .. } | Block::Paragraph { content, .. } => plain_text(content)
            .lines()
            .map(str::trim_end)
            .collect::<Vec<_>>()
            .join("\n"),
        Block::List {
            ordered,
            start,
            items,
        } => items
            .iter()
            .enumerate()
            .map(|(index, item)| {
                let marker = if *ordered {
                    format!("{}. ", start + index as u64)
                } else {
                    "• ".to_owned()
                };
                let indent = " ".repeat(marker.chars().count());
                let text = item.iter().map(self::block).collect::<Vec<_>>().join("\n");
                format!("{marker}{}", text.replace('\n', &format!("\n{indent}")))
            })
            .collect::<Vec<_>>()
            .join("\n"),
        Block::Table(table) => self::table(table),
        Block::Code(text) => text.clone(),
        Block::Quote(content) => blocks(content)
            .lines()
            .map(|line| format!("    {line}").trim_end().to_owned())
            .collect::<Vec<_>>()
            .join("\n"),
        Block::Image(picture) if picture.alt.is_empty() => String::new(),
        Block::Image(picture) => format!("[{}]", picture.alt),
        Block::Rule => "-".repeat(40),
        Block::PageBreak => String::new(),
    }
}

/// Cells are separated by tabs, so a table pastes into a spreadsheet.
fn table(table: &Table) -> String {
    let (columns, rows) = table.grid();
    rows.iter()
        .map(|row| {
            let mut cells = vec![String::new(); columns];
            for placed in row {
                if let Some(cell) = placed.cell {
                    cells[placed.column] = plain_text(&cell.content).replace('\n', " ");
                }
            }
            cells.join("\t").trim_end().to_owned()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_structure_readable() {
        let document = crate::read::parse_markdown(
            "# T\n\n1. a\n   - b\n2. c\n\n| x | y |\n|---|---|\n| 1 | 2 |\n",
        );
        assert_eq!(
            String::from_utf8(write(&document)).unwrap(),
            "T\n\n1. a\n   • b\n2. c\n\nx\ty\n1\t2\n"
        );
    }
}
