//! The demo's files: from a media folder (`demo/cloud-nine/make_media.py`
//! makes one, with `manifest.json`), or a few made here when there is
//! none, so the libraries are never empty.
//!
//! The manifest is read tolerantly: a list of entries, or an object with
//! a `files` (or `items`) list, or an object of lists by kind
//! (`{"pictures": [...], "music": [...]}`). Each entry is an object with
//! the file (`file`, `path` or `name`: a path under the media folder, or a
//! bare name found in the kind's folder), and optionally `kind`
//! (picture, music, video, document; else the folder or the extension
//! says), `title`, `description` (Markdown), `artist` or `band`,
//! `uploader` (a demo username), `price` (credits) and `pending` (true:
//! the upload waits for approval).

use crate::rng::Rng;
use crate::words::{Topic, Words};
use serde_json::Value;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Picture,
    Music,
    Video,
    Document,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Picture, Kind::Music, Kind::Video, Kind::Document];

    /// The media folder's subfolder for the kind.
    pub fn folder(self) -> &'static str {
        match self {
            Kind::Picture => "pictures",
            Kind::Music => "music",
            Kind::Video => "videos",
            Kind::Document => "documents",
        }
    }

    fn from_word(w: &str) -> Option<Kind> {
        match w.trim().to_ascii_lowercase().as_str() {
            "picture" | "pictures" | "image" | "images" | "photo" | "art" => Some(Kind::Picture),
            "music" | "song" | "songs" | "audio" | "track" => Some(Kind::Music),
            "video" | "videos" | "movie" | "clip" => Some(Kind::Video),
            "document" | "documents" | "doc" | "docs" | "text" | "pdf" => Some(Kind::Document),
            _ => None,
        }
    }

    fn from_name(name: &str) -> Kind {
        let ext = name
            .rsplit_once('.')
            .map(|(_, e)| e.to_ascii_lowercase())
            .unwrap_or_default();
        match ext.as_str() {
            "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" => Kind::Picture,
            "mp3" | "ogg" | "opus" | "flac" | "wav" | "m4a" | "aac" => Kind::Music,
            "mp4" | "webm" | "mkv" | "mov" | "avi" | "m4v" => Kind::Video,
            _ => Kind::Document,
        }
    }
}

/// One file to put in a library.
#[derive(Debug, Clone)]
pub struct Item {
    /// Where its bytes are.
    pub path: PathBuf,
    /// Its name in the library.
    pub name: String,
    pub kind: Kind,
    pub title: String,
    /// Markdown.
    pub description: String,
    pub uploader: Option<String>,
    pub price: Option<i64>,
    pub pending: bool,
}

