//! Pictures, videos and music in file libraries (D-54, D-55, D-103):
//! what a file is, its thumbnail, a picture's large copy for the viewer.
//!
//! Made copies are kept in `files/.media/<hash>` in the board folder, named
//! by the BLAKE3 hash of their bytes, which is also the asset hash the
//! terminal asks for. The originals are never changed.
//!
//! Pictures are decoded with limits on size and memory, so a hostile one
//! cannot eat the board's memory. Video frames come from `ffmpeg`, with a
//! time limit, only from the file itself (no playlists, no other files, no
//! network) and only when `[files] video_frames` is on. A song's length and
//! cover picture are read from its own tags, in Rust (`lofty`), with the
//! library's limit on how much one tag may take.

use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use image::{DynamicImage, ImageReader, Limits, imageops::FilterType};
use thea_store::files::Media;
use tracing::{debug, warn};

use crate::config::Config;

/// A thumbnail's long side, in pixels (D-54: the slider never needs more).
pub const THUMBNAIL_PX: u32 = 320;
/// A large copy's long side, in pixels (D-55).
pub const LARGE_PX: u32 = 1600;
/// The widest or tallest picture decoded at all.
const MAX_SIDE: u32 = 20_000;
/// The most memory one decode may take.
const MAX_ALLOC: u64 = 512 * 1024 * 1024;
/// How long `ffmpeg` or `ffprobe` may take over one video.
const VIDEO_TIME: Duration = Duration::from_secs(30);
/// Container formats `ffmpeg` may read a video as. Leaves out playlists
/// (`hls`), `concat` and the like, which could make it read other files.
const VIDEO_FORMATS: &str = "mov,mp4,m4a,3gp,3g2,mj2,matroska,webm,avi,ogg,mpeg,mpegts,flv,asf";

/// What a file is, from its name.
pub fn kind(name: &str) -> Option<Media> {
    let ext = name.rsplit_once('.')?.1.to_ascii_lowercase();
    match ext.as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" => Some(Media::Picture),
        "mp4" | "m4v" | "mov" | "mkv" | "webm" | "avi" | "ogv" | "mpg" | "mpeg" | "wmv" | "flv" => {
            Some(Media::Video)
        }
        "mp3" | "ogg" | "oga" | "opus" | "flac" | "wav" | "m4a" | "aac" => Some(Media::Music),
        _ => None,
    }
}

/// The folder made copies are kept in.
pub fn folder(config: &Config) -> PathBuf {
    config.path(Path::new("files/.media"))
}

/// Where the copy with this hash is kept.
pub fn cached(config: &Config, hash: &[u8]) -> PathBuf {
    folder(config).join(hex(hash))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// What [`describe`] found.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Described {
    pub media: Option<Media>,
    /// The thumbnail's hash, if one could be made.
    pub thumbnail: Option<[u8; 32]>,
    /// A video's or a song's length in seconds.
    pub duration: Option<f64>,
}

/// Works out what a library file is and makes its thumbnail. Anything that
/// goes wrong only means no thumbnail: the file stays in the library.
pub async fn describe(config: &Config, path: &Path, name: &str) -> Described {
    let Some(media) = kind(name) else {
        return Described::default();
    };
    let mut out = Described {
        media: Some(media),
        ..Described::default()
    };
    let made = match media {
        Media::Picture => scaled_file(path.to_path_buf(), THUMBNAIL_PX).await,
        Media::Video if config.files.video_frames => {
            out.duration = video_duration(path).await;
            match video_frame(path, out.duration).await {
                Some(png) => scaled_bytes(png, THUMBNAIL_PX).await,
                None => Err("no frame".into()),
            }
        }
        Media::Video => return out,
        Media::Music => {
            let (seconds, cover) = song(path.to_path_buf()).await;
            out.duration = seconds;
            match cover {
                Some(picture) => scaled_bytes(picture, THUMBNAIL_PX).await,
                None => Err("no cover picture".into()),
            }
        }
    };
    match made {
        Ok(bytes) => match keep(config, &bytes).await {
            Ok(h) => out.thumbnail = Some(h),
            Err(e) => warn!("thumbnail of {name}: {e}"),
        },
        Err(e) => debug!("no thumbnail for {name}: {e}"),
    }
    out
}

