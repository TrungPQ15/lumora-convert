//! Markdown, including the Markdown that [`super::pdf`] extracts from pages.

use std::path::Path;
use std::sync::Arc;

use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};

use super::picture;
use super::text::lines;
use crate::model::{Block, Cell, Document, Inline, Style, Table, push_text};

/// Deepest nesting that is kept; anything deeper joins the level above. No
/// real document gets here, but a crafted one must not exhaust the stack.
const MAX_DEPTH: usize = 32;

/// Parse Markdown. Pictures are read only from `folder` and below; remote ones
/// leave their description in the text.
pub fn parse(text: &str, folder: Option<&Path>) -> Document {
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_YAML_STYLE_METADATA_BLOCKS;
    let mut builder = Builder {
        folder,
        stack: vec![Frame::default()],
        style: Style::default(),
        lists: Vec::new(),
        table: None,
        code: None,
        picture: None,
        skipping: false,
    };
    for event in Parser::new_ext(text, options) {
        builder.event(event);
    }
    while builder.stack.len() > 1 {
        builder.stack.pop();
    }
    let mut root = builder.stack.pop().unwrap_or_default();
    root.flush();
    Document {
        title: None,
        landscape: false,
        blocks: root.blocks,
    }
}

/// Blocks being collected for one container: the page, a quote or a list item.
#[derive(Default)]
struct Frame {
    blocks: Vec<Block>,
    content: Vec<Inline>,
}

impl Frame {
    /// End the paragraph in progress, such as the text of a tight list item.
    fn flush(&mut self) {
        if !self.content.is_empty() {
            let content = std::mem::take(&mut self.content);
            self.blocks.push(Block::paragraph(content));
        }
    }
}

struct List {
    start: Option<u64>,
    items: Vec<Vec<Block>>,
}

struct Builder<'a> {
    folder: Option<&'a Path>,
    stack: Vec<Frame>,
    style: Style,
    lists: Vec<List>,
    table: Option<Table>,
    code: Option<String>,
    /// The address and description of the picture being read.
    picture: Option<(String, String)>,
    /// Inside front matter, which is not part of the text.
    skipping: bool,
}

