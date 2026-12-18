//! Decoding images and fitting them into rectangles (docs/screen-format.md §6.4).

use std::collections::HashMap;
use std::sync::Arc;
use thea_screen::AssetHash;
use thea_screen::types::Fit;
use tiny_skia::{ColorU8, Pixmap, Transform};

/// Largest image accepted, in pixels per side (a guard against huge or
/// hostile files).
pub const MAX_SIDE: u32 = 8192;

/// Decoded images by content hash.
#[derive(Default)]
pub struct ImageCache {
    decoded: HashMap<AssetHash, Option<Arc<Pixmap>>>,
    /// Animated pictures (GIF, PNG, WebP) as they play; `None` for a
    /// picture that turned out to be still.
    /// Keyed by the picture and whether it is a Hover picture's own play
    /// (which starts over each time the pointer comes).
    playing: HashMap<(AssetHash, bool), Option<Playing>>,
    /// Still pictures scaled to the size they are drawn at, so a screen
    /// drawn again (an animated picture's next frame) only copies them.
    scaled: HashMap<Scaled, Arc<Pixmap>>,
}

/// A kept scaled picture: the picture, its scale and its offset within a
/// pixel (as bits).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Scaled {
    hash: AssetHash,
    sx: u32,
    sy: u32,
    fx: u32,
    fy: u32,
}

impl std::fmt::Debug for ImageCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ImageCache")
            .field("decoded", &self.decoded.len())
            .field("playing", &self.playing.len())
            .finish()
    }
}

/// The bytes of a picture, for a decoder that owns what it reads.
struct Bytes(Arc<Vec<u8>>);

impl AsRef<[u8]> for Bytes {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

/// One animated picture, decoded a frame at a time as it plays and from
/// the start again at its end (as web browsers do, it plays on and on), so
/// it holds one frame however long it is.
struct Playing {
    bytes: Arc<Vec<u8>>,
    frames: image::Frames<'static>,
    /// The frame on show, and the clock (ms) at which it began and ends.
    current: Arc<Pixmap>,
    begins: u64,
    ends: u64,
    /// When this round began, and how long a round is once known.
    round_began: u64,
    round: Option<u64>,
}

/// The animation frames in `bytes`, if it is an animated GIF, PNG or WebP.
fn frames_of(bytes: &Arc<Vec<u8>>) -> Option<image::Frames<'static>> {
    use image::AnimationDecoder;
    use image::codecs::{gif::GifDecoder, png::PngDecoder, webp::WebPDecoder};
    let read = || std::io::Cursor::new(Bytes(bytes.clone()));
    match image::guess_format(bytes).ok()? {
        image::ImageFormat::Gif => Some(GifDecoder::new(read()).ok()?.into_frames()),
        image::ImageFormat::Png => {
            let d = PngDecoder::new(read()).ok()?;
            if !d.is_apng().ok()? {
                return None;
            }
            Some(d.apng().ok()?.into_frames())
        }
        image::ImageFormat::WebP => {
            let d = WebPDecoder::new(read()).ok()?;
            d.has_animation().then(|| d.into_frames())
        }
        _ => None,
    }
}

/// How long a frame shows, in ms. Very short delays are taken as 100 ms,
/// as web browsers take them (many old GIFs say 0 and mean "a moment").
fn delay_ms(frame: &image::Frame) -> u64 {
    let (n, d) = frame.delay().numer_denom_ms();
    let ms = u64::from(n) / u64::from(d.max(1));
    if ms <= 10 { 100 } else { ms }
}

fn rgba_pixmap(img: &image::RgbaImage) -> Option<Pixmap> {
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 || w > MAX_SIDE || h > MAX_SIDE {
        return None;
    }
    let mut pm = Pixmap::new(w, h)?;
    for (dst, src) in pm.pixels_mut().iter_mut().zip(img.pixels()) {
        let [r, g, b, a] = src.0;
        *dst = ColorU8::from_rgba(r, g, b, a).premultiply();
    }
    Some(pm)
}

impl Playing {
    /// Starts an animated picture at `clock`; `None` if it is still (one
    /// frame) or can't be read.
    fn start(bytes: &Arc<Vec<u8>>, clock: u64) -> Option<Playing> {
        let mut frames = frames_of(bytes)?;
        let first = frames.next()?.ok()?;
        // A second frame, or it is a still picture after all: read again
        // from the start so the first frame comes first.
        frames.next()?.ok()?;
        let mut frames = frames_of(bytes)?;
        frames.next();
        let ends = clock + delay_ms(&first);
        Some(Playing {
            bytes: bytes.clone(),
            frames,
            current: Arc::new(rgba_pixmap(first.buffer())?),
            begins: clock,
            ends,
            round_began: clock,
            round: None,
        })
    }

