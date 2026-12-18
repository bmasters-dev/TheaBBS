//! Videos on screens (D-113): a screen's `Video` boxes, played here. A
//! click (or `autoplay`) asks the board for the video by its library and
//! name; the board answers with the file, and it streams through the
//! same player as Files' viewer, on the screen's channel, charged to the
//! member's streaming allowance. The board streams one file at a time, so
//! one video plays at a time: starting another ends the one before.

use crate::player::Player;
use std::collections::BTreeMap;
use thea_canvas::{VideoClick, VideoLook};
use thea_proto::files::{FileAsk, FileNews};
use thea_screen::resolve::{RItem, ResolvedScreen};

/// Where one video is.
#[derive(Debug)]
enum State {
    /// Its poster shows.
    Waiting,
    /// Asked the board for it.
    Finding,
    Playing(Box<Player>),
}

#[derive(Debug)]
struct Video {
    library: String,
    name: String,
    repeat: bool,
    muted: bool,
    controls: bool,
    state: State,
}

/// The videos of the screen on display.
#[derive(Debug, Default)]
pub struct ScreenVideos {
    videos: BTreeMap<u32, Video>,
    /// Requests for the board, on the screen's channel.
    pub outbox: Vec<FileAsk>,
    /// Something to tell the member (in the status bar).
    pub problem: Option<String>,
}

impl ScreenVideos {
    /// A screen went up: the last one's videos stop, and an `autoplay`
    /// one of this one's is asked for. The same screen again keeps what
    /// plays.
    pub fn show(&mut self, screen: &ResolvedScreen, moved: bool) {
        if !moved {
            return;
        }
        self.stop();
        let mut autoplay = None;
        for item in &screen.items {
            if let RItem::Video {
                control,
                library,
                name,
                autoplay: auto,
                repeat,
                muted,
                controls,
                ..
            } = item
            {
                if *auto && autoplay.is_none() {
                    autoplay = Some(*control);
                }
                self.videos.insert(
                    *control,
                    Video {
                        library: library.clone(),
                        name: name.clone(),
                        repeat: *repeat,
                        muted: *muted,
                        controls: *controls,
                        state: State::Waiting,
                    },
                );
            }
        }
        if let Some(c) = autoplay {
            self.find(c);
        }
    }

    /// Stops them all (the call ended, the line went down, another screen).
    pub fn stop(&mut self) {
        for v in self.videos.values_mut() {
            if let State::Playing(p) = &mut v.state {
                p.stop();
                self.outbox.append(&mut p.outbox);
            }
        }
        self.videos.clear();
    }

    /// Asks the board for `control`'s video, ending any other that plays.
    fn find(&mut self, control: u32) {
        for (c, v) in &mut self.videos {
            if *c != control
                && let State::Playing(p) = &mut v.state
            {
                p.stop();
                self.outbox.append(&mut p.outbox);
                v.state = State::Waiting;
            }
        }
        if let Some(v) = self.videos.get_mut(&control) {
            v.state = State::Finding;
            self.outbox.push(FileAsk::Find {
                library: v.library.clone(),
                name: v.name.clone(),
            });
        }
    }

    /// The member clicked a video's box.
    pub fn click(&mut self, control: u32, click: VideoClick) {
        let Some(v) = self.videos.get_mut(&control) else {
            return;
        };
        match (&mut v.state, click) {
            (State::Waiting, _) => self.find(control),
            (State::Finding, _) => {}
            (State::Playing(p), VideoClick::Toggle) => p.toggle(),
            (State::Playing(p), VideoClick::Seek(at)) => {
                if let Some(d) = p.duration() {
                    p.seek(f64::from(at) * d);
                }
            }
            (State::Playing(p), VideoClick::Mute) => {
                v.muted = !v.muted;
                p.set_muted(v.muted);
            }
        }
    }

    /// The board's answers on the screen's channel.
    pub fn news(&mut self, news: FileNews) {
        match news {
            FileNews::Found {
                library,
                name,
                file,
                size,
            } => {
                let Some(v) = self
                    .videos
                    .values_mut()
                    .find(|v| matches!(v.state, State::Finding) && v.library == library && v.name == name)
                else {
                    return;
                };
                match Player::new(file, size) {
                    Ok(mut p) => {
                        p.set_muted(v.muted);
                        v.state = State::Playing(Box::new(p));
                    }
                    Err(why) => {
                        v.state = State::Waiting;
                        self.problem = Some(format!("This computer cannot play videos ({why})."));
                    }
                }
            }
            FileNews::NotFound { library, name, why } => {
                for v in self.videos.values_mut() {
                    if matches!(v.state, State::Finding) && v.library == library && v.name == name {
                        v.state = State::Waiting;
                    }
                }
                self.problem = Some(why);
            }
            FileNews::StreamStart { id, size, .. } => {
                if let Some(p) = self.player(id) {
                    p.started(id, size);
                }
            }
            FileNews::StreamChunk { id, offset, data } => {
                if let Some(p) = self.player(id) {
                    p.chunk(id, offset, &data);
                }
            }
            FileNews::StreamRefused { id, why } => {
                if let Some(p) = self.player(id) {
                    p.refused(id, why);
                }
            }
            _ => {}
        }
    }

    fn player(&mut self, stream: u32) -> Option<&mut Player> {
        self.videos.values_mut().find_map(|v| match &mut v.state {
            State::Playing(p) if p.owns(stream) => Some(&mut **p),
            _ => None,
        })
    }

    /// Keeps the streams going; call it often.
    pub fn tick(&mut self) {
        for v in self.videos.values_mut() {
            let State::Playing(p) = &mut v.state else { continue };
            p.tick();
            self.outbox.append(&mut p.outbox);
            if p.ended && v.repeat {
                // From the start again.
                p.ended = false;
                p.toggle();
            }
            if let Some(why) = p.problem.take() {
                p.stop();
                self.outbox.append(&mut p.outbox);
                v.state = State::Waiting;
                self.problem = Some(why);
            }
        }
    }

    /// How the started videos look, for the screen's view.
    pub fn looks(&self) -> Vec<(u32, VideoLook)> {
        self.videos
            .iter()
            .filter_map(|(c, v)| match &v.state {
                State::Playing(p) => Some((
                    *c,
                    VideoLook {
                        frame: p.frames(),
                        playing: p.playing,
                        progress: p
                            .position()
                            .zip(p.duration())
                            .filter(|(_, d)| *d > 0.0)
                            .map(|(at, d)| (at / d) as f32),
                        muted: v.muted,
                        controls: v.controls,
                    },
                )),
                _ => None,
            })
            .collect()
    }
}