fn text(v: &Value, keys: &[&str]) -> Option<String> {
    keys.iter()
        .find_map(|k| v.get(*k).and_then(Value::as_str))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// A title from a file name: `glass-horizon_02.mp3` is "Glass horizon 02".
pub fn title_of(name: &str) -> String {
    let stem = name.rsplit_once('.').map_or(name, |(s, _)| s);
    let words: String = stem
        .chars()
        .map(|c| if c == '-' || c == '_' { ' ' } else { c })
        .collect();
    crate::words::capital(words.split_whitespace().collect::<Vec<_>>().join(" ").as_str())
}

fn entries(v: &Value) -> Vec<(Option<Kind>, Value)> {
    match v {
        Value::Array(a) => a.iter().map(|e| (None, e.clone())).collect(),
        Value::Object(o) => {
            for k in ["files", "items", "media"] {
                if let Some(Value::Array(a)) = o.get(k) {
                    return a.iter().map(|e| (None, e.clone())).collect();
                }
            }
            o.iter()
                .filter_map(|(k, v)| Some((Kind::from_word(k)?, v.as_array()?)))
                .flat_map(|(k, a)| a.iter().map(move |e| (Some(k), e.clone())))
                .collect()
        }
        _ => Vec::new(),
    }
}

/// What the media folder holds: by its manifest where there is one, and
/// any other files in the four folders with titles from their names.
pub fn read(dir: &Path) -> Result<Vec<Item>, String> {
    let mut items = Vec::new();
    let mut left_out = Vec::new();
    let manifest = dir.join("manifest.json");
    if manifest.exists() {
        let t = std::fs::read_to_string(&manifest).map_err(|e| format!("{}: {e}", manifest.display()))?;
        let v: Value = serde_json::from_str(&t).map_err(|e| format!("{}: {e}", manifest.display()))?;
        for (kind_hint, e) in entries(&v) {
            let e = match e {
                Value::String(s) => serde_json::json!({ "file": s }),
                other => other,
            };
            let Some(file) = text(&e, &["file", "path", "name", "filename"]) else {
                continue;
            };
            // Members' pictures and songs' covers aren't library files.
            let kind_word = text(&e, &["kind", "type"])
                .unwrap_or_default()
                .to_ascii_lowercase();
            if kind_word.starts_with("avatar") || text(&e, &["role"]).is_some_and(|r| r == "cover") {
                left_out.push(dir.join(&file));
                continue;
            }
            let kind = text(&e, &["kind", "type", "library"])
                .and_then(|k| Kind::from_word(&k))
                .or(kind_hint)
                .or_else(|| {
                    Path::new(&file)
                        .components()
                        .next()
                        .and_then(|c| Kind::from_word(&c.as_os_str().to_string_lossy()))
                })
                .unwrap_or_else(|| Kind::from_name(&file));
            let path = [dir.join(&file), dir.join(kind.folder()).join(&file)]
                .into_iter()
                .find(|p| p.is_file());
            let Some(path) = path else {
                eprintln!(
                    "thea-demo: the manifest names {file}, which isn't in {}: left out",
                    dir.display()
                );
                continue;
            };
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let mut description = text(&e, &["description", "about", "caption"]).unwrap_or_default();
            if let Some(by) = text(&e, &["artist", "band", "by"]) {
                description = if description.is_empty() {
                    format!("By **{by}**.")
                } else {
                    format!("By **{by}**. {description}")
                };
            }
            items.push(Item {
                title: text(&e, &["title"]).unwrap_or_else(|| title_of(&name)),
                description,
                uploader: text(&e, &["uploader", "uploaded_by"]),
                price: e.get("price").and_then(Value::as_i64).filter(|p| *p > 0),
                pending: e.get("pending").and_then(Value::as_bool).unwrap_or(false),
                path,
                name,
                kind,
            });
        }
    }
    // Files the manifest doesn't name.
    for kind in Kind::ALL {
        let Ok(rd) = std::fs::read_dir(dir.join(kind.folder())) else {
            continue;
        };
        let mut found: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.is_file()).collect();
        found.sort();
        for path in found {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            if name.starts_with('.') || items.iter().any(|i| i.path == path) || left_out.contains(&path) {
                continue;
            }
            items.push(Item {
                title: title_of(&name),
                description: String::new(),
                uploader: None,
                price: None,
                pending: false,
                path,
                name,
                kind,
            });
        }
    }
    // One name per library.
    let mut seen = std::collections::HashSet::new();
    items.retain(|i| seen.insert((i.kind, i.name.to_lowercase())));
    Ok(items)
}

/// A member's picture from the media folder: `avatars/avatar-NN.png`.
pub fn avatar(dir: Option<&Path>, n: usize) -> Option<Vec<u8>> {
    let dir = dir?.join("avatars");
    ["png", "jpg", "jpeg", "webp"]
        .iter()
        .flat_map(|ext| [format!("avatar-{n:02}.{ext}"), format!("avatar-{n}.{ext}")])
        .find_map(|f| std::fs::read(dir.join(f)).ok())
}

fn png(img: &image::RgbImage) -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    // Writing a PNG to memory doesn't fail.
    let _ = img.write_to(&mut out, image::ImageFormat::Png);
    out.into_inner()
}

/// A sky with clouds, `w` by `h`, as PNG.
pub fn sky(rng: &mut Rng, w: u32, h: u32) -> Vec<u8> {
    let top = [
        rng.range(20, 70) as f64,
        rng.range(90, 150) as f64,
        rng.range(190, 240) as f64,
    ];
    let bottom = [rng.range(150, 230) as f64, rng.range(200, 235) as f64, 250.0];
    let clouds: Vec<(f64, f64, f64)> = (0..rng.range(4, 9))
        .map(|_| {
            (
                rng.unit() * f64::from(w),
                rng.unit() * f64::from(h) * 0.8,
                (rng.range(20, 70) as f64) * f64::from(w) / 400.0,
            )
        })
        .collect();
    let img = image::RgbImage::from_fn(w, h, |x, y| {
        let t = f64::from(y) / f64::from(h);
        let mut c = [0.0; 3];
        for i in 0..3 {
            c[i] = top[i] + (bottom[i] - top[i]) * t;
        }
        // Each cloud is a few soft puffs side by side.
        let mut white: f64 = 0.0;
        for &(cx, cy, r) in &clouds {
            for k in -2..=2 {
                let px = cx + f64::from(k) * r * 0.7;
                let py = cy - (2 - i32::abs(k)) as f64 * r * 0.25;
                let d = ((f64::from(x) - px).powi(2) + ((f64::from(y) - py) * 1.6).powi(2)).sqrt();
                white = white.max((1.0 - d / r).clamp(0.0, 1.0));
            }
        }
        let white = (white * 2.5).min(1.0);
        let px: Vec<u8> = c
            .iter()
            .map(|v| (v + (255.0 - v) * white).clamp(0.0, 255.0) as u8)
            .collect();
        image::Rgb([px[0], px[1], px[2]])
    });
    png(&img)
}

