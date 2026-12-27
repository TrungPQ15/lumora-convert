//! Pictures: normalised to PNG or JPEG so every writer can embed them.

use std::fs;
use std::io::Cursor;
use std::path::Path;

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader};

use crate::error::{Error, Result};
use crate::model::{Picture, PictureKind};

/// Prepare a picture for embedding. PNG and JPEG data is kept as it is, unless
/// a camera stored it rotated; everything else becomes PNG.
pub fn load(bytes: &[u8], alt: &str) -> Result<Picture> {
    let format = image::guess_format(bytes).map_err(Error::damaged)?;
    let mut decoder = reader(bytes, format)
        .into_decoder()
        .map_err(Error::damaged)?;
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let (width, height) = decoder.dimensions();

    let kind = match format {
        ImageFormat::Png => Some(PictureKind::Png),
        ImageFormat::Jpeg => Some(PictureKind::Jpeg),
        _ => None,
    };
    if let Some(kind) = kind
        && orientation == Orientation::NoTransforms
    {
        return Ok(Picture {
            data: bytes.to_vec(),
            kind,
            width,
            height,
            alt: alt.to_owned(),
        });
    }

    let mut image = DynamicImage::from_decoder(decoder).map_err(Error::damaged)?;
    image.apply_orientation(orientation);
    let mut data = Vec::new();
    image
        .write_to(&mut Cursor::new(&mut data), ImageFormat::Png)
        .map_err(Error::damaged)?;
    Ok(Picture {
        data,
        kind: PictureKind::Png,
        width: image.width(),
        height: image.height(),
        alt: alt.to_owned(),
    })
}

/// Find a picture that a page refers to: embedded in the address, or a file in
/// the page's own folder. Remote addresses are never opened, and neither are
/// files elsewhere on the disk: a page from a stranger must not be able to
/// pull private pictures into a result that is then shared.
pub fn resolve(address: &str, folder: Option<&Path>, alt: &str) -> Option<Picture> {
    if let Some(data) = address.strip_prefix("data:") {
        let (_, encoded) = data.split_once(";base64,")?;
        let encoded: String = encoded.split_whitespace().collect();
        return load(&BASE64_STANDARD.decode(encoded).ok()?, alt).ok();
    }
    let folder = fs::canonicalize(folder?).ok()?;
    let relative = address.replace("%20", " ");
    let path = fs::canonicalize(folder.join(relative)).ok()?;
    if !path.starts_with(&folder) {
        return None;
    }
    load(&fs::read(path).ok()?, alt).ok()
}

/// Decode a picture upright. An animation gives its first frame.
pub fn decode(bytes: &[u8]) -> Result<DynamicImage> {
    let format = image::guess_format(bytes).map_err(Error::damaged)?;
    let mut decoder = reader(bytes, format)
        .into_decoder()
        .map_err(Error::damaged)?;
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut image = DynamicImage::from_decoder(decoder).map_err(Error::damaged)?;
    image.apply_orientation(orientation);
    Ok(image)
}

/// The reader's default limits stop a small file from asking for gigabytes.
fn reader(bytes: &[u8], format: ImageFormat) -> ImageReader<Cursor<&[u8]>> {
    ImageReader::with_format(Cursor::new(bytes), format)
}

#[cfg(test)]
mod tests {
    use super::*;
    use convert_types::ErrorCode;

    #[test]
    fn keeps_png_and_converts_the_rest() {
        let image = DynamicImage::new_rgb8(4, 3);
        for (format, same) in [
            (ImageFormat::Png, true),
            (ImageFormat::Bmp, false),
            (ImageFormat::Tiff, false),
        ] {
            let mut data = Vec::new();
            image.write_to(&mut Cursor::new(&mut data), format).unwrap();
            let picture = load(&data, "alt").unwrap();
            assert_eq!((picture.width, picture.height), (4, 3));
            assert_eq!(picture.kind, PictureKind::Png);
            assert_eq!(picture.data == data, same);
        }
        let error = load(b"not a picture", "").unwrap_err();
        assert_eq!(error.code, ErrorCode::Damaged);
    }

    #[test]
    fn opens_only_pictures_next_to_the_page() {
        let root = tempfile::tempdir().unwrap();
        let page = root.path().join("page");
        fs::create_dir_all(page.join("img")).unwrap();
        let image = DynamicImage::new_rgb8(2, 2);
        image.save(page.join("img/in side.png")).unwrap();
        image.save(root.path().join("private.png")).unwrap();

        let found = |address: &str| resolve(address, Some(&page), "").is_some();
        assert!(found("img/in%20side.png"));
        assert!(!found("../private.png"));
        assert!(!found(root.path().join("private.png").to_str().unwrap()));
        assert!(!found("https://example.com/a.png"));
        assert!(!found("data:image/png;base64,AAAA"));
    }
}
