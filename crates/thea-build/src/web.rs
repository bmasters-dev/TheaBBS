//! Pictures dropped from a web browser: what a browser hands over is the
//! picture's address, not a file. These are the parts that need no
//! network: reading the address out of the drop, unpacking a `data:`
//! address, and naming what was fetched.

/// The web address in what was dropped: the first line of a `text/uri-list`
/// (whose `#` lines are comments) or of plain text, if it is an `http`,
/// `https` or `data:image/` address.
pub fn address(text: &str) -> Option<String> {
    let line = text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with('#'))?;
    let lower = line.to_ascii_lowercase();
    (lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("data:image/"))
        .then(|| line.to_string())
}

/// The text of a drop's `text/html`: UTF-8, or UTF-16 as Firefox writes
/// it on Linux.
pub fn html_text(bytes: &[u8]) -> String {
    let utf16 = bytes.starts_with(&[0xFF, 0xFE])
        || (bytes.len() >= 4 && bytes.len().is_multiple_of(2) && bytes[1] == 0 && bytes[3] == 0);
    if utf16 {
        let units: Vec<u16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&units)
            .trim_start_matches('\u{feff}')
            .to_string()
    } else {
        String::from_utf8_lossy(bytes).to_string()
    }
}

/// The address of the first picture in the HTML a browser hands over with
/// a dragged picture: the picture's own, even when it is also a link (whose
/// address is a web page).
pub fn picture_in_html(html: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let mut from = 0;
    while let Some(i) = lower[from..].find("<img") {
        let tag_start = from + i;
        let tag_end = lower[tag_start..]
            .find('>')
            .map_or(lower.len(), |e| tag_start + e);
        let tag = &html[tag_start..tag_end];
        let tag_lower = &lower[tag_start..tag_end];
        if let Some(at) = tag_lower.find(" src=").or_else(|| tag_lower.find("\nsrc=")) {
            let rest = &tag[at + 5..];
            let value = match rest.chars().next() {
                Some(q @ ('"' | '\'')) => rest[1..].split(q).next().unwrap_or(""),
                _ => rest.split([' ', '>']).next().unwrap_or(""),
            };
            let value = value.replace("&amp;", "&");
            if let Some(a) = address(&value) {
                return Some(a);
            }
        }
        from = tag_end;
    }
    None
}

/// Whether the address must be fetched from the network (else it is a
/// `data:` address, which carries the picture in itself).
pub fn is_remote(address: &str) -> bool {
    !address.to_ascii_lowercase().starts_with("data:")
}

/// The bytes a `data:` address carries (base64 or percent-encoded).
pub fn data_bytes(address: &str, limit: usize) -> Result<Vec<u8>, String> {
    let rest = address
        .get(5..)
        .filter(|_| address[..5].eq_ignore_ascii_case("data:"))
        .ok_or("not a data: address")?;
    let (head, payload) = rest
        .split_once(',')
        .ok_or("the data: address has no picture in it")?;
    if payload.len() > limit.saturating_mul(4) / 3 + 4 {
        return Err("the picture is too large".into());
    }
    if head.to_ascii_lowercase().ends_with(";base64") {
        base64(payload).ok_or_else(|| "the data: address is damaged".into())
    } else {
        Ok(percent_decode(payload))
    }
}

fn base64(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in percent_decode(text) {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' | b'\n' | b'\r' | b' ' | b'\t' => continue,
            _ => return None,
        };
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Some(out)
}

