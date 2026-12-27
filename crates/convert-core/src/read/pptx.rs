//! PowerPoint presentations: every slide becomes a titled section.

use std::collections::HashMap;
use std::sync::Arc;

use roxmltree::Node;

use super::docx::flatten;
use super::lists::{self, Item};
use super::package::{NodeExt, Package, Target, parse};
use super::picture;
use crate::error::Result;
use crate::model::{Block, Cell, Document, Inline, Picture, Style, Table, plain_text, push_text};

const PRESENTATION: &str = "ppt/presentation.xml";

pub fn read(bytes: &[u8]) -> Result<Document> {
    let mut package = Package::open(bytes)?;
    let xml = package.required_text(PRESENTATION)?;
    let relationships = package.relationships(PRESENTATION)?;
    let tree = parse(&xml)?;
    let slides: Vec<String> = tree
        .root_element()
        .child("sldIdLst")
        .into_iter()
        .flat_map(|list| list.children())
        .filter_map(|slide| {
            // `id` exists twice: the slide's own number and the relationship.
            let id = slide
                .attributes()
                .find(|a| a.name() == "id" && a.namespace().is_some())?;
            match relationships.get(id.value())? {
                Target::Part(part) => Some(part.clone()),
                Target::External(_) => None,
            }
        })
        .collect();

    let mut blocks = Vec::new();
    for slide in slides {
        let content = read_slide(&mut package, &slide)?;
        if content.is_empty() {
            continue;
        }
        if !blocks.is_empty() {
            blocks.push(Block::PageBreak);
        }
        blocks.extend(content);
    }
    Ok(Document {
        title: None,
        landscape: true,
        blocks,
    })
}

fn read_slide(package: &mut Package, part: &str) -> Result<Vec<Block>> {
    let Some(xml) = package.text(part)? else {
        return Ok(Vec::new());
    };
    let relationships = package.relationships(part)?;
    let mut pictures = HashMap::new();
    for (id, target) in &relationships {
        if let Target::Part(part) = target
            && part.contains("/media/")
            && let Some(data) = package.part(part)?
            && let Ok(picture) = picture::load(&data, "")
        {
            pictures.insert(id.clone(), Arc::new(picture));
        }
    }
    let tree = parse(&xml)?;
    let mut slide = Slide {
        relationships,
        pictures,
        title: None,
        blocks: Vec::new(),
    };
    if let Some(shapes) = tree.descendants().find(|n| n.is("spTree")) {
        slide.shapes(shapes);
    }
    let mut blocks = Vec::new();
    if let Some(content) = slide.title {
        blocks.push(Block::Heading { level: 1, content });
    }
    blocks.extend(slide.blocks);
    Ok(blocks)
}

struct Slide {
    relationships: HashMap<String, Target>,
    pictures: HashMap<String, Arc<Picture>>,
    title: Option<Vec<Inline>>,
    blocks: Vec<Block>,
}

impl Slide {
    fn shapes(&mut self, parent: Node) {
        for node in parent.children().filter(Node::is_element) {
            match node.tag_name().name() {
                "sp" => self.shape(node),
                "grpSp" => self.shapes(node),
                "pic" => self.picture(node),
                "graphicFrame" => {
                    if let Some(table) = node.descendants().find(|n| n.is("tbl")) {
                        self.table(table);
                    }
                }
                "AlternateContent" => {
                    if let Some(choice) = node.child("Choice").or_else(|| node.child("Fallback")) {
                        self.shapes(choice);
                    }
                }
                _ => {}
            }
        }
    }

    fn shape(&mut self, node: Node) {
        let Some(body) = node.child("txBody") else {
            return;
        };
        let placeholder = node.descendants().find(|n| n.is("ph"));
        let kind = placeholder.map(|p| p.attr("type").unwrap_or("body"));
        match kind {
            Some("title" | "ctrTitle") if self.title.is_none() => {
                let mut content = Vec::new();
                flatten(self.text(body, false), &mut content, &mut Vec::new(), "");
                if !plain_text(&content).trim().is_empty() {
                    self.title = Some(content);
                }
            }
            // The page number, date and footer repeat on every slide.
            Some("sldNum" | "dt" | "ftr") => {}
            Some("body") => {
                let blocks = self.text(body, true);
                self.blocks.extend(blocks);
            }
            _ => {
                let blocks = self.text(body, false);
                self.blocks.extend(blocks);
            }
        }
    }

