//! A photo's camera notes (#76): the EXIF, XMP and comments a camera or
//! phone writes into JPEG, PNG and WebP files, which can say where and
//! when a photo was taken. The terminal offers to leave them out before
//! an upload. The picture itself is copied untouched, never encoded again,
//! and a JPEG keeps which way up it goes.

/// What a file carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Found {
    /// Camera notes of any kind.
    pub notes: bool,
    /// Among them, where it was taken.
    pub location: bool,
}

/// Looks at a file's notes; nothing for files that aren't JPEG, PNG or
/// WebP, or that don't read as one.
pub fn look(bytes: &[u8]) -> Found {
    let mut found = Found::default();
    let mut note = |kind: Part, data: &[u8]| match kind {
        Part::Exif => {
            let exif = read_exif(data);
            found.notes |= !exif.only_orientation;
            found.location |= exif.location;
        }
        Part::Other => {
            found.notes = true;
            found.location |= contains(data, b"GPSLatitude") || contains(data, b"GPSLongitude");
        }
        Part::Comment => found.notes |= !encoder_comment(data),
    };
    if bytes.starts_with(&[0xff, 0xd8]) {
        let _ = jpeg(bytes, &mut |kind, data| {
            note(kind, data);
            false
        });
    } else if bytes.starts_with(PNG) {
        let _ = png(bytes, &mut |kind, data| {
            note(kind, data);
            false
        });
    } else if is_webp(bytes) {
        let _ = webp(bytes, &mut |kind, data| {
            note(kind, data);
            false
        });
    }
    found
}

/// The file without its notes; `None` if it isn't JPEG, PNG or WebP, or
/// doesn't read as one.
pub fn strip(bytes: &[u8]) -> Option<Vec<u8>> {
    let drop_all = &mut |_: Part, _: &[u8]| true;
    if bytes.starts_with(&[0xff, 0xd8]) {
        let orientation = {
            let mut o = None;
            let _ = jpeg(bytes, &mut |kind, data| {
                if kind == Part::Exif && o.is_none() {
                    o = read_exif(data).orientation;
                }
                false
            });
            o
        };
        let mut out = jpeg(bytes, drop_all)?;
        // Which way up it goes is not a note about the photographer: keep it.
        if let Some(o) = orientation.filter(|o| (2..=8).contains(o)) {
            let seg = orientation_segment(o);
            out.splice(2..2, seg);
        }
        Some(out)
    } else if bytes.starts_with(PNG) {
        png(bytes, drop_all)
    } else if is_webp(bytes) {
        webp(bytes, drop_all)
    } else {
        None
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    /// An EXIF block, from its byte-order mark on.
    Exif,
    /// XMP, IPTC, comments, text.
    Other,
    /// A JPEG comment (COM segment).
    Comment,
}

/// A JPEG comment an encoder writes about itself, not a note about the
/// photo (T19): "Lavc61.19.100", "CREATOR: gd-jpeg v1.0 …", "Created
/// with GIMP".
fn encoder_comment(data: &[u8]) -> bool {
    let t = String::from_utf8_lossy(data);
    let t = t.trim_matches(|c: char| c.is_whitespace() || c == '\0');
    [
        "Lavc",
        "Lavf",
        "CREATOR: gd-jpeg",
        "Created with GIMP",
        "File source:",
        "Intel(R) JPEG",
        "AppleMark",
    ]
    .iter()
    .any(|p| t.starts_with(p))
}

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len()).any(|w| w == needle)
}

fn is_webp(b: &[u8]) -> bool {
    b.len() >= 12 && b.starts_with(b"RIFF") && &b[8..12] == b"WEBP"
}

