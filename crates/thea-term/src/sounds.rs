//! Sounds on screens (#121): a screen's `Sound` items while it is shown,
//! and the sounds a board's `PlaySound` steps name. They play through
//! GStreamer, like the video player. The setting that turns them off is
//! kept in `sounds.ron` and stays on the member's machine.

use crate::boards::write_private;
use gstreamer as gst;
use gstreamer::prelude::*;
use gstreamer_app as gst_app;
use gtk4::glib;
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use thea_screen::resolve::{AssetHash, RItem, ResolvedScreen};

/// At most this many sounds play at once; another one past it is not
/// played.
const MAX_PLAYING: usize = 8;
/// The most bytes handed to GStreamer at once.
const BLOCK: usize = 64 * 1024;

/// What `sounds.ron` holds.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    on: bool,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings { on: true }
    }
}

/// How a sound that was playing ended.
type Ended = Rc<RefCell<Option<Result<(), String>>>>;

struct Playing {
    pipeline: gst::Element,
    ended: Ended,
    _watch: gst::bus::BusWatchGuard,
}

impl Drop for Playing {
    fn drop(&mut self) {
        let _ = self.pipeline.set_state(gst::State::Null);
    }
}

struct Sound {
    hash: AssetHash,
    repeat: bool,
    playing: Option<Playing>,
    /// It played to its end, or could not play: it is not started again.
    done: bool,
}

impl Sound {
    fn new(hash: AssetHash, repeat: bool) -> Sound {
        Sound {
            hash,
            repeat,
            playing: None,
            done: false,
        }
    }
}

pub struct Sounds {
    pub on: bool,
    dir: PathBuf,
    /// The title of the screen shown, and its sounds. The same screen drawn
    /// again (a count changed) keeps its sounds going, not starting over.
    screen: Option<(String, Vec<Sound>)>,
    /// Sounds from `PlaySound` steps.
    once: Vec<Sound>,
    /// Why a sound could not be played, for the status line; taken when
    /// shown, and said once per run.
    pub problem: Option<String>,
    said: bool,
}

impl std::fmt::Debug for Sounds {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Sounds")
            .field("on", &self.on)
            .finish_non_exhaustive()
    }
}

impl Sounds {
    /// Reads the setting from the config folder; missing or unreadable
    /// means on.
    pub fn load(dir: &Path) -> Sounds {
        let settings: Settings = std::fs::read_to_string(dir.join("sounds.ron"))
            .ok()
            .and_then(|t| ron::from_str(&t).ok())
            .unwrap_or_default();
        Sounds {
            on: settings.on,
            dir: dir.to_path_buf(),
            screen: None,
            once: Vec::new(),
            problem: None,
            said: false,
        }
    }

    /// Turns sounds on or off. Off stops those playing; on starts with
    /// the next screen or step.
    pub fn set_on(&mut self, on: bool) {
        self.on = on;
        if !on {
            self.stop();
        }
        if let Ok(text) = ron::ser::to_string_pretty(&Settings { on }, ron::ser::PrettyConfig::default()) {
            let path = self.dir.join("sounds.ron");
            let _ = std::fs::create_dir_all(&self.dir).and_then(|()| write_private(&path, text.as_bytes()));
        }
    }

    /// Silence: on hanging up, and when sounds are turned off. The screen
    /// shown stays known, so its sounds don't start on its next drawing.
    pub fn stop(&mut self) {
        self.once.clear();
        if let Some((_, list)) = &mut self.screen {
            for s in list {
                s.playing = None;
                s.done = true;
            }
        }
    }

    /// Forgets the screen too: on a new call.
    pub fn reset(&mut self) {
        self.stop();
        self.screen = None;
    }

    /// A screen is shown: its sounds start once their data is here, and
    /// the last screen's stop.
    pub fn show(&mut self, screen: &ResolvedScreen, assets: &BTreeMap<AssetHash, Arc<Vec<u8>>>) {
        let wanted: Vec<(AssetHash, bool)> = screen
            .items
            .iter()
            .filter_map(|i| match i {
                RItem::Sound { asset, repeat } => Some((*asset, *repeat)),
                _ => None,
            })
            .collect();
        match &mut self.screen {
            Some((title, list)) if *title == screen.title => {
                list.retain(|s| wanted.contains(&(s.hash, s.repeat)));
                for &(hash, repeat) in &wanted {
                    if !list.iter().any(|s| s.hash == hash && s.repeat == repeat) {
                        list.push(Sound::new(hash, repeat));
                    }
                }
            }
            _ => {
                let list = wanted
                    .iter()
                    .map(|&(hash, repeat)| Sound::new(hash, repeat))
                    .collect();
                self.screen = Some((screen.title.clone(), list));
            }
        }
        if !self.on {
            self.stop();
        }
        self.start(assets);
    }

