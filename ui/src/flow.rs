//! Geometry of the threads that run from the source files into the page.
//!
//! Rows have a fixed height, so every thread is computed from the scroll
//! position and the size of the stage, without measuring each row.

use std::ops::Range;

/// Height of a source row including the gap below it. Matches `--row` in
/// `styles.css`.
pub const ROW: f64 = 64.0;
/// Height of the visible part of a row.
pub const ROW_BODY: f64 = 54.0;
/// Space around the text of the page.
pub const PAGE_MARGIN: f64 = 28.0;
/// Where the lines of the page start, below the format name.
const LINES_TOP: f64 = 158.0;
/// Space kept free below the lines for the page's footer.
const LINES_BOTTOM: f64 = 64.0;
/// Most space between two lines.
const LINE_GAP: f64 = 26.0;

/// Where things are on the stage, in CSS pixels.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Stage {
    pub list_right: f64,
    pub list_top: f64,
    pub list_height: f64,
    pub page_left: f64,
    pub page_top: f64,
    pub page_width: f64,
    pub page_height: f64,
}

/// The two parts of one file's thread.
#[derive(Debug, Clone, PartialEq)]
pub struct Thread {
    /// From the file to the page.
    pub run: String,
    /// The line it becomes on the page.
    pub line: String,
    /// The thread cut short, for a file that cannot be converted.
    pub cut: String,
}

impl Stage {
    /// Space above the first row: a short list stands in the middle.
    pub fn list_offset(&self, rows: usize) -> f64 {
        ((self.list_height - rows as f64 * ROW + (ROW - ROW_BODY)) / 2.0).max(0.0)
    }

    /// The rows that can be seen, plus one on each side.
    pub fn visible(&self, rows: usize, scroll: f64) -> Range<usize> {
        let first = (scroll / ROW).floor().max(0.0) as usize;
        let count = (self.list_height / ROW).ceil() as usize + 1;
        first.saturating_sub(1).min(rows)..(first + count).min(rows)
    }

    /// The thread of one row, or `None` while the row is scrolled away.
    pub fn thread(&self, index: usize, rows: usize, scroll: f64) -> Option<Thread> {
        let row = index as f64 * ROW - scroll;
        let from = self.list_top + self.list_offset(rows) + row + ROW_BODY / 2.0;
        if from < self.list_top || from > self.list_top + self.list_height {
            return None;
        }
        let space = self.page_height - LINES_TOP - LINES_BOTTOM;
        let slots = (self.list_height / ROW).max(1.0);
        let gap = (space / slots).clamp(4.0, LINE_GAP);
        let to = self.page_top + LINES_TOP + (row / ROW).max(0.0) * gap;

        let start = self.list_right;
        let edge = self.page_left;
        let bend = (edge - start) * 0.5;
        let text = edge + PAGE_MARGIN;
        let end = text + (self.page_width - 2.0 * PAGE_MARGIN) * line_length(index, rows);
        Some(Thread {
            run: format!(
                "M{start:.1} {from:.1}C{:.1} {from:.1} {:.1} {to:.1} {edge:.1} {to:.1}H{text:.1}",
                start + bend,
                edge - bend,
            ),
            line: format!("M{text:.1} {to:.1}H{end:.1}"),
            cut: format!("M{start:.1} {from:.1}c18 0 30 2 34 12s-6 14 -4 22",),
        })
    }
}

/// Lines of a paragraph are uneven and the last one is short.
fn line_length(index: usize, rows: usize) -> f64 {
    const LENGTHS: [f64; 5] = [1.0, 0.93, 0.98, 0.88, 0.96];
    if rows > 1 && index + 1 == rows {
        0.62
    } else {
        LENGTHS[index % LENGTHS.len()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STAGE: Stage = Stage {
        list_right: 400.0,
        list_top: 20.0,
        list_height: 520.0,
        page_left: 600.0,
        page_top: 40.0,
        page_width: 300.0,
        page_height: 460.0,
    };

    #[test]
    fn short_lists_stand_in_the_middle_and_long_ones_start_at_the_top() {
        assert!(STAGE.list_offset(2) > 100.0);
        assert_eq!(STAGE.list_offset(40), 0.0);
    }

    #[test]
    fn only_visible_rows_are_drawn() {
        assert_eq!(STAGE.visible(3, 0.0), 0..3);
        let range = STAGE.visible(1_000, 640.0);
        assert!(range.start <= 10 && range.end >= 19 && range.len() < 14);
        assert!(STAGE.thread(0, 1_000, 640.0).is_none());
        assert!(STAGE.thread(12, 1_000, 640.0).is_some());
    }

    #[test]
    fn every_line_stays_on_the_page() {
        for index in 0..8 {
            let thread = STAGE.thread(index, 8, 0.0).unwrap();
            let y: f64 = thread.line[1..]
                .split_once(' ')
                .and_then(|(_, rest)| rest.split_once('H'))
                .and_then(|(y, _)| y.parse().ok())
                .unwrap();
            assert!(y < STAGE.page_top + STAGE.page_height - LINES_BOTTOM);
        }
    }
}