    /// Moves on to the frame due at `clock`. False when the picture can't
    /// be read on (it then stays on the frame it reached).
    fn advance(&mut self, clock: u64) -> bool {
        if clock < self.begins {
            // The clock started again (another screen): from the top.
            return self.restart(clock);
        }
        // Long away (a hidden window): skip whole rounds without decoding them.
        if let Some(round) = self.round
            && round > 0
            && clock >= self.ends + round
        {
            let skip = (clock - self.round_began) / round * round;
            if !self.restart(self.round_began + skip) {
                return false;
            }
        }
        let mut steps = 0;
        while clock >= self.ends && steps < 2000 {
            steps += 1;
            match self.frames.next() {
                Some(Ok(f)) => {
                    let Some(pm) = rgba_pixmap(f.buffer()) else {
                        return false;
                    };
                    self.current = Arc::new(pm);
                    self.begins = self.ends;
                    self.ends = self.begins + delay_ms(&f);
                }
                Some(Err(_)) => return false,
                None => {
                    // The end of a round: begin the next.
                    self.round = Some(self.ends - self.round_began);
                    let at = self.ends;
                    if !self.restart(at) {
                        return false;
                    }
                }
            }
        }
        true
    }

    /// From the first frame again, beginning at `clock`.
    fn restart(&mut self, clock: u64) -> bool {
        let Some(mut frames) = frames_of(&self.bytes) else {
            return false;
        };
        let Some(Ok(first)) = frames.next() else {
            return false;
        };
        let Some(pm) = rgba_pixmap(first.buffer()) else {
            return false;
        };
        self.frames = frames;
        self.current = Arc::new(pm);
        self.begins = clock;
        self.ends = clock + delay_ms(&first);
        self.round_began = clock;
        true
    }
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

    /// Still picture `hash` (`img`) as it is drawn by `device` (image
    /// pixels to window pixels: a scale and a move, no turn), made once
    /// with the best filter and kept while the window keeps its size. The
    /// window pixel its top left goes at comes with it: copied there pixel
    /// for pixel, it looks as if drawn directly.
    pub fn scaled(
        &mut self,
        hash: AssetHash,
        img: &Pixmap,
        device: Transform,
    ) -> Option<(Arc<Pixmap>, i32, i32)> {
        let (iw, ih) = (img.width() as f32, img.height() as f32);
        let (x0, y0) = (device.tx, device.ty);
        let (x1, y1) = (device.tx + iw * device.sx, device.ty + ih * device.sy);
        if !(device.sx > 0.0 && device.sy > 0.0 && x0.is_finite() && y0.is_finite()) {
            return None;
        }
        let (bx, by) = (x0.floor(), y0.floor());
        let (w, h) = ((x1.ceil() - bx) as u32, (y1.ceil() - by) as u32);
        if w == 0 || h == 0 || u64::from(w) * u64::from(h) > 4096 * 4096 {
            return None;
        }
        let key = Scaled {
            hash,
            sx: device.sx.to_bits(),
            sy: device.sy.to_bits(),
            fx: (x0 - bx).to_bits(),
            fy: (y0 - by).to_bits(),
        };
        if let Some(p) = self.scaled.get(&key) {
            return Some((p.clone(), bx as i32, by as i32));
        }
        if self.scaled.len() >= 64 {
            self.scaled.clear();
        }
        let mut out = Pixmap::new(w, h)?;
        let paint = tiny_skia::Paint {
            shader: tiny_skia::Pattern::new(
                img.as_ref(),
                tiny_skia::SpreadMode::Pad,
                tiny_skia::FilterQuality::Bicubic,
                1.0,
                device.post_translate(-bx, -by),
            ),
            ..tiny_skia::Paint::default()
        };
        out.fill_rect(
            tiny_skia::Rect::from_xywh(0.0, 0.0, w as f32, h as f32)?,
            &paint,
            Transform::identity(),
            None,
        );
        let out = Arc::new(out);
        self.scaled.insert(key, out.clone());
        Some((out, bx as i32, by as i32))
    }

