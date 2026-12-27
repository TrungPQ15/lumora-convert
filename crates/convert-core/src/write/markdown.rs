//! GitHub-flavoured Markdown. Pictures go to a folder next to the file.

use std::fmt::Write;

use crate::model::{Block, Document, Inline, Run, Table};

/// Write a document. `pictures` is the name of the folder the pictures will be
/// saved in; the caller saves the returned `(file name, data)` pairs there.
pub fn write(document: &Document, pictures: &str) -> (Vec<u8>, Vec<(String, Vec<u8>)>) {
    let mut writer = Writer {
        folder: pictures.replace(' ', "%20"),
        pictures: Vec::new(),
    };
    let mut text = writer.blocks(&document.blocks);
    text.push('\n');
    (text.into_bytes(), writer.pictures)
}

struct Writer {
    folder: String,
    pictures: Vec<(String, Vec<u8>)>,
}

impl Writer {
    fn blocks(&mut self, blocks: &[Block]) -> String {
        let mut parts: Vec<String> = Vec::new();
        for block in blocks {
            let part = self.block(block);
            if !part.is_empty() {
                parts.push(part);
            }
        }
        parts.join("\n\n")
    }

    fn block(&mut self, block: &Block) -> String {
        match block {
            Block::Heading { level, content } => {
                let text = inlines(content).replace("  \n", " ");
                format!("{} {text}", "#".repeat(usize::from(*level)))
            }
            Block::Paragraph { content, .. } => line_start(&inlines(content)),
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
                        "- ".to_owned()
                    };
                    let mut parts = String::new();
                    for block in item {
                        let part = self.block(block);
                        if !parts.is_empty() {
                            // A nested list may follow its item directly.
                            parts.push_str(if matches!(block, Block::List { .. }) {
                                "\n"
                            } else {
                                "\n\n"
                            });
                        }
                        parts.push_str(&part);
                    }
                    format!("{marker}{}", indent(&parts, &" ".repeat(marker.len())))
                })
                .collect::<Vec<_>>()
                .join("\n"),
            Block::Table(table) => self::table(table),
            Block::Code(text) => {
                // The fence must be longer than any run of backticks inside.
                let longest = text
                    .split(|c| c != '`')
                    .map(str::len)
                    .max()
                    .unwrap_or_default();
                let fence = "`".repeat(longest.max(2) + 1);
                format!("{fence}\n{text}\n{fence}")
            }
            Block::Quote(blocks) => self
                .blocks(blocks)
                .lines()
                .map(|line| format!("> {line}").trim_end().to_owned())
                .collect::<Vec<_>>()
                .join("\n"),
            Block::Image(picture) => {
                let name = format!(
                    "image-{}.{}",
                    self.pictures.len() + 1,
                    picture.kind.extension()
                );
                let markdown = format!("![{}]({}/{name})", escape(&picture.alt), self.folder);
                self.pictures.push((name, picture.data.clone()));
                markdown
            }
            Block::Rule => "---".to_owned(),
            Block::PageBreak => String::new(),
        }
    }
}

fn table(table: &Table) -> String {
    let (columns, rows) = table.grid();
    if columns == 0 {
        return String::new();
    }
    let mut lines = Vec::with_capacity(rows.len() + 2);
    if !table.header {
        lines.push(format!("|{}", "  |".repeat(columns)));
        lines.push(format!("|{}", " --- |".repeat(columns)));
    }
    for (index, row) in rows.iter().enumerate() {
        // Markdown has no spans: the text stands in the first cell.
        let mut cells = vec![String::new(); columns];
        for placed in row {
            if let Some(cell) = placed.cell {
                cells[placed.column] = inlines(&cell.content)
                    .replace("  \n", "<br>")
                    .replace('|', "\\|");
            }
        }
        lines.push(format!("| {} |", cells.join(" | ")));
        if table.header && index == 0 {
            lines.push(format!("|{}", " --- |".repeat(columns)));
        }
    }
    lines.join("\n")
}

