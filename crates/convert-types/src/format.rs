use serde::{Deserialize, Serialize};

/// A file type the app can read, write or both.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Pdf,
    Docx,
    Xlsx,
    Pptx,
    Md,
    Html,
    Txt,
    Csv,
    Png,
    Jpg,
    Webp,
    // Read only.
    Xls,
    Ods,
    Bmp,
    Gif,
    Tiff,
    // Read only, through LibreOffice.
    Doc,
    Odt,
    Rtf,
    Ppt,
    Odp,
}

/// Formats that convert in the same way.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Family {
    Pdf,
    Document,
    Sheet,
    Slides,
    Text,
    Image,
}

impl Format {
    pub const ALL: [Self; 21] = [
        Self::Pdf,
        Self::Docx,
        Self::Xlsx,
        Self::Pptx,
        Self::Md,
        Self::Html,
        Self::Txt,
        Self::Csv,
        Self::Png,
        Self::Jpg,
        Self::Webp,
        Self::Xls,
        Self::Ods,
        Self::Bmp,
        Self::Gif,
        Self::Tiff,
        Self::Doc,
        Self::Odt,
        Self::Rtf,
        Self::Ppt,
        Self::Odp,
    ];

    /// Formats the app can write, in the order the interface shows them.
    pub const TARGETS: [Self; 10] = [
        Self::Pdf,
        Self::Docx,
        Self::Xlsx,
        Self::Csv,
        Self::Md,
        Self::Html,
        Self::Txt,
        Self::Png,
        Self::Jpg,
        Self::Webp,
    ];

    /// The usual file extension, which is also the format's name in events.
    #[must_use]
    pub fn extension(self) -> &'static str {
        self.extensions()[0]
    }

    /// A short label for badges and buttons.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Pdf => "PDF",
            Self::Docx => "DOCX",
            Self::Xlsx => "XLSX",
            Self::Pptx => "PPTX",
            Self::Md => "MD",
            Self::Html => "HTML",
            Self::Txt => "TXT",
            Self::Csv => "CSV",
            Self::Png => "PNG",
            Self::Jpg => "JPG",
            Self::Webp => "WEBP",
            Self::Xls => "XLS",
            Self::Ods => "ODS",
            Self::Bmp => "BMP",
            Self::Gif => "GIF",
            Self::Tiff => "TIFF",
            Self::Doc => "DOC",
            Self::Odt => "ODT",
            Self::Rtf => "RTF",
            Self::Ppt => "PPT",
            Self::Odp => "ODP",
        }
    }

    /// Every extension that means this format, the usual one first.
    #[must_use]
    pub fn extensions(self) -> &'static [&'static str] {
        match self {
            Self::Pdf => &["pdf"],
            Self::Docx => &["docx", "docm", "dotx"],
            Self::Xlsx => &["xlsx", "xlsm", "xlsb"],
            Self::Pptx => &["pptx", "pptm", "ppsx"],
            Self::Md => &["md", "markdown", "mdown"],
            Self::Html => &["html", "htm", "xhtml"],
            Self::Txt => &["txt", "text", "log"],
            Self::Csv => &["csv", "tsv"],
            Self::Png => &["png"],
            Self::Jpg => &["jpg", "jpeg", "jpe", "jfif"],
            Self::Webp => &["webp"],
            Self::Xls => &["xls"],
            Self::Ods => &["ods"],
            Self::Bmp => &["bmp"],
            Self::Gif => &["gif"],
            Self::Tiff => &["tiff", "tif"],
            Self::Doc => &["doc"],
            Self::Odt => &["odt"],
            Self::Rtf => &["rtf"],
            Self::Ppt => &["ppt"],
            Self::Odp => &["odp"],
        }
    }

    /// Match an extension without its dot, in any case.
    #[must_use]
    pub fn from_extension(extension: &str) -> Option<Self> {
        let extension = extension.to_ascii_lowercase();
        Self::ALL
            .into_iter()
            .find(|format| format.extensions().contains(&extension.as_str()))
    }

    #[must_use]
    pub fn family(self) -> Family {
        match self {
            Self::Pdf => Family::Pdf,
            Self::Docx | Self::Doc | Self::Odt | Self::Rtf => Family::Document,
            Self::Xlsx | Self::Xls | Self::Ods | Self::Csv => Family::Sheet,
            Self::Pptx | Self::Ppt | Self::Odp => Family::Slides,
            Self::Md | Self::Html | Self::Txt => Family::Text,
            Self::Png | Self::Jpg | Self::Webp | Self::Bmp | Self::Gif | Self::Tiff => {
                Family::Image
            }
        }
    }

    /// Whether only LibreOffice can read this format.
    #[must_use]
    pub fn needs_office(self) -> bool {
        matches!(
            self,
            Self::Doc | Self::Odt | Self::Rtf | Self::Ppt | Self::Odp
        )
    }

    /// Whether a file of this format can become `target`. Converting to the
    /// same format is never offered.
    #[must_use]
    pub fn converts_to(self, target: Self) -> bool {
        if self == target || !Self::TARGETS.contains(&target) {
            return false;
        }
        match target.family() {
            // A picture can go into a page, but has no text to extract.
            Family::Pdf => true,
            Family::Document => true,
            Family::Text => self.family() != Family::Image,
            Family::Sheet => self.family() == Family::Sheet,
            Family::Image => matches!(self.family(), Family::Image | Family::Pdf),
            Family::Slides => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extensions_round_trip() {
        for format in Format::ALL {
            assert_eq!(Format::from_extension(format.extension()), Some(format));
            assert_eq!(
                serde_json::to_string(&format).unwrap(),
                format!("\"{}\"", format.extension())
            );
        }
        assert_eq!(Format::from_extension("JPEG"), Some(Format::Jpg));
        assert_eq!(Format::from_extension("exe"), None);
    }

    #[test]
    fn every_format_becomes_a_pdf() {
        for format in Format::ALL {
            assert_eq!(format.converts_to(Format::Pdf), format != Format::Pdf);
        }
    }

    #[test]
    fn offers_only_sensible_targets() {
        assert!(Format::Pdf.converts_to(Format::Docx));
        assert!(Format::Pdf.converts_to(Format::Png));
        assert!(Format::Xls.converts_to(Format::Csv));
        assert!(!Format::Png.converts_to(Format::Txt));
        assert!(!Format::Docx.converts_to(Format::Xlsx));
        assert!(!Format::Docx.converts_to(Format::Pptx));
        assert!(!Format::Docx.converts_to(Format::Docx));
    }
}
