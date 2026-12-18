//! The video player in the viewer (D-56, plan-m5.md 5.5b): GStreamer's
//! `playbin`, fed from the board by ranges of bytes.
//!
//! The bytes that came are kept in a sparse cache file, so seeking back
//! over them needs nothing from the board. The player's source (an
//! `appsrc` in random-access mode) reads from the cache; where it reads
//! decides where the board's stream should be: at the first gap from
//! there on. The terminal confirms bytes only up to [`READ_AHEAD`] past
//! what the player has taken, so the board sends (and charges) about what
//! is watched, not the whole file. Pictures come out as RGBA frames,
//! taken by the window on its own clock (see [`Player::frames`]); sound
//! goes to the computer's own output.
//!
//! Music (D-103) plays the same way, through [`Player::music`]: sound
//! only, with the song's own title, artist and album read from its tags.

use gstreamer as gst;
use gstreamer::prelude::*;
use gstreamer_app as gst_app;
use gstreamer_video as gst_video;
use gstreamer_video::prelude::*;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use thea_proto::files::FileAsk;

/// The sound level last chosen, kept for the next video (#75); full at first.
static LAST_VOLUME: AtomicU64 = AtomicU64::new(0x3FF0_0000_0000_0000);

/// How far past what the player took the terminal lets the board send.
const READ_AHEAD: u64 = 8 << 20;
/// The most bytes handed to the player at once.
const BLOCK: u64 = 64 * 1024;

/// GStreamer, started once; why not, if it cannot start.
pub fn gstreamer() -> Result<(), String> {
    static INIT: OnceLock<Result<(), String>> = OnceLock::new();
    INIT.get_or_init(|| gst::init().map_err(|e| e.to_string()))
        .clone()
}

/// Stream ids, one series for the whole terminal: a late chunk of an
/// old stream can never pass for one of the new.
fn stream_id() -> u32 {
    static NEXT: AtomicU32 = AtomicU32::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// From `from`, the first offset not in `set` (sorted, apart).
pub fn first_gap(set: &[(u64, u64)], from: u64) -> u64 {
    let mut at = from;
    for &(s, e) in set {
        if s <= at && at < e {
            at = e;
        }
    }
    at
}

/// Adds `a..b` to `set`, merging.
pub fn add(set: &mut Vec<(u64, u64)>, a: u64, b: u64) {
    if a >= b {
        return;
    }
    let (mut lo, mut hi) = (a, b);
    set.retain(|&(s, e)| {
        if e < lo || s > hi {
            true
        } else {
            lo = lo.min(s);
            hi = hi.max(e);
            false
        }
    });
    let at = set.partition_point(|&(s, _)| s < lo);
    set.insert(at, (lo, hi));
}

/// What the player's source and the window share.
struct Cache {
    file: File,
    size: u64,
    have: Vec<(u64, u64)>,
    /// Where the player reads next.
    pos: u64,
    /// The player asked for data that was not here yet.
    hungry: bool,
    ended: bool,
    /// How many bytes the player asked for last (0: any).
    want: u64,
}

impl Cache {
    /// Hands the player the next block if it is here (or the end).
    ///
    /// When the player asked for a number of bytes, exactly those come,
    /// once all are here: a demuxer that pulls (MP4's does) took a longer
    /// or shorter answer wrongly, and cut samples drew H.264 pictures with
    /// green blocks (#138 T3).
    fn feed(&mut self, src: &gst_app::AppSrc) {
        if self.pos >= self.size {
            if !self.ended {
                self.ended = true;
                let _ = src.end_of_stream();
            }
            self.hungry = false;
            return;
        }
        let here = first_gap(&self.have, self.pos);
        let need = self.want.max(1);
        if here < self.size.min(self.pos + need) {
            self.hungry = true;
            return;
        }
        // Exactly what was asked: more is as bad as less.
        let end = if self.want > 0 {
            self.size.min(self.pos + need)
        } else {
            here.min(self.pos + BLOCK)
        };
        let mut data = vec![0u8; usize::try_from(end - self.pos).unwrap_or(0)];
        if self.file.seek(SeekFrom::Start(self.pos)).is_err() || self.file.read_exact(&mut data).is_err() {
            self.hungry = true;
            return;
        }
        let mut buffer = gst::Buffer::from_mut_slice(data);
        if let Some(b) = buffer.get_mut() {
            b.set_offset(self.pos);
        }
        self.pos = end;
        self.hungry = false;
        let _ = src.push_buffer(buffer);
    }
}

/// The latest picture, as RGBA rows; taken (left empty) once shown.
pub type Frame = Arc<Mutex<Option<([usize; 2], Vec<u8>)>>>;

pub struct Player {
    pub file: i64,
    pipeline: gst::Element,
    cache: Arc<Mutex<Cache>>,
    src: Arc<Mutex<Option<gst_app::AppSrc>>>,
    cache_path: PathBuf,
    frame: Frame,
    /// The board stream on its way: its id, and the next offset due.
    stream: Option<(u32, u64)>,
    acked: u64,
    /// Requests for the board.
    pub outbox: Vec<FileAsk>,
    pub problem: Option<String>,
    pub playing: bool,
    pub volume: f64,
    /// Music: sound only, and the song's own names.
    music: bool,
    pub tags: Tags,
    /// It played to the end (music goes on to the next song).
    pub ended: bool,
}

/// What a song's tags say about it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tags {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
}

