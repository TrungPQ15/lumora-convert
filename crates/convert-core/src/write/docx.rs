//! Word documents, written part by part.
//!
//! Headings, lists and tables use Word's own structures, so the result can be
//! edited, restyled and given a table of contents.

use std::fmt::Write as _;
use std::io::{Cursor, Write as _};
use std::sync::Arc;

use convert_types::Paper;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use super::{escape, is_landscape};
use crate::error::{Error, Result};
use crate::model::{Align, Block, Document, Inline, Picture, Placed, Run, Table};

/// Twentieths of a point, the unit of page measures.
const MARGIN: u32 = 1247;
const INDENT: u32 = 360;
/// Word knows nine list levels.
const MAX_LEVEL: usize = 8;
const EMU_PER_TWIP: u32 = 635;
const EMU_PER_PIXEL: u32 = 9525;

const DECLARATION: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#;
const RELATIONSHIPS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const OFFICE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

pub fn write(document: &Document, paper: Paper) -> Result<Vec<u8>> {
    let landscape = is_landscape(document);
    let (width, height) = match (paper, landscape) {
        (Paper::A4, false) => (11906, 16838),
        (Paper::A4, true) => (16838, 11906),
        (Paper::Letter, false) => (12240, 15840),
        (Paper::Letter, true) => (15840, 12240),
    };
    let mut body = Body {
        text_width: width - 2 * MARGIN,
        text_height: height - 2 * MARGIN,
        ..Body::default()
    };
    body.blocks(&document.blocks, Place::default());

    let orientation = if landscape {
        r#" w:orient="landscape""#
    } else {
        ""
    };
    let main = format!(
        r#"{DECLARATION}<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="{OFFICE}" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture"><w:body>{}<w:sectPr><w:pgSz w:w="{width}" w:h="{height}"{orientation}/><w:pgMar w:top="{MARGIN}" w:right="{MARGIN}" w:bottom="{MARGIN}" w:left="{MARGIN}" w:header="708" w:footer="708" w:gutter="0"/></w:sectPr></w:body></w:document>"#,
        body.xml
    );
    let title = escape(document.title.as_deref().unwrap_or_default());
    let core = format!(
        r#"{DECLARATION}<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>{title}</dc:title></cp:coreProperties>"#
    );

    let mut archive = ZipWriter::new(Cursor::new(Vec::new()));
    let mut add = |name: &str, data: &[u8], method: CompressionMethod| {
        archive
            .start_file(
                name,
                SimpleFileOptions::default().compression_method(method),
            )
            .map_err(Error::write)?;
        archive.write_all(data).map_err(Error::write)
    };
    for (name, text) in [
        ("[Content_Types].xml", CONTENT_TYPES.to_owned()),
        ("_rels/.rels", package_relationships()),
        ("docProps/core.xml", core),
        ("word/document.xml", main),
        ("word/styles.xml", STYLES.to_owned()),
        ("word/numbering.xml", numbering(&body.lists)),
        (
            "word/_rels/document.xml.rels",
            document_relationships(&body.links, &body.pictures),
        ),
    ] {
        add(name, text.as_bytes(), CompressionMethod::Deflated)?;
    }
    for (index, picture) in body.pictures.iter().enumerate() {
        // PNG and JPEG are compressed already.
        add(
            &format!("word/media/image{index}.{}", picture.kind.extension()),
            &picture.data,
            CompressionMethod::Stored,
        )?;
    }
    Ok(archive.finish().map_err(Error::write)?.into_inner())
}

/// Where a paragraph stands: in the page, a quote or a list item.
#[derive(Debug, Clone, Copy, Default)]
struct Place {
    /// Paragraph style, unless the block has one of its own.
    style: Option<&'static str>,
    /// Indentation in steps.
    depth: usize,
    /// List number and level, for the first paragraph of an item.
    item: Option<(usize, usize)>,
}

struct List {
    ordered: bool,
    level: usize,
    start: u64,
}

#[derive(Default)]
struct Body {
    xml: String,
    text_width: u32,
    text_height: u32,
    lists: Vec<List>,
    links: Vec<String>,
    pictures: Vec<Arc<Picture>>,
    /// The next paragraph starts a page.
    page_break: bool,
}