fn inlines(content: &[Inline]) -> String {
    let mut text = String::new();
    for inline in content {
        match inline {
            Inline::Break => text.push_str("  \n"),
            Inline::Text(run) => self::run(&mut text, run),
        }
    }
    text.trim_end_matches("  \n").to_owned()
}

fn run(text: &mut String, run: &Run) {
    // Emphasis only works when its markers touch a word, so the spaces around
    // the words move outside.
    let content = run.text.trim();
    if content.is_empty() {
        text.push_str(&run.text);
        return;
    }
    let start = run.text.len() - run.text.trim_start().len();
    text.push_str(&run.text[..start]);

    let style = &run.style;
    let marks: Vec<&str> = [
        (style.bold, "**"),
        (style.italic, "*"),
        (style.strike, "~~"),
    ]
    .into_iter()
    .filter_map(|(on, mark)| on.then_some(mark))
    .collect();
    if style.link.is_some() {
        text.push('[');
    }
    text.extend(marks.iter().copied());
    if style.code {
        let fence = if content.contains('`') { "`` " } else { "`" };
        let end: String = fence.chars().rev().collect();
        let _ = write!(text, "{fence}{content}{end}");
    } else {
        text.push_str(&escape(content));
    }
    text.extend(marks.iter().rev().copied());
    if let Some(link) = &style.link {
        let _ = write!(
            text,
            "]({})",
            link.replace(' ', "%20")
                .replace('(', "%28")
                .replace(')', "%29")
        );
    }
    text.push_str(&run.text[start + content.len()..]);
}

/// Escape what Markdown would read as formatting anywhere in a line.
fn escape(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    for character in text.chars() {
        if matches!(character, '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '~') {
            result.push('\\');
        }
        result.push(if character == '\n' { ' ' } else { character });
    }
    result
}

/// Escape what is only special at the start of a paragraph.
fn line_start(text: &str) -> String {
    text.split('\n')
        .map(|line| {
            let digits = line.bytes().take_while(u8::is_ascii_digit).count();
            let after = line[digits..].chars().next();
            if line.starts_with(['#', '>', '+', '=']) || line.starts_with("- ") || line == "---" {
                format!("\\{line}")
            } else if digits > 0 && matches!(after, Some('.' | ')')) {
                format!("{}\\{}", &line[..digits], &line[digits..])
            } else {
                line.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn indent(text: &str, by: &str) -> String {
    text.split('\n')
        .enumerate()
        .map(|(index, line)| {
            if index == 0 || line.is_empty() {
                line.to_owned()
            } else {
                format!("{by}{line}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Style;

    fn paragraph(text: &str) -> String {
        let document = Document {
            title: None,
            landscape: false,
            blocks: vec![Block::paragraph(vec![Inline::text(text)])],
        };
        String::from_utf8(write(&document, "x").0).unwrap()
    }

    #[test]
    fn escapes_only_what_matters() {
        assert_eq!(paragraph("1. a * b"), "1\\. a \\* b\n");
        assert_eq!(paragraph("# not a heading"), "\\# not a heading\n");
        assert_eq!(paragraph("3.5% của 20 (a-b)."), "3\\.5% của 20 (a-b).\n");
        assert_eq!(paragraph("plain - text"), "plain - text\n");
    }

    #[test]
    fn emphasis_hugs_the_words() {
        let bold = Style {
            bold: true,
            ..Style::default()
        };
        let text = inlines(&[
            Inline::text("a"),
            Inline::styled(" b ", bold),
            Inline::text("c"),
        ]);
        assert_eq!(text, "a **b** c");
    }

    #[test]
    fn round_trips_through_the_reader() {
        let source = "# Title\n\nText **bold** and *it*.\n\n- a\n  - b\n- c\n\n\
                      | x | y |\n| --- | --- |\n| 1 | 2\\|3 |\n\n```\ncode\n```\n\n> quote\n";
        let document = crate::read::parse_markdown(source);
        assert_eq!(String::from_utf8(write(&document, "x").0).unwrap(), source);
    }
}