/// A round picture for a member, as PNG.
pub fn face(rng: &mut Rng) -> Vec<u8> {
    let a = [
        rng.range(40, 230) as f64,
        rng.range(40, 230) as f64,
        rng.range(80, 250) as f64,
    ];
    let b = [
        rng.range(150, 255) as f64,
        rng.range(150, 255) as f64,
        rng.range(150, 255) as f64,
    ];
    let img = image::RgbImage::from_fn(256, 256, |x, y| {
        let (dx, dy) = (f64::from(x) - 128.0, f64::from(y) - 110.0);
        let head = (dx * dx + dy * dy).sqrt() < 60.0;
        let body = (f64::from(y) > 180.0) && (dx.abs() < 95.0 - (f64::from(y) - 180.0) * -0.3);
        let t = f64::from(x + y) / 512.0;
        let c: Vec<u8> = if head || body {
            b.iter().map(|v| *v as u8).collect()
        } else {
            a.iter().map(|v| (v * (0.7 + 0.3 * t)) as u8).collect()
        };
        image::Rgb([c[0], c[1], c[2]])
    });
    png(&img)
}

/// A little tune as an 8-bit WAV file, `seconds` long.
pub fn tune(rng: &mut Rng, seconds: u32) -> Vec<u8> {
    const RATE: u32 = 8000;
    let scale = [262.0, 294.0, 330.0, 392.0, 440.0, 523.0];
    let notes: Vec<f64> = (0..seconds * 4).map(|_| *rng.pick(&scale)).collect();
    let n = RATE * seconds;
    let mut data = Vec::with_capacity(n as usize);
    for i in 0..n {
        let t = f64::from(i) / f64::from(RATE);
        let note = notes[(i / (RATE / 4)) as usize % notes.len()];
        let fade = 1.0 - f64::from(i % (RATE / 4)) / f64::from(RATE / 4);
        let v = (t * note * std::f64::consts::TAU).sin() * 0.5 * fade;
        data.push((128.0 + v * 127.0) as u8);
    }
    let mut out = Vec::new();
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + n).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&RATE.to_le_bytes());
    out.extend_from_slice(&RATE.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&8u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&n.to_le_bytes());
    out.extend_from_slice(&data);
    out
}