impl Body {
    fn blocks(&mut self, blocks: &[Block], place: Place) {
        for block in blocks {
            self.block(block, place);
        }
    }

    fn block(&mut self, block: &Block, place: Place) {
        match block {
            Block::Heading { level, content } => {
                let style = format!("Heading{level}");
                self.paragraph(Some(&style), place, Align::Start, |body| {
                    body.inlines(content, false);
                });
            }
            Block::Paragraph { content, align } => {
                self.paragraph(place.style, place, *align, |body| {
                    body.inlines(content, false);
                });
            }
            Block::List {
                ordered,
                start,
                items,
            } => self.list(*ordered, *start, items, place),
            Block::Table(table) => self.table(table),
            Block::Code(text) => {
                self.paragraph(Some("Code"), place, Align::Start, |body| {
                    body.run(&Run {
                        text: text.clone(),
                        ..Run::default()
                    });
                });
            }
            Block::Quote(blocks) => {
                let place = Place {
                    style: Some("Quote"),
                    depth: place.depth + 1,
                    item: place.item,
                };
                self.blocks(blocks, place);
            }
            Block::Image(picture) => {
                self.paragraph(None, place, Align::Start, |body| body.picture(picture));
            }
            Block::Rule => self.paragraph(Some("Rule"), place, Align::Start, |_| {}),
            Block::PageBreak => self.page_break = !self.xml.is_empty(),
        }
    }

