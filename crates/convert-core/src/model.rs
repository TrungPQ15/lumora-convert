//! The document model every reader produces and every writer consumes.

use std::sync::Arc;

/// A document as a flow of blocks.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Document {
    pub title: Option<String>,
    /// Pages are wider than high, as in a presentation.
    pub landscape: bool,
    pub blocks: Vec<Block>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    /// `level` is 1 to 6.
    Heading {
        level: u8,
        content: Vec<Inline>,
    },
    Paragraph {
        content: Vec<Inline>,
        align: Align,
    },
    List {
        ordered: bool,
        start: u64,
        items: Vec<Vec<Block>>,
    },
    Table(Table),
    Code(String),
    Quote(Vec<Block>),
    Image(Arc<Picture>),
    Rule,
    PageBreak,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Align {
    #[default]
    Start,
    Center,
    End,
    Justify,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Inline {
    Text(Run),
    Break,
}

/// Text that shares one style.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Run {
    pub text: String,
    pub style: Style,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Style {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub code: bool,
    pub link: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Table {
    /// The first row is a header.
    pub header: bool,
    pub rows: Vec<Vec<Cell>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Cell {
    pub content: Vec<Inline>,
    pub col_span: usize,
    pub row_span: usize,
}

/// A picture in a format every writer can embed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    pub data: Vec<u8>,
    pub kind: PictureKind,
    pub width: u32,
    pub height: u32,
    pub alt: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PictureKind {
    Png,
    Jpeg,
}

impl PictureKind {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
        }
    }

    pub fn mime(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
        }
    }
}

/// Sheets of values, kept apart from [`Document`] so numbers stay numbers.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Workbook {
    pub sheets: Vec<Sheet>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Sheet {
    pub name: String,
    /// Hidden in the source application.
    pub hidden: bool,
    pub rows: Vec<Vec<Value>>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub enum Value {
    #[default]
    Empty,
    Text(String),
    Number(f64),
    Bool(bool),
    /// An Excel serial date, and how it reads.
    Date {
        serial: f64,
        text: String,
    },
}

impl Value {
    /// The value as a person would read it.
    pub fn display(&self) -> String {
        match self {
            Self::Empty => String::new(),
            Self::Text(text) | Self::Date { text, .. } => text.clone(),
            Self::Number(number) => display_number(*number),
            Self::Bool(true) => "TRUE".into(),
            Self::Bool(false) => "FALSE".into(),
        }
    }
}

impl Inline {
    pub fn text(text: impl Into<String>) -> Self {
        Self::styled(text, Style::default())
    }

    pub fn styled(text: impl Into<String>, style: Style) -> Self {
        Self::Text(Run {
            text: text.into(),
            style,
        })
    }
}

impl Cell {
    pub fn new(content: Vec<Inline>) -> Self {
        Self {
            content,
            col_span: 1,
            row_span: 1,
        }
    }
}

impl Block {
    pub fn paragraph(content: Vec<Inline>) -> Self {
        Self::Paragraph {
            content,
            align: Align::Start,
        }
    }
}

/// A cell at its place in the grid.
#[derive(Debug, Clone, Copy)]
pub struct Placed<'a> {
    pub column: usize,
    pub col_span: usize,
    pub row_span: usize,
    /// `None` for a gap that the source left open.
    pub cell: Option<&'a Cell>,
}

impl Table {
    /// Lay the cells out on a full grid: gaps are filled, and spans that run
    /// into each other or out of the table are cut. Writers can rely on every
    /// position being covered exactly once.
    pub fn grid(&self) -> (usize, Vec<Vec<Placed<'_>>>) {
        let mut columns = 0;
        let mut rows: Vec<Vec<Placed>> = Vec::with_capacity(self.rows.len());
        // For each column, how many more rows a cell from above covers, before
        // each row. Kept to fill the gaps once the width is known.
        let mut history: Vec<Vec<usize>> = Vec::with_capacity(self.rows.len());
        let mut covered: Vec<usize> = Vec::new();

        for (index, row) in self.rows.iter().enumerate() {
            history.push(covered.clone());
            let is_free = |column: usize| covered.get(column).is_none_or(|left| *left == 0);
            let mut next: Vec<usize> = covered.iter().map(|left| left.saturating_sub(1)).collect();
            let mut placed = Vec::with_capacity(row.len());
            let mut column = 0;
            for cell in row {
                while !is_free(column) {
                    column += 1;
                }
                let col_span = (0..cell.col_span.max(1))
                    .take_while(|offset| is_free(column + offset))
                    .count();
                let row_span = cell.row_span.clamp(1, self.rows.len() - index);
                if next.len() < column + col_span {
                    next.resize(column + col_span, 0);
                }
                next[column..column + col_span].fill(row_span - 1);
                placed.push(Placed {
                    column,
                    col_span,
                    row_span,
                    cell: Some(cell),
                });
                column += col_span;
            }
            columns = columns.max(next.len());
            covered = next;
            rows.push(placed);
        }

        for (row, covered) in rows.iter_mut().zip(history) {
            let end = row.last().map_or(0, |last| last.column + last.col_span);
            row.extend(
                (end..columns)
                    .filter(|column| covered.get(*column).is_none_or(|left| *left == 0))
                    .map(|column| Placed {
                        column,
                        col_span: 1,
                        row_span: 1,
                        cell: None,
                    }),
            );
        }
        (columns, rows)
    }