    /// Paragraphs of a text body. Body placeholders are bulleted by default.
    fn text(&self, body: Node, bulleted: bool) -> Vec<Block> {
        let mut blocks = Vec::new();
        let mut items = Vec::new();
        for paragraph in body.children().filter(|n| n.is("p")) {
            let content = self.runs(paragraph);
            if plain_text(&content).trim().is_empty() {
                continue;
            }
            let properties = paragraph.child("pPr");
            let has = |name| properties.is_some_and(|p| p.child(name).is_some());
            let block = Block::paragraph(content);
            if has("buAutoNum") || has("buChar") || (bulleted && !has("buNone")) {
                items.push(Item {
                    level: properties
                        .and_then(|p| p.attr("lvl"))
                        .and_then(|level| level.parse().ok())
                        .unwrap_or(0),
                    ordered: has("buAutoNum"),
                    start: 1,
                    blocks: vec![block],
                });
            } else {
                blocks.extend(lists::nest(std::mem::take(&mut items)));
                blocks.push(block);
            }
        }
        blocks.extend(lists::nest(items));
        blocks
    }

    fn runs(&self, paragraph: Node) -> Vec<Inline> {
        let mut content = Vec::new();
        for node in paragraph.children().filter(Node::is_element) {
            match node.tag_name().name() {
                "r" | "fld" => {
                    let properties = node.child("rPr");
                    let on = |name| {
                        properties
                            .and_then(|p| p.attr(name))
                            .is_some_and(|value| !matches!(value, "0" | "false" | "none"))
                    };
                    let link = properties
                        .and_then(|p| p.child("hlinkClick"))
                        .and_then(|link| link.attr("id"))
                        .and_then(|id| match self.relationships.get(id)? {
                            Target::External(url) => Some(url.clone()),
                            Target::Part(_) => None,
                        });
                    let style = Style {
                        bold: on("b"),
                        italic: on("i"),
                        underline: on("u") && link.is_none(),
                        strike: properties
                            .and_then(|p| p.attr("strike"))
                            .is_some_and(|value| value != "noStrike"),
                        code: false,
                        link,
                    };
                    let text = node.child("t").and_then(|t| t.text()).unwrap_or_default();
                    push_text(&mut content, text, &style);
                }
                "br" => content.push(Inline::Break),
                _ => {}
            }
        }
        content
    }

    fn picture(&mut self, node: Node) {
        let alt = node
            .descendants()
            .find(|n| n.is("cNvPr"))
            .and_then(|n| n.attr("descr"))
            .unwrap_or_default();
        let picture = node
            .descendants()
            .find(|n| n.is("blip"))
            .and_then(|n| n.attr("embed"))
            .and_then(|id| self.pictures.get(id));
        if let Some(picture) = picture {
            self.blocks.push(Block::Image(Arc::new(Picture {
                alt: alt.to_owned(),
                ..Picture::clone(picture)
            })));
        }
    }

    fn table(&mut self, node: Node) {
        let header = node
            .child("tblPr")
            .and_then(|p| p.attr("firstRow"))
            .is_some_and(|value| value == "1" || value == "true");
        let span = |cell: Node, name| {
            cell.attr(name)
                .and_then(|value| value.parse::<usize>().ok())
                .unwrap_or(1)
                .clamp(1, 100)
        };
        let rows = node
            .children()
            .filter(|n| n.is("tr"))
            .map(|row| {
                row.children()
                    .filter(|n| n.is("tc"))
                    .filter(|cell| cell.attr("hMerge").is_none() && cell.attr("vMerge").is_none())
                    .map(|cell| {
                        let mut content = Vec::new();
                        if let Some(body) = cell.child("txBody") {
                            let blocks = self.text(body, false);
                            flatten(blocks, &mut content, &mut Vec::new(), "");
                        }
                        Cell {
                            content,
                            col_span: span(cell, "gridSpan"),
                            row_span: span(cell, "rowSpan"),
                        }
                    })
                    .collect()
            })
            .collect();
        self.blocks.push(Block::Table(Table { header, rows }));
    }
}
