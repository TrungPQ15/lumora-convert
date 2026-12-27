//! Word documents.
//!
//! Reads the text body with headings, emphasis, links, lists, tables,
//! pictures, text boxes and footnotes. Headers, footers and comments are left
//! out: they belong to the page, not to the text.

use std::collections::HashMap;
use std::sync::Arc;

use roxmltree::Node;

use super::lists::{self, Item};
use super::package::{NodeExt, Package, Target, parse};
use super::picture;
use crate::error::Result;
use crate::model::{
    Align, Block, Cell, Document, Inline, Picture, Style, Table, plain_text, push_text,
};

/// Deepest nesting of tables and text boxes that is followed.
const MAX_DEPTH: usize = 24;

const BODY: &str = "word/document.xml";

pub fn read(bytes: &[u8]) -> Result<Document> {
    let mut package = Package::open(bytes)?;
    let xml = package.required_text(BODY)?;
    let styles = match package.text("word/styles.xml")? {
        Some(xml) => Styles::parse(&xml)?,
        None => Styles::default(),
    };
    let numbering = match package.text("word/numbering.xml")? {
        Some(xml) => Numbering::parse(&xml)?,
        None => Numbering::default(),
    };
    let relationships = package.relationships(BODY)?;
    let mut pictures = HashMap::new();
    for (id, target) in &relationships {
        if let Target::Part(part) = target
            && part.contains("/media/")
            && let Some(data) = package.part(part)?
            // Vector formats such as EMF cannot be embedded; the text matters more.
            && let Ok(picture) = picture::load(&data, "")
        {
            pictures.insert(id.clone(), Arc::new(picture));
        }
    }

    let tree = parse(&xml)?;
    let mut reader = Reader {
        styles,
        numbering,
        relationships,
        pictures,
        notes: Vec::new(),
        depth: 0,
    };
    let body = tree.root_element().child("body");
    let mut blocks = body.map_or_else(Vec::new, |body| reader.blocks(body));

    if !reader.notes.is_empty()
        && let Some(xml) = package.text("word/footnotes.xml")?
    {
        blocks.extend(reader.footnotes(&xml)?);
    }
    Ok(Document {
        title: None,
        landscape: false,
        blocks,
    })
}

struct Reader {
    styles: Styles,
    numbering: Numbering,
    relationships: HashMap<String, Target>,
    pictures: HashMap<String, Arc<Picture>>,
    /// Ids of the footnotes, in the order the text refers to them.
    notes: Vec<String>,
    depth: usize,
}

/// A paragraph, with what has to stand on its own after it.
#[derive(Default)]
struct Flow {
    blocks: Vec<Block>,
    content: Vec<Inline>,
}

impl Reader {
    /// The blocks of a container: the body, a cell or a text box.
    fn blocks(&mut self, container: Node) -> Vec<Block> {
        if self.depth > MAX_DEPTH {
            return Vec::new();
        }
        self.depth += 1;
        let mut blocks = Vec::new();
        let mut items: Vec<Item> = Vec::new();
        for node in content_nodes(container) {
            if node.is("p") {
                match self.paragraph(node) {
                    Paragraph::Item(item) => items.push(item),
                    Paragraph::Blocks(content) => {
                        blocks.extend(lists::nest(std::mem::take(&mut items)));
                        blocks.extend(content);
                    }
                }
            } else if node.is("tbl") {
                blocks.extend(lists::nest(std::mem::take(&mut items)));
                blocks.extend(self.table(node));
            }
        }
        blocks.extend(lists::nest(items));
        self.depth -= 1;
        blocks
    }