impl std::fmt::Debug for Player {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Player")
            .field("file", &self.file)
            .finish_non_exhaustive()
    }
}

impl Player {
    /// A player for `file` (`size` bytes, `name` for the cache file's
    /// name). It asks the board for the first bytes at once.
    pub fn new(file: i64, size: u64) -> Result<Player, String> {
        Player::make(file, size, false)
    }

    /// A player for a song: sound only (D-103).
    pub fn music(file: i64, size: u64) -> Result<Player, String> {
        Player::make(file, size, true)
    }

    fn make(file: i64, size: u64, music: bool) -> Result<Player, String> {
        gstreamer()?;
        let cache_path = std::env::temp_dir().join(format!(
            "thea-term-{}-{file}-{}.stream",
            std::process::id(),
            stream_id()
        ));
        let cache_file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(&cache_path)
            .map_err(|e| format!("{}: {e}", cache_path.display()))?;
        // Where the system allows (Unix), the name goes at once and the
        // open file stays ours: nothing is left behind, even after a crash.
        let _ = std::fs::remove_file(&cache_path);
        let cache = Arc::new(Mutex::new(Cache {
            file: cache_file,
            size,
            have: Vec::new(),
            pos: 0,
            hungry: false,
            ended: false,
            want: 0,
        }));
        let pipeline = gst::ElementFactory::make("playbin")
            .property("uri", "appsrc://")
            .build()
            .map_err(|_| {
                "GStreamer's playbin is missing (the gstreamer1.0-plugins-base package)".to_string()
            })?;
        // Pictures: RGBA frames, kept for the window to draw.
        let frame: Frame = Arc::default();
        let sink = gst_app::AppSink::builder()
            .caps(
                &gst_video::VideoCapsBuilder::new()
                    .format(gst_video::VideoFormat::Rgba)
                    .build(),
            )
            .build();
        let frame2 = frame.clone();
        let frame3 = frame.clone();
        sink.set_callbacks(
            gst_app::AppSinkCallbacks::builder()
                .new_sample(move |sink| {
                    let sample = sink.pull_sample().map_err(|_| gst::FlowError::Eos)?;
                    if let Some(picture) = rgba(&sample)
                        && let Ok(mut f) = frame2.lock()
                    {
                        *f = Some(picture);
                    }
                    Ok(gst::FlowSuccess::Ok)
                })
                // Paused, a seek's picture comes as a preroll: show it at
                // once rather than on Play (#75).
                .new_preroll(move |sink| {
                    let sample = sink.pull_preroll().map_err(|_| gst::FlowError::Eos)?;
                    if let Some(picture) = rgba(&sample)
                        && let Ok(mut f) = frame3.lock()
                    {
                        *f = Some(picture);
                    }
                    Ok(gst::FlowSuccess::Ok)
                })
                .build(),
        );
        if music {
            // Sound only: a cover picture in the file is not decoded.
            pipeline.set_property_from_str("flags", "audio+soft-volume");
        } else {
            pipeline.set_property("video-sink", &sink);
        }
        // Tests and quiet machines: no sound device touched.
        if std::env::var_os("THEA_TERM_NO_AUDIO").is_some()
            && let Ok(quiet) = gst::ElementFactory::make("fakesink")
                .property("sync", true)
                .build()
        {
            pipeline.set_property("audio-sink", &quiet);
        }
        // The source: reads from the cache, says where it reads.
        let src: Arc<Mutex<Option<gst_app::AppSrc>>> = Arc::default();
        let (cache2, src2) = (cache.clone(), src.clone());
        pipeline.connect("source-setup", false, move |args| {
            let element = args.get(1).and_then(|a| a.get::<gst::Element>().ok())?;
            let appsrc = element.downcast::<gst_app::AppSrc>().ok()?;
            appsrc.set_stream_type(gst_app::AppStreamType::RandomAccess);
            appsrc.set_size(i64::try_from(size).unwrap_or(i64::MAX));
            let (c_need, c_seek) = (cache2.clone(), cache2.clone());
            appsrc.set_callbacks(
                gst_app::AppSrcCallbacks::builder()
                    .need_data(move |src, len| {
                        if let Ok(mut c) = c_need.lock() {
                            c.want = if len == u32::MAX { 0 } else { u64::from(len) };
                            c.feed(src);
                        }
                    })
                    .seek_data(move |_src, offset| {
                        if let Ok(mut c) = c_seek.lock() {
                            c.pos = offset;
                            c.ended = false;
                        }
                        true
                    })
                    .build(),
            );
            if let Ok(mut s) = src2.lock() {
                *s = Some(appsrc);
            }
            None
        });
        let mut p = Player {
            file,
            pipeline,
            cache,
            src,
            cache_path,
            frame,
            stream: None,
            acked: 0,
            outbox: Vec::new(),
            problem: None,
            playing: true,
            volume: f64::from_bits(LAST_VOLUME.load(Ordering::Relaxed)),
            music,
            tags: Tags::default(),
            ended: false,
        };
        p.pipeline.set_property("volume", p.volume);
        p.want_from(0);
        p.pipeline.set_state(gst::State::Playing).map_err(|_| {
            if music {
                "the music player would not start"
            } else {
                "the video player would not start"
            }
            .to_string()
        })?;
        Ok(p)
    }

