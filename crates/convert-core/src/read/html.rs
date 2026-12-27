//! HTML pages. Scripts never run and nothing is fetched.

use std::path::Path;
use std::sync::Arc;

use scraper::{ElementRef, Html, Node};

use super::docx::flatten;
use super::picture;
use crate::model::{Align, Block, Cell, Document, Inline, Style, Table, plain_text, push_text};

/// Deepest nesting whose structure is kept; deeper elements give their text.
/// Pages from page builders stay far below this.
const MAX_DEPTH: usize = 200;

pub fn parse(html: &str, folder: Option<&Path>) -> Document {
    let page = Html::parse_document(html);
    let mut flow = Flow::default();
    let reader = Reader { folder };
    reader.children(page.root_element(), &Style::default(), &mut flow);
    flow.flush();
    Document {
        title: page
            .root_element()
            .descendent_elements()
            .find(|element| element.value().name() == "title")
            .map(|title| {
                collapse(&title.text().collect::<String>())
                    .trim()
                    .to_owned()
            })
            .filter(|title| !title.is_empty()),
        landscape: false,
        blocks: flow.blocks,
    }
}

#[derive(Default)]
struct Flow {
    blocks: Vec<Block>,
    content: Vec<Inline>,
    align: Align,
    depth: usize,
}

impl Flow {
    fn take(&mut self) -> Vec<Inline> {
        let mut content = std::mem::take(&mut self.content);
        while matches!(content.last(), Some(Inline::Break)) {
            content.pop();
        }
        if let Some(Inline::Text(last)) = content.last_mut() {
            last.text.truncate(last.text.trim_end().len());
        }
        content
    }

    fn flush(&mut self) {
        let content = self.take();
        if !plain_text(&content).trim().is_empty() {
            self.blocks.push(Block::Paragraph {
                content,
                align: self.align,
            });
        }
    }

    fn text(&mut self, text: &str, style: &Style) {
        let mut text = collapse(text);
        // Space at the start of a line, or after another space, is not shown.
        let after_space = match self.content.last() {
            None | Some(Inline::Break) => true,
            Some(Inline::Text(run)) => run.text.ends_with(' '),
        };
        if after_space {
            text = text.trim_start().to_owned();
        }
        push_text(&mut self.content, &text, style);
    }
}

struct Reader<'a> {
    folder: Option<&'a Path>,
}

impl Reader<'_> {
    fn children(&self, element: ElementRef, style: &Style, flow: &mut Flow) {
        if flow.depth > MAX_DEPTH {
            flow.text(&element.text().collect::<String>(), style);
            return;
        }
        flow.depth += 1;
        for child in element.children() {
            match child.value() {
                Node::Text(text) => flow.text(text, style),
                Node::Element(_) => {
                    if let Some(element) = ElementRef::wrap(child) {
                        self.element(element, style, flow);
                    }
                }
                _ => {}
            }
        }
        flow.depth -= 1;
    }

    /// The blocks of an element that stands on its own, such as a list item.
    fn contained(&self, element: ElementRef, style: &Style, depth: usize) -> Vec<Block> {
        let mut flow = Flow {
            depth,
            ..Flow::default()
        };
        self.children(element, style, &mut flow);
        flow.flush();
        flow.blocks
    }

    fn element(&self, element: ElementRef, style: &Style, flow: &mut Flow) {
        let value = element.value();
        if value.attr("hidden").is_some() {
            return;
        }
        let with = |change: fn(&mut Style)| {
            let mut style = style.clone();
            change(&mut style);
            style
        };
        match value.name() {
            "head" | "script" | "style" | "template" | "noscript" | "svg" | "iframe" | "select"
            | "button" | "video" | "audio" | "canvas" => {}
            "b" | "strong" => self.children(element, &with(|s| s.bold = true), flow),
            "i" | "em" | "cite" | "dfn" => {
                self.children(element, &with(|s| s.italic = true), flow);
            }
            "u" | "ins" => self.children(element, &with(|s| s.underline = true), flow),
            "s" | "del" | "strike" => self.children(element, &with(|s| s.strike = true), flow),
            "code" | "kbd" | "samp" | "tt" => {
                self.children(element, &with(|s| s.code = true), flow);
            }
            "a" => {
                let link = value
                    .attr("href")
                    .filter(|href| {
                        ["http://", "https://", "mailto:"]
                            .iter()
                            .any(|scheme| href.starts_with(scheme))
                    })
                    .map(str::to_owned);
                let style = Style {
                    link: link.or_else(|| style.link.clone()),
                    ..style.clone()
                };
                self.children(element, &style, flow);
            }
            "br" => flow.content.push(Inline::Break),
            "hr" => {
                flow.flush();
                flow.blocks.push(Block::Rule);
            }
            "img" => {
                let alt = value.attr("alt").unwrap_or_default();
                let picture = value
                    .attr("src")
                    .and_then(|address| picture::resolve(address, self.folder, alt));
                match picture {
                    Some(picture) => {
                        flow.flush();
                        flow.blocks.push(Block::Image(Arc::new(picture)));
                    }
                    None => flow.text(alt, style),
                }
            }
            name @ ("h1" | "h2" | "h3" | "h4" | "h5" | "h6") => {
                flow.flush();
                self.children(element, style, flow);
                let content = flow.take();
                if !plain_text(&content).trim().is_empty() {
                    flow.blocks.push(Block::Heading {
                        level: name.as_bytes()[1] - b'0',
                        content,
                    });
                }
            }
            "ul" | "ol" | "menu" => {
                flow.flush();
                let items = element
                    .child_elements()
                    .map(|item| self.contained(item, style, flow.depth))
                    .filter(|blocks| !blocks.is_empty())
                    .collect::<Vec<_>>();
                if !items.is_empty() {
                    flow.blocks.push(Block::List {
                        ordered: value.name() == "ol",
                        start: value
                            .attr("start")
                            .and_then(|start| start.parse().ok())
                            .unwrap_or(1),
                        items,
                    });
                }
            }
            "blockquote" => {
                flow.flush();
                let blocks = self.contained(element, style, flow.depth);
                flow.blocks.push(Block::Quote(blocks));
            }
            "pre" => {
                flow.flush();
                let text: String = element.text().collect();
                flow.blocks
                    .push(Block::Code(text.trim_matches('\n').to_owned()));
            }
            "table" => {
                flow.flush();
                self.table(element, style, flow);
            }
            // Inline elements without a meaning of their own.
            "span" | "font" | "small" | "big" | "label" | "abbr" | "time" | "mark" | "sub"
            | "sup" | "q" | "bdi" | "bdo" | "data" | "var" | "wbr" => {
                self.children(element, style, flow);
            }
            // Everything else starts and ends a block, known or not.
            _ => {
                flow.flush();
                let outer = flow.align;
                flow.align = alignment(element).unwrap_or(outer);
                self.children(element, style, flow);
                flow.flush();
                flow.align = outer;
            }
        }
    }

    fn table(&self, element: ElementRef, style: &Style, flow: &mut Flow) {
        let mut rows = Vec::new();
        let mut pictures = Vec::new();
        let mut header = false;
        for section in element.child_elements() {
            let section_rows: Vec<ElementRef> = match section.value().name() {
                "tr" => vec![section],
                "thead" | "tbody" | "tfoot" => section
                    .child_elements()
                    .filter(|row| row.value().name() == "tr")
                    .collect(),
                "caption" => {
                    flow.blocks
                        .extend(self.contained(section, style, flow.depth));
                    continue;
                }
                _ => continue,
            };
            for row in section_rows {
                let mut cells = Vec::new();
                let mut heads = true;
                for cell in row.child_elements() {
                    let head = match cell.value().name() {
                        "th" => true,
                        "td" => false,
                        _ => continue,
                    };
                    heads &= head;
                    let span = |name| {
                        cell.value()
                            .attr(name)
                            .and_then(|span| span.parse::<usize>().ok())
                            .unwrap_or(1)
                            .clamp(1, 1000)
                    };
                    let mut content = Vec::new();
                    let blocks = self.contained(cell, style, flow.depth);
                    flatten(blocks, &mut content, &mut pictures, "");
                    cells.push(Cell {
                        content,
                        col_span: span("colspan"),
                        row_span: span("rowspan"),
                    });
                }
                if cells.is_empty() {
                    continue;
                }
                header |= rows.is_empty() && heads;
                rows.push(cells);
            }
        }
        if !rows.is_empty() {
            let mut table = Table {
                header: false,
                rows,
            };
            if header {
                table.mark_header();
            }
            flow.blocks.push(Block::Table(table));
        }
        flow.blocks.extend(pictures);
    }
}

