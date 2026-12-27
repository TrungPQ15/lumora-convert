//! Small display helpers.

use convert_types::{Family, Format};

/// A file size such as `512 B`, `12.4 KB` or `3.1 MB`.
pub fn bytes(value: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut size = value as f64;
    let mut unit = 0;
    while size >= 1024.0 && unit < UNITS.len() - 1 {
        size /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{size:.0} {}", UNITS[unit])
    } else {
        format!("{size:.1} {}", UNITS[unit])
    }
}

/// The last part of a path, on any system.
pub fn file_name(path: &str) -> &str {
    path.trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(path)
}

/// The CSS class that gives a format its thread colour.
pub fn tint(format: Option<Format>) -> &'static str {
    match format.map(Format::family) {
        Some(Family::Pdf) => "tint-pdf",
        Some(Family::Document) => "tint-document",
        Some(Family::Sheet) => "tint-sheet",
        Some(Family::Slides) => "tint-slides",
        Some(Family::Text) => "tint-text",
        Some(Family::Image) => "tint-image",
        None => "tint-none",
    }
}

/// How far the display font is stretched, in percent, so that every format
/// name fills the same width: "MD" as wide as "DOCX". Measured from the font.
pub fn stretch(format: Format) -> f64 {
    match format {
        Format::Pdf => 122.8,
        Format::Docx => 84.4,
        Format::Xlsx => 89.2,
        Format::Csv => 111.6,
        Format::Md => 147.0,
        Format::Html => 83.5,
        Format::Txt => 114.9,
        Format::Png => 107.3,
        Format::Jpg => 113.4,
        Format::Webp => 79.6,
        _ => 100.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_sizes() {
        assert_eq!(bytes(512), "512 B");
        assert_eq!(bytes(2048), "2.0 KB");
        assert_eq!(bytes(5 * 1024 * 1024), "5.0 MB");
    }

    #[test]
    fn finds_file_names_on_every_system() {
        assert_eq!(file_name("/home/an/báo cáo.pdf"), "báo cáo.pdf");
        assert_eq!(file_name(r"C:\Users\An\a.pdf"), "a.pdf");
        assert_eq!(file_name("/home/an/out/"), "out");
    }

    #[test]
    fn every_target_has_a_measured_width() {
        for target in Format::TARGETS {
            assert_ne!(stretch(target), 100.0, "{target:?}");
        }
    }
}