    /// Points the board's stream at `from`.
    fn want_from(&mut self, from: u64) {
        let id = stream_id();
        self.stream = Some((id, from));
        self.acked = from;
        self.outbox.push(FileAsk::Stream {
            file: self.file,
            id,
            from,
        });
    }

    /// Stream ids this player uses are its own: the window routes by them.
    pub fn owns(&self, id: u32) -> bool {
        self.stream.is_some_and(|(s, _)| s == id)
    }

    /// The board began the stream: nothing to do but wait for chunks.
    pub fn started(&mut self, _id: u32, size: u64) {
        if let Ok(mut c) = self.cache.lock() {
            c.size = size;
        }
    }

    pub fn chunk(&mut self, id: u32, offset: u64, data: &[u8]) {
        let Some((sid, next)) = &mut self.stream else {
            return;
        };
        if *sid != id || offset != *next {
            return;
        }
        *next += data.len() as u64;
        if let Ok(mut c) = self.cache.lock() {
            let written = c.file.seek(SeekFrom::Start(offset)).is_ok() && c.file.write_all(data).is_ok();
            if written {
                add(&mut c.have, offset, offset + data.len() as u64);
            }
            if c.hungry
                && let Ok(src) = self.src.lock()
                && let Some(src) = src.as_ref()
            {
                c.feed(src);
            }
        }
    }

    pub fn refused(&mut self, id: u32, why: String) {
        if !self.owns(id) {
            return;
        }
        self.stream = None;
        self.problem = Some(why);
    }