/// Files made here when there is no media folder: skies, tunes and
/// notes, written to `dir`.
pub fn made(dir: &Path, rng: &mut Rng) -> Result<Vec<Item>, String> {
    let mut items = Vec::new();
    let mut put = |kind: Kind, name: &str, title: &str, description: String, bytes: Vec<u8>| {
        let folder = dir.join(kind.folder());
        std::fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        let path = folder.join(name);
        std::fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        items.push(Item {
            path,
            name: name.into(),
            kind,
            title: title.into(),
            description,
            uploader: None,
            price: None,
            pending: false,
        });
        Ok::<(), String>(())
    };
    let skies = [
        ("morning-puffs.png", "Morning puffs"),
        ("afternoon-towers.png", "Afternoon towers"),
        ("blue-hour.png", "Blue hour"),
        ("over-the-lake.png", "Over the lake"),
        ("cotton-field.png", "Cotton field"),
        ("high-and-wispy.png", "High and wispy"),
        ("after-the-storm.png", "After the storm"),
        ("lazy-sunday-sky.png", "Lazy Sunday sky"),
        ("porch-view.png", "Porch view"),
        ("the-big-one.png", "The big one"),
    ];
    for (name, title) in skies {
        let description = Words { rng: &mut *rng }.paragraph(Topic::Skies, 2);
        let w = 480 + 32 * rng.range(0, 6) as u32;
        let picture = sky(rng, w, w * 2 / 3);
        put(Kind::Picture, name, title, description, picture)?;
    }
    for (name, title) in [
        ("glass-horizon.wav", "Glass Horizon"),
        ("sky-high.wav", "Sky High"),
        ("fizz.wav", "Fizz"),
        ("snow-mode.wav", "Snow Mode"),
    ] {
        let description = Words { rng: &mut *rng }.paragraph(Topic::Music, 2);
        let seconds = rng.range(6, 12) as u32;
        let song = tune(rng, seconds);
        put(Kind::Music, name, title, description, song)?;
    }
    for (name, title) in [
        ("cloud-field-guide.md", "A field guide to clouds"),
        ("modem-tips.txt", "Modem tips from the old days"),
        ("swap-meet-rules.txt", "How the swap meet works"),
        ("pixel-palettes.md", "Ten palettes for pixel skies"),
    ] {
        let topic = match name.chars().next() {
            Some('c') => Topic::Skies,
            Some('m') => Topic::Tech,
            Some('s') => Topic::Swap,
            _ => Topic::Pixels,
        };
        let mut w = Words { rng: &mut *rng };
        let body: Vec<String> = (0..8).map(|_| w.paragraph(topic, 4)).collect();
        let description = w.paragraph(topic, 1);
        let text = format!("{title}\n\n{}\n", body.join("\n\n"));
        put(Kind::Document, name, title, description, text.into_bytes())?;
    }
    Ok(items)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_from_names() {
        assert_eq!(title_of("glass-horizon_02.mp3"), "Glass horizon 02");
        assert_eq!(title_of("x"), "X");
    }

    #[test]
    fn manifests_of_every_shape() {
        let d = tempfile::tempdir().expect("dir");
        std::fs::create_dir_all(d.path().join("pictures")).expect("mkdir");
        std::fs::create_dir_all(d.path().join("music")).expect("mkdir");
        std::fs::write(d.path().join("pictures/sky.png"), b"x").expect("write");
        std::fs::write(d.path().join("pictures/extra.png"), b"x").expect("write");
        std::fs::write(d.path().join("pictures/cover.png"), b"x").expect("write");
        std::fs::write(d.path().join("music/fizz.mp3"), b"x").expect("write");
        for manifest in [
            r#"[{"file": "pictures/sky.png", "title": "Sky", "description": "Blue."},
                {"file": "fizz.mp3", "kind": "music", "band": "Bubbleworks", "price": 5},
                {"file": "nowhere.png"},
                {"path": "pictures/cover.png", "kind": "picture", "role": "cover"},
                {"path": "avatars/avatar-01.png", "kind": "avatar"}]"#,
            r#"{"files": [{"path": "pictures/sky.png", "title": "Sky", "description": "Blue."},
                {"name": "music/fizz.mp3", "artist": "Bubbleworks", "price": 5}]}"#,
            r#"{"pictures": [{"file": "sky.png", "title": "Sky", "description": "Blue."}],
                "music": [{"file": "fizz.mp3", "band": "Bubbleworks", "price": 5}]}"#,
        ] {
            std::fs::write(d.path().join("manifest.json"), manifest).expect("write");
            let items = read(d.path()).expect("read");
            // A cover the manifest names is left out; one it doesn't is a picture.
            let want = if manifest.contains("cover") { 3 } else { 4 };
            assert_eq!(items.len(), want, "{manifest}");
            let sky = items.iter().find(|i| i.name == "sky.png").expect("sky");
            assert_eq!(
                (sky.kind, sky.title.as_str(), sky.description.as_str()),
                (Kind::Picture, "Sky", "Blue.")
            );
            let fizz = items.iter().find(|i| i.name == "fizz.mp3").expect("fizz");
            assert_eq!(fizz.kind, Kind::Music);
            assert_eq!(fizz.price, Some(5));
            assert!(fizz.description.contains("Bubbleworks"));
            let extra = items.iter().find(|i| i.name == "extra.png").expect("extra");
            assert_eq!(extra.title, "Extra");
        }
    }

    #[test]
    fn made_files_are_real() {
        let d = tempfile::tempdir().expect("dir");
        let items = made(d.path(), &mut Rng::new(1)).expect("made");
        assert!(items.iter().any(|i| i.kind == Kind::Picture));
        let pic = items.iter().find(|i| i.kind == Kind::Picture).expect("picture");
        let bytes = std::fs::read(&pic.path).expect("read");
        assert!(image::load_from_memory(&bytes).is_ok());
        assert!(thea_store::pictures::prepare(&face(&mut Rng::new(2))).is_ok());
    }
}