/// A song's length and its cover picture (the front cover, else the first
/// picture in its tags). Nothing found is not a problem.
async fn song(path: PathBuf) -> (Option<f64>, Option<Vec<u8>>) {
    tokio::task::spawn_blocking(move || {
        use lofty::prelude::*;
        let read = lofty::probe::Probe::open(&path)
            .map(|p| p.options(lofty::config::ParseOptions::new().read_cover_art(true)))
            .and_then(|p| p.read());
        let file = match read {
            Ok(f) => f,
            Err(e) => {
                debug!("{}: {e}", path.display());
                return (None, None);
            }
        };
        let seconds = file.properties().duration().as_secs_f64();
        let pictures = file.tags().iter().flat_map(|t| t.pictures());
        let front = pictures
            .clone()
            .find(|p| p.pic_type() == lofty::picture::PictureType::CoverFront);
        let cover = front
            .or_else(|| pictures.clone().next())
            .map(|p| p.data().to_vec());
        ((seconds > 0.0).then_some(seconds), cover)
    })
    .await
    .unwrap_or((None, None))
}

/// Makes (or finds) a picture's large copy for the viewer.
pub async fn large_copy(config: &Config, path: &Path) -> Result<[u8; 32], String> {
    let bytes = scaled_file(path.to_path_buf(), LARGE_PX).await?;
    keep(config, &bytes).await
}

/// Stores made bytes under their hash; already there is fine.
async fn keep(config: &Config, bytes: &[u8]) -> Result<[u8; 32], String> {
    let hash = *blake3::hash(bytes).as_bytes();
    let dir = folder(config);
    let path = dir.join(hex(&hash));
    if tokio::fs::try_exists(&path).await.unwrap_or(false) {
        return Ok(hash);
    }
    tokio::fs::create_dir_all(&dir)
        .await
        .map_err(|e| format!("{}: {e}", dir.display()))?;
    let part = dir.join(format!(".{}.part", hex(&hash)));
    tokio::fs::write(&part, bytes)
        .await
        .map_err(|e| format!("{}: {e}", part.display()))?;
    tokio::fs::rename(&part, &path)
        .await
        .map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(hash)
}

async fn scaled_file(path: PathBuf, px: u32) -> Result<Vec<u8>, String> {
    tokio::task::spawn_blocking(move || {
        let reader = ImageReader::open(&path).map_err(|e| e.to_string())?;
        scale(reader.with_guessed_format().map_err(|e| e.to_string())?, px)
    })
    .await
    .map_err(|e| e.to_string())?
}