    /// A `PlaySound` step ran.
    pub fn play(&mut self, hash: AssetHash, assets: &BTreeMap<AssetHash, Arc<Vec<u8>>>) {
        if !self.on || self.once.len() >= MAX_PLAYING {
            return;
        }
        self.once.push(Sound::new(hash, false));
        self.start(assets);
    }

    /// Starts the sounds whose data is here (called again as assets arrive).
    pub fn start(&mut self, assets: &BTreeMap<AssetHash, Arc<Vec<u8>>>) {
        if !self.on {
            return;
        }
        let mut playing = self.all().filter(|s| s.playing.is_some()).count();
        let mut problem = None;
        let screen = self.screen.as_mut().map(|(_, l)| l.iter_mut());
        for s in screen.into_iter().flatten().chain(self.once.iter_mut()) {
            if s.playing.is_some() || s.done || playing >= MAX_PLAYING {
                continue;
            }
            let Some(data) = assets.get(&s.hash) else { continue };
            match play(data.clone(), s.repeat) {
                Ok(p) => {
                    s.playing = Some(p);
                    playing += 1;
                }
                Err(e) => {
                    s.done = true;
                    problem = Some(e);
                }
            }
        }
        if let Some(e) = problem {
            self.trouble(e);
        }
    }

    /// Looks at what ended; sounds played to the end are let go.
    pub fn tick(&mut self) {
        let mut problem = None;
        let screen = self.screen.as_mut().map(|(_, l)| l.iter_mut());
        for s in screen.into_iter().flatten().chain(self.once.iter_mut()) {
            let ended = s.playing.as_ref().and_then(|p| p.ended.borrow_mut().take());
            if let Some(how) = ended {
                s.playing = None;
                s.done = true;
                if let Err(e) = how {
                    problem = Some(e);
                }
            }
        }
        self.once.retain(|s| !s.done);
        if let Some(e) = problem {
            self.trouble(e);
        }
    }

    fn all(&self) -> impl Iterator<Item = &Sound> {
        self.screen
            .iter()
            .flat_map(|(_, l)| l.iter())
            .chain(self.once.iter())
    }

    fn trouble(&mut self, e: String) {
        if !self.said {
            self.said = true;
            self.problem = Some(format!("This computer cannot play the board's sounds ({e})"));
        }
    }

    #[cfg(test)]
    fn playing(&self) -> usize {
        self.all().filter(|s| s.playing.is_some()).count()
    }
}