/// Walks a JPEG, copying it; `drop` hears each notes segment and says
/// whether to leave it out.
fn jpeg(b: &[u8], drop: &mut dyn FnMut(Part, &[u8]) -> bool) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(b.len());
    out.extend_from_slice(&b[..2]);
    let mut i = 2;
    loop {
        // A marker: fill bytes, then its code.
        if *b.get(i)? != 0xff {
            return None;
        }
        while b.get(i + 1) == Some(&0xff) {
            i += 1;
        }
        let code = *b.get(i + 1)?;
        match code {
            0xd9 => {
                // The end; anything after (a second picture) goes.
                out.extend_from_slice(&b[i..i + 2]);
                return Some(out);
            }
            0x01 | 0xd0..=0xd7 => {
                out.extend_from_slice(&b[i..i + 2]);
                i += 2;
                continue;
            }
            _ => {}
        }
        let len = usize::from(u16::from_be_bytes([*b.get(i + 2)?, *b.get(i + 3)?]));
        if len < 2 {
            return None;
        }
        let end = i + 2 + len;
        let seg = b.get(i..end)?;
        let data = &seg[4..];
        let kind = match code {
            0xe1 if data.starts_with(b"Exif\0\0") => Some((Part::Exif, &data[6..])),
            // APP2 is kept for a color profile only (a multi-picture index
            // would point at the second picture, which goes).
            0xe2 if data.starts_with(b"ICC_PROFILE\0") => None,
            0xfe => Some((Part::Comment, data)),
            0xe1..=0xed | 0xef => Some((Part::Other, data)),
            _ => None,
        };
        let gone = kind.is_some_and(|(k, d)| drop(k, d));
        if !gone {
            out.extend_from_slice(seg);
        }
        i = end;
        if code == 0xda {
            // The picture's data, up to the next marker that isn't a
            // stuffed byte or a restart.
            let start = i;
            loop {
                let at = i + b.get(i..)?.iter().position(|&x| x == 0xff)?;
                match *b.get(at + 1)? {
                    0x00 | 0xd0..=0xd7 | 0xff => i = at + 1,
                    _ => {
                        out.extend_from_slice(&b[start..at]);
                        i = at;
                        break;
                    }
                }
            }
        }
    }
}

/// A JPEG APP1 segment holding only an EXIF orientation.
fn orientation_segment(o: u16) -> Vec<u8> {
    let mut d = b"Exif\0\0MM\0\x2a\0\0\0\x08".to_vec();
    d.extend_from_slice(&1u16.to_be_bytes()); // one entry
    d.extend_from_slice(&0x0112u16.to_be_bytes()); // Orientation
    d.extend_from_slice(&3u16.to_be_bytes()); // SHORT
    d.extend_from_slice(&1u32.to_be_bytes());
    d.extend_from_slice(&o.to_be_bytes());
    d.extend_from_slice(&[0, 0]);
    d.extend_from_slice(&0u32.to_be_bytes()); // no next directory
    let mut seg = vec![0xff, 0xe1];
    seg.extend_from_slice(&u16::try_from(d.len() + 2).unwrap_or(u16::MAX).to_be_bytes());
    seg.extend_from_slice(&d);
    seg
}

struct Exif {
    orientation: Option<u16>,
    location: bool,
    /// Nothing in it but which way up the picture goes.
    only_orientation: bool,
}

/// Reads the first directory of an EXIF block (from "II" or "MM" on).
fn read_exif(t: &[u8]) -> Exif {
    let mut e = Exif {
        orientation: None,
        location: false,
        only_orientation: false,
    };
    let big = match t.get(..2) {
        Some(b"MM") => true,
        Some(b"II") => false,
        _ => return e,
    };
    let u16_at = |i: usize| -> Option<u16> {
        let b = [*t.get(i)?, *t.get(i + 1)?];
        Some(if big {
            u16::from_be_bytes(b)
        } else {
            u16::from_le_bytes(b)
        })
    };
    let u32_at = |i: usize| -> Option<u32> {
        let b = [*t.get(i)?, *t.get(i + 1)?, *t.get(i + 2)?, *t.get(i + 3)?];
        Some(if big {
            u32::from_be_bytes(b)
        } else {
            u32::from_le_bytes(b)
        })
    };
    let Some(ifd) = u32_at(4).and_then(|o| usize::try_from(o).ok()) else {
        return e;
    };
    let Some(n) = u16_at(ifd) else { return e };
    let mut tags = Vec::new();
    for k in 0..usize::from(n) {
        let at = ifd + 2 + k * 12;
        let Some(tag) = u16_at(at) else { break };
        tags.push(tag);
        match tag {
            0x0112 => e.orientation = u16_at(at + 8),
            0x8825 => e.location = true,
            _ => {}
        }
    }
    let next = u32_at(ifd + 2 + usize::from(n) * 12).unwrap_or(1);
    e.only_orientation = tags == [0x0112] && next == 0;
    e
}