    fn paragraph(&mut self, node: Node) -> Paragraph {
        let properties = node.child("pPr");
        let style = properties
            .and_then(|p| p.child_val("pStyle"))
            .and_then(|id| self.styles.get(id));
        let level = properties
            .and_then(|p| p.child_val("outlineLvl"))
            .and_then(|level| level.parse::<u8>().ok())
            .filter(|level| *level < 9)
            .map(|level| level + 1)
            .or_else(|| style.as_ref().and_then(|s| s.heading));
        let align = match properties.and_then(|p| p.child_val("jc")) {
            Some("center") => Align::Center,
            Some("right" | "end") => Align::End,
            Some("both" | "distribute") => Align::Justify,
            Some(_) => Align::Start,
            None => style.as_ref().map(|s| s.align).unwrap_or_default(),
        };
        let numbering = properties
            .and_then(|p| p.child("numPr"))
            .map(|number| {
                (
                    number.child_val("numId").map(str::to_owned),
                    number.child_val("ilvl").and_then(|l| l.parse().ok()),
                )
            })
            .or_else(|| {
                let (id, level) = style.as_ref()?.numbering.clone()?;
                Some((Some(id), Some(level)))
            })
            // Zero switches the numbering of a style off.
            .filter(|(id, _)| id.as_deref() != Some("0"));

        let base = Style {
            bold: style.as_ref().is_some_and(|s| s.bold) && level.is_none(),
            italic: style.as_ref().is_some_and(|s| s.italic),
            ..Style::default()
        };
        let mut flow = Flow::default();
        self.inlines(node, &base, &mut flow);

        if let Some(level) = level
            && !plain_text(&flow.content).trim().is_empty()
        {
            let mut blocks = flow.blocks;
            blocks.push(Block::Heading {
                level: level.clamp(1, 6),
                content: flow.content,
            });
            return Paragraph::Blocks(blocks);
        }

        let mut blocks = flow.blocks;
        if !flow.content.is_empty() {
            blocks.push(Block::Paragraph {
                content: flow.content,
                align,
            });
        }
        if let Some((Some(id), depth)) = numbering
            && let Some(kind) = self.numbering.level(&id, depth.unwrap_or(0))
            && !blocks.is_empty()
        {
            let nesting = style.as_ref().map_or(0, |s| s.nesting);
            return Paragraph::Item(Item {
                level: depth.unwrap_or(0) + nesting,
                ordered: kind.ordered,
                start: kind.start,
                blocks,
            });
        }
        Paragraph::Blocks(blocks)
    }

    /// Runs, links and fields inside a paragraph.
    fn inlines(&mut self, node: Node, base: &Style, flow: &mut Flow) {
        for child in content_nodes(node) {
            match child.tag_name().name() {
                "r" => self.run(child, base, flow),
                "hyperlink" => {
                    let link = child
                        .attr("id")
                        .and_then(|id| self.relationships.get(id))
                        .and_then(|target| match target {
                            Target::External(url) => Some(url.clone()),
                            Target::Part(_) => None,
                        });
                    let style = Style {
                        link: link.or_else(|| base.link.clone()),
                        ..base.clone()
                    };
                    self.inlines(child, &style, flow);
                }
                // Accepted insertions count, deletions do not.
                "ins" | "moveTo" | "smartTag" | "fldSimple" => self.inlines(child, base, flow),
                _ => {}
            }
        }
    }

    fn run(&mut self, node: Node, base: &Style, flow: &mut Flow) {
        let mut style = base.clone();
        if let Some(properties) = node.child("rPr") {
            if properties.flag("vanish") {
                return;
            }
            if let Some(id) = properties.child_val("rStyle")
                && let Some(named) = self.styles.get(id)
            {
                style.bold |= named.bold;
                style.italic |= named.italic;
            }
            if properties.child("b").is_some() {
                style.bold = properties.flag("b");
            }
            if properties.child("i").is_some() {
                style.italic = properties.flag("i");
            }
            style.underline = properties.flag("u") && style.link.is_none();
            style.strike = properties.flag("strike") || properties.flag("dstrike");
        }
        for child in content_nodes(node) {
            match child.tag_name().name() {
                "t" => push_text(&mut flow.content, child.text().unwrap_or_default(), &style),
                "tab" => push_text(&mut flow.content, "    ", &style),
                "noBreakHyphen" => push_text(&mut flow.content, "\u{2011}", &style),
                "br" | "cr" => {
                    if child.attr("type") == Some("page") {
                        self.stand_alone(Block::PageBreak, flow);
                    } else {
                        flow.content.push(Inline::Break);
                    }
                }
                "footnoteReference" => {
                    if let Some(id) = child.attr("id") {
                        self.notes.push(id.to_owned());
                        let mark = format!("[{}]", self.notes.len());
                        push_text(&mut flow.content, &mark, &Style::default());
                    }
                }
                "drawing" | "pict" | "object" => self.drawing(child, flow),
                _ => {}
            }
        }
    }

