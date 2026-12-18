//! The Files window (content.md §2, M5 step 5.2): a forum's libraries
//! on the left with what is new in each, the files of the one chosen on
//! the right (sorted and filtered here), and a chosen file's details
//! below them. The window asks the board through `outbox`. A library can
//! show as a gallery, and pictures open in the viewer (`gallery.rs`).
//! Songs play in the music bar along the bottom (`music.rs`, D-103).

use crate::editor::{EditorView, Env, RichEditor};
use crate::gallery::{self, Did, GalleryView, Pictures, Prefs, Viewer, ViewerView};
use crate::gtk_ui::{
    self, CANCEL_ICON, Here, OK_ICON, REJECT_ICON, column, label, line, pad, row, tool, worded,
};
use crate::reader::{DocArea, next_id};
use crate::transfers::UploadRequest;
use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use gtk4 as gtk;
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::path::PathBuf;
use thea_proto::files::{
    FileAsk, FileInfo, FileNews, FileRights, LibraryInfo, Listing, MAX_BONUS_MIB, MAX_REASON, MediaKind,
};
use thea_render::rich::Theme;
use thea_rtext::Doc;
use thea_screen::AssetHash;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sort {
    Name,
    Date,
    Size,
    Downloads,
    Library,
    By,
    About,
    Rating,
}

/// The list's columns: how each sorts, its heading and width.
const COLUMNS: [(Sort, &str, i32); 8] = [
    (Sort::Name, "Name", 220),
    (Sort::Size, "Size", 80),
    (Sort::Date, "Date", 100),
    (Sort::Downloads, "Downloads", 90),
    (Sort::Rating, "Rating", 100),
    (Sort::Library, "Library", 150),
    (Sort::By, "By", 110),
    (Sort::About, "About", 240),
];

/// What the right side lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Showing {
    Nothing,
    Library(i64),
    NewFiles,
    /// Uploads waiting for the member's approval (D-61).
    Waiting,
}

struct UploadForm {
    /// New for each form, so its window knows.
    seq: u64,
    library: i64,
    library_title: String,
    /// Approved at once, without a moderator (D-62).
    straight_in: bool,
    path: String,
    title: String,
    editor: RichEditor,
    /// The board keeps the camera's notes in photos (#76).
    keeps_notes: bool,
    /// The file last looked at, and its notes.
    looked: Option<(String, crate::camera::Found)>,
    /// The member leaves the notes out (when the board lets them).
    leave_out: bool,
}

/// Photos bigger than this aren't looked at for camera notes.
const MAX_LOOK: u64 = 256 * 1024 * 1024;

impl UploadForm {
    /// The chosen file's camera notes, looked at once per file.
    fn notes(&mut self) -> crate::camera::Found {
        let path = self.path.trim().to_string();
        if self.looked.as_ref().map(|(p, _)| p) != Some(&path) {
            let found = std::fs::metadata(&path)
                .ok()
                .filter(|m| m.is_file() && m.len() <= MAX_LOOK)
                .and_then(|_| std::fs::read(&path).ok())
                .map(|b| crate::camera::look(&b))
                .unwrap_or_default();
            self.looked = Some((path, found));
        }
        self.looked.as_ref().map(|(_, f)| *f).unwrap_or_default()
    }

    /// The file's size, if `path` names one.
    fn size(&self) -> Option<u64> {
        std::fs::metadata(self.path.trim())
            .ok()
            .filter(|m| m.is_file())
            .map(|m| m.len())
    }
}

/// A file's description, once it came.
struct Description {
    id: u64,
    doc: Doc,
    pictures: BTreeMap<String, AssetHash>,
}

struct Details {
    /// New for each time details come, so the pane is built again.
    seq: u64,
    file: FileInfo,
    /// The description, none, or why it cannot be shown.
    view: Result<Option<Description>, String>,
    rights: FileRights,
    /// What an archive holds.
    listing: Option<Listing>,
    /// For moderators: files on the board a pending upload looks like.
    looks_like: Vec<String>,
    /// The moderator's bonus (MiB) and reason, as typed.
    bonus: String,
    reason: String,
    /// "Reject" was pressed once: ask before deleting.
    rejecting: bool,
}

impl Details {
    fn bonus(&self) -> Option<u32> {
        self.bonus
            .trim()
            .parse::<u32>()
            .ok()
            .filter(|n| *n > 0 && *n <= MAX_BONUS_MIB)
    }
}

pub struct FilesWin {
    libraries: Vec<LibraryInfo>,
    showing: Showing,
    files: Vec<FileInfo>,
    rights: FileRights,
    sort: Sort,
    /// Smallest first (A to Z, oldest, smallest, fewest).
    ascending: bool,
    filter: String,
    /// Counts each change to what the list shows, so it is drawn again.
    seq: u64,
    details: Option<Details>,
    /// A line for the member: (text, is it bad news).
    notice: Option<(String, bool)>,
    notice_since: crate::notice::Since,
    /// Requests for the board.
    pub outbox: Vec<FileAsk>,
    /// Files the member chose to download, for the queue.
    pub downloads: Vec<FileInfo>,
    /// Files the member chose to send, for the queue.
    pub uploads: Vec<UploadRequest>,
    upload_form: Option<UploadForm>,
    prefs: Prefs,
    /// Changed prefs, saved a moment later (the slider moves a lot).
    prefs_changed: Option<std::time::Instant>,
    pictures: Pictures,
    viewer: Option<Viewer>,
    music: crate::music::Music,
    /// The member's username, to know their own uploads.
    me: Option<String>,
    /// The music was paused for a video, and plays on when it is gone (T8).
    music_waits: bool,
    /// The member moderates at least one library here (D-61).
    moderates: bool,
    /// New files in every library on the board, when the board said.
    new_total: Option<u32>,
}

impl std::fmt::Debug for FilesWin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FilesWin")
            .field("libraries", &self.libraries.len())
            .field("files", &self.files.len())
            .finish_non_exhaustive()
    }
}

impl FilesWin {
    /// `prefs` is where the member's gallery choices are kept; `me` is
    /// their username.
    pub fn new(prefs: Option<PathBuf>, me: Option<String>) -> FilesWin {
        FilesWin {
            me,
            libraries: Vec::new(),
            showing: Showing::Nothing,
            files: Vec::new(),
            rights: FileRights::default(),
            sort: Sort::Name,
            ascending: true,
            filter: String::new(),
            seq: 0,
            details: None,
            notice: None,
            notice_since: Default::default(),
            outbox: Vec::new(),
            downloads: Vec::new(),
            uploads: Vec::new(),
            upload_form: None,
            prefs: Prefs::load(prefs),
            prefs_changed: None,
            pictures: Pictures::default(),
            viewer: None,
            music: crate::music::Music::default(),
            music_waits: false,
            moderates: false,
            new_total: None,
        }
    }

    /// Pictures to ask the board for (thumbnails and large copies).
    pub fn take_wants(&mut self) -> Vec<AssetHash> {
        std::mem::take(&mut self.pictures.borrow_mut().wants)
    }

    /// Keeps things moving: notices go, pictures that came are decoded,
    /// a video plays, prefs are saved. Every update.
    pub fn tick(&mut self, env: &Env) {
        crate::notice::tick(&mut self.notice, &mut self.notice_since);
        if self.pictures.borrow_mut().decode(env.assets) {
            gtk_ui::later();
        }
        if let Some(v) = &mut self.viewer {
            let file = v.file().and_then(|id| self.files.iter().find(|f| f.id == id));
            v.tick(file);
            self.outbox.append(&mut v.outbox);
            // A video's sound would play over the music: the music waits.
            if v.player.as_ref().is_some_and(|p| p.playing)
                && let Some(p) = &mut self.music.player
                && p.playing
            {
                p.toggle();
                self.music_waits = true;
            }
        }
        // The video is gone (the viewer closed, or shows something else):
        // the music plays on from where it waited.
        let video = self.viewer.as_ref().is_some_and(|v| v.player.is_some());
        if self.music_waits && !video {
            self.music_waits = false;
            if let Some(p) = &mut self.music.player
                && !p.playing
                && !p.ended
            {
                p.toggle();
            }
        }
        self.music.tick();
        self.outbox.append(&mut self.music.outbox);
        if self
            .prefs_changed
            .is_some_and(|t| t.elapsed() > std::time::Duration::from_millis(500))
        {
            self.prefs_changed = None;
            self.prefs.save();
        }
    }

    /// The list changed: draw it again.
    fn touch(&mut self) {
        self.seq += 1;
    }

    /// The library on show is a gallery: the member's choice, else the
    /// admin's default; never for guests (D-57).
    fn gallery_on(&self) -> bool {
        let Showing::Library(id) = self.showing else {
            return false;
        };
        self.rights.view
            && self.prefs.views.get(&id).copied().unwrap_or_else(|| {
                self.libraries
                    .iter()
                    .find(|l| l.id == id)
                    .is_some_and(|l| l.thumbnails)
            })
    }

    /// Opens the viewer on `file`, in the order the gallery shows.
    fn open_viewer(&mut self, file: i64) {
        let order: Vec<i64> = arrange(&self.files, self.sort, self.ascending, &self.filter)
            .into_iter()
            .filter(|f| matches!(f.media, Some(MediaKind::Picture | MediaKind::Video)))
            .map(|f| f.id)
            .collect();
        self.viewer = Some(Viewer::new(order, file));
        self.ask_for_viewer();
    }