/// Walks a PNG's chunks, copying them; text, EXIF and times are notes.
fn png(b: &[u8], drop: &mut dyn FnMut(Part, &[u8]) -> bool) -> Option<Vec<u8>> {
    let mut out = PNG.to_vec();
    let mut i = PNG.len();
    while i < b.len() {
        let len = usize::try_from(u32::from_be_bytes(b.get(i..i + 4)?.try_into().ok()?)).ok()?;
        let kind = b.get(i + 4..i + 8)?;
        let end = i + 12 + len;
        let chunk = b.get(i..end)?;
        let data = &chunk[8..8 + len];
        let part = match kind {
            b"eXIf" => Some(Part::Exif),
            b"tEXt" | b"zTXt" | b"iTXt" | b"tIME" => Some(Part::Other),
            _ => None,
        };
        if !part.is_some_and(|p| drop(p, data)) {
            out.extend_from_slice(chunk);
        }
        i = end;
        if kind == b"IEND" {
            break;
        }
    }
    Some(out)
}

/// Walks a WebP's chunks, copying them; EXIF and XMP are notes, and the
/// header's flags for them are cleared when they go.
fn webp(b: &[u8], drop: &mut dyn FnMut(Part, &[u8]) -> bool) -> Option<Vec<u8>> {
    let mut out = b[..12].to_vec();
    let mut i = 12;
    let mut flags_at = None;
    let mut gone = 0u8;
    while i + 8 <= b.len() {
        let kind = &b[i..i + 4];
        let len = usize::try_from(u32::from_le_bytes(b[i + 4..i + 8].try_into().ok()?)).ok()?;
        let end = i + 8 + len + (len & 1);
        let chunk = b.get(i..end.min(b.len()))?;
        let data = b.get(i + 8..i + 8 + len)?;
        let part = match kind {
            b"EXIF" => Some((Part::Exif, 0x08)),
            b"XMP " => Some((Part::Other, 0x04)),
            _ => None,
        };
        // An EXIF chunk may start with the JPEG-style "Exif\0\0".
        let data = data.strip_prefix(b"Exif\0\0").unwrap_or(data);
        match part {
            Some((p, flag)) if drop(p, data) => gone |= flag,
            _ => {
                if kind == b"VP8X" {
                    flags_at = Some(out.len() + 8);
                }
                out.extend_from_slice(chunk);
            }
        }
        i = end;
    }
    if let Some(at) = flags_at
        && let Some(f) = out.get_mut(at)
    {
        *f &= !gone;
    }
    let size = u32::try_from(out.len() - 8).ok()?;
    out[4..8].copy_from_slice(&size.to_le_bytes());
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A little-endian EXIF block: orientation 6 and a GPS pointer.
    fn exif_with_gps() -> Vec<u8> {
        let mut t = b"II\x2a\0\x08\0\0\0".to_vec();
        t.extend_from_slice(&2u16.to_le_bytes());
        for (tag, kind, value) in [(0x0112u16, 3u16, 6u32), (0x8825, 4, 100)] {
            t.extend_from_slice(&tag.to_le_bytes());
            t.extend_from_slice(&kind.to_le_bytes());
            t.extend_from_slice(&1u32.to_le_bytes());
            t.extend_from_slice(&value.to_le_bytes());
        }
        t.extend_from_slice(&0u32.to_le_bytes());
        t
    }

    fn segment(code: u8, data: &[u8]) -> Vec<u8> {
        let mut s = vec![0xff, code];
        s.extend_from_slice(&u16::try_from(data.len() + 2).expect("small").to_be_bytes());
        s.extend_from_slice(data);
        s
    }

    /// A real JPEG made by the image crate, with notes added after SOI.
    fn photo() -> (Vec<u8>, Vec<u8>) {
        let img = image::RgbImage::from_pixel(16, 8, image::Rgb([200, 40, 40]));
        let mut plain = Vec::new();
        image::codecs::jpeg::JpegEncoder::new(&mut plain)
            .encode_image(&img)
            .expect("encode");
        let mut noted = plain[..2].to_vec();
        noted.extend(segment(
            0xe1,
            &[b"Exif\0\0".as_slice(), &exif_with_gps()].concat(),
        ));
        noted.extend(segment(0xe1, b"http://ns.adobe.com/xap/1.0/\0<x:xmpmeta/>"));
        noted.extend(segment(0xfe, b"taken at grandma's"));
        noted.extend_from_slice(&plain[2..]);
        noted.extend_from_slice(b"\xff\xd8 a second picture after the end");
        (plain, noted)
    }

    #[test]
    fn a_jpeg_loses_its_notes_but_not_its_picture_or_its_way_up() {
        let (plain, noted) = photo();
        assert_eq!(look(&plain), Found::default());
        assert_eq!(
            look(&noted),
            Found {
                notes: true,
                location: true
            }
        );
        let clean = strip(&noted).expect("a jpeg");
        assert_eq!(look(&clean), Found::default(), "only the way up is left");
        assert!(!contains(&clean, b"grandma") && !contains(&clean, b"xmpmeta"));
        assert!(clean.ends_with(&[0xff, 0xd9]), "nothing after the end");
        let a = image::load_from_memory(&plain).expect("plain").to_rgb8();
        let b = image::load_from_memory(&clean).expect("clean").to_rgb8();
        assert_eq!(a, b, "the same picture, not encoded again");
        let mut d = image::ImageReader::new(std::io::Cursor::new(&clean))
            .with_guessed_format()
            .expect("format")
            .into_decoder()
            .expect("decoder");
        use image::ImageDecoder;
        assert_eq!(
            d.orientation().expect("orientation"),
            image::metadata::Orientation::Rotate90
        );
        assert_eq!(strip(&clean).as_deref(), Some(clean.as_slice()), "twice is once");
    }

    #[test]
    fn png_and_webp_lose_text_and_exif() {
        let img = image::RgbaImage::from_pixel(4, 4, image::Rgba([1, 2, 3, 255]));
        let mut plain = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut plain), image::ImageFormat::Png)
            .expect("png");
        let chunk = |kind: &[u8], data: &[u8]| {
            let mut c = u32::try_from(data.len()).expect("small").to_be_bytes().to_vec();
            c.extend_from_slice(kind);
            c.extend_from_slice(data);
            c.extend_from_slice(&[0; 4]);
            c
        };
        let mut noted = plain[..33].to_vec(); // signature and IHDR
        noted.extend(chunk(b"tEXt", b"Comment\0at the lake"));
        noted.extend(chunk(b"eXIf", &exif_with_gps()));
        noted.extend_from_slice(&plain[33..]);
        assert_eq!(
            look(&noted),
            Found {
                notes: true,
                location: true
            }
        );
        assert_eq!(strip(&noted).as_deref(), Some(plain.as_slice()));

        let mut webp = b"RIFF\0\0\0\0WEBPVP8X\x0a\0\0\0\x0c\0\0\0\0\0\0\0\0\0".to_vec();
        webp.extend_from_slice(b"VP8L\x02\0\0\0ab");
        webp.extend_from_slice(b"EXIF");
        webp.extend_from_slice(&u32::try_from(exif_with_gps().len()).expect("small").to_le_bytes());
        webp.extend(exif_with_gps());
        webp.extend_from_slice(b"XMP \x03\0\0\0xyz\0");
        let n = u32::try_from(webp.len() - 8).expect("small");
        webp[4..8].copy_from_slice(&n.to_le_bytes());
        assert_eq!(
            look(&webp),
            Found {
                notes: true,
                location: true
            }
        );
        let clean = strip(&webp).expect("webp");
        assert_eq!(look(&clean), Found::default());
        assert_eq!(clean[20], 0, "the EXIF and XMP flags are cleared");
        assert_eq!(
            usize::try_from(u32::from_le_bytes(clean[4..8].try_into().expect("4"))).expect("n"),
            clean.len() - 8
        );
    }

    #[test]
    fn an_encoder_comment_is_not_a_camera_note() {
        let (pic, _) = photo();
        let mut f = vec![0xff, 0xd8];
        f.extend(segment(0xfe, b"Lavc61.19.100"));
        f.extend_from_slice(&pic[2..]);
        assert!(!look(&f).notes);
        let mut g = vec![0xff, 0xd8];
        g.extend(segment(0xfe, b"Taken at Grandma's house"));
        g.extend_from_slice(&pic[2..]);
        assert!(look(&g).notes);
    }

    #[test]
    fn other_files_are_left_alone() {
        assert_eq!(look(b"GIF89a..."), Found::default());
        assert_eq!(strip(b"GIF89a..."), None);
        assert_eq!(strip(b"\xff\xd8 broken"), None);
    }
}