    fn paragraph(
        &mut self,
        style: Option<&str>,
        place: Place,
        align: Align,
        content: impl FnOnce(&mut Self),
    ) {
        // The schema fixes the order of these elements.
        self.xml.push_str("<w:p><w:pPr>");
        if let Some(style) = style {
            let _ = write!(self.xml, r#"<w:pStyle w:val="{style}"/>"#);
        }
        if std::mem::take(&mut self.page_break) {
            self.xml.push_str("<w:pageBreakBefore/>");
        }
        if let Some((number, level)) = place.item {
            let _ = write!(
                self.xml,
                r#"<w:numPr><w:ilvl w:val="{level}"/><w:numId w:val="{number}"/></w:numPr>"#
            );
        } else if place.depth > 0 {
            let indent = INDENT * u32::try_from(place.depth.min(20)).unwrap_or(0);
            let _ = write!(self.xml, r#"<w:ind w:left="{indent}"/>"#);
        }
        match align {
            Align::Start => {}
            Align::Center => self.xml.push_str(r#"<w:jc w:val="center"/>"#),
            Align::End => self.xml.push_str(r#"<w:jc w:val="right"/>"#),
            Align::Justify => self.xml.push_str(r#"<w:jc w:val="both"/>"#),
        }
        self.xml.push_str("</w:pPr>");
        content(self);
        self.xml.push_str("</w:p>");
    }

    fn list(&mut self, ordered: bool, start: u64, items: &[Vec<Block>], place: Place) {
        let level = place.depth.min(MAX_LEVEL);
        // Every list has a number of its own, so counting starts again.
        self.lists.push(List {
            ordered,
            level,
            start,
        });
        let number = self.lists.len();
        for item in items {
            let inner = Place {
                style: place.style,
                depth: place.depth + 1,
                item: None,
            };
            let numbered = Place {
                item: Some((number, level)),
                ..inner
            };
            match item.split_first() {
                Some((first @ Block::Paragraph { .. }, rest)) => {
                    self.block(first, numbered);
                    self.blocks(rest, inner);
                }
                _ => {
                    // The marker needs a paragraph to stand in.
                    self.paragraph(place.style, numbered, Align::Start, |_| {});
                    self.blocks(item, inner);
                }
            }
        }
    }

    fn table(&mut self, table: &Table) {
        let (columns, rows) = table.grid();
        if columns == 0 {
            return;
        }
        if self.page_break {
            self.paragraph(None, Place::default(), Align::Start, |_| {});
        }
        let widths = column_widths(columns, table, self.text_width);
        self.xml.push_str(
            r#"<w:tbl><w:tblPr><w:tblStyle w:val="TableGrid"/><w:tblW w:w="0" w:type="auto"/></w:tblPr><w:tblGrid>"#,
        );
        for width in &widths {
            let _ = write!(self.xml, r#"<w:gridCol w:w="{width}"/>"#);
        }
        self.xml.push_str("</w:tblGrid>");

        // Word repeats a merged cell in every row it covers.
        let mut layout: Vec<Vec<Part>> = rows.iter().map(|_| Vec::new()).collect();
        for (index, row) in rows.iter().enumerate() {
            for placed in row {
                for (offset, line) in layout[index..index + placed.row_span]
                    .iter_mut()
                    .enumerate()
                {
                    line.push(Part {
                        placed: *placed,
                        continues: offset > 0,
                    });
                }
            }
        }
        for (index, mut row) in layout.into_iter().enumerate() {
            row.sort_by_key(|part| part.placed.column);
            let header = table.header && index == 0;
            self.xml.push_str("<w:tr>");
            if header {
                self.xml.push_str("<w:trPr><w:tblHeader/></w:trPr>");
            }
            for Part { placed, continues } in row {
                let (column, span) = (placed.column, placed.col_span);
                let width: u32 = widths[column..column + span].iter().sum();
                let _ = write!(
                    self.xml,
                    r#"<w:tc><w:tcPr><w:tcW w:w="{width}" w:type="dxa"/>"#
                );
                if span > 1 {
                    let _ = write!(self.xml, r#"<w:gridSpan w:val="{span}"/>"#);
                }
                if continues {
                    self.xml.push_str("<w:vMerge/>");
                } else if placed.row_span > 1 {
                    self.xml.push_str(r#"<w:vMerge w:val="restart"/>"#);
                }
                if header {
                    self.xml
                        .push_str(r#"<w:shd w:val="clear" w:color="auto" w:fill="F0F0F0"/>"#);
                }
                self.xml.push_str("</w:tcPr>");
                self.paragraph(Some("Cell"), Place::default(), Align::Start, |body| {
                    if let Some(cell) = placed.cell.filter(|_| !continues) {
                        body.inlines(&cell.content, header);
                    }
                });
                self.xml.push_str("</w:tc>");
            }
            self.xml.push_str("</w:tr>");
        }
        self.xml.push_str("</w:tbl>");
        // Two tables in a row would join without a paragraph between them.
        self.paragraph(Some("Cell"), Place::default(), Align::Start, |_| {});
    }

    fn inlines(&mut self, content: &[Inline], bold: bool) {
        for inline in content {
            match inline {
                Inline::Break => self.xml.push_str("<w:r><w:br/></w:r>"),
                Inline::Text(run) if bold => {
                    let mut run = run.clone();
                    run.style.bold = true;
                    self.run(&run);
                }
                Inline::Text(run) => self.run(run),
            }
        }
    }

    fn run(&mut self, run: &Run) {
        let style = &run.style;
        if let Some(link) = &style.link {
            self.links.push(link.clone());
            let _ = write!(self.xml, r#"<w:hyperlink r:id="link{}">"#, self.links.len());
        }
        self.xml.push_str("<w:r><w:rPr>");
        for (on, element) in [
            (style.link.is_some(), r#"<w:rStyle w:val="Hyperlink"/>"#),
            (
                style.code,
                r#"<w:rFonts w:ascii="Consolas" w:hAnsi="Consolas" w:cs="Consolas"/>"#,
            ),
            (style.bold, "<w:b/>"),
            (style.italic, "<w:i/>"),
            (style.strike, "<w:strike/>"),
            (style.underline, r#"<w:u w:val="single"/>"#),
        ] {
            if on {
                self.xml.push_str(element);
            }
        }
        self.xml.push_str("</w:rPr>");
        for (index, line) in run.text.split('\n').enumerate() {
            if index > 0 {
                self.xml.push_str("<w:br/>");
            }
            for (index, part) in line.split('\t').enumerate() {
                if index > 0 {
                    self.xml.push_str("<w:tab/>");
                }
                let _ = write!(
                    self.xml,
                    r#"<w:t xml:space="preserve">{}</w:t>"#,
                    escape(part)
                );
            }
        }
        self.xml.push_str("</w:r>");
        if style.link.is_some() {
            self.xml.push_str("</w:hyperlink>");
        }
    }

    fn picture(&mut self, picture: &Arc<Picture>) {
        let id = self.pictures.len();
        self.pictures.push(picture.clone());
        let width = u64::from(picture.width.max(1)) * u64::from(EMU_PER_PIXEL);
        let height = u64::from(picture.height.max(1)) * u64::from(EMU_PER_PIXEL);
        let room = |twips: u32| u64::from(twips) * u64::from(EMU_PER_TWIP);
        // Shrink to the page, keeping the proportions.
        let (width, height) = {
            let limited = width.min(room(self.text_width));
            let scaled = height * limited / width;
            let tallest = room(self.text_height) * 9 / 10;
            if scaled > tallest {
                ((limited * tallest / scaled).max(1), tallest)
            } else {
                (limited, scaled.max(1))
            }
        };
        let alt = escape(&picture.alt);
        let number = id + 1;
        let _ = write!(
            self.xml,
            r#"<w:r><w:drawing><wp:inline distT="0" distB="0" distL="0" distR="0"><wp:extent cx="{width}" cy="{height}"/><wp:docPr id="{number}" name="Picture {number}" descr="{alt}"/><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic><pic:nvPicPr><pic:cNvPr id="{number}" name="Picture {number}"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="image{id}"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{width}" cy="{height}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>"#
        );
    }
}

/// One row's share of a cell.
struct Part<'a> {
    placed: Placed<'a>,
    /// The cell started in a row above.
    continues: bool,
}

/// Share the text width by how much each column holds.
fn column_widths(columns: usize, table: &Table, available: u32) -> Vec<u32> {
    const PER_CHARACTER: u32 = 120;
    const PADDING: u32 = 260;
    let mut natural = vec![PADDING + 4 * PER_CHARACTER; columns];
    for placed in table.grid().1.into_iter().flatten() {
        let Some(cell) = placed.cell.filter(|_| placed.col_span == 1) else {
            continue;
        };
        let longest = crate::model::plain_text(&cell.content)
            .lines()
            .map(|line| line.chars().count())
            .max()
            .unwrap_or(0)
            .min(60);
        let width = PADDING + PER_CHARACTER * u32::try_from(longest).unwrap_or(60);
        natural[placed.column] = natural[placed.column].max(width);
    }
    let total: u32 = natural.iter().sum();
    if total > available {
        for width in &mut natural {
            let share = u64::from(*width) * u64::from(available) / u64::from(total);
            *width = u32::try_from(share).unwrap_or(1).max(1);
        }
    }
    natural
}

fn package_relationships() -> String {
    format!(
        r#"{DECLARATION}<Relationships xmlns="{RELATIONSHIPS}"><Relationship Id="document" Type="{OFFICE}/officeDocument" Target="word/document.xml"/><Relationship Id="core" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/></Relationships>"#
    )
}

fn document_relationships(links: &[String], pictures: &[Arc<Picture>]) -> String {
    let mut xml = format!(
        r#"{DECLARATION}<Relationships xmlns="{RELATIONSHIPS}"><Relationship Id="styles" Type="{OFFICE}/styles" Target="styles.xml"/><Relationship Id="numbering" Type="{OFFICE}/numbering" Target="numbering.xml"/>"#
    );
    for (index, link) in links.iter().enumerate() {
        let _ = write!(
            xml,
            r#"<Relationship Id="link{}" Type="{OFFICE}/hyperlink" Target="{}" TargetMode="External"/>"#,
            index + 1,
            escape(link)
        );
    }
    for (index, picture) in pictures.iter().enumerate() {
        let _ = write!(
            xml,
            r#"<Relationship Id="image{index}" Type="{OFFICE}/image" Target="media/image{index}.{}"/>"#,
            picture.kind.extension()
        );
    }
    xml.push_str("</Relationships>");
    xml
}

/// Two definitions, bullets and numbers, and one instance per list.
fn numbering(lists: &[List]) -> String {
    let mut xml = format!(
        r#"{DECLARATION}<w:numbering xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#
    );
    for ordered in [false, true] {
        let _ = write!(
            xml,
            r#"<w:abstractNum w:abstractNumId="{}"><w:multiLevelType w:val="hybridMultilevel"/>"#,
            usize::from(ordered)
        );
        for level in 0..=MAX_LEVEL {
            let (kind, text) = if ordered {
                ("decimal", format!("%{}.", level + 1))
            } else {
                ("bullet", ["•", "◦", "–"][level % 3].to_owned())
            };
            let left = INDENT * (u32::try_from(level).unwrap_or(0) + 1);
            let _ = write!(
                xml,
                r#"<w:lvl w:ilvl="{level}"><w:start w:val="1"/><w:numFmt w:val="{kind}"/><w:lvlText w:val="{text}"/><w:lvlJc w:val="left"/><w:pPr><w:ind w:left="{left}" w:hanging="{INDENT}"/></w:pPr></w:lvl>"#
            );
        }
        xml.push_str("</w:abstractNum>");
    }
    for (index, list) in lists.iter().enumerate() {
        let _ = write!(
            xml,
            r#"<w:num w:numId="{}"><w:abstractNumId w:val="{}"/>"#,
            index + 1,
            usize::from(list.ordered)
        );
        if list.ordered {
            let _ = write!(
                xml,
                r#"<w:lvlOverride w:ilvl="{}"><w:startOverride w:val="{}"/></w:lvlOverride>"#,
                list.level,
                list.start.min(32_767)
            );
        }
        xml.push_str("</w:num>");
    }
    xml.push_str("</w:numbering>");
    xml
}

const CONTENT_TYPES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Default Extension="jpg" ContentType="image/jpeg"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/><Override PartName="/word/numbering.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml"/><Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/></Types>"#;

const STYLES: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
    r#"<w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri" w:cs="Calibri"/><w:sz w:val="22"/><w:szCs w:val="22"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="140" w:line="269" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults>"#,
    r#"<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:qFormat/></w:style>"#,
    r#"<w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before="360" w:after="120"/><w:outlineLvl w:val="0"/></w:pPr><w:rPr><w:b/><w:sz w:val="36"/></w:rPr></w:style>"#,
    r#"<w:style w:type="paragraph" w:styleId="Heading2"><w:name w:val="heading 2"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before="300" w:after="100"/><w:outlineLvl w:val="1"/></w:pPr><w:rPr><w:b/><w:sz w:val="29"/></w:rPr></w:style>"#,
    r#"<w:style w:type="paragraph" w:styleId="Heading3"><w:name w:val="heading 3"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before="240" w:after="80"/><w:outlineLvl w:val="2"/></w:pPr><w:rPr><w:b/><w:sz w:val="25"/></w:rPr></w:style>"#,
    r#"<w:style w:type="paragraph" w:styleId="Heading4"><w:name w:val="heading 4"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before="200" w:after="60"/><w:outlineLvl w:val="3"/></w:pPr><w:rPr><w:b/></w:rPr></w:style>"#,
    r#"<w:style w:type="paragraph" w:styleId="Heading5"><w:name w:val="heading 5"/><w:basedOn w:val="Heading4"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:outlineLvl w:val="4"/></w:pPr></w:style>"#,
    r#"<w:style w:type="paragraph" w:styleId="Heading6"><w:name w:val="heading 6"/><w:basedOn w:val="Heading4"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:outlineLvl w:val="5"/></w:pPr></w:style>"#,
    r#"<w:style w:type="paragraph" w:styleId="Quote"><w:name w:val="Quote"/><w:basedOn w:val="Normal"/><w:qFormat/><w:pPr><w:pBdr><w:left w:val="single" w:sz="18" w:space="8" w:color="C8C8C8"/></w:pBdr></w:pPr><w:rPr><w:color w:val="555555"/></w:rPr></w:style>"#,
    r#"<w:style w:type="paragraph" w:customStyle="1" w:styleId="Code"><w:name w:val="Code"/><w:basedOn w:val="Normal"/><w:pPr><w:shd w:val="clear" w:color="auto" w:fill="F5F5F5"/><w:spacing w:line="240" w:lineRule="auto"/></w:pPr><w:rPr><w:rFonts w:ascii="Consolas" w:hAnsi="Consolas" w:cs="Consolas"/><w:sz w:val="19"/></w:rPr></w:style>"#,
    r#"<w:style w:type="paragraph" w:customStyle="1" w:styleId="Cell"><w:name w:val="Cell"/><w:basedOn w:val="Normal"/><w:pPr><w:spacing w:before="40" w:after="40" w:line="240" w:lineRule="auto"/></w:pPr></w:style>"#,
    r#"<w:style w:type="paragraph" w:customStyle="1" w:styleId="Rule"><w:name w:val="Rule"/><w:basedOn w:val="Normal"/><w:pPr><w:pBdr><w:bottom w:val="single" w:sz="6" w:space="1" w:color="B4B4B4"/></w:pBdr></w:pPr></w:style>"#,
    r#"<w:style w:type="character" w:styleId="Hyperlink"><w:name w:val="Hyperlink"/><w:rPr><w:color w:val="1A5FB4"/><w:u w:val="single"/></w:rPr></w:style>"#,
    r#"<w:style w:type="table" w:default="1" w:styleId="TableNormal"><w:name w:val="Normal Table"/><w:tblPr><w:tblInd w:w="0" w:type="dxa"/><w:tblCellMar><w:top w:w="0" w:type="dxa"/><w:left w:w="108" w:type="dxa"/><w:bottom w:w="0" w:type="dxa"/><w:right w:w="108" w:type="dxa"/></w:tblCellMar></w:tblPr></w:style>"#,
    r#"<w:style w:type="table" w:styleId="TableGrid"><w:name w:val="Table Grid"/><w:basedOn w:val="TableNormal"/><w:tblPr><w:tblBorders><w:top w:val="single" w:sz="4" w:space="0" w:color="B4B4B4"/><w:left w:val="single" w:sz="4" w:space="0" w:color="B4B4B4"/><w:bottom w:val="single" w:sz="4" w:space="0" w:color="B4B4B4"/><w:right w:val="single" w:sz="4" w:space="0" w:color="B4B4B4"/><w:insideH w:val="single" w:sz="4" w:space="0" w:color="B4B4B4"/><w:insideV w:val="single" w:sz="4" w:space="0" w:color="B4B4B4"/></w:tblBorders></w:tblPr></w:style>"#,
    "</w:styles>"
);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Cell;
    use crate::read::{parse_docx, parse_markdown};

    #[test]
    fn round_trips_through_the_reader() {
        let source = parse_markdown(
            "# One\n\nA **b** *c* ~~d~~ [link](https://example.com/?a=1&b=2) & <x>\n\n\
             3. three\n   - nested\n4. four\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n## Two\n\nEnd\n",
        );
        let result = parse_docx(&write(&source, Paper::A4).unwrap()).unwrap();
        assert_eq!(result.blocks[..2], source.blocks[..2]);
        let Block::List { ordered, items, .. } = &result.blocks[2] else {
            panic!("no list");
        };
        assert!(ordered);
        assert_eq!(items.len(), 2);
        assert!(matches!(items[0][1], Block::List { ordered: false, .. }));
        let Block::Table(table) = &result.blocks[3] else {
            panic!("no table");
        };
        assert!(table.header);
        assert_eq!(table.columns(), 2);
        assert_eq!(result.blocks[4..], source.blocks[4..]);
    }

    #[test]
    fn keeps_merged_cells() {
        let cell = |text: &str, col_span, row_span| Cell {
            col_span,
            row_span,
            ..Cell::new(vec![Inline::text(text)])
        };
        let table = Table {
            header: false,
            rows: vec![
                vec![cell("a", 1, 2), cell("b", 2, 1)],
                vec![cell("c", 1, 1), cell("d", 1, 1)],
            ],
        };
        let document = Document {
            title: None,
            landscape: false,
            blocks: vec![Block::Table(table.clone())],
        };
        let result = parse_docx(&write(&document, Paper::A4).unwrap()).unwrap();
        assert_eq!(result.blocks, [Block::Table(table)]);
    }
}