    /// A picture's large copy comes from the board; a video asks for its
    /// stream itself, from the player.
    fn ask_for_viewer(&mut self) {
        let Some(id) = self.viewer.as_ref().and_then(Viewer::file) else {
            return;
        };
        if self
            .files
            .iter()
            .any(|f| f.id == id && f.media == Some(MediaKind::Picture))
        {
            self.outbox.push(FileAsk::View { file: id });
        }
    }

    /// Takes in what the board sent; returns picture hashes to fetch.
    pub fn news(&mut self, n: FileNews) -> Vec<AssetHash> {
        match n {
            FileNews::Libraries(list) => {
                // The board opens a library itself (the first, or one it
                // was asked to show from Search).
                if let Showing::Library(id) = self.showing
                    && !list.iter().any(|l| l.id == id)
                {
                    // Closed to the member since.
                    self.showing = Showing::Nothing;
                    self.files.clear();
                    self.details = None;
                    self.touch();
                } else if let Showing::Library(id) = self.showing
                    && let Some(old) = self.libraries.iter().find(|l| l.id == id)
                    && list.iter().find(|l| l.id == id) != Some(old)
                {
                    // Its files changed (an upload approved, say): the
                    // list catches up without Refresh (T14).
                    self.ask(FileAsk::Library { library: id });
                }
                self.libraries = list;
            }
            FileNews::Files {
                library,
                files,
                rights,
            } => {
                if self.showing != Showing::Library(library.id) {
                    self.details = None;
                }
                self.showing = Showing::Library(library.id);
                if let Some(l) = self.libraries.iter_mut().find(|l| l.id == library.id) {
                    // Opened: its new files are seen.
                    if let Some(t) = &mut self.new_total {
                        *t = t.saturating_sub(l.new.saturating_sub(library.new));
                    }
                    *l = library;
                }
                self.files = files;
                self.rights = rights;
                self.moderates |= rights.manage;
                self.touch();
            }
            FileNews::Waiting(files) => {
                self.showing = Showing::Waiting;
                self.details = None;
                self.files = files;
                self.rights = FileRights {
                    download: true,
                    upload: false,
                    manage: true,
                    view: true,
                };
                self.touch();
            }
            FileNews::Moderated { file, text } => {
                if self.details.as_ref().is_some_and(|d| d.file.id == file) {
                    self.details = None;
                }
                self.files.retain(|f| f.id != file || !f.pending);
                self.touch();
                self.outbox.push(FileAsk::Libraries);
                match self.showing {
                    Showing::Library(id) => self.outbox.push(FileAsk::Library { library: id }),
                    Showing::Waiting => self.outbox.push(FileAsk::Waiting),
                    Showing::NewFiles | Showing::Nothing => {}
                }
                self.notice = Some((text, false));
            }
            FileNews::NewTotal(n) => self.new_total = Some(n),
            FileNews::NewFiles(files) => {
                self.showing = Showing::NewFiles;
                self.details = None;
                self.files = files;
                self.rights = FileRights::default();
                self.touch();
            }
            FileNews::Details {
                file,
                description,
                pictures,
                rights,
                listing,
                looks_like,
            } => {
                let hashes = pictures.iter().map(|(_, h)| *h).collect();
                let view = if description.is_empty() {
                    Ok(None)
                } else {
                    Doc::from_cbor(&description)
                        .map(|doc| {
                            Some(Description {
                                id: next_id(),
                                doc,
                                pictures: pictures.into_iter().collect(),
                            })
                        })
                        .map_err(|e| format!("The description cannot be shown: {e}"))
                };
                self.moderates |= rights.manage;
                self.details = Some(Details {
                    seq: next_id(),
                    file: *file,
                    view,
                    rights,
                    listing: listing.map(|l| *l),
                    looks_like,
                    bonus: String::new(),
                    reason: String::new(),
                    rejecting: false,
                });
                return hashes;
            }
            FileNews::Refused(why) => self.notice = Some((why, true)),
            FileNews::Viewing { file, picture } => {
                if let Some(v) = &mut self.viewer
                    && v.file() == Some(file)
                {
                    v.picture = Some(picture);
                }
            }
            FileNews::StreamStart { id, size, .. } => {
                if let Some(p) = self.viewer.as_mut().and_then(|v| v.player_for(id)) {
                    p.started(id, size);
                } else if let Some(p) = self.music.player_for(id) {
                    p.started(id, size);
                }
            }
            FileNews::StreamChunk { id, offset, data } => {
                if let Some(p) = self.viewer.as_mut().and_then(|v| v.player_for(id)) {
                    p.chunk(id, offset, &data);
                } else if let Some(p) = self.music.player_for(id) {
                    p.chunk(id, offset, &data);
                }
            }
            FileNews::StreamRefused { id, why } => {
                if let Some(p) = self.viewer.as_mut().and_then(|v| v.player_for(id)) {
                    p.refused(id, why);
                } else if let Some(p) = self.music.player_for(id) {
                    p.refused(id, why);
                }
            }
            FileNews::ViewRefused { file, why } => {
                if let Some(v) = &mut self.viewer
                    && v.file() == Some(file)
                {
                    v.refused = Some(why);
                }
            }
            FileNews::UploadHere { library } => self.start_upload(library),
            // A screen's videos' answers (D-113): never on a Files window.
            FileNews::Found { .. } | FileNews::NotFound { .. } => {}
            FileNews::Rated {
                file,
                rating,
                ratings,
                mine,
            } => self.rated(file, rating, ratings, mine),
        }
        Vec::new()
    }

    /// A file landed in `library`: show it if that is the one on show.
    pub fn landed(&mut self, library: i64) {
        if self.showing == Showing::Library(library) {
            self.outbox.push(FileAsk::Library { library });
        }
    }

    /// The board counted a download of `file`: show the new count where
    /// the file is on show (#73).
    pub fn counted(&mut self, file: i64) {
        if self.details.as_ref().is_some_and(|d| d.file.id == file) {
            self.outbox.push(FileAsk::Details { file });
        }
        if let Showing::Library(library) = self.showing
            && self.files.iter().any(|f| f.id == file)
        {
            self.outbox.push(FileAsk::Library { library });
        }
    }

    fn start_upload(&mut self, library: i64) {
        let l = self.libraries.iter().find(|l| l.id == library);
        let library_title = l.map_or_else(|| "the library".to_string(), |l| l.title.clone());
        let straight_in = l.is_some_and(|l| l.straight_in);
        let keeps_notes = l.is_some_and(|l| l.keeps_camera_notes);
        self.upload_form = Some(UploadForm {
            keeps_notes,
            looked: None,
            leave_out: true,
            seq: next_id(),
            library,
            library_title,
            straight_in,
            path: String::new(),
            title: String::new(),
            editor: RichEditor::new(&Doc::default()),
        });
    }

    /// Whether an unsent upload form is open (#59).
    pub fn unsent(&self) -> bool {
        self.upload_form
            .as_ref()
            .is_some_and(|f| f.editor.changed() || !f.title.is_empty())
    }

    fn ask(&mut self, a: FileAsk) {
        self.notice = None;
        self.outbox.push(a);
    }

    // ----- what the member does ----------------------------------------------

    fn choose_library(&mut self, id: i64) {
        self.details = None;
        self.ask(FileAsk::Library { library: id });
    }

    fn choose_new(&mut self) {
        self.ask(FileAsk::NewFiles);
    }

    fn choose_waiting(&mut self) {
        self.details = None;
        self.ask(FileAsk::Waiting);
    }

    fn set_filter(&mut self, filter: String) {
        if filter != self.filter {
            self.filter = filter;
            self.touch();
        }
    }

    fn upload_here(&mut self) {
        if let Showing::Library(id) = self.showing
            && self.rights.upload
        {
            self.start_upload(id);
        }
    }

    fn refresh_all(&mut self) {
        self.ask(FileAsk::Libraries);
        match self.showing {
            Showing::Library(id) => self.ask(FileAsk::Library { library: id }),
            Showing::NewFiles => self.ask(FileAsk::NewFiles),
            Showing::Waiting => self.ask(FileAsk::Waiting),
            Showing::Nothing => {}
        }
    }

    /// Details or Thumbnails, for the library on show.
    fn set_gallery(&mut self, on: bool) {
        if let Showing::Library(id) = self.showing
            && on != self.gallery_on()
        {
            self.prefs.views.insert(id, on);
            self.prefs.save();
        }
    }

    fn set_size(&mut self, size: f64) {
        self.prefs.size = (size as f32).clamp(gallery::MIN_SIZE, gallery::MAX_SIZE);
        self.prefs_changed = Some(std::time::Instant::now());
    }

    /// A column heading was clicked: sort by it, or turn the order round.
    fn resort(&mut self, sort: Sort, ascending: bool) {
        if self.sort == sort {
            self.ascending = ascending;
        } else {
            self.sort = sort;
            // Words A to Z; numbers biggest or newest first.
            self.ascending = matches!(sort, Sort::Name | Sort::Library | Sort::By | Sort::About);
        }
        self.touch();
    }

    /// A file chosen in the list: its details.
    fn open(&mut self, id: i64) {
        if self.details.as_ref().is_none_or(|d| d.file.id != id) {
            self.ask(FileAsk::Details { file: id });
        }
    }