    /// Pictures and text boxes. Both become blocks of their own.
    fn drawing(&mut self, node: Node, flow: &mut Flow) {
        let alt = node
            .descendants()
            .find(|n| n.is("docPr"))
            .and_then(|n| n.attr("descr"))
            .unwrap_or_default();
        let text_box = node.descendants().find(|n| n.is("txbxContent"));
        if let Some(text_box) = text_box {
            for block in self.blocks(text_box) {
                self.stand_alone(block, flow);
            }
            return;
        }
        for image in node.descendants() {
            let id = match image.tag_name().name() {
                "blip" => image.attr("embed"),
                "imagedata" => image.attr("id"),
                _ => None,
            };
            if let Some(picture) = id.and_then(|id| self.pictures.get(id)) {
                let picture = Arc::new(Picture {
                    alt: alt.to_owned(),
                    ..Picture::clone(picture)
                });
                self.stand_alone(Block::Image(picture), flow);
            }
        }
    }

    /// End the text so far and put a block after it.
    fn stand_alone(&self, block: Block, flow: &mut Flow) {
        let content = std::mem::take(&mut flow.content);
        if !plain_text(&content).trim().is_empty() {
            flow.blocks.push(Block::paragraph(content));
        }
        flow.blocks.push(block);
    }

    fn table(&mut self, node: Node) -> Vec<Block> {
        let rows: Vec<Node> = content_nodes(node).filter(|n| n.is("tr")).collect();

        // A table with one cell is a frame around text, not data.
        if let [row] = rows.as_slice() {
            let mut cells = content_nodes(*row).filter(|n| n.is("tc"));
            if let (Some(cell), None) = (cells.next(), cells.next()) {
                return self.blocks(cell);
            }
        }

        let mut pictures = Vec::new();
        let mut table = Table::default();
        // For each grid column, the row and cell a vertical merge started in.
        let mut merges: HashMap<usize, (usize, usize)> = HashMap::new();
        for (index, row) in rows.iter().enumerate() {
            let mut cells = Vec::new();
            let mut column = 0;
            for cell in content_nodes(*row).filter(|n| n.is("tc")) {
                let properties = cell.child("tcPr");
                let span = properties
                    .and_then(|p| p.child_val("gridSpan"))
                    .and_then(|span| span.parse::<usize>().ok())
                    .unwrap_or(1)
                    .clamp(1, 63);
                let merge = properties.and_then(|p| p.child("vMerge"));
                let continues = merge.is_some_and(|merge| merge.attr("val") != Some("restart"));
                if continues && let Some((row, cell)) = merges.get(&column) {
                    let origin: &mut Cell = &mut table.rows[*row][*cell];
                    origin.row_span = index - row + 1;
                } else {
                    if merge.is_some() {
                        merges.insert(column, (index, cells.len()));
                    } else {
                        merges.remove(&column);
                    }
                    let mut content = Vec::new();
                    flatten(self.blocks(cell), &mut content, &mut pictures, "");
                    cells.push(Cell {
                        content,
                        col_span: span,
                        row_span: 1,
                    });
                }
                column += span;
            }
            table.rows.push(cells);
        }
        let declared = rows
            .first()
            .and_then(|row| row.child("trPr"))
            .is_some_and(|properties| properties.flag("tblHeader"));
        if rows.len() > 1 && (declared || table.is_header_bold()) {
            table.mark_header();
        }

        let mut blocks = vec![Block::Table(table)];
        blocks.extend(pictures);
        blocks
    }