fn alignment(element: ElementRef) -> Option<Align> {
    let value = element.value();
    let align = value.attr("align").map(str::to_owned).or_else(|| {
        let style = value.attr("style")?.to_ascii_lowercase();
        let (_, align) = style.split_once("text-align")?;
        Some(
            align
                .trim_start_matches([':', ' '])
                .chars()
                .take_while(char::is_ascii_alphabetic)
                .collect(),
        )
    })?;
    match align.to_ascii_lowercase().as_str() {
        "center" => Some(Align::Center),
        "right" | "end" => Some(Align::End),
        "justify" => Some(Align::Justify),
        "left" | "start" => Some(Align::Start),
        _ => None,
    }
}

/// Collapse white space as browsers do, keeping non-breaking spaces.
fn collapse(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut space = false;
    for character in text.chars() {
        if matches!(character, ' ' | '\t' | '\n' | '\r' | '\u{c}') {
            if !space {
                result.push(' ');
            }
            space = true;
        } else {
            result.push(character);
            space = false;
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_structure_and_ignores_scripts() {
        let document = parse(
            "<html><head><title>T  x</title><style>p{}</style></head><body>
             <h2>Head</h2><script>alert(1)</script>
             <p align=center>one   <b>two</b>
             three</p><ul><li>a<ul><li>b</li></ul></li></ul>
             <table><tr><th>x</th></tr><tr><td>1</td></tr></table></body></html>",
            None,
        );
        assert_eq!(document.title.as_deref(), Some("T x"));
        assert_eq!(document.blocks.len(), 4);
        let Block::Paragraph { content, align } = &document.blocks[1] else {
            panic!("not a paragraph");
        };
        assert_eq!(plain_text(content), "one two three");
        assert_eq!(*align, Align::Center);
        let Block::Table(table) = &document.blocks[3] else {
            panic!("not a table");
        };
        assert!(table.header);
        assert_eq!(table.rows.len(), 2);
    }

    #[test]
    fn survives_absurd_nesting() {
        let document = parse(&format!("{}deep", "<div>".repeat(20_000)), None);
        assert!(!document.is_empty());
    }

    #[test]
    fn drops_links_that_run_code() {
        let document = parse("<a href='javascript:x()'>a</a>", None);
        let Block::Paragraph { content, .. } = &document.blocks[0] else {
            panic!("not a paragraph");
        };
        assert_eq!(content, &[Inline::text("a")]);
    }
}