    /// A tile clicked: pictures and videos open in the viewer, songs play;
    /// anything else shows its details.
    fn tile_pick(&mut self, id: i64) {
        let viewable = self.files.iter().any(|f| f.id == id && f.media.is_some());
        if self.music_here(id) {
            self.play_from(id);
        } else if viewable && self.rights.view {
            self.open_viewer(id);
        } else {
            self.ask(FileAsk::Details { file: id });
        }
    }

    fn close_details(&mut self) {
        self.details = None;
    }

    fn download_details(&mut self) {
        if let Some(d) = &self.details {
            self.downloads.push(d.file.clone());
            self.notice = Some((format!("{} is in your transfers.", d.file.name), false));
        }
    }

    fn view_details(&mut self) {
        if let Some(id) = self.details.as_ref().map(|d| d.file.id) {
            if self.music_here(id) {
                self.play_from(id);
            } else {
                self.open_viewer(id);
            }
        }
    }

    /// A song in the list on show that the member may play.
    fn music_here(&self, id: i64) -> bool {
        self.rights.view && self.files.iter().any(|f| f.id == id && crate::music::is_music(f))
    }

    /// The songs on show, in the order shown.
    fn songs_shown(&self) -> Vec<FileInfo> {
        let shown: Vec<FileInfo> = arrange(&self.files, self.sort, self.ascending, &self.filter)
            .into_iter()
            .cloned()
            .collect();
        crate::music::Music::songs(&shown)
    }

    /// Plays the songs on show, from this one on.
    fn play_from(&mut self, id: i64) {
        let songs = self.songs_shown();
        let first = songs.iter().position(|f| f.id == id).unwrap_or(0);
        self.music.play_all(songs, first);
    }

    /// **Play all**: every song on show, from the first.
    fn play_all(&mut self) {
        if self.rights.view {
            let songs = self.songs_shown();
            self.music.play_all(songs, 0);
        }
    }

    /// Stars for the file in the details.
    fn rate_details(&mut self, stars: u8) {
        if let Some(id) = self.details.as_ref().map(|d| d.file.id) {
            self.ask(FileAsk::Rate { file: id, stars });
        }
    }

    /// The board took a rating: every copy of the file shows it.
    fn rated(&mut self, file: i64, rating: u8, ratings: u32, mine: u8) {
        let set = |f: &mut FileInfo| {
            if f.id == file {
                f.rating = rating;
                f.ratings = ratings;
                f.mine = mine;
            }
        };
        self.files.iter_mut().for_each(set);
        self.music.queue.iter_mut().for_each(set);
        if let Some(d) = &mut self.details {
            set(&mut d.file);
        }
        self.touch();
    }

    /// **Add to queue**, for the song in the details.
    fn queue_details(&mut self) {
        if let Some(f) = self.details.as_ref().map(|d| d.file.clone())
            && self.music_here(f.id)
        {
            self.notice = Some((format!("{} is in the queue.", f.name), false));
            self.music.add(f);
        }
    }

    fn music_did(&mut self, d: crate::music::Do) {
        use crate::music::Do;
        let m = &mut self.music;
        match d {
            Do::Toggle => m.toggle(),
            Do::Next => m.next(),
            Do::Previous => m.previous(),
            Do::Seek(at) => m.seek(at),
            Do::Volume(v) => m.set_volume(v),
            Do::Play(i) => m.start(i),
            Do::Remove(i) => m.remove(i),
            Do::Stop => m.stop(),
            Do::Rate(stars) => {
                if let Some(id) = m.now().map(|f| f.id) {
                    self.outbox.push(FileAsk::Rate { file: id, stars });
                }
            }
        }
        self.outbox.append(&mut self.music.outbox);
    }

    fn judge(&mut self, f: impl FnOnce(&mut Details) -> Option<FileAsk>) {
        if let Some(a) = self.details.as_mut().and_then(f) {
            self.ask(a);
        }
    }

    fn viewer_did(&mut self, did: Did) {
        let Some(v) = &mut self.viewer else { return };
        let file = v
            .file()
            .and_then(|id| self.files.iter().find(|f| f.id == id))
            .cloned();
        match did {
            Did::Step(by) => {
                if v.step(by) {
                    self.outbox.append(&mut v.outbox);
                    self.ask_for_viewer();
                }
            }
            Did::FullScreen => v.full_screen = !v.full_screen,
            Did::Rate(stars) => {
                if let Some(f) = &file {
                    self.ask(FileAsk::Rate { file: f.id, stars });
                }
            }
            Did::Toggle => {
                if let Some(p) = &mut v.player {
                    p.toggle();
                }
            }
            Did::Seek(at) => {
                if let Some(p) = &mut v.player {
                    p.seek(at);
                }
            }
            Did::Volume(to) => {
                if let Some(p) = &mut v.player {
                    p.set_volume(to);
                }
            }
            Did::Download => {
                if self.rights.download
                    && let Some(f) = file
                    && !f.missing
                {
                    self.notice = Some((format!("{} is in your transfers.", f.name), false));
                    self.downloads.push(f);
                }
            }
            Did::Details | Did::Close => {
                if let Some(mut v) = self.viewer.take() {
                    v.drop_player();
                    self.outbox.append(&mut v.outbox);
                }
                if did == Did::Details
                    && let Some(f) = file
                {
                    self.ask(FileAsk::Details { file: f.id });
                }
            }
        }
    }

    fn send_upload(&mut self) {
        if self.upload_form.as_ref().and_then(UploadForm::size).is_none() {
            return;
        }
        let Some(mut f) = self.upload_form.take() else {
            return;
        };
        let strip = !f.keeps_notes && f.leave_out && f.notes().notes;
        let doc = f.editor.ed.to_doc();
        let description = if thea_rtext::plain(&doc).trim().is_empty() && doc.pictures().is_empty() {
            Vec::new()
        } else {
            doc.to_cbor()
        };
        let path = PathBuf::from(f.path.trim());
        let name = path
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        self.uploads.push(UploadRequest {
            library: f.library,
            library_title: f.library_title,
            path,
            title: f.title.trim().to_string(),
            description,
            attachment: false,
            strip,
        });
        self.notice = Some((format!("{name} is in your transfers."), false));
    }
}

// ----- the window ------------------------------------------------------------

/// The pending upload's judging controls, set from the model each update.
/// The Upload button's name.
const UPLOAD: &str = "Upload\u{2026}";
/// The icon of looking at a picture.
const VIEW_ICON: &str = "thea-view-symbolic";

struct Judge {
    bonus: gtk::Button,
    ask: gtk::Button,
    confirm: gtk::Box,
}

/// The upload form's window.
struct Upload {
    seq: u64,
    window: gtk::Window,
    path: gtk::Entry,
    size: gtk::Label,
    /// Leave out the camera's notes (#76), or the warning that the board
    /// keeps them.
    notes: gtk::CheckButton,
    notes_kept: gtk::Label,
    title: gtk::Entry,
    editor: EditorView,
    send: gtk::Button,
}

/// The Files window's widgets, built once and brought up to date from the
/// `FilesWin` each update.
pub struct View {
    here: Here<FilesWin>,
    /// Bookmarks the library shown, and the file whose details are open (D-118).
    mark_library: crate::bookmarks::MarkButton,
    mark_file: crate::bookmarks::MarkButton,
    stack: gtk::Stack,
    find: gtk::SearchEntry,
    upload: gtk::Button,
    about: gtk::Label,
    notice: gtk::Label,
    libs: gtk::ListBox,
    libs_drawn: Option<String>,
    bar: gtk::Box,
    as_list: gtk::ToggleButton,
    as_tiles: gtk::ToggleButton,
    sizes: gtk::Box,
    size: gtk::Scale,
    where_line: gtk::Label,
    content: gtk::Stack,
    say: gtk::Label,
    columns: gtk::ColumnView,
    cols: Vec<(Sort, gtk::ColumnViewColumn)>,
    /// What a download costs, after Size; shown when something costs (C1).
    price_col: gtk::ColumnViewColumn,
    store: gio::ListStore,
    selection: gtk::SingleSelection,
    /// What the list was drawn from: the model's count, and the ids.
    list_drawn: Option<(u64, bool)>,
    shown_ids: Vec<i64>,
    sort_drawn: Option<(Sort, bool)>,
    gallery: GalleryView,
    paned: gtk::Paned,
    pane: gtk::Box,
    d_name: gtk::Label,
    d_view: gtk::Button,
    d_stars: crate::stars::Stars,
    d_queue: gtk::Button,
    d_download: gtk::Button,
    d_body: gtk::Box,
    d_drawn: Option<u64>,
    d_area: Option<DocArea>,
    judge: Option<Judge>,
    viewer: ViewerView,
    viewing: bool,
    form: Option<Upload>,
    play_all: gtk::Button,
    music: crate::music::MusicView,
}

impl std::fmt::Debug for View {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("files::View").finish_non_exhaustive()
    }
}

/// The text of a cell in the list.
fn cell(f: &FileInfo, sort: Sort) -> String {
    match sort {
        Sort::Name => f.name.clone(),
        Sort::Size => size_words(f.size),
        Sort::Date => day(f.uploaded_at),
        Sort::Downloads => f.downloads.to_string(),
        Sort::Library => f.library_title.clone(),
        Sort::By => uploader(f).into(),
        Sort::About => f.summary.clone(),
        Sort::Rating => crate::stars::rating_words(f),
    }
}

