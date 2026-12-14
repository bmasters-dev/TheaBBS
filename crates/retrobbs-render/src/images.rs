//! Decoding images and fitting them into rectangles (docs/screen-format.md §6.4).

use retrobbs_screen::AssetHash;
use retrobbs_screen::types::Fit;
use std::collections::HashMap;
use std::sync::Arc;
use tiny_skia::{ColorU8, Pixmap, Transform};

/// Largest image accepted, in pixels per side (a guard against huge or
/// hostile files).
pub const MAX_SIDE: u32 = 8192;

/// Decoded images by content hash.
#[derive(Debug, Default)]
pub struct ImageCache {
    decoded: HashMap<AssetHash, Option<Arc<Pixmap>>>,
}

impl ImageCache {
    /// The decoded image, or `None` if it cannot be decoded (remembered, so
    /// a broken file is reported once).
    pub fn get(&mut self, hash: AssetHash, bytes: &[u8], warnings: &mut Vec<String>) -> Option<Arc<Pixmap>> {
        self.decoded
            .entry(hash)
            .or_insert_with(|| match decode(bytes) {
                Ok(p) => Some(Arc::new(p)),
                Err(e) => {
                    warnings.push(format!("image {hash}: {e}"));
                    None
                }
            })
            .clone()
    }
}

/// Decodes PNG, JPEG, GIF and WebP (first frame) and BMP into a premultiplied pixmap.
pub fn decode(bytes: &[u8]) -> Result<Pixmap, String> {
    let reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    let (w, h) = reader.into_dimensions().map_err(|e| e.to_string())?;
    if w == 0 || h == 0 || w > MAX_SIDE || h > MAX_SIDE {
        return Err(format!(
            "{w}x{h} is outside the allowed size (1 to {MAX_SIDE} per side)"
        ));
    }
    let img = image::load_from_memory(bytes)
        .map_err(|e| e.to_string())?
        .into_rgba8();
    let mut pm = Pixmap::new(w, h).ok_or("cannot allocate the image")?;
    for (dst, src) in pm.pixels_mut().iter_mut().zip(img.pixels()) {
        let [r, g, b, a] = src.0;
        *dst = ColorU8::from_rgba(r, g, b, a).premultiply();
    }
    Ok(pm)
}

/// Where an image goes inside `rect` (canvas units): the transform from
/// image pixels to canvas units, and the rectangle it covers, which the
/// caller clips to. `Tile` repeats from the rectangle's top left at one
/// image pixel per canvas unit.
pub fn fit(img: &Pixmap, rect: (f32, f32, f32, f32), fit: Fit) -> Transform {
    let (x, y, w, h) = rect;
    let (iw, ih) = (img.width() as f32, img.height() as f32);
    match fit {
        Fit::Stretch => Transform::from_row(w / iw, 0.0, 0.0, h / ih, x, y),
        Fit::Tile => Transform::from_translate(x, y),
        Fit::Center => Transform::from_translate(x + (w - iw) / 2.0, y + (h - ih) / 2.0),
        Fit::Contain | Fit::Cover => {
            let s = if fit == Fit::Contain {
                (w / iw).min(h / ih)
            } else {
                (w / iw).max(h / ih)
            };
            Transform::from_row(s, 0.0, 0.0, s, x + (w - iw * s) / 2.0, y + (h - ih * s) / 2.0)
        }
    }
}
