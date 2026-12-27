//! Work on finished PDF pages: joining files and turning pages into pictures.

use std::collections::HashSet;

use convert_types::ErrorCode;
use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::{DecryptionError, LoadPdfError, Pdf};
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings, render};
use image::{DynamicImage, RgbaImage};
use lopdf::{Dictionary, Document, Object, ObjectId, dictionary};

use crate::error::{Error, Result};

/// Dots per inch of page pictures: sharp in print, still small enough to send.
const RESOLUTION: f32 = 200.0;
/// Longest side in pixels, so a poster cannot exhaust the memory.
const MAX_SIDE: f32 = 12_000.0;

/// Page settings that a page can inherit from the tree above it. The tree is
/// rebuilt, so every page has to carry its own.
const INHERITED: [&[u8]; 4] = [b"Resources", b"MediaBox", b"CropBox", b"Rotate"];

/// Join PDF files in order. Pages are copied as they are; bookmarks and form
/// fields, which belong to the original file as a whole, are not.
pub fn merge(files: impl IntoIterator<Item = Result<Vec<u8>>>) -> Result<Vec<u8>> {
    let mut merged = Document::with_version("1.7");
    let mut pages: Vec<ObjectId> = Vec::new();
    for bytes in files {
        let mut file = load(&bytes?)?;
        file.renumber_objects_with(merged.max_id + 1);
        let ids: Vec<ObjectId> = file.page_iter().collect();
        if ids.is_empty() {
            return Err(Error::damaged("no pages"));
        }
        for id in &ids {
            let inherited = inherited(&file, *id);
            let page = file.get_dictionary_mut(*id).map_err(Error::damaged)?;
            for (key, value) in inherited {
                page.set(key, value);
            }
        }
        pages.extend(ids);
        merged.max_id = file.max_id;
        merged.objects.extend(file.objects);
    }

    let root = merged.new_object_id();
    for id in &pages {
        merged
            .get_dictionary_mut(*id)
            .map_err(Error::damaged)?
            .set("Parent", root);
    }
    let count = i64::try_from(pages.len()).map_err(Error::write)?;
    let kids: Vec<Object> = pages.into_iter().map(Object::from).collect();
    merged.objects.insert(
        root,
        dictionary! { "Type" => "Pages", "Count" => count, "Kids" => kids }.into(),
    );
    let catalog = merged.add_object(dictionary! { "Type" => "Catalog", "Pages" => root });
    merged.trailer.set("Root", catalog);
    // The old page trees and catalogs are no longer reachable.
    merged.prune_objects();

    let mut data = Vec::new();
    merged.save_to(&mut data).map_err(Error::write)?;
    Ok(data)
}

fn load(bytes: &[u8]) -> Result<Document> {
    let mut file = Document::load_mem(bytes).map_err(|error| match error {
        lopdf::Error::InvalidPassword => ErrorCode::Encrypted.into(),
        error => Error::damaged(error),
    })?;
    if file.is_encrypted() {
        // Files that only restrict printing open with an empty password.
        file.decrypt("")
            .map_err(|error| Error::new(ErrorCode::Encrypted, error))?;
    }
    Ok(file)
}

/// The settings a page takes from its parents.
fn inherited(file: &Document, page: ObjectId) -> Vec<(&'static [u8], Object)> {
    let Ok(own) = file.get_dictionary(page) else {
        return Vec::new();
    };
    let parent = |node: &Dictionary| node.get(b"Parent").and_then(Object::as_reference).ok();
    let mut found: Vec<(&'static [u8], Object)> = Vec::new();
    let mut visited = HashSet::new();
    let mut next = parent(own);
    while let Some(id) = next.filter(|id| visited.insert(*id)) {
        let Ok(node) = file.get_dictionary(id) else {
            break;
        };
        for key in INHERITED {
            if !own.has(key)
                && !found.iter().any(|(name, _)| *name == key)
                && let Ok(value) = node.get(key)
            {
                found.push((key, value.clone()));
            }
        }
        next = parent(node);
    }
    found
}

/// Draw every page and hand the pictures over one by one, with the number of
/// the page and how many there are.
pub fn pages(
    bytes: Vec<u8>,
    mut on_page: impl FnMut(usize, usize, &DynamicImage) -> Result<()>,
) -> Result<()> {
    let pdf = Pdf::new(bytes).map_err(|error| match error {
        LoadPdfError::Decryption(DecryptionError::InvalidEncryption) => Error::damaged(error),
        LoadPdfError::Decryption(_) => ErrorCode::Encrypted.into(),
        LoadPdfError::Invalid => Error::damaged(error),
    })?;
    let pages = pdf.pages();
    if pages.is_empty() {
        return Err(Error::damaged("no pages"));
    }
    let cache = RenderCache::new();
    let interpreter = InterpreterSettings::default();
    let settings = RenderSettings::default();
    for (index, page) in pages.iter().enumerate() {
        let (width, height) = page.render_dimensions();
        let scale = (RESOLUTION / 72.0).min(MAX_SIDE / width.max(height).max(1.0));
        let pixmap = render(
            page,
            &cache,
            &interpreter,
            &settings,
            &PixmapSettings {
                x_scale: scale,
                y_scale: scale,
                bg_color: WHITE,
            },
        );
        // Pages are drawn on white, so there is no transparency to undo.
        let image = RgbaImage::from_raw(
            u32::from(pixmap.width()),
            u32::from(pixmap.height()),
            pixmap.data_as_u8_slice().to_vec(),
        )
        .filter(|image| image.width() > 0 && image.height() > 0)
        .ok_or_else(|| Error::damaged(format!("page {} has no size", index + 1)))?;
        let image = DynamicImage::from(DynamicImage::from(image).to_rgb8());
        on_page(index + 1, pages.len(), &image)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Block, Document as Text, Inline};
    use convert_types::Paper;

    fn sample(text: &str, paper: Paper) -> Vec<u8> {
        let page = |text: &str| Block::paragraph(vec![Inline::text(text)]);
        let document = Text {
            title: None,
            landscape: false,
            blocks: vec![page(text), Block::PageBreak, page("last")],
        };
        crate::write::pdf(&document, paper).unwrap()
    }

    #[test]
    fn merges_in_order_and_keeps_page_sizes() {
        let merged = merge([
            Ok(sample("one", Paper::A4)),
            Ok(sample("two", Paper::Letter)),
        ])
        .unwrap();
        let mut sizes = Vec::new();
        pages(merged, |number, total, image| {
            assert_eq!(total, 4);
            // Letter is wider than A4.
            sizes.push((number, image.width() > 1_675));
            Ok(())
        })
        .unwrap();
        assert_eq!(sizes, [(1, false), (2, false), (3, true), (4, true)]);
    }

    #[test]
    fn refuses_what_is_not_a_pdf() {
        let error = merge([Ok(b"hello".to_vec())]).unwrap_err();
        assert_eq!(error.code, ErrorCode::Damaged);
        let error = pages(b"hello".to_vec(), |_, _, _| Ok(())).unwrap_err();
        assert_eq!(error.code, ErrorCode::Damaged);
    }
}