fn sort_id(sort: Sort) -> &'static str {
    match sort {
        Sort::Name => "name",
        Sort::Size => "size",
        Sort::Date => "date",
        Sort::Downloads => "downloads",
        Sort::Library => "library",
        Sort::By => "by",
        Sort::About => "about",
        Sort::Rating => "rating",
    }
}

/// A list column of labels, `text` giving each file's.
fn list_column(
    title: &str,
    width: i32,
    text: impl Fn(&FileInfo) -> (String, bool) + 'static,
) -> gtk::ColumnViewColumn {
    let factory = gtk::SignalListItemFactory::new();
    factory.connect_setup(|_, item| {
        if let Some(item) = item.downcast_ref::<gtk::ListItem>() {
            let l = line("", &[]);
            item.set_child(Some(&l));
        }
    });
    factory.connect_bind(move |_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
            return;
        };
        let (Some(l), Some(obj)) = (
            item.child().and_downcast::<gtk::Label>(),
            item.item().and_downcast::<glib::BoxedAnyObject>(),
        ) else {
            return;
        };
        let f = obj.borrow::<FileInfo>();
        let (t, strong) = text(&f);
        l.set_text(&t);
        gtk_ui::set_bold(&l, strong);
        l.set_tooltip_text((!f.title.is_empty()).then_some(f.title.as_str()));
    });
    let c = gtk::ColumnViewColumn::new(Some(title), Some(factory));
    c.set_fixed_width(width);
    c.set_resizable(true);
    c
}

impl View {
    pub fn new(here: Here<FilesWin>) -> (View, gtk::Widget) {
        let stack = gtk::Stack::new();
        let browse = column(4);
        pad(&browse, 8);

        // Find, Upload…, Refresh.
        let top = row(4);
        top.append(&line("Find:", &[]));
        let find = gtk::SearchEntry::builder()
            .placeholder_text("part of a name or title")
            .width_request(240)
            .build();
        {
            let here = here.clone();
            find.connect_changed(move |e| {
                let t = e.text().to_string();
                here.run(|f| f.set_filter(t));
            });
        }
        top.append(&find);
        top.append(&gtk::Separator::new(gtk::Orientation::Vertical));
        let upload = {
            let here = here.clone();
            tool("thea-upload-symbolic", UPLOAD, "", move || {
                here.run(FilesWin::upload_here)
            })
        };
        top.append(&upload);
        let mark_library =
            crate::bookmarks::MarkButton::new("Bookmark this library", "Keep the library in your bookmarks");
        top.append(&mark_library.button);
        top.append(&{
            let here = here.clone();
            tool("view-refresh-symbolic", "Refresh", "", move || {
                here.run(FilesWin::refresh_all)
            })
        });
        browse.append(&top);
        // Always a line, so the panes below do not jump.
        let about = line(" ", &["dim-label"]);
        browse.append(&about);
        let notice = crate::notice::label();
        browse.append(&notice);
        browse.append(&gtk::Separator::new(gtk::Orientation::Horizontal));

        // The libraries.
        let libs = gtk::ListBox::new();
        libs.add_css_class("navigation-sidebar");
        {
            let here = here.clone();
            libs.connect_row_activated(move |_, r| {
                let name = r.widget_name().to_string();
                here.run(|f| match name.as_str() {
                    "new" => f.choose_new(),
                    "waiting" => f.choose_waiting(),
                    n => {
                        if let Some(id) = n.strip_prefix("lib:").and_then(|i| i.parse().ok()) {
                            f.choose_library(id);
                        }
                    }
                });
            });
        }
        let libs_scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&libs)
            .width_request(180)
            .build();

        // Details or Thumbnails, the size, where the member is.
        let bar = row(8);
        let as_list = thea_icons::toggle(
            "thea-details-view-symbolic",
            "Details",
            "The files as a list, with columns",
        );
        let as_tiles = thea_icons::toggle("view-grid-symbolic", "Thumbnails", "The files as pictures");
        as_tiles.set_group(Some(&as_list));
        for (b, on) in [(&as_list, false), (&as_tiles, true)] {
            let here = here.clone();
            b.connect_toggled(move |b| {
                if b.is_active() {
                    here.run(|f| f.set_gallery(on));
                }
            });
        }
        let toggles = row(0);
        toggles.add_css_class("linked");
        toggles.append(&as_list);
        toggles.append(&as_tiles);
        bar.append(&toggles);
        let sizes = row(8);
        sizes.append(&gtk::Separator::new(gtk::Orientation::Vertical));
        sizes.append(&line("Size:", &[]));
        let size = gtk::Scale::with_range(
            gtk::Orientation::Horizontal,
            f64::from(gallery::MIN_SIZE),
            f64::from(gallery::MAX_SIZE),
            8.0,
        );
        size.set_draw_value(false);
        size.set_width_request(160);
        {
            let here = here.clone();
            size.connect_change_value(move |_, _, v| {
                here.run(|f| f.set_size(v));
                glib::Propagation::Proceed
            });
        }
        sizes.append(&size);
        sizes.append(&gtk::Separator::new(gtk::Orientation::Vertical));
        let where_line = line("", &["dim-label"]);
        sizes.append(&where_line);
        bar.append(&sizes);
        let play_all = {
            let here = here.clone();
            tool(
                "media-playlist-consecutive-symbolic",
                "Play all",
                "Plays the songs on show, in order",
                move || here.run(FilesWin::play_all),
            )
        };
        play_all.set_halign(gtk::Align::End);
        play_all.set_hexpand(true);
        bar.append(&play_all);

        // The list: columns with headings that sort.
        let store = gio::ListStore::new::<glib::BoxedAnyObject>();
        let selection = gtk::SingleSelection::builder()
            .model(&store)
            .autoselect(false)
            .can_unselect(true)
            .build();
        {
            let here = here.clone();
            selection.connect_selection_changed(move |s, _, _| {
                let id = s
                    .selected_item()
                    .and_downcast::<glib::BoxedAnyObject>()
                    .map(|o| o.borrow::<FileInfo>().id);
                if let Some(id) = id {
                    here.run(|f| f.open(id));
                }
            });
        }
        let columns = gtk::ColumnView::builder()
            .model(&selection)
            .show_column_separators(true)
            .reorderable(false)
            .build();
        columns.add_css_class("data-table");
        let mut cols = Vec::new();
        for (sort, title, width) in COLUMNS {
            let c = list_column(title, width, move |f| {
                (cell(f, sort), sort == Sort::Name && f.new)
            });
            c.set_id(Some(sort_id(sort)));
            // A sorter, so the heading can be clicked; the order is ours.
            c.set_sorter(Some(&gtk::CustomSorter::new(|_, _| gtk::Ordering::Equal)));
            if sort == Sort::About {
                c.set_expand(true);
            }
            columns.append_column(&c);
            cols.push((sort, c));
        }
        let price_col = list_column("Price", 80, |f| {
            let words = if f.price > 0 {
                plural(u32::try_from(f.price).unwrap_or(u32::MAX), "credit")
            } else {
                String::new()
            };
            (words, false)
        });
        price_col.set_visible(false);
        columns.insert_column(2, &price_col);
        // Room for "new, waiting for approval" (#138 T14).
        let marks_col = list_column("", 220, |f| (marks(f), false));
        columns.append_column(&marks_col);
        if let Some(sorter) = columns.sorter().and_downcast::<gtk::ColumnViewSorter>() {
            let here = here.clone();
            sorter.connect_changed(move |s, _| {
                let Some(c) = s.primary_sort_column() else { return };
                let id = c.id().map(|i| i.to_string()).unwrap_or_default();
                let Some(&(sort, _, _)) = COLUMNS.iter().find(|(s, _, _)| sort_id(*s) == id) else {
                    return;
                };
                let ascending = s.primary_sort_order() == gtk::SortType::Ascending;
                here.run(|f| f.resort(sort, ascending));
            });
        }
        let list_scroll = gtk::ScrolledWindow::builder()
            .child(&columns)
            .vexpand(true)
            .build();

        let gallery = {
            let here = here.clone();
            GalleryView::new(move |id| here.run(|f| f.tile_pick(id)))
        };
        let say = label("", &["dim-label"]);
        say.set_valign(gtk::Align::Start);
        pad(&say, 8);
        let content = gtk::Stack::new();
        content.add_named(&say, Some("say"));
        content.add_named(&list_scroll, Some("list"));
        content.add_named(&gallery.widget, Some("gallery"));
        content.set_vexpand(true);