    fn footnotes(&mut self, xml: &str) -> Result<Vec<Block>> {
        let tree = parse(xml)?;
        let notes = std::mem::take(&mut self.notes);
        let mut blocks = vec![Block::Rule];
        for (index, id) in notes.iter().enumerate() {
            let note = tree
                .root_element()
                .children()
                .find(|n| n.is("footnote") && n.attr("id") == Some(id));
            let Some(note) = note else { continue };
            let mut content = vec![Inline::text(format!("[{}] ", index + 1))];
            let mut pictures = Vec::new();
            flatten(self.blocks(note), &mut content, &mut pictures, "");
            blocks.push(Block::paragraph(content));
        }
        Ok(blocks)
    }
}

enum Paragraph {
    Item(Item),
    Blocks(Vec<Block>),
}

/// Child elements, looking through wrappers that only add behaviour: content
/// controls and compatibility alternatives.
fn content_nodes<'a, 'input: 'a>(
    node: Node<'a, 'input>,
) -> Box<dyn Iterator<Item = Node<'a, 'input>> + 'a> {
    Box::new(node.children().filter(Node::is_element).flat_map(|child| {
        match child.tag_name().name() {
            "sdt" => child
                .child("sdtContent")
                .map_or_else(|| empty(), content_nodes),
            "AlternateContent" => child
                .child("Choice")
                .or_else(|| child.child("Fallback"))
                .map_or_else(|| empty(), content_nodes),
            _ => Box::new(std::iter::once(child)),
        }
    }))
}

fn empty<'a, 'input: 'a>() -> Box<dyn Iterator<Item = Node<'a, 'input>> + 'a> {
    Box::new(std::iter::empty())
}

/// Reduce blocks to inline content for a table cell. Pictures cannot stand in
/// a cell of the model, so they are collected and follow the table.
pub(super) fn flatten(
    blocks: Vec<Block>,
    content: &mut Vec<Inline>,
    pictures: &mut Vec<Block>,
    prefix: &str,
) {
    for block in blocks {
        let line = |content: &mut Vec<Inline>| {
            let started = content
                .iter()
                .any(|inline| matches!(inline, Inline::Text(run) if !run.text.is_empty()));
            if started
                && !matches!(content.last(), Some(Inline::Text(run)) if run.text.ends_with("] "))
            {
                content.push(Inline::Break);
            }
            if !prefix.is_empty() {
                content.push(Inline::text(prefix));
            }
        };
        match block {
            Block::Heading { content: text, .. } | Block::Paragraph { content: text, .. } => {
                line(content);
                content.extend(text);
            }
            Block::Code(text) => {
                line(content);
                content.extend(super::text::lines(&text));
            }
            Block::List {
                ordered,
                start,
                items,
            } => {
                for (index, item) in items.into_iter().enumerate() {
                    let marker = if ordered {
                        format!("{}. ", start + index as u64)
                    } else {
                        "• ".to_owned()
                    };
                    flatten(item, content, pictures, &marker);
                }
            }
            Block::Quote(blocks) => flatten(blocks, content, pictures, prefix),
            Block::Table(table) => {
                for row in table.rows {
                    line(content);
                    for (index, cell) in row.into_iter().enumerate() {
                        if index > 0 {
                            content.push(Inline::text(" | "));
                        }
                        content.extend(cell.content);
                    }
                }
            }
            Block::Image(_) => pictures.push(block),
            Block::Rule | Block::PageBreak => {}
        }
    }
}

/// What a named style means for the text.
#[derive(Debug, Clone, Default)]
struct NamedStyle {
    based_on: Option<String>,
    heading: Option<u8>,
    align: Align,
    bold: bool,
    italic: bool,
    numbering: Option<(String, usize)>,
    /// Word's own "List Bullet 2" and its relatives are nested by name.
    nesting: usize,
}

#[derive(Default)]
struct Styles(HashMap<String, NamedStyle>);

