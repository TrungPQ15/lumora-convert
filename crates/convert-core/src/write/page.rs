//! PDF pages, laid out by Typst inside the app.

use std::fmt::Write;
use std::sync::{Arc, LazyLock};

use convert_types::{ErrorCode, Paper};
use typst::diag::{FileError, FileResult};
use typst::foundations::{Bytes, Datetime, Duration};
use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt, World};
use typst_kit::fonts::{self, FontStore};
use typst_pdf::PdfOptions;

use super::is_landscape;
use crate::error::{Error, Result};
use crate::model::{Align, Block, Document, Inline, Picture, Table};

/// The bundled fonts, which cover Latin (Vietnamese included), Greek and
/// Cyrillic, then the fonts of the computer for every other script.
static FONTS: LazyLock<FontStore> = LazyLock::new(|| {
    let mut store = FontStore::new();
    store.extend(fonts::embedded());
    store.extend(fonts::system());
    store
});

static LIBRARY: LazyLock<LazyHash<Library>> =
    LazyLock::new(|| LazyHash::new(<Library as LibraryExt>::default()));

pub fn write(document: &Document, paper: Paper) -> Result<Vec<u8>> {
    let layout = Layout::new(document, paper);
    let mut markup = Markup {
        layout,
        depth: 0,
        source: String::new(),
        pictures: Vec::new(),
    };
    if let [Block::Image(picture)] = document.blocks.as_slice() {
        markup.picture_page(picture);
    } else {
        markup.preamble(document);
        markup.blocks(&document.blocks);
    }

    let world = PageWorld::new(markup.source, markup.pictures)?;
    let result = typst::compile::<typst_layout::PagedDocument>(&world);
    // Typst remembers layouts for editors; a converter never needs them again.
    typst::comemo::evict(0);
    let pages = result.output.map_err(internal)?;
    typst_pdf::pdf(&pages, &PdfOptions::default()).map_err(internal)
}

/// The markup is generated here, so an error in it is a bug, not a bad file.
fn internal(errors: impl IntoIterator<Item = typst::diag::SourceDiagnostic>) -> Error {
    let detail = errors
        .into_iter()
        .next()
        .map(|error| error.message.to_string())
        .unwrap_or_default();
    Error::new(ErrorCode::Internal, detail)
}

/// Page geometry in points.
struct Layout {
    paper: &'static str,
    flipped: bool,
    text_width: f64,
    text_height: f64,
}

const MARGIN: f64 = 62.0;

impl Layout {
    fn new(document: &Document, paper: Paper) -> Self {
        let (name, width, height) = match paper {
            Paper::A4 => ("a4", 595.28, 841.89),
            Paper::Letter => ("us-letter", 612.0, 792.0),
        };
        let flipped = match document.blocks.as_slice() {
            [Block::Image(picture)] => picture.width > picture.height,
            _ => is_landscape(document),
        };
        let (width, height) = if flipped {
            (height, width)
        } else {
            (width, height)
        };
        Self {
            paper: name,
            flipped,
            text_width: width - 2.0 * MARGIN,
            text_height: height - 2.0 * MARGIN,
        }
    }
}

/// Builds Typst markup. All text goes in as quoted strings, so nothing in a
/// document can be read as markup or code.
struct Markup {
    layout: Layout,
    /// How many list items surround the current block.
    depth: usize,
    source: String,
    pictures: Vec<Arc<Picture>>,
}

