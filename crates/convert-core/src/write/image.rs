//! Pictures as PNG, JPEG or WebP.

use std::io::Cursor;

use convert_types::Format;
use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, ImageFormat, Rgb, RgbImage};

use crate::error::{Error, Result};

/// High enough that compression is not visible on text and photos.
const JPEG_QUALITY: u8 = 90;

/// Convert a picture. Camera data such as the place a photo was taken is not
/// copied to the result.
pub fn picture(bytes: &[u8], target: Format) -> Result<Vec<u8>> {
    encode(&crate::read::decode_picture(bytes)?, target)
}

pub fn encode(image: &DynamicImage, target: Format) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    let mut output = Cursor::new(&mut data);
    match target {
        Format::Jpg => on_white(image)
            .write_with_encoder(JpegEncoder::new_with_quality(&mut output, JPEG_QUALITY)),
        // The encoder supports 8 bits per channel.
        Format::Webp => {
            DynamicImage::from(image.to_rgba8()).write_to(&mut output, ImageFormat::WebP)
        }
        _ => image.write_to(&mut output, ImageFormat::Png),
    }
    .map_err(Error::write)?;
    Ok(data)
}

/// JPEG has no transparency; see-through areas become white, not black.
fn on_white(image: &DynamicImage) -> RgbImage {
    if !image.color().has_alpha() {
        return image.to_rgb8();
    }
    let source = image.to_rgba8();
    RgbImage::from_fn(source.width(), source.height(), |x, y| {
        let [red, green, blue, alpha] = source.get_pixel(x, y).0;
        let alpha = u16::from(alpha);
        let blend = |channel: u8| {
            let value = (u16::from(channel) * alpha + 255 * (255 - alpha)) / 255;
            u8::try_from(value).unwrap_or(u8::MAX)
        };
        Rgb([blend(red), blend(green), blend(blue)])
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_every_target() {
        let clear = DynamicImage::new_rgba16(3, 2);
        for (target, format) in [
            (Format::Png, ImageFormat::Png),
            (Format::Jpg, ImageFormat::Jpeg),
            (Format::Webp, ImageFormat::WebP),
        ] {
            let data = encode(&clear, target).unwrap();
            assert_eq!(image::guess_format(&data).unwrap(), format);
        }
        let jpeg = encode(&clear, Format::Jpg).unwrap();
        let pixel = crate::read::decode_picture(&jpeg).unwrap().to_rgb8();
        assert_eq!(pixel.get_pixel(0, 0).0, [255, 255, 255]);
    }
}