        // A chosen file's details, below.
        let pane = column(6);
        pad(&pane, 6);
        let head = row(4);
        let d_name = line("", &["title-4"]);
        d_name.set_hexpand(true);
        d_name.set_selectable(true);
        head.append(&d_name);
        let d_view = {
            let here = here.clone();
            tool(VIEW_ICON, "View", "", move || here.run(FilesWin::view_details))
        };
        let d_stars = {
            let here = here.clone();
            crate::stars::Stars::new(move |n| here.run(|f| f.rate_details(n)))
        };
        head.append(&d_view);
        let d_queue = {
            let here = here.clone();
            tool(
                "thea-queue-add-symbolic",
                "Add to queue",
                "Plays after the songs already queued",
                move || here.run(FilesWin::queue_details),
            )
        };
        head.append(&d_queue);
        let d_download = {
            let here = here.clone();
            tool(
                "thea-download-symbolic",
                "Download",
                "Adds it to your transfers",
                move || here.run(FilesWin::download_details),
            )
        };
        head.append(&d_download);
        let mark_file =
            crate::bookmarks::MarkButton::new("Bookmark this file", "Keep the file in your bookmarks");
        head.append(&mark_file.button);
        head.append(&{
            let here = here.clone();
            tool("window-close-symbolic", "Close", "", move || {
                here.run(FilesWin::close_details)
            })
        });
        pane.append(&head);
        pane.append(&d_stars.widget);
        let d_body = column(6);
        let d_scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&d_body)
            .vexpand(true)
            .build();
        pane.append(&d_scroll);
        pane.set_visible(false);

        let right = column(6);
        right.append(&bar);
        right.append(&content);
        let paned = gtk::Paned::builder()
            .orientation(gtk::Orientation::Vertical)
            .start_child(&right)
            .end_child(&pane)
            .resize_start_child(true)
            .shrink_start_child(false)
            .shrink_end_child(false)
            .vexpand(true)
            .build();
        let sides = gtk::Paned::builder()
            .orientation(gtk::Orientation::Horizontal)
            .start_child(&libs_scroll)
            .end_child(&paned)
            .position(240)
            .shrink_start_child(false)
            .resize_start_child(false)
            .vexpand(true)
            .build();
        browse.append(&sides);
        stack.add_named(&browse, Some("browse"));

        let viewer = {
            let here = here.clone();
            ViewerView::new(move |did| here.run(|f| f.viewer_did(did)))
        };
        stack.add_named(&viewer.widget, Some("viewer"));
        stack.set_vexpand(true);
        // The music bar, under both the browser and the viewer.
        let music = {
            let here = here.clone();
            crate::music::MusicView::new(move |d| here.run(|f| f.music_did(d)))
        };
        let whole = gtk::Box::new(gtk::Orientation::Vertical, 0);
        whole.append(&stack);
        whole.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        whole.append(&music.widget);
        let root = whole.upcast();
        (
            View {
                here,
                stack,
                find,
                upload,
                mark_library,
                mark_file,
                about,
                notice,
                libs,
                libs_drawn: None,
                bar,
                as_list,
                as_tiles,
                sizes,
                size,
                where_line,
                content,
                say,
                columns,
                cols,
                price_col,
                store,
                selection,
                list_drawn: None,
                shown_ids: Vec::new(),
                sort_drawn: None,
                gallery,
                paned,
                pane,
                d_name,
                d_view,
                d_stars,
                d_queue,
                d_download,
                d_body,
                d_drawn: None,
                d_area: None,
                judge: None,
                viewer,
                viewing: false,
                form: None,
                play_all,
                music,
            },
            root,
        )
    }

    pub fn refresh(&mut self, f: &mut FilesWin, env: &mut Env) {
        // The gallery shares the window's pictures.
        self.gallery.use_pictures(&f.pictures);
        self.upload_form(f, env);
        self.music.refresh(&f.music, &f.pictures);
        if let Some(v) = &mut f.viewer {
            if !self.viewing {
                self.viewing = true;
                self.stack.set_visible_child_name("viewer");
                self.viewer.focus();
            }
            let file = v.file().and_then(|id| f.files.iter().find(|x| x.id == id));
            self.viewer.refresh(v, file, f.rights.download, &f.pictures);
            return;
        }
        if self.viewing {
            self.viewing = false;
            self.viewer.leave(&f.pictures);
            self.stack.set_visible_child_name("browse");
        }
        gtk_ui::set_text(&self.find, &f.filter);
        let in_library = matches!(f.showing, Showing::Library(_));
        self.mark_library.set(match f.showing {
            Showing::Library(id) => Some(thea_proto::bookmarks::Place::Library(id)),
            _ => None,
        });
        self.mark_file.set(
            f.details
                .as_ref()
                .filter(|d| !d.file.pending)
                .map(|d| thea_proto::bookmarks::Place::File(d.file.id)),
        );
        self.upload.set_visible(in_library);
        self.upload.set_sensitive(f.rights.upload);
        let tip = if f.rights.upload {
            ""
        } else {
            "This library does not take uploads from you"
        };
        thea_icons::name_it(&self.upload, UPLOAD, tip);
        let about = match f.showing {
            Showing::Library(id) => f
                .libraries
                .iter()
                .find(|l| l.id == id)
                .map_or(String::new(), |l| l.description.clone()),
            Showing::NewFiles => "Files added since you last opened each library".into(),
            Showing::Waiting => {
                "Uploads waiting for your approval: check each, then approve or reject it".into()
            }
            Showing::Nothing => String::new(),
        };
        gtk_ui::set_label(&self.about, if about.is_empty() { " " } else { &about });
        crate::notice::show(&self.notice, &f.notice);
        self.libraries(f);
        self.files(f);
        self.details(f, env);
    }

    fn libraries(&mut self, f: &FilesWin) {
        let new = f
            .new_total
            .unwrap_or_else(|| f.libraries.iter().map(|l| l.new).sum());
        let key = format!(
            "{new} {} {:?}",
            f.moderates,
            f.libraries
                .iter()
                .map(|l| (l.id, &l.title, l.files, l.new, l.yours_waiting))
                .collect::<Vec<_>>()
        );
        if self.libs_drawn.as_ref() != Some(&key) {
            self.libs_drawn = Some(key);
            self.libs.remove_all();
            let add = |name: &str, title: &str, strong: bool, sub: Option<&str>, tip: &str| {
                let b = column(0);
                pad(&b, 4);
                let t = label(title, &[]);
                gtk_ui::set_bold(&t, strong);
                b.append(&t);
                if let Some(s) = sub {
                    b.append(&label(s, &["dim-label", "caption"]));
                }
                let r = gtk::ListBoxRow::builder().child(&b).name(name).build();
                if !tip.is_empty() {
                    r.set_tooltip_text(Some(tip));
                }
                self.libs.append(&r);
            };
            let title = if new > 0 {
                format!("New files ({new})")
            } else {
                "New files".into()
            };
            add(
                "new",
                &title,
                new > 0,
                None,
                "Files added since you last looked, in every library",
            );
            if f.moderates {
                add(
                    "waiting",
                    "Waiting for approval",
                    false,
                    None,
                    "Uploads you can check and approve or reject",
                );
            }
            if f.libraries.is_empty() {
                let r = gtk::ListBoxRow::builder()
                    .child(&label("No libraries here.", &["dim-label"]))
                    .activatable(false)
                    .selectable(false)
                    .build();
                self.libs.append(&r);
            }
            for l in &f.libraries {
                let mut sub = plural(l.files, "file");
                if l.new > 0 {
                    sub.push_str(&format!(" \u{b7} {} new", l.new));
                }
                if l.yours_waiting > 0 {
                    sub.push_str(&format!(
                        " \u{b7} {} of yours waiting for approval",
                        l.yours_waiting
                    ));
                }
                add(&format!("lib:{}", l.id), &l.title, l.new > 0, Some(&sub), "");
            }
            // A line between the lists of everywhere and the libraries.
            let mut r = self.libs.first_child();
            while let Some(w) = r {
                if w.widget_name().starts_with("lib:") || w.widget_name() == "GtkListBoxRow" {
                    if let Ok(row) = w.clone().downcast::<gtk::ListBoxRow>() {
                        let sep = gtk::Separator::new(gtk::Orientation::Horizontal);
                        sep.set_margin_top(4);
                        sep.set_margin_bottom(4);
                        row.set_header(Some(&sep));
                    }
                    break;
                }
                r = w.next_sibling();
            }
        }
        let want = match f.showing {
            Showing::Library(id) => format!("lib:{id}"),
            Showing::NewFiles => "new".into(),
            Showing::Waiting => "waiting".into(),
            Showing::Nothing => String::new(),
        };
        let mut r = self.libs.first_child();
        let mut found = None;
        while let Some(w) = r {
            if w.widget_name() == want.as_str() {
                found = w.clone().downcast::<gtk::ListBoxRow>().ok();
            }
            r = w.next_sibling();
        }
        match found {
            Some(row) => {
                if self.libs.selected_row().as_ref() != Some(&row) {
                    self.libs.select_row(Some(&row));
                }
            }
            None => self.libs.unselect_all(),
        }
    }

    fn files(&mut self, f: &FilesWin) {
        let tiles = f.gallery_on();
        let show_bar = matches!(f.showing, Showing::Library(_)) && f.rights.view;
        self.bar.set_visible(show_bar && f.showing != Showing::Nothing);
        self.sizes.set_visible(tiles);
        if self.as_tiles.is_active() != tiles || self.as_list.is_active() == tiles {
            self.as_tiles.set_active(tiles);
            self.as_list.set_active(!tiles);
        }
        if (self.size.value() - f64::from(f.prefs.size)).abs() > 0.5 {
            self.size.set_value(f64::from(f.prefs.size));
        }
        let shown = arrange(&f.files, f.sort, f.ascending, &f.filter);
        self.play_all
            .set_visible(shown.iter().any(|x| crate::music::is_music(x)));
        let say = if f.showing == Showing::Nothing {
            Some(if f.libraries.is_empty() {
                "Opening\u{2026}"
            } else {
                "Choose a library."
            })
        } else if shown.is_empty() {
            Some(match (f.files.is_empty(), f.showing) {
                (true, Showing::NewFiles) => "Nothing new since you last looked.",
                (true, Showing::Waiting) => "No uploads are waiting for approval.",
                (true, _) => "No files here yet.",
                (false, _) => "No file matches.",
            })
        } else {
            None
        };
        let chosen = f.details.as_ref().map(|d| d.file.id);
        if let Some(say) = say {
            gtk_ui::set_label(&self.say, say);
            self.content.set_visible_child_name("say");
            return;
        }
        if tiles {
            self.content.set_visible_child_name("gallery");
            let line = self.gallery.refresh(&shown, f.seq, f.prefs.size, chosen);
            gtk_ui::set_label(&self.where_line, &line);
            return;
        }
        self.content.set_visible_child_name("list");
        let mixed = matches!(f.showing, Showing::NewFiles | Showing::Waiting);
        for (sort, c) in &self.cols {
            if *sort == Sort::Library {
                c.set_visible(mixed);
            }
        }
        self.price_col.set_visible(shown.iter().any(|x| x.price > 0));
        if self.sort_drawn != Some((f.sort, f.ascending)) {
            self.sort_drawn = Some((f.sort, f.ascending));
            if let Some((_, c)) = self.cols.iter().find(|(s, _)| *s == f.sort) {
                let order = if f.ascending {
                    gtk::SortType::Ascending
                } else {
                    gtk::SortType::Descending
                };
                self.columns.sort_by_column(Some(c), order);
            }
        }
        if self.list_drawn != Some((f.seq, mixed)) {
            self.list_drawn = Some((f.seq, mixed));
            let objs: Vec<glib::BoxedAnyObject> = shown
                .iter()
                .map(|x| glib::BoxedAnyObject::new((*x).clone()))
                .collect();
            self.store.splice(0, self.store.n_items(), &objs);
            self.shown_ids = shown.iter().map(|x| x.id).collect();
        }
        let at = chosen
            .and_then(|id| self.shown_ids.iter().position(|x| *x == id))
            .and_then(|p| u32::try_from(p).ok())
            .unwrap_or(gtk::INVALID_LIST_POSITION);
        if self.selection.selected() != at {
            self.selection.set_selected(at);
        }
    }

    fn details(&mut self, f: &mut FilesWin, env: &mut Env) {
        let Some(d) = &mut f.details else {
            if self.d_drawn.take().is_some() {
                self.pane.set_visible(false);
                gtk_ui::empty(&self.d_body);
                self.d_area = None;
                self.judge = None;
            }
            return;
        };
        if self.d_drawn != Some(d.seq) {
            let first = self.d_drawn.is_none();
            self.d_drawn = Some(d.seq);
            self.build_details(d);
            self.pane.set_visible(true);
            if first {
                let h = self.paned.height();
                self.paned.set_position(if h > 200 { h * 55 / 100 } else { 300 });
            }
        }
        let play = match d.file.media {
            Some(MediaKind::Picture) => Some((VIEW_ICON, "View")),
            Some(MediaKind::Video | MediaKind::Music) => Some(("media-playback-start-symbolic", "Play")),
            None => None,
        };
        let song = d.file.media == Some(MediaKind::Music);
        self.d_stars.show(Some(&d.file));
        // A member's own upload has no stars to give: say why (T14).
        if d.file.media.is_some()
            && !d.file.rateable
            && !d.file.pending
            && d.file.ratings == 0
            && d.file.uploader.is_some()
            && d.file.uploader == f.me
        {
            self.d_stars.note("Yours: others rate it");
        }
        let listed = f.files.iter().any(|x| x.id == d.file.id);
        match play {
            Some((icon, word)) if d.rights.view && !d.file.missing && listed => {
                if self.d_view.icon_name().as_deref() != Some(icon) {
                    thea_icons::make_tool(&self.d_view, icon, word, "");
                }
                self.d_view.set_visible(true);
            }
            _ => self.d_view.set_visible(false),
        }
        self.d_queue
            .set_visible(song && d.rights.view && !d.file.missing && listed);
        self.d_download
            .set_sensitive(d.rights.download && !d.file.missing);
        if let Some(j) = &self.judge {
            j.bonus.set_sensitive(d.bonus().is_some());
            j.ask.set_visible(!d.rejecting);
            let asking = d.rejecting && !j.confirm.is_visible();
            j.confirm.set_visible(d.rejecting);
            if asking {
                // The question sits at the foot of the details: on a short
                // window, focus on its first button scrolls it into view (T19).
                j.confirm.child_focus(gtk::DirectionType::TabForward);
            }
        }
        if let (Some(area), Ok(Some(desc))) = (&mut self.d_area, &d.view) {
            area.refresh(desc.id, &desc.doc, &desc.pictures, env.renderer, env.assets);
        }
    }

    fn build_details(&mut self, d: &Details) {
        let body = &self.d_body;
        gtk_ui::empty(body);
        self.d_area = None;
        self.judge = None;
        gtk_ui::set_label(&self.d_name, &d.file.name);
        if !d.file.title.is_empty() {
            let t = label("", &[]);
            t.set_markup(&format!("<i>{}</i>", glib::markup_escape_text(&d.file.title)));
            body.append(&t);
        }
        if !d.rights.download {
            body.append(&label(
                "Downloading this file is not open to you.",
                &["dim-label"],
            ));
        }
        let facts = gtk::Grid::builder().column_spacing(16).row_spacing(2).build();
        let mut rows: Vec<(&str, String)> = vec![
            (
                "Size",
                if d.file.size < 1024 {
                    size_words(d.file.size)
                } else {
                    format!("{} ({} bytes)", size_words(d.file.size), thousands(d.file.size))
                },
            ),
            (
                "Added",
                match d.file.uploader {
                    Some(_) => format!("{} by {}", day(d.file.uploaded_at), uploader(&d.file)),
                    None => day(d.file.uploaded_at),
                },
            ),
            ("File date", day(d.file.file_date)),
            ("Downloads", d.file.downloads.to_string()),
            (
                "Price",
                if d.file.price > 0 {
                    format!(
                        "{} a download (once paid for, never again)",
                        plural(u32::try_from(d.file.price).unwrap_or(u32::MAX), "credit")
                    )
                } else {
                    "free".into()
                },
            ),
            ("Library", d.file.library_title.clone()),
        ];
        let m = marks(&d.file);
        if !m.is_empty() {
            rows.push(("Note", m));
        }
        for (i, (k, v)) in rows.into_iter().enumerate() {
            let i = i as i32;
            facts.attach(&label(k, &["dim-label"]), 0, i, 1, 1);
            let v = label(&v, &[]);
            v.set_selectable(true);
            facts.attach(&v, 1, i, 1, 1);
        }
        body.append(&facts);
        if let Some(l) = &d.listing {
            body.append(&listing_view(l));
        }
        if d.file.pending && d.rights.manage {
            self.judge = Some(judge_view(body, d, &self.here));
        }
        body.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        match &d.view {
            Ok(Some(_)) => {
                let area = DocArea::new(Theme {
                    size: 16.0,
                    ..Theme::default()
                });
                body.append(&area.widget);
                self.d_area = Some(area);
            }
            Ok(None) => body.append(&label("No description.", &["dim-label"])),
            Err(why) => body.append(&label(why, &["dim-label"])),
        }
    }

    /// The upload form: its own window over this one, while the model has
    /// one.
    fn upload_form(&mut self, f: &mut FilesWin, env: &mut Env) {
        let Some(u) = &mut f.upload_form else {
            if let Some(w) = self.form.take() {
                w.window.destroy();
            }
            return;
        };
        if self.form.as_ref().map(|w| w.seq) != Some(u.seq) {
            if let Some(w) = self.form.take() {
                w.window.destroy();
            }
            let parent = self.stack.root().and_downcast::<gtk::Window>();
            self.form = Some(upload_window(&self.here, u, parent.as_ref()));
            if let Some(w) = &mut self.form {
                w.editor.refresh(&mut u.editor, env);
                // After the editor's first refresh, which takes the focus.
                w.path.grab_focus();
            }
        }
        let Some(w) = &mut self.form else { return };
        gtk_ui::set_text(&w.path, &u.path);
        gtk_ui::set_text(&w.title, &u.title);
        let size = u.size();
        match size {
            Some(n) => {
                gtk_ui::set_label(&w.size, &size_words(n));
                w.size.set_css_classes(&["dim-label"]);
            }
            None if !u.path.trim().is_empty() => {
                gtk_ui::set_label(&w.size, "There is no file there.");
                w.size.set_css_classes(&["error"]);
            }
            None => gtk_ui::set_label(&w.size, " "),
        }
        w.send.set_sensitive(size.is_some());
        let found = u.notes();
        let (offer, warn) = match (found.notes, u.keeps_notes) {
            (false, _) => (None, None),
            (true, false) => (
                Some(if found.location {
                    "Leave out the camera's notes (this photo says where it was taken)"
                } else {
                    "Leave out the camera's notes (such as when it was taken, and with what)"
                }),
                None,
            ),
            (true, true) => (
                None,
                Some(if found.location {
                    "This board keeps the camera's notes in uploads, and this photo's say where it was taken. Anyone who downloads it can read them."
                } else {
                    "This board keeps the camera's notes in uploads (such as when this photo was taken, and with what). Anyone who downloads it can read them."
                }),
            ),
        };
        w.notes.set_visible(offer.is_some());
        if let Some(t) = offer
            && w.notes.label().as_deref() != Some(t)
        {
            w.notes.set_label(Some(t));
        }
        if w.notes.is_active() != u.leave_out {
            w.notes.set_active(u.leave_out);
        }
        w.notes_kept.set_visible(warn.is_some());
        if let Some(t) = warn {
            gtk_ui::set_label(&w.notes_kept, t);
        }
        w.editor.refresh(&mut u.editor, env);
    }
}

