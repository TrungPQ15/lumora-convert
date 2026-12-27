//! One self-contained HTML page: styles and pictures are inside the file.

use std::fmt::Write;

use base64::Engine;
use base64::prelude::BASE64_STANDARD;

use super::escape;
use crate::model::{Align, Block, Document, Inline, Table};

const STYLE: &str = "body{max-width:48rem;margin:2.5rem auto;padding:0 1.25rem;\
font:16px/1.6 system-ui,sans-serif;color:#1c1f1d}\
h1,h2,h3{line-height:1.25}img{max-width:100%;height:auto}\
table{border-collapse:collapse;display:block;overflow-x:auto}\
th,td{border:1px solid #ccc;padding:.35rem .6rem;text-align:left;vertical-align:top}\
th{background:#f3f5f4}pre{background:#f3f5f4;padding:.75rem;overflow:auto;border-radius:6px}\
blockquote{margin:0;padding-left:1rem;border-left:3px solid #ccc;color:#555}\
@media print{table{display:table}}";

/// `name` titles the page when the document has no title of its own.
pub fn write(document: &Document, name: &str) -> Vec<u8> {
    let title = escape(document.title.as_deref().unwrap_or(name));
    let mut html = format!(
        "<!DOCTYPE html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <title>{title}</title>\n<style>{STYLE}</style>\n</head>\n<body>\n"
    );
    blocks(&mut html, &document.blocks);
    html.push_str("</body>\n</html>\n");
    html.into_bytes()
}

fn blocks(html: &mut String, content: &[Block]) {
    for block in content {
        self::block(html, block);
    }
}

fn block(html: &mut String, block: &Block) {
    match block {
        Block::Heading { level, content } => {
            let _ = write!(html, "<h{level}>");
            inlines(html, content);
            let _ = writeln!(html, "</h{level}>");
        }
        Block::Paragraph { content, align } => {
            html.push_str(match align {
                Align::Start => "<p>",
                Align::Center => "<p style=\"text-align:center\">",
                Align::End => "<p style=\"text-align:end\">",
                Align::Justify => "<p style=\"text-align:justify\">",
            });
            inlines(html, content);
            html.push_str("</p>\n");
        }
        Block::List {
            ordered,
            start,
            items,
        } => {
            let tag = if *ordered { "ol" } else { "ul" };
            if *ordered && *start != 1 {
                let _ = writeln!(html, "<ol start=\"{start}\">");
            } else {
                let _ = writeln!(html, "<{tag}>");
            }
            for item in items {
                html.push_str("<li>");
                // A lone paragraph needs no element inside the item.
                match item.split_first() {
                    Some((Block::Paragraph { content, .. }, rest)) => {
                        inlines(html, content);
                        blocks(html, rest);
                    }
                    _ => blocks(html, item),
                }
                html.push_str("</li>\n");
            }
            let _ = writeln!(html, "</{tag}>");
        }
        Block::Table(table) => self::table(html, table),
        Block::Code(text) => {
            let _ = writeln!(html, "<pre><code>{}</code></pre>", escape(text));
        }
        Block::Quote(content) => {
            html.push_str("<blockquote>\n");
            blocks(html, content);
            html.push_str("</blockquote>\n");
        }
        Block::Image(picture) => {
            let _ = writeln!(
                html,
                "<p><img src=\"data:{};base64,{}\" width=\"{}\" height=\"{}\" alt=\"{}\"></p>",
                picture.kind.mime(),
                BASE64_STANDARD.encode(&picture.data),
                picture.width,
                picture.height,
                escape(&picture.alt)
            );
        }
        Block::Rule | Block::PageBreak => html.push_str("<hr>\n"),
    }
}

fn table(html: &mut String, table: &Table) {
    html.push_str("<table>\n");
    for (index, row) in table.grid().1.iter().enumerate() {
        let tag = if table.header && index == 0 {
            "th"
        } else {
            "td"
        };
        html.push_str("<tr>");
        for placed in row {
            let _ = write!(html, "<{tag}");
            if placed.col_span > 1 {
                let _ = write!(html, " colspan=\"{}\"", placed.col_span);
            }
            if placed.row_span > 1 {
                let _ = write!(html, " rowspan=\"{}\"", placed.row_span);
            }
            html.push('>');
            if let Some(cell) = placed.cell {
                inlines(html, &cell.content);
            }
            let _ = write!(html, "</{tag}>");
        }
        html.push_str("</tr>\n");
    }
    html.push_str("</table>\n");
}

fn inlines(html: &mut String, content: &[Inline]) {
    for inline in content {
        let Inline::Text(run) = inline else {
            html.push_str("<br>");
            continue;
        };
        let style = &run.style;
        let mut close = Vec::new();
        if let Some(link) = &style.link {
            let _ = write!(html, "<a href=\"{}\">", escape(link));
            close.push("a");
        }
        for (on, tag) in [
            (style.bold, "strong"),
            (style.italic, "em"),
            (style.underline, "u"),
            (style.strike, "s"),
            (style.code, "code"),
        ] {
            if on {
                let _ = write!(html, "<{tag}>");
                close.push(tag);
            }
        }
        html.push_str(&escape(&run.text));
        for tag in close.iter().rev() {
            let _ = write!(html, "</{tag}>");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_text() {
        let document = Document {
            title: Some("<b>".into()),
            landscape: false,
            blocks: vec![Block::paragraph(vec![Inline::text(
                "<script>\u{1}&\"</script>",
            )])],
        };
        let html = String::from_utf8(write(&document, "")).unwrap();
        assert!(html.contains("<title>&lt;b&gt;</title>"));
        assert!(html.contains("<p>&lt;script&gt;&amp;&quot;&lt;/script&gt;</p>"));
    }
}
