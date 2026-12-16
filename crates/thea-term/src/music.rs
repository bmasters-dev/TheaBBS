//! The music player (D-103): songs from the file libraries, played one
//! after another from a queue, in a bar along the bottom of the Files
//! window. It keeps playing while other windows are used, until the Files
//! window closes. Songs stream from the board like videos (`player.rs`)
//! and count against the music allowance, not the video one.

use crate::gallery::Pictures;
use crate::gtk_ui::{self, label, line, row, tool};
use crate::player::{Player, Tags, clock};
use gtk::glib;
use gtk::prelude::*;
use gtk4 as gtk;
use std::cell::Cell;
use std::rc::Rc;
use thea_proto::files::{FileAsk, FileInfo, MediaKind};
use thea_screen::AssetHash;

/// Back this far into a song, Previous starts it again instead.
const RESTART_AFTER: f64 = 3.0;

/// The queue and the song playing.
#[derive(Debug, Default)]
pub struct Music {
    pub queue: Vec<FileInfo>,
    /// The song playing (or last played) in `queue`.
    pub at: usize,
    pub player: Option<Player>,
    /// Requests for the board.
    pub outbox: Vec<FileAsk>,
    /// Why the song stopped, in plain words.
    pub problem: Option<String>,
    /// Counts each change to the queue, so its list is drawn again.
    pub seq: u64,
    /// The tags of songs played this visit, so the queue and the bar
    /// name them as the song does even when it is not playing (T13).
    pub known: std::collections::HashMap<i64, Tags>,
}

/// Is this a song the player can take?
pub fn is_music(f: &FileInfo) -> bool {
    f.media == Some(MediaKind::Music) && !f.missing
}

impl Music {
    /// Plays these songs, from `first`, in place of the queue.
    pub fn play_all(&mut self, songs: Vec<FileInfo>, first: usize) {
        self.stop();
        self.queue = songs.into_iter().filter(is_music).collect();
        self.seq += 1;
        self.start(first);
    }

    /// Adds a song to the end of the queue; it plays now if nothing does.
    pub fn add(&mut self, song: FileInfo) {
        if !is_music(&song) {
            return;
        }
        self.queue.push(song);
        self.seq += 1;
        if self.player.is_none() {
            self.start(self.queue.len() - 1);
        }
    }

    /// Plays the song at `i` in the queue.
    pub fn start(&mut self, i: usize) {
        self.end_player();
        self.problem = None;
        let Some(f) = self.queue.get(i) else {
            return;
        };
        self.at = i;
        self.seq += 1;
        match Player::music(f.id, f.size) {
            Ok(p) => self.player = Some(p),
            Err(e) => self.problem = Some(format!("The music player cannot start: {e}.")),
        }
    }

    fn end_player(&mut self) {
        if let Some(mut p) = self.player.take() {
            p.stop();
            self.outbox.append(&mut p.outbox);
        }
    }

    pub fn next(&mut self) {
        if self.at + 1 < self.queue.len() {
            self.start(self.at + 1);
        }
    }

    /// The song before, or this one again if it has played a while.
    pub fn previous(&mut self) {
        let into = self.player.as_ref().and_then(Player::position).unwrap_or(0.0);
        if into > RESTART_AFTER || self.at == 0 {
            if let Some(p) = &mut self.player {
                p.seek(0.0);
            } else {
                self.start(self.at);
            }
        } else {
            self.start(self.at - 1);
        }
    }

    pub fn toggle(&mut self) {
        match &mut self.player {
            Some(p) => p.toggle(),
            None => self.start(self.at),
        }
    }

    pub fn seek(&mut self, at: f64) {
        if let Some(p) = &mut self.player {
            p.seek(at);
        }
    }

    pub fn set_volume(&mut self, v: f64) {
        if let Some(p) = &mut self.player {
            p.set_volume(v);
        }
    }