/// The upload form's window.
fn upload_window(here: &Here<FilesWin>, u: &UploadForm, parent: Option<&gtk::Window>) -> Upload {
    let body = column(8);
    pad(&body, 12);
    body.set_width_request(560);
    body.append(&label(
        &format!("Send a file to {}", u.library_title),
        &["title-4"],
    ));
    let file_row = row(8);
    file_row.append(&line("File:", &[]));
    let path = gtk::Entry::builder()
        .placeholder_text("choose, drop one here, or type its path")
        .hexpand(true)
        .build();
    {
        let here = here.clone();
        path.connect_changed(move |e| {
            let t = e.text().to_string();
            here.run(|f| {
                if let Some(u) = &mut f.upload_form {
                    u.path = t;
                }
            });
        });
    }
    file_row.append(&path);
    let choose = tool(
        "document-open-symbolic",
        "Choose\u{2026}",
        "Pick the file to send",
        || {},
    );
    {
        let here = here.clone();
        choose.connect_clicked(move |b| {
            let parent = b.root().and_downcast::<gtk::Window>();
            let dialog = gtk::FileDialog::builder()
                .title("Send a file")
                .modal(true)
                .build();
            let here = here.clone();
            dialog.open(parent.as_ref(), None::<&gio::Cancellable>, move |r| {
                let file = match r {
                    Ok(file) => file,
                    Err(e) if e.matches(gtk::DialogError::Dismissed) => return,
                    Err(e) => {
                        let why =
                            format!("The file chooser did not open: {e}. Type the file's path instead.");
                        return here.run(|f| f.notice = Some((why, true)));
                    }
                };
                if let Some(p) = file.path() {
                    here.run(|f| {
                        if let Some(u) = &mut f.upload_form {
                            u.path = p.display().to_string();
                        }
                    });
                }
            });
        });
    }
    file_row.append(&choose);
    body.append(&file_row);
    let size = line(" ", &["dim-label"]);
    body.append(&size);
    let notes = gtk::CheckButton::with_label("Leave out the camera's notes");
    notes.set_active(u.leave_out);
    notes.set_visible(false);
    {
        let here = here.clone();
        notes.connect_toggled(move |c| {
            let on = c.is_active();
            here.run(|f| {
                if let Some(u) = &mut f.upload_form {
                    u.leave_out = on;
                }
            });
        });
    }
    body.append(&notes);
    let notes_kept = label(" ", &["warning"]);
    notes_kept.set_wrap(true);
    notes_kept.set_visible(false);
    body.append(&notes_kept);
    let title_row = row(8);
    title_row.append(&line("Title:", &[]));
    let title = gtk::Entry::builder()
        .placeholder_text("optional: a few words about it")
        .max_length(100)
        .hexpand(true)
        .build();
    {
        let here = here.clone();
        title.connect_changed(move |e| {
            let t = e.text().to_string();
            here.run(|f| {
                if let Some(u) = &mut f.upload_form {
                    u.title = t;
                }
            });
        });
    }
    title_row.append(&title);
    body.append(&title_row);
    body.append(&label("Description (optional):", &[]));
    let editor = EditorView::new(here.part(|f| f.upload_form.as_mut().map(|u| &mut u.editor)));
    editor.widget.set_size_request(-1, 220);
    editor.widget.set_vexpand(true);
    body.append(&editor.widget);
    body.append(&label(
        if u.straight_in {
            "Others can see it as soon as it arrives."
        } else {
            "A moderator looks at new files before others can see them."
        },
        &["dim-label"],
    ));
    let send = {
        let here = here.clone();
        tool("document-send-symbolic", "Send", "", move || {
            here.run(FilesWin::send_upload)
        })
    };
    send.add_css_class("suggested-action");
    let cancel_here = here.clone();
    let cancel = move || cancel_here.run(|f| f.upload_form = None);
    let cancel = std::rc::Rc::new(cancel);
    let cancel_button = {
        let cancel = cancel.clone();
        tool(CANCEL_ICON, "Cancel", "Esc", move || cancel())
    };
    body.append(&gtk_ui::buttons(vec![send.clone(), cancel_button]));
    let window = gtk_ui::modal(parent, "Send a file", &body, move || cancel());
    window.set_resizable(true);
    window.set_default_size(600, 560);
    // A file dropped on the form is the one to send.
    let drop = gtk::DropTarget::new(gdk::FileList::static_type(), gdk::DragAction::COPY);
    {
        let here = here.clone();
        drop.connect_drop(move |_, value, _, _| {
            let Ok(list) = value.get::<gdk::FileList>() else {
                return false;
            };
            let Some(p) = list.files().first().and_then(gio::prelude::FileExt::path) else {
                return false;
            };
            here.run(|f| {
                if let Some(u) = &mut f.upload_form {
                    u.path = p.display().to_string();
                }
            });
            true
        });
    }
    window.add_controller(drop);
    Upload {
        seq: u.seq,
        window,
        path,
        size,
        notes,
        notes_kept,
        title,
        editor,
        send,
    }
}