/// Plays `data` from memory; `repeat` starts it again at its end.
fn play(data: Arc<Vec<u8>>, repeat: bool) -> Result<Playing, String> {
    crate::player::gstreamer()?;
    let pipeline = gst::ElementFactory::make("playbin")
        .property("uri", "appsrc://")
        .build()
        .map_err(|_| "GStreamer's playbin is missing".to_string())?;
    // Sound only: a cover picture in an MP3 opens no window.
    pipeline.set_property_from_str("flags", "audio+soft-volume");
    // Tests and quiet machines: no sound device touched.
    if (cfg!(test) || std::env::var_os("THEA_TERM_NO_AUDIO").is_some())
        && let Ok(quiet) = gst::ElementFactory::make("fakesink")
            .property("sync", true)
            .build()
    {
        pipeline.set_property("audio-sink", &quiet);
    }
    let size = data.len();
    pipeline.connect("source-setup", false, move |args| {
        let element = args.get(1).and_then(|a| a.get::<gst::Element>().ok())?;
        let appsrc = element.downcast::<gst_app::AppSrc>().ok()?;
        appsrc.set_stream_type(gst_app::AppStreamType::RandomAccess);
        appsrc.set_size(i64::try_from(size).unwrap_or(i64::MAX));
        let at = Arc::new(Mutex::new(0usize));
        let (d, at_need, at_seek) = (data.clone(), at.clone(), at);
        appsrc.set_callbacks(
            gst_app::AppSrcCallbacks::builder()
                .need_data(move |src, _len| {
                    let Ok(mut at) = at_need.lock() else { return };
                    if *at >= d.len() {
                        let _ = src.end_of_stream();
                        return;
                    }
                    let end = (*at + BLOCK).min(d.len());
                    let mut buffer = gst::Buffer::from_slice(d[*at..end].to_vec());
                    if let Some(b) = buffer.get_mut() {
                        b.set_offset(*at as u64);
                    }
                    *at = end;
                    let _ = src.push_buffer(buffer);
                })
                .seek_data(move |_src, offset| {
                    if let Ok(mut at) = at_seek.lock() {
                        *at = usize::try_from(offset).unwrap_or(usize::MAX);
                    }
                    true
                })
                .build(),
        );
        None
    });
    let ended: Ended = Rc::default();
    let bus = pipeline.bus().ok_or("GStreamer gave no bus")?;
    let (to, again) = (ended.clone(), pipeline.downgrade());
    let watch = bus
        .add_watch_local(move |_, m| {
            match m.view() {
                gst::MessageView::Eos(_) if repeat => {
                    if let Some(p) = again.upgrade()
                        && p.seek_simple(gst::SeekFlags::FLUSH, gst::ClockTime::ZERO)
                            .is_err()
                    {
                        *to.borrow_mut() = Some(Ok(()));
                    }
                }
                gst::MessageView::Eos(_) => *to.borrow_mut() = Some(Ok(())),
                gst::MessageView::Error(e) => *to.borrow_mut() = Some(Err(e.error().to_string())),
                _ => {}
            }
            glib::ControlFlow::Continue
        })
        .map_err(|e| e.to_string())?;
    pipeline
        .set_state(gst::State::Playing)
        .map_err(|_| "the sound would not start".to_string())?;
    Ok(Playing {
        pipeline,
        ended,
        _watch: watch,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use thea_screen::color::Rgba;
    use thea_screen::resolve::RBackground;

    fn screen(title: &str, sounds: &[(AssetHash, bool)]) -> ResolvedScreen {
        ResolvedScreen {
            title: title.into(),
            canvas: (100, 100),
            background: RBackground::Solid(Rgba(0, 0, 0, 255)),
            margin: None,
            cache: Default::default(),
            transition: Default::default(),
            transition_ms: None,
            menus: Vec::new(),
            items: sounds
                .iter()
                .map(|&(asset, repeat)| RItem::Sound { asset, repeat })
                .collect(),
        }
    }

    /// A short WAV: a tenth of a second of silence.
    fn wav() -> Vec<u8> {
        let samples = 800u32;
        let mut w = Vec::new();
        w.extend_from_slice(b"RIFF");
        w.extend_from_slice(&(36 + samples * 2).to_le_bytes());
        w.extend_from_slice(b"WAVEfmt ");
        w.extend_from_slice(&16u32.to_le_bytes());
        w.extend_from_slice(&1u16.to_le_bytes()); // PCM
        w.extend_from_slice(&1u16.to_le_bytes()); // mono
        w.extend_from_slice(&8000u32.to_le_bytes());
        w.extend_from_slice(&16000u32.to_le_bytes());
        w.extend_from_slice(&2u16.to_le_bytes());
        w.extend_from_slice(&16u16.to_le_bytes());
        w.extend_from_slice(b"data");
        w.extend_from_slice(&(samples * 2).to_le_bytes());
        w.resize(w.len() + samples as usize * 2, 0);
        w
    }

    #[test]
    fn screen_sounds_wait_for_their_data_and_stop_with_the_screen() {
        if crate::player::gstreamer().is_err() || gst::ElementFactory::find("playbin").is_none() {
            return; // no GStreamer here: nothing to hear
        }
        // The bus watches belong to the main context of this thread.
        let context = glib::MainContext::new();
        context
            .with_thread_default(|| {
                let dir = tempfile::tempdir().expect("temp dir");
                let mut s = Sounds::load(dir.path());
                assert!(s.on, "on unless turned off");
                let data = Arc::new(wav());
                let h = AssetHash::of(&data);
                let mut assets = BTreeMap::new();
                s.show(&screen("Main", &[(h, true)]), &assets);
                assert_eq!(s.playing(), 0, "not here yet");
                assets.insert(h, data);
                s.start(&assets);
                assert_eq!(s.playing(), 1);
                // The same screen drawn again keeps it going.
                s.show(&screen("Main", &[(h, true)]), &assets);
                assert_eq!(s.playing(), 1);
                s.show(&screen("Files", &[]), &assets);
                assert_eq!(s.playing(), 0, "another screen stops it");
                s.play(h, &assets);
                assert_eq!(s.playing(), 1);
                // Played to its end, it is let go.
                let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
                while s.playing() > 0 && std::time::Instant::now() < until {
                    context.iteration(false);
                    s.tick();
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                assert_eq!(s.playing(), 0, "a tenth of a second, then done");
                assert!(s.problem.is_none(), "{:?}", s.problem);
                s.set_on(false);
                assert!(!Sounds::load(dir.path()).on, "kept off");
            })
            .expect("a main context of its own");
    }
}