impl Markup {
    fn preamble(&mut self, document: &Document) {
        let Layout { paper, flipped, .. } = self.layout;
        let title = document
            .title
            .as_deref()
            .map_or_else(|| "none".to_owned(), quote);
        let _ = write!(
            self.source,
            "#set document(title: {title})
#set page(paper: \"{paper}\", flipped: {flipped}, margin: {MARGIN}pt)
#set text(font: \"Libertinus Serif\", size: 11pt, hyphenate: false)
#set par(leading: 0.62em, spacing: 1em)
#set list(marker: ([•], [◦], [–]), spacing: 0.62em)
#set enum(spacing: 0.62em)
#set table(stroke: 0.5pt + luma(180), inset: (x: 6pt, y: 5pt))
#show heading: set block(above: 1.4em, below: 0.7em)
#show heading.where(level: 1): set text(size: 18pt)
#show heading.where(level: 2): set text(size: 14.5pt)
#show heading.where(level: 3): set text(size: 12.5pt)
#show link: set text(fill: rgb(\"#1a5fb4\"))
#show raw: set text(font: \"DejaVu Sans Mono\", size: 0.82em)
#show raw.where(block: true): block.with(fill: luma(246), inset: 8pt, radius: 3pt, width: 100%)
#show table.cell: set par(leading: 0.5em)
"
        );
    }

    /// A page of its own for a picture: turned to fit, as large as possible
    /// without enlarging a small one beyond its size on screen.
    fn picture_page(&mut self, picture: &Arc<Picture>) {
        let Layout { paper, flipped, .. } = self.layout;
        let margin = 28.0;
        let extra = 2.0 * (MARGIN - margin);
        let (width, _) = fit(
            picture,
            self.layout.text_width + extra,
            self.layout.text_height + extra,
        );
        let path = self.picture_path(picture);
        let alt = quote(&picture.alt);
        let _ = write!(
            self.source,
            "#set page(paper: \"{paper}\", flipped: {flipped}, margin: {margin}pt)
#align(center + horizon, image({path}, width: {width}pt, alt: {alt}))
"
        );
    }

    fn picture_path(&mut self, picture: &Arc<Picture>) -> String {
        let path = format!("\"/{}.{}\"", self.pictures.len(), picture.kind.extension());
        self.pictures.push(picture.clone());
        path
    }

    fn blocks(&mut self, blocks: &[Block]) {
        for block in blocks {
            self.block(block);
        }
    }

    fn block(&mut self, block: &Block) {
        match block {
            Block::Heading { level, content } => {
                let _ = write!(self.source, "#heading(level: {level})[");
                self.inlines(content);
                self.source.push_str("]\n");
            }
            Block::Paragraph { content, align } => {
                let (open, close) = match align {
                    Align::Start => ("#par[", "]\n"),
                    Align::Center => ("#align(center)[#par[", "]]\n"),
                    Align::End => ("#align(end)[#par[", "]]\n"),
                    Align::Justify => ("#par(justify: true)[", "]\n"),
                };
                self.source.push_str(open);
                self.inlines(content);
                self.source.push_str(close);
            }
            Block::List {
                ordered,
                start,
                items,
            } => {
                // A list stands apart from the text around it, but not from the
                // item it belongs to.
                let outer = self.depth == 0;
                if outer {
                    self.source.push_str("#block(above: 1em, below: 1em)[");
                }
                if *ordered {
                    let _ = write!(self.source, "#enum(start: {start}");
                } else {
                    self.source.push_str("#list(");
                }
                for (index, item) in items.iter().enumerate() {
                    if *ordered || index > 0 {
                        self.source.push(',');
                    }
                    self.source.push('[');
                    self.item(item);
                    self.source.push(']');
                }
                self.source.push_str(if outer { ")]\n" } else { ")\n" });
            }
            Block::Table(table) => self.table(table),
            Block::Code(text) => {
                let _ = writeln!(self.source, "#raw(block: true, {})", quote(text));
            }
            Block::Quote(blocks) => {
                self.source.push_str("#quote(block: true)[");
                self.blocks(blocks);
                self.source.push_str("]\n");
            }
            Block::Image(picture) => {
                let (width, _) = fit(
                    picture,
                    self.layout.text_width,
                    // Leave room for a caption on the same page.
                    self.layout.text_height * 0.9,
                );
                let path = self.picture_path(picture);
                let alt = quote(&picture.alt);
                let _ = writeln!(
                    self.source,
                    "#block(image({path}, width: {width}pt, alt: {alt}))"
                );
            }
            Block::Rule => self
                .source
                .push_str("#line(length: 100%, stroke: 0.5pt + luma(180))\n"),
            Block::PageBreak => self.source.push_str("#pagebreak(weak: true)\n"),
        }
    }