    /// Keeps the board's stream where the player reads, confirms what may
    /// come next, and reads the player's news. Call it every frame.
    pub fn tick(&mut self) {
        let (pos, size, gap, want) = match self.cache.lock() {
            Ok(c) => (c.pos, c.size, first_gap(&c.have, c.pos), c.want),
            Err(_) => return,
        };
        // Confirm first: what came is paid for even when the stream stops.
        if let Some((id, next)) = self.stream {
            let upto = next.min(pos + READ_AHEAD.max(want));
            if upto > self.acked {
                self.acked = upto;
                self.outbox.push(FileAsk::StreamAck { id, upto });
            }
        }
        if self.problem.is_none() {
            match self.stream {
                _ if gap >= size => {
                    // All from here on is here: no stream needed.
                    if let Some((id, _)) = self.stream.take() {
                        self.outbox.push(FileAsk::StreamStop { id });
                    }
                }
                Some((_, next)) if next == gap => {}
                Some((_, next)) if next > gap || gap - next > READ_AHEAD => {
                    // The stream is somewhere else: move it.
                    if let Some((id, _)) = self.stream.take() {
                        self.outbox.push(FileAsk::StreamStop { id });
                    }
                    self.want_from(gap);
                }
                Some(_) => {}
                None => self.want_from(gap),
            }
        }
        if let Some(bus) = self.pipeline.bus() {
            while let Some(m) = bus.pop() {
                match m.view() {
                    gst::MessageView::Error(e) => {
                        self.problem = Some(format!(
                            "This computer cannot play this {} ({}). Download keeps it to play elsewhere.",
                            if self.music { "song" } else { "video" },
                            e.error()
                        ));
                        let _ = self.pipeline.set_state(gst::State::Null);
                        self.playing = false;
                    }
                    gst::MessageView::Eos(_) => {
                        self.playing = false;
                        self.ended = true;
                        let _ = self.pipeline.set_state(gst::State::Paused);
                    }
                    gst::MessageView::Tag(t) if self.music => {
                        let tags = t.tags();
                        let word = |v: Option<gst::tags::TagValue<&str>>| {
                            v.map(|v| v.get().trim().to_string()).filter(|v| !v.is_empty())
                        };
                        if let Some(v) = word(tags.get::<gst::tags::Title>()) {
                            self.tags.title = Some(v);
                        }
                        if let Some(v) = word(tags.get::<gst::tags::Artist>()) {
                            self.tags.artist = Some(v);
                        }
                        if let Some(v) = word(tags.get::<gst::tags::Album>()) {
                            self.tags.album = Some(v);
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    pub fn toggle(&mut self) {
        let at_end = self
            .position()
            .zip(self.duration())
            .is_some_and(|(p, d)| d - p < 0.25);
        if !self.playing && at_end {
            self.seek(0.0);
            self.ended = false;
        }
        self.playing = !self.playing;
        let _ = self.pipeline.set_state(if self.playing {
            gst::State::Playing
        } else {
            gst::State::Paused
        });
    }

    /// To this many seconds in, exactly: a short clip may have a key frame
    /// only every ten seconds, so snapping to one would jump far off.
    pub fn seek(&mut self, seconds: f64) {
        let t = gst::ClockTime::from_nseconds((seconds.max(0.0) * 1e9) as u64);
        let _ = self
            .pipeline
            .seek_simple(gst::SeekFlags::FLUSH | gst::SeekFlags::ACCURATE, t);
    }

    pub fn position(&self) -> Option<f64> {
        self.pipeline
            .query_position::<gst::ClockTime>()
            .map(|t| t.nseconds() as f64 / 1e9)
    }

    pub fn duration(&self) -> Option<f64> {
        self.pipeline
            .query_duration::<gst::ClockTime>()
            .map(|t| t.nseconds() as f64 / 1e9)
    }

    /// Where the pictures come: the window takes each new one as it
    /// draws.
    pub fn frames(&self) -> Frame {
        self.frame.clone()
    }

    /// Sound off or on again, keeping the level (a screen's video, D-113).
    pub fn set_muted(&mut self, muted: bool) {
        self.pipeline.set_property("mute", muted);
    }

    /// Sound, from 0 (none) to 1.
    pub fn set_volume(&mut self, volume: f64) {
        self.volume = volume.clamp(0.0, 1.0);
        self.pipeline.set_property("volume", self.volume);
        LAST_VOLUME.store(self.volume.to_bits(), Ordering::Relaxed);
    }
}

impl Player {
    /// Stops playing and the board's stream (its request is left in
    /// `outbox` for the window to send).
    pub fn stop(&mut self) {
        let _ = self.pipeline.set_state(gst::State::Null);
        self.playing = false;
        if let Some((id, _)) = self.stream.take() {
            self.outbox.push(FileAsk::StreamStop { id });
        }
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        let _ = self.pipeline.set_state(gst::State::Null);
        let _ = std::fs::remove_file(&self.cache_path);
    }
}

/// A sample's picture as tightly packed RGBA rows.
fn rgba(sample: &gst::Sample) -> Option<([usize; 2], Vec<u8>)> {
    let info = gst_video::VideoInfo::from_caps(sample.caps()?).ok()?;
    let buffer = sample.buffer()?;
    let frame = gst_video::VideoFrameRef::from_buffer_ref_readable(buffer, &info).ok()?;
    let (w, h) = (info.width() as usize, info.height() as usize);
    let stride = usize::try_from(*frame.plane_stride().first()?).ok()?;
    let data = frame.plane_data(0).ok()?;
    let mut out = Vec::with_capacity(w * h * 4);
    for row in 0..h {
        out.extend_from_slice(data.get(row * stride..row * stride + w * 4)?);
    }
    Some(([w, h], out))
}

/// 75.4 seconds as 1:15; an hour and more as 1:02:03.
pub fn clock(seconds: f64) -> String {
    let s = seconds.max(0.0) as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gaps_and_ranges() {
        let mut set = Vec::new();
        add(&mut set, 0, 100);
        add(&mut set, 200, 300);
        assert_eq!(first_gap(&set, 0), 100);
        assert_eq!(first_gap(&set, 150), 150);
        assert_eq!(first_gap(&set, 250), 300);
        add(&mut set, 100, 200);
        assert_eq!(set, [(0, 300)]);
        assert_eq!(first_gap(&set, 0), 300);
    }

    #[test]
    fn clocks_read_well() {
        assert_eq!(clock(75.4), "1:15");
        assert_eq!(clock(3723.0), "1:02:03");
        assert_eq!(clock(-1.0), "0:00");
    }
}