    /// Takes a song out of the queue.
    pub fn remove(&mut self, i: usize) {
        if i >= self.queue.len() {
            return;
        }
        self.queue.remove(i);
        self.seq += 1;
        if i < self.at {
            self.at -= 1;
        } else if i == self.at {
            if self.at < self.queue.len() && self.player.is_some() {
                self.start(self.at);
            } else {
                self.end_player();
                self.at = self.at.min(self.queue.len().saturating_sub(1));
            }
        }
    }

    /// Stops and empties the queue.
    pub fn stop(&mut self) {
        self.end_player();
        self.queue.clear();
        self.at = 0;
        self.problem = None;
        self.seq += 1;
    }

    /// The player, for news from the board about stream `id`.
    pub fn player_for(&mut self, id: u32) -> Option<&mut Player> {
        self.player.as_mut().filter(|p| p.owns(id))
    }

    /// The song playing, or the one that would play.
    pub fn now(&self) -> Option<&FileInfo> {
        self.queue.get(self.at)
    }

    /// Feeds the player, goes on to the next song at the end of one.
    /// Every update.
    pub fn tick(&mut self) {
        let Some(p) = &mut self.player else { return };
        p.tick();
        self.outbox.append(&mut p.outbox);
        if p.tags != Tags::default() && self.known.get(&p.file) != Some(&p.tags) {
            self.known.insert(p.file, p.tags.clone());
            self.seq += 1;
        }
        if let Some(why) = p.problem.take() {
            // Refused (the allowance is spent) or unplayable: the queue
            // waits for the member rather than running through itself.
            self.problem = Some(why);
            self.end_player();
            // Said now, not at the next click.
            gtk_ui::later();
        } else if p.ended {
            if self.at + 1 < self.queue.len() {
                self.start(self.at + 1);
            } else {
                self.end_player();
            }
        }
    }

    /// What is known of a song's tags.
    pub fn tags(&self, f: &FileInfo) -> Tags {
        self.known.get(&f.id).cloned().unwrap_or_default()
    }

    /// Songs in this list of files, in its order.
    pub fn songs(files: &[FileInfo]) -> Vec<FileInfo> {
        files.iter().filter(|f| is_music(f)).cloned().collect()
    }
}

/// The song's names for the bar: what plays, and who by.
pub fn names(f: &FileInfo, tags: &Tags) -> (String, String) {
    let title = tags
        .title
        .clone()
        .or_else(|| (!f.title.is_empty()).then(|| f.title.clone()))
        .unwrap_or_else(|| f.name.clone());
    let by = [tags.artist.as_deref(), tags.album.as_deref()]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" \u{2014} ");
    (title, by)
}

/// What the bar sends back.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Do {
    Toggle,
    Next,
    Previous,
    Seek(f64),
    Volume(f64),
    Play(usize),
    Remove(usize),
    Stop,
    /// Stars for the song playing; 0 takes the rating back (D-105).
    Rate(u8),
}

/// The bar along the bottom of the Files window.
pub struct MusicView {
    pub widget: gtk::Box,
    cover: gtk::Picture,
    note: gtk::Label,
    shown_cover: Option<AssetHash>,
    title: gtk::Label,
    by: gtk::Label,
    play: gtk::Button,
    clock: gtk::Label,
    seek: gtk::Scale,
    held: Rc<Cell<Option<std::time::Instant>>>,
    volume: gtk::Scale,
    problem: gtk::Label,
    stars: crate::stars::Stars,
    queue: gtk::ListBox,
    queue_button: gtk::MenuButton,
    /// What the Queue button's tip says now.
    queue_said: String,
    queue_drawn: Option<u64>,
    on: Rc<dyn Fn(Do)>,
    /// Keeps updates coming while a song plays, whatever window is on top.
    beat: Rc<Cell<bool>>,
}

impl std::fmt::Debug for MusicView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MusicView").finish_non_exhaustive()
    }
}

