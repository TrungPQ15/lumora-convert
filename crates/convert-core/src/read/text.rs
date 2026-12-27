//! Plain text and character encodings.

use chardetng::{EncodingDetector, Iso2022JpDetection, Utf8Detection};
use encoding_rs::Encoding;

use crate::model::{Block, Document, Inline};

/// Decode text of any common encoding: a byte order mark wins, then UTF-8,
/// then a guess from the content (Windows-1258, Shift_JIS, GBK, …).
pub fn decode(bytes: &[u8]) -> String {
    if let Some((encoding, _)) = Encoding::for_bom(bytes) {
        return encoding.decode(bytes).0.into_owned();
    }
    if let Ok(text) = std::str::from_utf8(bytes) {
        return text.to_owned();
    }
    let mut detector = EncodingDetector::new(Iso2022JpDetection::Deny);
    detector.feed(bytes, true);
    let encoding = detector.guess(None, Utf8Detection::Deny);
    encoding.decode_without_bom_handling(bytes).0.into_owned()
}

/// Blank lines separate paragraphs; other line breaks are kept.
pub fn parse(text: &str) -> Document {
    let mut blocks = Vec::new();
    let mut paragraph: Vec<&str> = Vec::new();
    // A form feed is how plain text asks for a new page.
    for (page, content) in text.split('\u{c}').enumerate() {
        if page > 0 {
            blocks.push(Block::PageBreak);
        }
        for line in content.lines().chain([""]) {
            if !line.trim().is_empty() {
                paragraph.push(line.trim_end());
            } else if !paragraph.is_empty() {
                blocks.push(Block::paragraph(lines(&paragraph.join("\n"))));
                paragraph.clear();
            }
        }
    }
    Document {
        title: None,
        landscape: false,
        blocks,
    }
}

/// Text as inline content, with a break for every line.
pub fn lines(text: &str) -> Vec<Inline> {
    let mut content = Vec::new();
    for (index, line) in text.lines().enumerate() {
        if index > 0 {
            content.push(Inline::Break);
        }
        if !line.is_empty() {
            content.push(Inline::text(line.replace('\t', "    ")));
        }
    }
    content
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::plain_text;

    #[test]
    fn decodes_byte_order_marks_and_legacy_text() {
        let mut utf16 = vec![0xff, 0xfe];
        utf16.extend("Tiếng Việt".encode_utf16().flat_map(u16::to_le_bytes));
        assert_eq!(decode(&utf16), "Tiếng Việt");
        assert_eq!(decode("\u{feff}xin chào".as_bytes()), "xin chào");
        let japanese = "これは日本語の文章です。文字コードを調べます。";
        let (shift_jis, _, _) = encoding_rs::SHIFT_JIS.encode(japanese);
        assert_eq!(decode(&shift_jis), japanese);
    }

    #[test]
    fn splits_paragraphs_on_blank_lines() {
        let document = parse("one\ntwo\n\n  \nthree\u{c}four");
        assert_eq!(document.blocks.len(), 4);
        let Block::Paragraph { content, .. } = &document.blocks[0] else {
            panic!("not a paragraph");
        };
        assert_eq!(plain_text(content), "one\ntwo");
        assert_eq!(document.blocks[2], Block::PageBreak);
    }
}