    /// The frame of picture `hash` due at `clock` (ms): an animated one's
    /// frame then, and when the next is due; a still picture as [`get`](Self::get).
    pub fn at(
        &mut self,
        hash: AssetHash,
        bytes: &Arc<Vec<u8>>,
        clock: u64,
        hover: bool,
        warnings: &mut Vec<String>,
    ) -> Option<(Arc<Pixmap>, Option<u64>)> {
        let playing = self
            .playing
            .entry((hash, hover))
            .or_insert_with(|| Playing::start(bytes, clock));
        if let Some(p) = playing {
            if p.advance(clock) {
                return Some((p.current.clone(), Some(p.ends)));
            }
            // It broke off: the frame it reached, from now on.
            let still = p.current.clone();
            self.playing.insert((hash, hover), None);
            self.decoded.insert(hash, Some(still.clone()));
            return Some((still, None));
        }
        self.get(hash, bytes, warnings).map(|p| (p, None))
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
/// member clips to. `Tile` repeats from the rectangle's top left at one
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

#[cfg(test)]
mod tests {
    use super::*;
    use image::codecs::gif::{GifEncoder, Repeat};
    use image::{Delay, Frame, Rgba, RgbaImage};

    /// A 4×4 GIF of solid frames: red, green, blue, each `ms` long.
    fn gif(ms: u32) -> Arc<Vec<u8>> {
        let mut out = Vec::new();
        {
            let mut enc = GifEncoder::new(&mut out);
            enc.set_repeat(Repeat::Infinite).expect("repeat");
            for c in [[255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255]] {
                let img = RgbaImage::from_pixel(4, 4, Rgba(c));
                enc.encode_frame(Frame::from_parts(img, 0, 0, Delay::from_numer_denom_ms(ms, 1)))
                    .expect("frame");
            }
        }
        Arc::new(out)
    }

    fn color(p: &Pixmap) -> (u8, u8, u8) {
        let c = p.pixel(1, 1).expect("pixel");
        (c.red(), c.green(), c.blue())
    }

    #[test]
    fn an_animated_gif_plays_round_and_round() {
        let bytes = gif(100);
        let hash = AssetHash::of(&bytes);
        let mut cache = ImageCache::default();
        let mut w = Vec::new();
        let at = |cache: &mut ImageCache, t: u64, w: &mut Vec<String>| {
            let (p, next) = cache.at(hash, &bytes, t, false, w).expect("frame");
            (color(&p), next)
        };
        assert_eq!(at(&mut cache, 0, &mut w), ((255, 0, 0), Some(100)));
        assert_eq!(at(&mut cache, 150, &mut w), ((0, 255, 0), Some(200)));
        assert_eq!(at(&mut cache, 250, &mut w), ((0, 0, 255), Some(300)));
        // The end of a round: from the first frame again.
        assert_eq!(at(&mut cache, 310, &mut w), ((255, 0, 0), Some(400)));
        // Long away: whole rounds skipped, at the right place in one.
        assert_eq!(at(&mut cache, 30_000 + 120, &mut w), ((0, 255, 0), Some(30_200)));
        // The clock started again (another screen): the first frame.
        assert_eq!(at(&mut cache, 0, &mut w), ((255, 0, 0), Some(100)));
        assert!(w.is_empty(), "{w:?}");
    }

    #[test]
    fn zero_delays_mean_a_tenth_of_a_second_and_stills_stay_still() {
        let bytes = gif(0);
        let mut cache = ImageCache::default();
        let mut w = Vec::new();
        let (_, next) = cache
            .at(AssetHash::of(&bytes), &bytes, 0, false, &mut w)
            .expect("frame");
        assert_eq!(next, Some(100));

        let mut png = Vec::new();
        RgbaImage::from_pixel(4, 4, Rgba([9, 9, 9, 255]))
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .expect("png");
        let png = Arc::new(png);
        let (p, next) = cache
            .at(AssetHash::of(&png), &png, 500, false, &mut w)
            .expect("still");
        assert_eq!((color(&p), next), ((9, 9, 9), None));
    }

    #[test]
    fn a_hover_play_starts_over_and_leaves_the_other_alone() {
        let bytes = gif(100);
        let hash = AssetHash::of(&bytes);
        let mut cache = ImageCache::default();
        let mut w = Vec::new();
        cache.at(hash, &bytes, 0, false, &mut w);
        let (p, _) = cache.at(hash, &bytes, 150, false, &mut w).expect("always");
        assert_eq!(color(&p), (0, 255, 0));
        // The pointer comes: the Hover play's own clock starts at 0.
        let (p, _) = cache.at(hash, &bytes, 0, true, &mut w).expect("hover");
        assert_eq!(color(&p), (255, 0, 0));
        let (p, _) = cache.at(hash, &bytes, 160, false, &mut w).expect("always");
        assert_eq!(color(&p), (0, 255, 0));
    }
}