async fn scaled_bytes(data: Vec<u8>, px: u32) -> Result<Vec<u8>, String> {
    tokio::task::spawn_blocking(move || {
        let reader = ImageReader::new(Cursor::new(data))
            .with_guessed_format()
            .map_err(|e| e.to_string())?;
        scale(reader, px)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Decodes within limits, fits the picture in `px` × `px` (never
/// enlarging), and encodes it again: JPEG, or PNG when it is see-through.
/// Encoding again also drops whatever else the file carried.
fn scale<R: std::io::BufRead + std::io::Seek>(
    mut reader: ImageReader<R>,
    px: u32,
) -> Result<Vec<u8>, String> {
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(MAX_ALLOC);
    reader.limits(limits);
    let picture = reader.decode().map_err(|e| e.to_string())?;
    let picture = if picture.width() > px || picture.height() > px {
        picture.resize(px, px, FilterType::Triangle)
    } else {
        picture
    };
    encode(&picture)
}

/// Fingerprints closer than this (in differing bits of 64) look alike
/// (D-61): resizing, recompressing or a re-encoded video frame stay well
/// under it; different pictures land around 32.
pub const LOOK_DISTANCE: u32 = 10;

/// A picture's "looks like" fingerprint (a difference hash): shrunk to
/// 9 × 8 in gray, each bit says whether a pixel is brighter than its right
/// neighbor. Pictures that look alike differ in few bits.
pub fn look_of(bytes: &[u8]) -> Option<u64> {
    let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(MAX_ALLOC);
    reader.limits(limits);
    let gray = reader
        .decode()
        .ok()?
        .resize_exact(9, 8, FilterType::Triangle)
        .to_luma8();
    let mut look = 0u64;
    for y in 0..8 {
        for x in 0..8 {
            look <<= 1;
            if gray.get_pixel(x, y)[0] > gray.get_pixel(x + 1, y)[0] {
                look |= 1;
            }
        }
    }
    Some(look)
}

/// The fingerprint of a thumbnail the board made, by its hash.
pub async fn look(config: &Config, thumbnail: &[u8]) -> Option<u64> {
    let bytes = tokio::fs::read(cached(config, thumbnail)).await.ok()?;
    tokio::task::spawn_blocking(move || look_of(&bytes)).await.ok()?
}

/// Whether two fingerprints look alike.
pub fn alike(a: u64, b: u64) -> bool {
    (a ^ b).count_ones() <= LOOK_DISTANCE
}

fn encode(picture: &DynamicImage) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    if picture.color().has_alpha() {
        picture
            .to_rgba8()
            .write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png)
            .map_err(|e| e.to_string())?;
    } else {
        let mut jpeg = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 85);
        jpeg.encode_image(&picture.to_rgb8()).map_err(|e| e.to_string())?;
    }
    Ok(out)
}

/// The arguments that keep `ffmpeg` and `ffprobe` to the one file.
fn fenced(path: &Path) -> Vec<std::ffi::OsString> {
    let mut a: Vec<std::ffi::OsString> = [
        "-hide_banner",
        "-loglevel",
        "error",
        "-protocol_whitelist",
        "file",
        "-format_whitelist",
        VIDEO_FORMATS,
        "-i",
    ]
    .iter()
    .map(Into::into)
    .collect();
    // A name starting with `-` must not read as an option.
    let mut p = std::ffi::OsString::from("file:");
    p.push(path.as_os_str());
    a.push(p);
    a
}

async fn run(program: &str, args: Vec<std::ffi::OsString>) -> Option<Vec<u8>> {
    let child = tokio::process::Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn();
    let child = match child {
        Ok(c) => c,
        Err(e) => {
            debug!("{program}: {e}");
            return None;
        }
    };
    match tokio::time::timeout(VIDEO_TIME, child.wait_with_output()).await {
        Ok(Ok(o)) if o.status.success() && !o.stdout.is_empty() => Some(o.stdout),
        Ok(_) => None,
        Err(_) => {
            warn!("{program} took longer than {} seconds", VIDEO_TIME.as_secs());
            None
        }
    }
}

async fn video_duration(path: &Path) -> Option<f64> {
    let mut args: Vec<std::ffi::OsString> = Vec::new();
    for a in ["-show_entries", "format=duration", "-of", "csv=p=0"] {
        args.push(a.into());
    }
    args.extend(fenced(path));
    let out = run("ffprobe", args).await?;
    let d: f64 = String::from_utf8_lossy(&out).trim().parse().ok()?;
    (d.is_finite() && d > 0.0).then_some(d)
}

/// One frame as PNG: a tenth of the way in (past titles and black), or the
/// first when that fails.
async fn video_frame(path: &Path, duration: Option<f64>) -> Option<Vec<u8>> {
    let at = duration.map_or(0.0, |d| (d / 10.0).min(60.0));
    let grab = |at: f64| {
        let mut args: Vec<std::ffi::OsString> = vec!["-nostdin".into()];
        if at > 0.0 {
            args.push("-ss".into());
            args.push(format!("{at:.2}").into());
        }
        args.extend(fenced(path));
        for a in [
            "-frames:v",
            "1",
            "-vf",
            "scale=640:640:force_original_aspect_ratio=decrease",
            "-f",
            "image2pipe",
            "-vcodec",
            "png",
            "-",
        ] {
            args.push(a.into());
        }
        run("ffmpeg", args)
    };
    match grab(at).await {
        Some(f) => Some(f),
        None if at > 0.0 => grab(0.0).await,
        None => None,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn look_alikes_survive_resizing_and_recompressing() {
        // A gradient with a bright block: something with a shape.
        let original = DynamicImage::ImageRgb8(image::RgbImage::from_fn(400, 300, |x, y| {
            let v = if (100..200).contains(&x) && (50..150).contains(&y) {
                255
            } else {
                u8::try_from((x + y) * 255 / 700).unwrap()
            };
            image::Rgb([v, v / 2, 255 - v])
        }));
        let png = |img: &DynamicImage, format| {
            let mut out = Vec::new();
            img.write_to(&mut Cursor::new(&mut out), format).unwrap();
            out
        };
        let a = look_of(&png(&original, image::ImageFormat::Png)).unwrap();
        let smaller = original.resize(160, 120, FilterType::Lanczos3);
        let b = look_of(&png(&smaller, image::ImageFormat::Jpeg)).unwrap();
        assert!(alike(a, b), "{} bits apart", (a ^ b).count_ones());
        let flipped = original.fliph();
        let c = look_of(&png(&flipped, image::ImageFormat::Png)).unwrap();
        assert!(!alike(a, c), "a mirror image is another picture");
        assert_eq!(look_of(b"not a picture"), None);
    }

    #[test]
    fn kinds_come_from_the_name() {
        assert_eq!(kind("Dusk.JPG"), Some(Media::Picture));
        assert_eq!(kind("trip.webm"), Some(Media::Video));
        assert_eq!(kind("Dusk Song.FLAC"), Some(Media::Music));
        assert_eq!(kind("tune.opus"), Some(Media::Music));
        assert_eq!(kind("notes.txt"), None);
        assert_eq!(kind("png"), None);
    }

    fn picture(w: u32, h: u32, alpha: bool) -> Vec<u8> {
        let img = if alpha {
            DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(w, h, image::Rgba([1, 2, 3, 128])))
        } else {
            DynamicImage::ImageRgb8(image::RgbImage::from_pixel(w, h, image::Rgb([200, 90, 30])))
        };
        let mut out = Vec::new();
        img.write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png)
            .unwrap();
        out
    }

    fn reread(bytes: &[u8]) -> (DynamicImage, image::ImageFormat) {
        let r = ImageReader::new(Cursor::new(bytes))
            .with_guessed_format()
            .unwrap();
        let f = r.format().unwrap();
        (r.decode().unwrap(), f)
    }

    #[tokio::test]
    async fn pictures_shrink_to_fit_and_never_grow() {
        let t = scaled_bytes(picture(1000, 500, false), THUMBNAIL_PX)
            .await
            .unwrap();
        let (img, f) = reread(&t);
        assert_eq!(
            (img.width(), img.height(), f),
            (320, 160, image::ImageFormat::Jpeg)
        );
        let t = scaled_bytes(picture(40, 30, true), THUMBNAIL_PX).await.unwrap();
        let (img, f) = reread(&t);
        assert_eq!((img.width(), img.height(), f), (40, 30, image::ImageFormat::Png));
    }

    fn have_ffmpeg() -> bool {
        std::process::Command::new("ffmpeg")
            .arg("-version")
            .stdout(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }

    #[tokio::test]
    async fn videos_give_a_frame_and_a_length() {
        if !have_ffmpeg() {
            eprintln!("no ffmpeg here: skipped");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let clip = dir.path().join("-clip.webm");
        let made = std::process::Command::new("ffmpeg")
            .args(["-nostdin", "-loglevel", "error", "-f", "lavfi", "-i"])
            .arg("testsrc=duration=3:size=480x270:rate=10")
            .args(["-c:v", "libvpx", "-b:v", "200k"])
            .arg(&clip)
            .status()
            .unwrap();
        assert!(made.success());
        let d = video_duration(&clip).await.unwrap();
        assert!((2.5..3.5).contains(&d), "{d}");
        let frame = video_frame(&clip, Some(d)).await.unwrap();
        let t = scaled_bytes(frame, THUMBNAIL_PX).await.unwrap();
        let (img, _) = reread(&t);
        assert_eq!((img.width(), img.height()), (320, 180));
    }

    #[tokio::test]
    async fn a_list_of_other_files_named_like_a_video_reads_nothing() {
        if !have_ffmpeg() {
            return;
        }
        // Unfenced, ffmpeg takes this for its concat list whatever the
        // name and plays the file it names: here a real clip, standing in
        // for anything else on the board's disk.
        let dir = tempfile::tempdir().unwrap();
        let made = std::process::Command::new("ffmpeg")
            .args(["-nostdin", "-loglevel", "error", "-f", "lavfi", "-i"])
            .arg("testsrc=duration=1:size=64x64:rate=5")
            .arg(dir.path().join("other.ts"))
            .status()
            .unwrap();
        assert!(made.success());
        let evil = dir.path().join("evil.mp4");
        std::fs::write(&evil, "ffconcat version 1.0\nfile other.ts\n").unwrap();
        let open = std::process::Command::new("ffprobe")
            .args([
                "-loglevel",
                "quiet",
                "-show_entries",
                "format=duration",
                "-of",
                "csv=p=0",
            ])
            .arg(&evil)
            .output()
            .unwrap();
        assert!(
            open.status.success(),
            "the trick works on this ffmpeg, so the fence is tested"
        );
        assert_eq!(video_duration(&evil).await, None);
        assert_eq!(video_frame(&evil, None).await, None);
    }

    #[tokio::test]
    async fn oversized_and_broken_pictures_are_refused() {
        // A PNG header claiming 30,000 × 30,000 pixels.
        let mut big = Vec::new();
        {
            let mut e = png::Encoder::new(&mut big, 30_000, 30_000);
            e.set_color(png::ColorType::Grayscale);
            let _ = e.write_header().unwrap();
        }
        assert!(scaled_bytes(big, THUMBNAIL_PX).await.is_err());
        assert!(
            scaled_bytes(b"not a picture".to_vec(), THUMBNAIL_PX)
                .await
                .is_err()
        );
    }
}