const COVER_PX: i32 = 56;
const PREVIOUS: &str = "media-skip-backward-symbolic";
const NEXT: &str = "media-skip-forward-symbolic";
const PLAY: &str = "media-playback-start-symbolic";
const PAUSE: &str = "media-playback-pause-symbolic";
const QUEUE: &str = "thea-queue-symbolic";
const QUEUE_TIP: &str = "The songs to play, in order";

impl MusicView {
    pub fn new(on: impl Fn(Do) + 'static) -> MusicView {
        let on: Rc<dyn Fn(Do)> = Rc::new(on);
        let send = |d: Do| {
            let on = on.clone();
            move || on(d)
        };
        let widget = row(8);
        gtk_ui::pad(&widget, 6);
        widget.add_css_class("toolbar");
        widget.set_visible(false);

        let cover_box = gtk::Overlay::new();
        cover_box.set_size_request(COVER_PX, COVER_PX);
        let note = gtk::Label::new(Some("\u{266b}"));
        note.add_css_class("title-1");
        note.add_css_class("dim-label");
        cover_box.set_child(Some(&note));
        let cover = gtk::Picture::builder()
            .content_fit(gtk::ContentFit::Cover)
            .can_shrink(true)
            .width_request(COVER_PX)
            .height_request(COVER_PX)
            .visible(false)
            .build();
        cover_box.add_overlay(&cover);
        widget.append(&cover_box);

        let names = gtk::Box::new(gtk::Orientation::Vertical, 2);
        names.set_valign(gtk::Align::Center);
        names.set_width_request(220);
        // One width whatever the song (#138 T13): the bar keeps its
        // shape, and the window doesn't grow when it appears.
        let title = line("", &["heading"]);
        title.set_width_chars(24);
        title.set_max_width_chars(24);
        let by = line("", &["dim-label"]);
        by.set_width_chars(24);
        by.set_max_width_chars(24);
        names.append(&title);
        names.append(&by);
        widget.append(&names);

        let buttons = row(0);
        buttons.add_css_class("linked");
        buttons.set_valign(gtk::Align::Center);
        buttons.append(&tool(PREVIOUS, "Previous song", "", send(Do::Previous)));
        let play = tool(PAUSE, "Pause or play", "", send(Do::Toggle));
        buttons.append(&play);
        buttons.append(&tool(NEXT, "Next song", "", send(Do::Next)));
        widget.append(&buttons);

        let middle = gtk::Box::new(gtk::Orientation::Vertical, 0);
        middle.set_hexpand(true);
        middle.set_valign(gtk::Align::Center);
        let seek_row = row(6);
        let clock = label("", &["monospace"]);
        clock.set_wrap(false);
        seek_row.append(&clock);
        let seek = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 1.0, 1.0);
        seek.set_hexpand(true);
        seek.set_draw_value(false);
        let held: Rc<Cell<Option<std::time::Instant>>> = Rc::default();
        {
            let (on, held) = (on.clone(), held.clone());
            seek.connect_change_value(move |_, _, v| {
                held.set(Some(
                    std::time::Instant::now() + std::time::Duration::from_millis(600),
                ));
                on(Do::Seek(v));
                glib::Propagation::Proceed
            });
        }
        seek_row.append(&seek);
        middle.append(&seek_row);
        // The stars under the seek bar, where nothing beside them moves
        // them (#138 T2).
        let stars = {
            let on = on.clone();
            crate::stars::Stars::new(move |n| on(Do::Rate(n)))
        };
        middle.append(&stars.widget);
        // Why the music stopped, whole (#138 T13): it wraps, never cut.
        let problem = label("", &["error"]);
        problem.set_max_width_chars(80);
        problem.set_visible(false);
        middle.append(&problem);
        widget.append(&middle);