    /// Mark the first row as a header. Writers make headers bold themselves,
    /// so bold that only repeats this is dropped.
    pub fn mark_header(&mut self) {
        self.header = true;
        if self.is_header_bold() {
            for inline in self.rows[0].iter_mut().flat_map(|cell| &mut cell.content) {
                if let Inline::Text(run) = inline {
                    run.style.bold = false;
                }
            }
        }
    }

    /// Whether every word of the first row is bold, which is how most people
    /// mark a header.
    pub fn is_header_bold(&self) -> bool {
        let mut runs = self
            .rows
            .first()
            .into_iter()
            .flatten()
            .flat_map(|cell| &cell.content)
            .filter_map(|inline| match inline {
                Inline::Text(run) if !run.text.trim().is_empty() => Some(run),
                _ => None,
            })
            .peekable();
        runs.peek().is_some() && runs.all(|run| run.style.bold)
    }

    /// Columns of the full grid.
    pub fn columns(&self) -> usize {
        self.grid().0
    }
}

impl Document {
    /// Whether nothing would be visible.
    pub fn is_empty(&self) -> bool {
        self.blocks.iter().all(Block::is_empty)
    }
}

impl Block {
    fn is_empty(&self) -> bool {
        match self {
            Self::Heading { content, .. } | Self::Paragraph { content, .. } => {
                plain_text(content).trim().is_empty()
            }
            Self::List { items, .. } => items.iter().flatten().all(Self::is_empty),
            Self::Table(table) => table
                .rows
                .iter()
                .flatten()
                .all(|cell| plain_text(&cell.content).trim().is_empty()),
            Self::Code(text) => text.trim().is_empty(),
            Self::Quote(blocks) => blocks.iter().all(Self::is_empty),
            Self::Image(_) => false,
            Self::Rule | Self::PageBreak => true,
        }
    }
}

/// A number as spreadsheets show it: 15 significant digits, so binary noise
/// such as `0.30000000000000004` disappears.
fn display_number(number: f64) -> String {
    format!("{number:.14e}")
        .parse::<f64>()
        .unwrap_or(number)
        .to_string()
}

/// The text of inline content without its styles.
pub fn plain_text(content: &[Inline]) -> String {
    content
        .iter()
        .map(|inline| match inline {
            Inline::Text(run) => run.text.as_str(),
            Inline::Break => "\n",
        })
        .collect()
}

/// Add text to `content`, joining it with the last run when the style is the
/// same, so writers do not produce one element per source fragment.
pub fn push_text(content: &mut Vec<Inline>, text: &str, style: &Style) {
    if text.is_empty() {
        return;
    }
    if let Some(Inline::Text(last)) = content.last_mut()
        && last.style == *style
    {
        last.text.push_str(text);
        return;
    }
    content.push(Inline::styled(text, style.clone()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn covers_the_grid_exactly_once() {
        let cell = |cols, rows| Cell {
            col_span: cols,
            row_span: rows,
            ..Cell::new(vec![])
        };
        let table = Table {
            header: false,
            rows: vec![
                vec![cell(1, 2), cell(2, 1)],
                vec![cell(1, 1), cell(5, 9)],
                vec![],
                vec![cell(1, 1)],
            ],
        };
        let (columns, rows) = table.grid();
        assert_eq!(columns, 7);
        let mut seen = vec![vec![0; columns]; rows.len()];
        for (index, row) in rows.iter().enumerate() {
            for placed in row {
                for line in &mut seen[index..index + placed.row_span] {
                    for column in &mut line[placed.column..placed.column + placed.col_span] {
                        *column += 1;
                    }
                }
            }
        }
        assert!(seen.iter().flatten().all(|count| *count == 1), "{seen:?}");
    }

    #[test]
    fn joins_runs_of_one_style() {
        let mut content = Vec::new();
        let bold = Style {
            bold: true,
            ..Style::default()
        };
        push_text(&mut content, "a", &Style::default());
        push_text(&mut content, "b", &Style::default());
        push_text(&mut content, "c", &bold);
        assert_eq!(content, vec![Inline::text("ab"), Inline::styled("c", bold)]);
    }

    #[test]
    fn numbers_read_naturally() {
        assert_eq!(Value::Number(3.0).display(), "3");
        assert_eq!(Value::Number(0.25).display(), "0.25");
        assert_eq!(Value::Number(0.1 + 0.2).display(), "0.3");
        assert_eq!(Value::Number(1_234_567_890.0).display(), "1234567890");
    }
}