/// A moderator's choices for a pending upload (D-61): what it looks like,
/// approve (with a bonus), or reject with a reason after asking once.
fn judge_view(body: &gtk::Box, d: &Details, here: &Here<FilesWin>) -> Judge {
    let file = d.file.id;
    body.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    body.append(&label("Waiting for your approval", &["heading"]));
    if d.looks_like.is_empty() {
        body.append(&label(
            "It looks like nothing else on the board (pictures and videos are compared).",
            &["dim-label"],
        ));
    } else {
        body.append(&label(
            &format!("Looks like: {}", d.looks_like.join(", ")),
            &["warning"],
        ));
    }
    body.append(&label(
        "Checking it (Download, View or Play) is free.",
        &["dim-label"],
    ));
    let r = row(8);
    r.append(&{
        let here = here.clone();
        tool(
            OK_ICON,
            "Approve",
            "Others can see it; its uploader earns credit as others download it",
            move || here.run(|f| f.judge(|_| Some(FileAsk::Approve { file, bonus_mib: 0 }))),
        )
    });
    r.append(&gtk::Separator::new(gtk::Orientation::Vertical));
    r.append(&line("Bonus:", &[]));
    let bonus_entry = gtk::Entry::builder()
        .width_chars(6)
        .max_width_chars(6)
        .text(d.bonus.as_str())
        .build();
    {
        let here = here.clone();
        bonus_entry.connect_changed(move |e| {
            let t = e.text().to_string();
            here.run(|f| {
                if let Some(d) = &mut f.details {
                    d.bonus = t;
                }
            });
        });
    }
    r.append(&bonus_entry);
    r.append(&line("MB", &[]));
    let bonus = {
        let here = here.clone();
        tool(
            "thea-approve-bonus-symbolic",
            "Approve with bonus",
            "Adds that much to the uploader's download allowance now",
            move || {
                here.run(|f| {
                    f.judge(|d| d.bonus().map(|bonus_mib| FileAsk::Approve { file, bonus_mib }));
                });
            },
        )
    };
    r.append(&bonus);
    // Approving and turning down on one line, wrapping only when narrow.
    let judging = thea_icons::bar();
    judging.set_column_spacing(16);
    thea_icons::put(&judging, &r);
    let r = row(8);
    r.append(&line("Reason:", &[]));
    let reason = gtk::Entry::builder()
        .placeholder_text("told to the uploader by mail")
        .max_length(MAX_REASON as i32)
        .width_request(320)
        .text(d.reason.as_str())
        .build();
    {
        let here = here.clone();
        reason.connect_changed(move |e| {
            let t = e.text().to_string();
            here.run(|f| {
                if let Some(d) = &mut f.details {
                    d.reason = t;
                }
            });
        });
    }
    r.append(&reason);
    let ask = {
        let here = here.clone();
        tool(
            REJECT_ICON,
            "Reject\u{2026}",
            "With the reason typed beside it; asks first",
            move || {
                here.run(|f| {
                    f.judge(|d| {
                        d.rejecting = true;
                        None
                    })
                });
            },
        )
    };
    r.append(&ask);
    let confirm = row(8);
    confirm.append(&label("Delete it and tell the uploader?", &["error"]));
    confirm.append(&{
        let here = here.clone();
        worded(REJECT_ICON, "Reject", "", move || {
            here.run(|f| {
                f.judge(|d| {
                    Some(FileAsk::Reject {
                        file,
                        reason: d.reason.trim().to_string(),
                    })
                });
            });
        })
    });
    confirm.append(&{
        let here = here.clone();
        worded("edit-undo-symbolic", "Keep it", "", move || {
            here.run(|f| {
                f.judge(|d| {
                    d.rejecting = false;
                    None
                })
            });
        })
    });
    confirm.set_visible(false);
    thea_icons::put(&judging, &r);
    body.append(&judging);
    body.append(&confirm);
    Judge { bonus, ask, confirm }
}