impl Builder<'_> {
    fn frame(&mut self) -> &mut Frame {
        if self.stack.is_empty() {
            self.stack.push(Frame::default());
        }
        let last = self.stack.len() - 1;
        &mut self.stack[last]
    }

    fn text(&mut self, text: &str) {
        if self.skipping {
            return;
        }
        if let Some((_, alt)) = &mut self.picture {
            alt.push_str(text);
        } else if let Some(code) = &mut self.code {
            code.push_str(text);
        } else {
            let style = self.style.clone();
            push_text(&mut self.frame().content, text, &style);
        }
    }

    fn event(&mut self, event: Event) {
        match event {
            Event::Start(tag) => self.start(tag),
            Event::End(tag) => self.end(tag),
            Event::Text(text) => self.text(&text),
            Event::Code(text) => {
                let style = Style {
                    code: true,
                    ..self.style.clone()
                };
                push_text(&mut self.frame().content, &text, &style);
            }
            Event::SoftBreak => self.text(" "),
            Event::HardBreak => self.frame().content.push(Inline::Break),
            Event::Rule => {
                self.frame().flush();
                self.frame().blocks.push(Block::Rule);
            }
            Event::TaskListMarker(done) => self.text(if done { "☑ " } else { "☐ " }),
            Event::InlineHtml(tag) => match tag.trim().to_ascii_lowercase().as_str() {
                "<br>" | "<br/>" | "<br />" => self.frame().content.push(Inline::Break),
                "<u>" => self.style.underline = true,
                "</u>" => self.style.underline = false,
                _ => {}
            },
            // Raw HTML blocks are page furniture such as badges and comments.
            _ => {}
        }
    }

    fn start(&mut self, tag: Tag) {
        match tag {
            Tag::Paragraph => self.frame().flush(),
            Tag::Heading { .. } => self.frame().flush(),
            Tag::BlockQuote(_) => {
                self.frame().flush();
                self.stack.push(Frame::default());
            }
            Tag::CodeBlock(CodeBlockKind::Fenced(_) | CodeBlockKind::Indented) => {
                self.frame().flush();
                self.code = Some(String::new());
            }
            Tag::List(start) => {
                self.frame().flush();
                self.lists.push(List {
                    start,
                    items: Vec::new(),
                });
            }
            Tag::Item => self.stack.push(Frame::default()),
            Tag::Table(_) => {
                self.frame().flush();
                self.table = Some(Table {
                    header: true,
                    rows: Vec::new(),
                });
            }
            Tag::TableHead | Tag::TableRow => {
                if let Some(table) = &mut self.table {
                    table.rows.push(Vec::new());
                }
            }
            Tag::TableCell => self.stack.push(Frame::default()),
            Tag::Emphasis => self.style.italic = true,
            Tag::Strong => self.style.bold = true,
            Tag::Strikethrough => self.style.strike = true,
            Tag::Link { dest_url, .. } => self.style.link = Some(dest_url.to_string()),
            Tag::Image { dest_url, .. } => {
                self.picture = Some((dest_url.to_string(), String::new()));
            }
            Tag::MetadataBlock(_) => self.skipping = true,
            _ => {}
        }
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Paragraph => self.frame().flush(),
            TagEnd::Heading(level) => {
                let content = std::mem::take(&mut self.frame().content);
                self.frame().blocks.push(Block::Heading {
                    level: level_number(level),
                    content,
                });
            }
            TagEnd::BlockQuote(_) => {
                let blocks = self.close();
                if self.stack.len() > MAX_DEPTH {
                    self.frame().blocks.extend(blocks);
                } else {
                    self.frame().blocks.push(Block::Quote(blocks));
                }
            }
            TagEnd::CodeBlock => {
                if let Some(code) = self.code.take() {
                    self.frame()
                        .blocks
                        .push(Block::Code(code.trim_end_matches('\n').to_owned()));
                }
            }
            TagEnd::Item => {
                let blocks = self.close();
                if let Some(list) = self.lists.last_mut() {
                    list.items.push(blocks);
                }
            }
            TagEnd::List(_) => {
                if let Some(list) = self.lists.pop() {
                    if self.stack.len() > MAX_DEPTH {
                        self.frame().blocks.extend(list.items.into_iter().flatten());
                        return;
                    }
                    self.frame().blocks.push(Block::List {
                        ordered: list.start.is_some(),
                        start: list.start.unwrap_or(1),
                        items: list.items,
                    });
                }
            }
            TagEnd::TableCell => {
                let content = self.stack.pop().map(|frame| frame.content);
                if let Some(row) = self.table.as_mut().and_then(|t| t.rows.last_mut()) {
                    row.push(Cell::new(content.unwrap_or_default()));
                }
            }
            TagEnd::Table => {
                if let Some(mut table) = self.table.take() {
                    // A table needs a header row in Markdown, even an empty one.
                    if table
                        .rows
                        .first()
                        .is_some_and(|row| row.iter().all(|cell| cell.content.is_empty()))
                    {
                        table.rows.remove(0);
                        table.header = false;
                    } else {
                        table.mark_header();
                    }
                    self.frame().blocks.push(Block::Table(table));
                }
            }
            TagEnd::Emphasis => self.style.italic = false,
            TagEnd::Strong => self.style.bold = false,
            TagEnd::Strikethrough => self.style.strike = false,
            TagEnd::Link => self.style.link = None,
            TagEnd::Image => self.end_picture(),
            TagEnd::MetadataBlock(_) => self.skipping = false,
            _ => {}
        }
    }

    fn close(&mut self) -> Vec<Block> {
        let mut frame = self.stack.pop().unwrap_or_default();
        frame.flush();
        frame.blocks
    }

    fn end_picture(&mut self) {
        let Some((address, alt)) = self.picture.take() else {
            return;
        };
        match picture::resolve(&address, self.folder, &alt) {
            // A cell cannot hold a picture; its description stands in for it.
            Some(picture) if self.table.is_none() => {
                self.frame().flush();
                self.frame().blocks.push(Block::Image(Arc::new(picture)));
            }
            _ => self.frame().content.extend(lines(&alt)),
        }
    }
}

fn level_number(level: HeadingLevel) -> u8 {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::plain_text;

    #[test]
    fn reads_the_common_blocks() {
        let document = parse(
            "---\ntitle: x\n---\n# One\n\nA **b** [c](https://example.com)\n\n- x\n  - y\n- z\n\n\
             3. three\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n```rs\nlet x;\n```\n\n> q\n",
            None,
        );
        let kinds: Vec<_> = document
            .blocks
            .iter()
            .map(|block| match block {
                Block::Heading { .. } => "heading",
                Block::Paragraph { .. } => "paragraph",
                Block::List { ordered: false, .. } => "bullets",
                Block::List { ordered: true, .. } => "numbers",
                Block::Table(_) => "table",
                Block::Code(_) => "code",
                Block::Quote(_) => "quote",
                _ => "other",
            })
            .collect();
        assert_eq!(
            kinds,
            [
                "heading",
                "paragraph",
                "bullets",
                "numbers",
                "table",
                "code",
                "quote"
            ]
        );
        let Block::List { items, .. } = &document.blocks[2] else {
            unreachable!()
        };
        assert_eq!(items.len(), 2);
        assert!(matches!(items[0][1], Block::List { .. }));
        assert!(matches!(document.blocks[3], Block::List { start: 3, .. }));
    }

    #[test]
    fn survives_absurd_nesting() {
        let document = parse(&format!("{} deep", ">".repeat(50_000)), None);
        assert!(!document.is_empty());
    }

    #[test]
    fn remote_pictures_leave_their_description() {
        let document = parse("![a chart](https://example.com/x.png)", None);
        let Block::Paragraph { content, .. } = &document.blocks[0] else {
            panic!("not a paragraph");
        };
        assert_eq!(plain_text(content), "a chart");
    }
}