impl Styles {
    fn parse(xml: &str) -> Result<Self> {
        let tree = parse(xml)?;
        let mut styles = HashMap::new();
        for node in tree.root_element().children().filter(|n| n.is("style")) {
            let Some(id) = node.attr("styleId") else {
                continue;
            };
            let name = node.child_val("name").unwrap_or(id).to_ascii_lowercase();
            let paragraph = node.child("pPr");
            let run = node.child("rPr");
            let heading = match name.as_str() {
                "title" => Some(1),
                name => name
                    .strip_prefix("heading ")
                    .and_then(|level| level.parse::<u8>().ok()),
            }
            .or_else(|| {
                paragraph?
                    .child_val("outlineLvl")?
                    .parse::<u8>()
                    .ok()
                    .filter(|level| *level < 9)
                    .map(|level| level + 1)
            });
            let numbering = paragraph.and_then(|p| p.child("numPr")).and_then(|number| {
                Some((
                    number.child_val("numId")?.to_owned(),
                    number
                        .child_val("ilvl")
                        .and_then(|level| level.parse().ok())
                        .unwrap_or(0),
                ))
            });
            let nesting = name
                .strip_prefix("list bullet ")
                .or_else(|| name.strip_prefix("list number "))
                .and_then(|level| level.parse::<usize>().ok())
                .map_or(0, |level| level.clamp(1, 9) - 1);
            styles.insert(
                id.to_owned(),
                NamedStyle {
                    based_on: node.child_val("basedOn").map(str::to_owned),
                    heading,
                    align: match paragraph.and_then(|p| p.child_val("jc")) {
                        Some("center") => Align::Center,
                        Some("right" | "end") => Align::End,
                        Some("both") => Align::Justify,
                        _ => Align::Start,
                    },
                    bold: run.is_some_and(|r| r.flag("b")),
                    italic: run.is_some_and(|r| r.flag("i")),
                    numbering,
                    nesting,
                },
            );
        }
        Ok(Self(styles))
    }

    /// A style with what it inherits.
    fn get(&self, id: &str) -> Option<NamedStyle> {
        let mut style = self.0.get(id)?.clone();
        let mut parent = style.based_on.clone();
        // Bounded, because a damaged file can inherit in a circle.
        for _ in 0..10 {
            let Some(base) = parent.as_deref().and_then(|id| self.0.get(id)) else {
                break;
            };
            style.heading = style.heading.or(base.heading);
            style.bold |= base.bold;
            style.italic |= base.italic;
            if style.align == Align::Start {
                style.align = base.align;
            }
            style.nesting = style.nesting.max(base.nesting);
            style.numbering = style.numbering.or_else(|| base.numbering.clone());
            parent = base.based_on.clone();
        }
        Some(style)
    }
}

#[derive(Debug, Clone, Copy)]
struct ListLevel {
    ordered: bool,
    start: u64,
}

#[derive(Default)]
struct Numbering {
    /// Levels of each numbering instance.
    instances: HashMap<String, Vec<ListLevel>>,
}

impl Numbering {
    fn parse(xml: &str) -> Result<Self> {
        let tree = parse(xml)?;
        let root = tree.root_element();
        let definitions: HashMap<&str, Vec<ListLevel>> = root
            .children()
            .filter(|n| n.is("abstractNum"))
            .filter_map(|node| {
                let levels = node
                    .children()
                    .filter(|n| n.is("lvl"))
                    .map(|level| ListLevel {
                        ordered: !matches!(level.child_val("numFmt"), Some("bullet" | "none")),
                        start: level
                            .child_val("start")
                            .and_then(|start| start.parse().ok())
                            .unwrap_or(1),
                    })
                    .collect();
                Some((node.attr("abstractNumId")?, levels))
            })
            .collect();
        let instances = root
            .children()
            .filter(|n| n.is("num"))
            .filter_map(|node| {
                let levels = definitions.get(node.child_val("abstractNumId")?)?;
                Some((node.attr("numId")?.to_owned(), levels.clone()))
            })
            .collect();
        Ok(Self { instances })
    }

    fn level(&self, id: &str, level: usize) -> Option<ListLevel> {
        self.instances.get(id)?.get(level).copied()
    }
}