    /// The first paragraph of a list item stands next to its marker.
    fn item(&mut self, blocks: &[Block]) {
        self.depth += 1;
        match blocks.split_first() {
            Some((Block::Paragraph { content, .. }, rest)) => {
                self.inlines(content);
                self.source.push('\n');
                self.blocks(rest);
            }
            _ => self.blocks(blocks),
        }
        self.depth -= 1;
    }

    fn table(&mut self, table: &Table) {
        let (columns, rows) = table.grid();
        if columns == 0 {
            return;
        }
        let size = match columns {
            0..=5 => 10.0,
            6..=9 => 9.0,
            10..=14 => 7.5,
            _ => 6.0,
        };
        // A repeated header cannot reach into the rows below it.
        let header =
            table.header && rows.len() > 1 && rows[0].iter().all(|cell| cell.row_span == 1);
        let _ = write!(
            self.source,
            "#[#set text(size: {size}pt)\n#table(columns: {columns}, "
        );
        for (index, row) in rows.iter().enumerate() {
            if header && index == 0 {
                self.source.push_str("table.header(");
            }
            for placed in row {
                let _ = write!(
                    self.source,
                    "table.cell(x: {}, y: {index}, colspan: {}, rowspan: {}",
                    placed.column, placed.col_span, placed.row_span
                );
                if table.header && index == 0 {
                    self.source.push_str(", fill: luma(240))[#strong[");
                } else {
                    self.source.push_str(")[#[");
                }
                if let Some(cell) = placed.cell {
                    self.inlines(&cell.content);
                }
                self.source.push_str("]],");
            }
            if header && index == 0 {
                self.source.push_str("),");
            }
            self.source.push('\n');
        }
        self.source.push_str(")]\n");
    }

    fn inlines(&mut self, content: &[Inline]) {
        for inline in content {
            let Inline::Text(run) = inline else {
                self.source.push_str("#linebreak()");
                continue;
            };
            let mut open = 0;
            let mut wrap = |source: &mut String, function: &str| {
                source.push_str(function);
                source.push('[');
                open += 1;
            };
            if let Some(link) = run.style.link.as_deref().filter(|link| !link.is_empty()) {
                wrap(&mut self.source, &format!("#link({})", quote(link)));
            }
            if run.style.bold {
                wrap(&mut self.source, "#strong");
            }
            if run.style.italic {
                wrap(&mut self.source, "#emph");
            }
            if run.style.underline {
                wrap(&mut self.source, "#underline");
            }
            if run.style.strike {
                wrap(&mut self.source, "#strike");
            }
            if run.style.code {
                let _ = write!(self.source, "#raw({})", quote(&run.text));
            } else {
                let _ = write!(self.source, "#{}", quote(&run.text));
            }
            // Ends the expression, so the next character cannot continue it.
            self.source.push(';');
            for _ in 0..open {
                self.source.push(']');
            }
        }
    }
}

/// The size of a picture in points: as on screen, shrunk to fit.
fn fit(picture: &Picture, max_width: f64, max_height: f64) -> (f64, f64) {
    let width = f64::from(picture.width.max(1)) * 0.75;
    let height = f64::from(picture.height.max(1)) * 0.75;
    let scale = (max_width / width).min(max_height / height).min(1.0);
    (width * scale, height * scale)
}

/// A Typst string literal.
fn quote(text: &str) -> String {
    let mut result = String::with_capacity(text.len() + 2);
    result.push('"');
    for character in text.chars() {
        match character {
            '"' => result.push_str("\\\""),
            '\\' => result.push_str("\\\\"),
            '\n' => result.push_str("\\n"),
            '\t' => result.push_str("    "),
            character if character.is_control() => {}
            character => result.push(character),
        }
    }
    result.push('"');
    result
}