fn percent_decode(text: &str) -> Vec<u8> {
    let b = text.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && let Some(h) = b.get(i + 1..i + 3)
            && let Ok(s) = std::str::from_utf8(h)
            && let Ok(v) = u8::from_str_radix(s, 16)
        {
            out.push(v);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    out
}

/// A file name for the picture fetched from `address`: the last part of
/// its path, with the extension its bytes call for. Refuses a web page
/// (the address of the page a picture is on, not of the picture) and
/// anything the board can't show.
pub fn name_for(address: &str, bytes: &[u8]) -> Result<String, String> {
    let start = bytes
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .map_or(&bytes[..0], |i| &bytes[i..]);
    let head = String::from_utf8_lossy(&start[..start.len().min(512)]).to_ascii_lowercase();
    if head.starts_with("<!doctype html") || head.starts_with("<html") || head.contains("<head") {
        return Err(
            "That address is a web page, not a picture. Open the picture on its own \
                    (right-click it, Open Image in New Tab) and drag it from there."
                .into(),
        );
    }
    if head.starts_with("<svg") || head.starts_with("<?xml") {
        return Err("That's an SVG drawing; a screen shows PNG, JPEG, GIF, WebP and BMP pictures.".into());
    }
    let ext = match image::guess_format(bytes) {
        Ok(image::ImageFormat::Png) => "png",
        Ok(image::ImageFormat::Jpeg) => "jpg",
        Ok(image::ImageFormat::Gif) => "gif",
        Ok(image::ImageFormat::WebP) => "webp",
        Ok(image::ImageFormat::Bmp) => "bmp",
        _ => {
            return Err("That isn't a picture the board can show (PNG, JPEG, GIF, WebP or BMP).".into());
        }
    };
    let stem = if is_remote(address) {
        let path = address.split(['?', '#']).next().unwrap_or("");
        let after_host = path.splitn(4, '/').nth(3).unwrap_or("");
        let last = after_host.rsplit('/').next().unwrap_or("");
        let last = String::from_utf8_lossy(&percent_decode(last)).to_string();
        match last.rsplit_once('.') {
            Some((stem, e)) if !stem.is_empty() && e.len() <= 5 => stem.to_string(),
            _ => last,
        }
    } else {
        String::new()
    };
    let stem = stem.trim();
    let stem = if stem.is_empty() { "picture" } else { stem };
    Ok(format!("{stem}.{ext}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PNG: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 13];
    const JPEG: &[u8] = &[0xFF, 0xD8, 0xFF, 0xE0, 0, 16, b'J', b'F', b'I', b'F'];

    #[test]
    fn reads_the_address_out_of_a_drop() {
        assert_eq!(
            address("# a comment\r\nhttps://example.com/a/sunset.jpg\r\n").as_deref(),
            Some("https://example.com/a/sunset.jpg")
        );
        assert_eq!(
            address("data:image/png;base64,iVBO").as_deref(),
            Some("data:image/png;base64,iVBO")
        );
        assert_eq!(address("file:///home/me/x.png"), None);
        assert_eq!(address("just some words"), None);
        assert_eq!(address("tool:text"), None);
    }

    #[test]
    fn names_what_was_fetched_by_its_bytes() {
        assert_eq!(
            name_for("https://example.com/pics/Sunset%20Sky.jpg?w=800", JPEG),
            Ok("Sunset Sky.jpg".into())
        );
        // The address says one thing, the bytes another: the bytes win.
        assert_eq!(
            name_for("https://example.com/img/cat.jpg", PNG),
            Ok("cat.png".into())
        );
        assert_eq!(
            name_for("https://example.com/render.php?id=4", PNG),
            Ok("render.png".into())
        );
        assert_eq!(name_for("https://example.com/", PNG), Ok("picture.png".into()));
        assert_eq!(
            name_for("data:image/png;base64,xx", PNG),
            Ok("picture.png".into())
        );
        assert!(
            name_for("https://example.com/post/42", b"<!DOCTYPE html><html>")
                .is_err_and(|e| e.contains("web page"))
        );
        assert!(name_for("https://example.com/logo.svg", b"<svg xmlns=").is_err_and(|e| e.contains("SVG")));
        assert!(name_for("https://example.com/x", b"nothing at all").is_err());
    }

    #[test]
    fn finds_the_picture_in_a_browsers_html() {
        let linked = r#"<a href="https://example.com/post/42"><img alt="x" src="https://example.com/pics/lock.png?a=1&amp;b=2"></a>"#;
        assert_eq!(
            picture_in_html(linked).as_deref(),
            Some("https://example.com/pics/lock.png?a=1&b=2")
        );
        assert_eq!(
            picture_in_html("<IMG SRC='data:image/png;base64,iVBO'>").as_deref(),
            Some("data:image/png;base64,iVBO")
        );
        // A relative address can't be fetched: the next picture, or none.
        assert_eq!(
            picture_in_html(r#"<img src="pics/a.png"><img src="http://e.com/b.gif">"#).as_deref(),
            Some("http://e.com/b.gif")
        );
        assert_eq!(
            picture_in_html(r#"<a href="https://example.com/">a link</a>"#),
            None
        );
        let utf16: Vec<u8> = "\u{feff}<img src=\"http://e.com/c.png\">"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        assert_eq!(
            picture_in_html(&html_text(&utf16)).as_deref(),
            Some("http://e.com/c.png")
        );
    }

    #[test]
    fn unpacks_data_addresses() {
        assert_eq!(
            data_bytes("data:image/png;base64,iVBORw0KGgo=", 1000),
            Ok(PNG[..8].to_vec())
        );
        assert_eq!(
            data_bytes("data:image/svg+xml,%3Csvg%3E", 1000),
            Ok(b"<svg>".to_vec())
        );
        assert!(data_bytes("data:image/png;base64,!!!!", 1000).is_err());
        assert!(data_bytes(&format!("data:image/png;base64,{}", "A".repeat(4000)), 1000).is_err());
    }
}