/// What an archive holds: a heading that opens a list of its entries
/// (only the rows in view are made).
fn listing_view(l: &Listing) -> gtk::Widget {
    let files = l.entries.iter().filter(|e| !e.folder).count();
    let mut head = match (l.more, l.total) {
        (true, Some(t)) => format!(
            "What it holds: the first {} of {} entries",
            thousands(l.entries.len() as u64),
            thousands(t)
        ),
        (true, None) => format!(
            "What it holds: the first {} entries",
            thousands(l.entries.len() as u64)
        ),
        _ => format!(
            "What it holds: {}",
            plural(u32::try_from(files).unwrap_or(u32::MAX), "file")
        ),
    };
    if l.entries.is_empty() && l.problem.is_some() {
        head = "What it holds".into();
    }
    let inside = column(4);
    if let Some(p) = &l.problem {
        inside.append(&label(p, &["dim-label"]));
    }
    // Each entry as "size \t date \t name"; a folder has no size.
    let rows: Vec<String> = l
        .entries
        .iter()
        .map(|e| {
            format!(
                "{}\t{}\t{}",
                if e.folder {
                    String::new()
                } else {
                    size_words(e.size)
                },
                e.date.map(day).unwrap_or_default(),
                e.name
            )
        })
        .collect();
    let strings: Vec<&str> = rows.iter().map(String::as_str).collect();
    let model = gtk::StringList::new(&strings);
    let factory = gtk::SignalListItemFactory::new();
    factory.connect_setup(|_, item| {
        if let Some(item) = item.downcast_ref::<gtk::ListItem>() {
            let r = row(8);
            let size = line("", &[]);
            size.set_width_request(110);
            let date = line("", &[]);
            date.set_width_request(90);
            let name = line("", &[]);
            name.set_hexpand(true);
            r.append(&size);
            r.append(&date);
            r.append(&name);
            item.set_child(Some(&r));
        }
    });
    factory.connect_bind(|_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
            return;
        };
        let (Some(r), Some(s)) = (
            item.child().and_downcast::<gtk::Box>(),
            item.item().and_downcast::<gtk::StringObject>(),
        ) else {
            return;
        };
        let text = s.string();
        let mut parts = text.splitn(3, '\t');
        let (size, date, name) = (
            parts.next().unwrap_or(""),
            parts.next().unwrap_or(""),
            parts.next().unwrap_or(""),
        );
        let labels: Vec<gtk::Label> = std::iter::successors(r.first_child(), |w| w.next_sibling())
            .filter_map(|w| w.downcast::<gtk::Label>().ok())
            .collect();
        if let [a, b, c] = labels.as_slice() {
            a.set_text(size);
            b.set_text(date);
            c.set_text(name);
            if size.is_empty() {
                c.add_css_class("dim-label");
            } else {
                c.remove_css_class("dim-label");
            }
        }
    });
    let list = gtk::ListView::new(Some(gtk::NoSelection::new(Some(model))), Some(factory));
    let scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(&list)
        .max_content_height(180)
        .propagate_natural_height(true)
        .build();
    inside.append(&scroll);
    let e = gtk::Expander::builder()
        .label(head)
        .child(&inside)
        .expanded(true)
        .build();
    e.upcast()
}

/// The files to list: those matching `filter` (in the name or title, case
/// ignored), in order.
pub fn arrange<'a>(files: &'a [FileInfo], sort: Sort, ascending: bool, filter: &str) -> Vec<&'a FileInfo> {
    let filter = filter.trim().to_lowercase();
    let mut out: Vec<&FileInfo> = files
        .iter()
        .filter(|f| {
            filter.is_empty()
                || f.name.to_lowercase().contains(&filter)
                || f.title.to_lowercase().contains(&filter)
        })
        .collect();
    let by_name = |a: &FileInfo, b: &FileInfo| a.name.to_lowercase().cmp(&b.name.to_lowercase());
    out.sort_by(|a, b| {
        let o = match sort {
            Sort::Name => Ordering::Equal,
            Sort::Date => a.uploaded_at.cmp(&b.uploaded_at),
            Sort::Size => a.size.cmp(&b.size),
            Sort::Downloads => a.downloads.cmp(&b.downloads),
            Sort::Library => a
                .library_title
                .to_lowercase()
                .cmp(&b.library_title.to_lowercase()),
            Sort::By => {
                let by = |f: &FileInfo| uploader(f).to_lowercase();
                by(a).cmp(&by(b))
            }
            Sort::About => a.summary.to_lowercase().cmp(&b.summary.to_lowercase()),
            Sort::Rating => a.rating.cmp(&b.rating).then(a.ratings.cmp(&b.ratings)),
        };
        let o = o.then_with(|| by_name(a, b));
        if ascending { o } else { o.reverse() }
    });
    out
}

/// Who uploaded a file, as the board names them ("a former member" for a
/// removed one); "nobody" for files put on the board by hand (A3).
fn uploader(f: &FileInfo) -> &str {
    f.uploader.as_deref().unwrap_or("nobody")
}

/// What is special about a file, in words.
fn marks(f: &FileInfo) -> String {
    let mut m = Vec::new();
    if f.new {
        m.push("new");
    }
    if f.pending {
        m.push("waiting for approval");
    }
    if f.missing {
        m.push("missing from the board");
    }
    m.join(", ")
}

fn plural(n: u32, what: &str) -> String {
    if n == 1 {
        format!("1 {what}")
    } else {
        format!("{n} {what}s")
    }
}

/// A day in the member's own time zone, as 2026-12-13.
pub fn day(t: i64) -> String {
    jiff::Timestamp::from_second(t)
        .map(|t| {
            t.to_zoned_datetime(jiff::tz::TimeZone::system())
                .strftime("%Y-%m-%d")
                .to_string()
        })
        .unwrap_or_default()
}

/// Bytes the way people say them: 512 bytes, 1.5 KB, 12.3 MB.
pub fn size_words(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return if bytes == 1 {
            "1 byte".into()
        } else {
            format!("{bytes} bytes")
        };
    }
    #[expect(clippy::cast_precision_loss, reason = "a size for people to read")]
    let mut n = bytes as f64 / 1024.0;
    let mut unit = 0;
    while n >= 1024.0 && unit + 1 < UNITS.len() {
        n /= 1024.0;
        unit += 1;
    }
    format!("{n:.1} {}", UNITS[unit])
}

/// 1234567 as 1,234,567.
fn thousands(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, title: &str, at: i64, size: u64, downloads: u32) -> FileInfo {
        FileInfo {
            id: at,
            library: 1,
            library_title: "Main".into(),
            name: name.into(),
            title: title.into(),
            size,
            hash: vec![0; 32],
            file_date: at,
            uploaded_at: at,
            uploader: None,
            downloads,
            pending: false,
            missing: false,
            new: false,
            media: None,
            thumbnail: None,
            seconds: None,
            summary: String::new(),
            price: 0,
            rating: 0,
            ratings: 0,
            mine: 0,
            rateable: false,
        }
    }

    fn names(v: &[&FileInfo]) -> Vec<String> {
        v.iter().map(|f| f.name.clone()).collect()
    }

    #[test]
    fn files_sort_and_filter() {
        let files = [
            file("beta.zip", "A game", 3, 500, 9),
            file("Alpha.txt", "", 1, 10, 0),
            file("gamma.png", "Sunset", 2, 900, 9),
        ];
        assert_eq!(
            names(&arrange(&files, Sort::Name, true, "")),
            ["Alpha.txt", "beta.zip", "gamma.png"]
        );
        assert_eq!(
            names(&arrange(&files, Sort::Name, false, "")),
            ["gamma.png", "beta.zip", "Alpha.txt"]
        );
        assert_eq!(
            names(&arrange(&files, Sort::Date, false, "")),
            ["beta.zip", "gamma.png", "Alpha.txt"]
        );
        assert_eq!(
            names(&arrange(&files, Sort::Size, true, "")),
            ["Alpha.txt", "beta.zip", "gamma.png"]
        );
        // Ties go by name.
        assert_eq!(
            names(&arrange(&files, Sort::Downloads, true, "")),
            ["Alpha.txt", "beta.zip", "gamma.png"]
        );
        // Words sort too; files nobody uploaded go under "nobody".
        let mut by = files.clone();
        by[0].uploader = Some("Zed".into());
        by[2].uploader = Some("ann".into());
        assert_eq!(
            names(&arrange(&by, Sort::By, true, "")),
            ["gamma.png", "Alpha.txt", "beta.zip"]
        );
        assert_eq!(names(&arrange(&files, Sort::Name, true, "GAME")), ["beta.zip"]);
        assert_eq!(names(&arrange(&files, Sort::Name, true, " sun ")), ["gamma.png"]);
        assert!(arrange(&files, Sort::Name, true, "nothing").is_empty());
    }

    #[test]
    fn sizes_and_counts_read_well() {
        assert_eq!(size_words(1), "1 byte");
        assert_eq!(size_words(553), "553 bytes");
        assert_eq!(size_words(1536), "1.5 KB");
        assert_eq!(size_words(5 * 1024 * 1024), "5.0 MB");
        assert_eq!(thousands(1_234_567), "1,234,567");
        assert_eq!(thousands(999), "999");
    }
}