/// Everything Typst may see: one generated source and its pictures. Files on
/// disk and packages from the internet do not exist in this world.
struct PageWorld {
    main: Source,
    pictures: Vec<(FileId, Bytes)>,
}

impl PageWorld {
    fn new(source: String, pictures: Vec<Arc<Picture>>) -> Result<Self> {
        let pictures = pictures
            .into_iter()
            .enumerate()
            .map(|(index, picture)| {
                let id = file_id(&format!("/{index}.{}", picture.kind.extension()))?;
                Ok((id, Bytes::new(picture.data.clone())))
            })
            .collect::<Result<_>>()?;
        Ok(Self {
            main: Source::new(file_id("/main.typ")?, source),
            pictures,
        })
    }
}

fn file_id(path: &str) -> Result<FileId> {
    let path = VirtualPath::new(path).map_err(|e| Error::new(ErrorCode::Internal, e))?;
    Ok(RootedPath::new(VirtualRoot::Project, path).intern())
}

impl World for PageWorld {
    fn library(&self) -> &LazyHash<Library> {
        &LIBRARY
    }

    fn book(&self) -> &LazyHash<FontBook> {
        FONTS.book()
    }

    fn main(&self) -> FileId {
        self.main.id()
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        if id == self.main.id() {
            Ok(self.main.clone())
        } else {
            Err(FileError::AccessDenied)
        }
    }

    fn file(&self, id: FileId) -> FileResult<Bytes> {
        self.pictures
            .iter()
            .find(|(picture, _)| *picture == id)
            .map(|(_, data)| data.clone())
            .ok_or(FileError::AccessDenied)
    }

    fn font(&self, index: usize) -> Option<Font> {
        FONTS.font(index)
    }

    fn today(&self, _offset: Option<Duration>) -> Option<Datetime> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Cell, Style};

    #[test]
    fn text_cannot_become_markup() {
        assert_eq!(quote("a\"#eval(\\"), "\"a\\\"#eval(\\\\\"");
        let document = Document {
            title: None,
            landscape: false,
            blocks: vec![
                Block::paragraph(vec![
                    Inline::text("#panic(\"x\") $x$ *b* \"]\\"),
                    Inline::text(".len() (a)[b]"),
                ]),
                Block::Code("```\n#panic()".into()),
            ],
        };
        assert!(write(&document, Paper::A4).unwrap().starts_with(b"%PDF"));
    }

    #[test]
    fn lays_out_every_block() {
        let text = |text: &str| vec![Inline::text(text)];
        let styled = Style {
            bold: true,
            italic: true,
            underline: true,
            strike: true,
            code: true,
            link: Some("https://example.com/?a=\"b\"".into()),
        };
        let document = Document {
            title: Some("Báo cáo \"quý\"".into()),
            landscape: false,
            blocks: vec![
                Block::Heading {
                    level: 1,
                    content: text("Tiếng Việt"),
                },
                Block::paragraph(vec![Inline::styled("x", styled), Inline::Break]),
                Block::List {
                    ordered: true,
                    start: 4,
                    items: vec![vec![
                        Block::paragraph(text("a")),
                        Block::List {
                            ordered: false,
                            start: 1,
                            items: vec![vec![Block::paragraph(text("b"))], vec![]],
                        },
                    ]],
                },
                Block::Table(Table {
                    header: true,
                    rows: vec![
                        vec![Cell::new(text("h")), Cell::new(text("i"))],
                        vec![Cell {
                            row_span: 3,
                            col_span: 4,
                            ..Cell::new(text("s"))
                        }],
                        vec![],
                    ],
                }),
                Block::Quote(vec![Block::paragraph(text("q"))]),
                Block::Rule,
                Block::PageBreak,
                Block::Code("let x = 1;".into()),
            ],
        };
        for paper in [Paper::A4, Paper::Letter] {
            assert!(write(&document, paper).unwrap().starts_with(b"%PDF"));
        }
    }
}