        let sound = line("Sound", &["dim-label"]);
        sound.set_ellipsize(gtk::pango::EllipsizeMode::None);
        widget.append(&sound);
        let volume = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 1.0, 0.05);
        volume.set_draw_value(false);
        volume.set_width_request(90);
        {
            let on = on.clone();
            volume.connect_change_value(move |_, _, v| {
                on(Do::Volume(v.clamp(0.0, 1.0)));
                glib::Propagation::Proceed
            });
        }
        widget.append(&volume);

        let queue = gtk::ListBox::new();
        queue.set_selection_mode(gtk::SelectionMode::None);
        {
            let on = on.clone();
            queue.connect_row_activated(move |_, r| {
                if let Ok(i) = usize::try_from(r.index()) {
                    on(Do::Play(i));
                }
            });
        }
        let pop_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
        gtk_ui::pad(&pop_box, 6);
        pop_box.append(&line("Click a song to play it.", &["dim-label"]));
        pop_box.append(
            &gtk::ScrolledWindow::builder()
                .hscrollbar_policy(gtk::PolicyType::Never)
                .propagate_natural_height(true)
                .max_content_height(360)
                .min_content_width(340)
                .child(&queue)
                .build(),
        );
        let stop = tool(
            "media-playback-stop-symbolic",
            "Stop and clear the queue",
            "",
            send(Do::Stop),
        );
        stop.set_halign(gtk::Align::Start);
        pop_box.append(&stop);
        let popover = gtk::Popover::builder().child(&pop_box).build();
        let queue_button = gtk::MenuButton::builder()
            .icon_name(QUEUE)
            .popover(&popover)
            .valign(gtk::Align::Center)
            .build();
        thea_icons::name_it(&queue_button, "Queue", QUEUE_TIP);
        widget.append(&queue_button);

        let beat = Rc::new(Cell::new(false));
        {
            let beat = Rc::downgrade(&beat);
            glib::timeout_add_local(std::time::Duration::from_millis(250), move || {
                let Some(b) = beat.upgrade() else {
                    return glib::ControlFlow::Break;
                };
                if b.get() {
                    gtk_ui::later();
                }
                glib::ControlFlow::Continue
            });
        }

        MusicView {
            widget,
            cover,
            note,
            shown_cover: None,
            title,
            by,
            play,
            clock,
            seek,
            held,
            volume,
            problem,
            stars,
            queue,
            queue_button,
            queue_said: String::new(),
            queue_drawn: None,
            on,
            beat,
        }
    }

    pub fn refresh(&mut self, m: &Music, pictures: &Pictures) {
        self.beat.set(m.player.is_some());
        let Some(now) = m.now() else {
            self.widget.set_visible(false);
            self.queue_button.popdown();
            return;
        };
        self.widget.set_visible(true);
        let (title, by) = names(now, &m.tags(now));
        gtk_ui::set_label(&self.title, &title);
        gtk_ui::set_label(&self.by, &by);
        self.by.set_visible(!by.is_empty());
        self.stars.show(Some(now));
        if now.thumbnail != self.shown_cover {
            self.shown_cover = now.thumbnail;
            match now.thumbnail {
                Some(h) => pictures.borrow_mut().show(h, &self.cover),
                None => pictures.borrow_mut().forget(&self.cover),
            }
        }
        let has_cover = self.cover.paintable().is_some();
        self.cover.set_visible(has_cover);
        self.note.set_visible(!has_cover);

        let playing = m.player.as_ref().is_some_and(|p| p.playing);
        let icon = if playing { PAUSE } else { PLAY };
        if self.play.icon_name().as_deref() != Some(icon) {
            self.play.set_icon_name(icon);
        }
        let at = m.player.as_ref().and_then(Player::position).unwrap_or(0.0);
        let long = m
            .player
            .as_ref()
            .and_then(Player::duration)
            .or_else(|| now.seconds.map(f64::from))
            .unwrap_or(0.0);
        gtk_ui::set_label(&self.clock, &format!("{} / {}", clock(at), clock(long)));
        let held = self.held.get().is_some_and(|t| std::time::Instant::now() < t);
        if !held {
            let adj = self.seek.adjustment();
            if (adj.upper() - long.max(1.0)).abs() > 0.01 {
                adj.set_upper(long.max(1.0));
            }
            if (self.seek.value() - at).abs() > 0.05 {
                self.seek.set_value(at);
            }
        }
        self.seek.set_sensitive(m.player.is_some());
        if let Some(p) = &m.player
            && (self.volume.value() - p.volume).abs() > 0.001
        {
            self.volume.set_value(p.volume);
        }
        let why = m.problem.as_deref().unwrap_or("");
        gtk_ui::set_label(&self.problem, why);
        self.problem.set_visible(!why.is_empty());

        let word = format!("{QUEUE_TIP}: song {} of {}", m.at + 1, m.queue.len());
        if self.queue_said != word {
            thea_icons::name_it(&self.queue_button, "Queue", &word);
            self.queue_said = word;
        }
        if self.queue_drawn != Some(m.seq) {
            self.queue_drawn = Some(m.seq);
            self.draw_queue(m);
        }
    }

    fn draw_queue(&self, m: &Music) {
        while let Some(c) = self.queue.first_child() {
            self.queue.remove(&c);
        }
        for (i, f) in m.queue.iter().enumerate() {
            let r = row(8);
            gtk_ui::pad(&r, 2);
            let name = line(&format!("{}. {}", i + 1, names(f, &m.tags(f)).0), &[]);
            name.set_hexpand(true);
            name.set_width_chars(26);
            name.set_ellipsize(gtk::pango::EllipsizeMode::End);
            gtk_ui::set_bold(&name, i == m.at);
            r.append(&name);
            if let Some(s) = f.seconds {
                let long = line(&clock(f64::from(s)), &["dim-label", "monospace"]);
                long.set_ellipsize(gtk::pango::EllipsizeMode::None);
                r.append(&long);
            }
            let on = self.on.clone();
            let out = tool(
                "list-remove-symbolic",
                "Take it out",
                "Takes it out of the queue",
                move || on(Do::Remove(i)),
            );
            out.add_css_class("flat");
            r.append(&out);
            self.queue.append(&r);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(id: i64, name: &str) -> FileInfo {
        FileInfo {
            id,
            library: 1,
            library_title: "Main".into(),
            name: name.into(),
            title: String::new(),
            size: 10,
            hash: Vec::new(),
            file_date: 0,
            uploaded_at: 0,
            uploader: None,
            downloads: 0,
            pending: false,
            missing: false,
            new: false,
            media: Some(MediaKind::Music),
            thumbnail: None,
            seconds: Some(60),
            summary: String::new(),
            price: 0,
            rating: 0,
            ratings: 0,
            mine: 0,
            rateable: true,
        }
    }

    #[test]
    fn the_queue_keeps_its_place_as_songs_come_and_go() {
        let mut m = Music::default();
        let mut picture = song(9, "cat.png");
        picture.media = Some(MediaKind::Picture);
        m.queue = vec![song(1, "a.ogg"), song(2, "b.ogg"), song(3, "c.ogg")];
        m.at = 1;
        m.add(picture);
        assert_eq!(m.queue.len(), 3, "only music goes in the queue");
        m.remove(0);
        assert_eq!((m.at, m.now().map(|f| f.id)), (0, Some(2)));
        m.remove(1);
        assert_eq!(m.queue.iter().map(|f| f.id).collect::<Vec<_>>(), vec![2]);
        m.stop();
        assert!(m.now().is_none());
    }

    #[test]
    fn the_bar_names_the_song_from_its_tags_first() {
        let f = song(1, "track01.mp3");
        let none = Tags::default();
        assert_eq!(names(&f, &none), ("track01.mp3".into(), String::new()));
        let tags = Tags {
            title: Some("Dusk".into()),
            artist: Some("The Owls".into()),
            album: Some("Night".into()),
        };
        assert_eq!(
            names(&f, &tags),
            ("Dusk".into(), "The Owls \u{2014} Night".into())
        );
    }
}
