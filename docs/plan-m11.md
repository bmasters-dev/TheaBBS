# TheaBBS M11 work plan: loose ends

Status: **agreed** 2026-12-15 (D-100). The web terminal, first planned as M11, went on the back
burner the same day (D-99); the admin chose a milestone of loose ends in its place, so the
program is tidy before their own testing begins.

**M11 is done when** the old GitHub milestones (M1, M2, M4, M5, M6, M7, M8) are closed, each of
their issues either fixed, written into the specs, or closed with the reason it won't be done;
the terminal plays a screen's sounds (#121); the M10 builder's small things (#117) are
fixed; and a test session from the guides finds nothing new of medium priority or worse.

Not in M11: the web terminal (D-99); light and dark mode (#106); other languages (#105); a
screen's own fonts (#122, which waits on #5); the wishes (#108, #119); the control panel from
another computer (#109); the add-on plumbing (#110); social features (#82). They stay open
without a milestone.

## 11.1 Triage

Many of the old issues are older than M6, and later milestones may have fixed some along the
way. Each is checked against today's code:

- already done → closed, saying where;
- still true → kept for the step below that takes it;
- not worth doing → closed with the reason (proposed: #9, a GTK test driver, since the Xvfb
  runs cover the windows; #19, sqlx's `query!` macros, since every query has a test and the
  macros would make every build need a prepared database).

*Done 2026-12-15.* Closed: #5 (reviewed: only the bundled fonts are parsed; the note in
`.cargo/audit.toml` names when to look again, and #122 must settle it before board fonts load),
#9 and #19 (not worth doing, for the reasons above). Still true, and kept for the steps below:
#1, #2, #6 (the code reads `screens/shared/`; only the spec lacks it), #7, #8, #20, #22, #26 (the
board list has no export or import, and the key-change warning isn't modal; the Window menu
exists), #27, #62 (rooms, forums, templates and flag definitions can't be removed yet), and the
window findings #72 to #76, checked when 11.3 runs them.

## 11.2 The specs say it

Gaps that need words more than code:

- #1 where a field's label goes (decide in `screen-format.md` §7.3; the builder and the
  accessibility labels of M10 bear on it);
- #6 where board-wide `shared:` assets live (`screen-format.md` §3, the admin guide);
- #8 hot keys while a field has focus (`terminal.md` §1);
- #27 local-only mode's two limits (the admin guide; ending outside connections when it
  goes on, if a broadcast can say why).

*Done 2026-12-15.* #1: the field label stays a hint inside the box (beside it on a tick box),
written into §7.3 with "put a `Text` item beside it" for one that stays in view. #6: §3 and
the admin guide name `screens/shared/`. #8: `terminal.md` §1 says hot keys wait while a field
has the keyboard (Esc lets go of it, Tab moves on). #27: switching to `local` now ends the
connections from outside at once, each told why, and catches one signing in at that moment
(`Board::end_outside`, test `local_only_ends_connections_from_outside`); the admin guide says
so and names the web-server-or-tunnel case.

## 11.3 The terminal's windows

The M4 and M5 test findings still open: #72 (questions shown in the main window rather than the
one in use), #73 (lines and counts that go stale), #74 (things that move or hide under the
pointer), #75 (the player, chat and the guest menu), #7 (a transition skipped on resize), and
what is left of #26 (the board list's export and import, a modal key-change warning).

*Part done 2026-12-15:* #72 (questions open over the window they are about, which is kept in
front; tried on Xvfb with kwin), #7 (the old screen is stretched to the new size), #26 (Export…
and Import… on the board list; the key-change warning was already modal, and Connect again after
a dropped line was tried in the window). Two leftover "call"s became "visit". #73 to #75 are being
checked against the GTK4 terminal, as most were found before it.

*#73 to #75 done 2026-12-15.* A helper checked all 19 points against the GTK4 terminal: 5 were
fixed already (74a, b, d, e, and two of 74f's three), and the other 14 are fixed now. Protocol
**1.2** begins here (`TransferNews::UploadDecided`, sent only to 1.2 terminals); #121 and #22
add theirs to the same minor version. Library changes in the store bump the accounts version,
so open Files windows get the list again when it changed.

## 11.4 The network

- #20: a board with a certificate valid for its name (Let's Encrypt and the like) is checked
  the usual way, so a renewed certificate with a new key does not warn; pinning stays for
  boards with their own key (D-08).
- #22: screens cached across visits, so a terminal does not fetch a screen it already holds.

*#20 done 2026-12-15:* the terminal checks a certificate by name first, against the computer's
own authorities (`rustls-platform-verifier`; no second crypto library), and pins only when that
fails. A board once checked by name must stay so: one that later can't show a valid certificate
is refused before anything is sent, not learned afresh. The board list says "checked by name";
the terminal package recommends `ca-certificates`. Test
`a_certificate_valid_for_the_name_is_not_pinned`, with an authority of the test's own.

*#22 done 2026-12-15:* not the terminal listing what it holds (its cache is shared by every
board, so that would tell one board about others), but the board remembering, while open, the
`Persistent` screens each member was sent (512 each) and naming them with `ShowCached`; a
terminal that lost one asks `GetScreen` (protocol 1.2). Test
`persistent_screens_come_from_the_cache_on_a_later_visit`.

## 11.5 Sounds on screens (#121)

The terminal plays a screen's `Sound` items (with `repeat`) through GStreamer, like the video
player; `PlaySound` reaches the terminal and plays; a setting turns sounds off; the builder's
Files tab looks at a sound when it is added. `screen-format.md` §6.7, Try it and the guides
stop saying sounds aren't played.

*Done 2026-12-15:* `thea-term/src/sounds.rs` plays from memory (playbin with an app source,
sound only), at most eight at once, a screen's sounds kept going while the same screen is drawn
again (same title) and stopped by another; a bus watch loops `repeat` sounds by seeking to the
start. The board resolves each `PlaySound` to one of the screen's assets (`Resolution.sounds`)
and sends `PlaySound { hash }` to 1.2 terminals. The Files tab's look at sounds was already done
in M10 (8d16703); the screen check now looks too. Try it in the builder still only says what a
step would play: sound in the builder would need GStreamer there.

## 11.6 Smaller things

- #2 named fill patterns: a bitmap of our own for each name.
  *Done:* 25 patterns with plain names in `thea-screen/src/patterns.rs`, checked by name; the
  numbered and 16-color sets dropped (FOR-YOU).
- #5 the unmaintained `ttf-parser`: check whether cosmic-text has moved on; if not, say why the
  warning stays (board fonts are refused, #122).
- #62 commands an admin will look for: whatever `thea-conf` and `thea-admin` still lack after
  M6 to M10.
  *Done:* listing and removing members were there; removing a forum (refused while it has
  libraries, which would cascade), a chat room, a template (the board's own four stay) and a
  flag (from everyone; never `admin`) added to both tools, sharing `thea_server::remove_areas`.
- #76 a photo's camera data: offer to strip it when uploading.
  *Done:* `thea-term/src/camera.rs` takes EXIF, XMP, IPTC and comments out of JPEG, PNG and WebP
  without encoding again (a JPEG keeps its orientation); the terminal sends a copy kept beside
  its queue. The admin asked for a board-wide switch to keep them, with members warned
  (`files.keep_camera_notes`, `LibraryInfo.keeps_camera_notes`).
- #117 the builder's small things from the M10 test.

## 11.6b Music in the libraries (D-103)

Asked for by the admin during M11.

1. **Store**: migration 0033: `files.music` (the `media` column's check allows only pictures and
   videos, and `files` can't be rebuilt safely); `music_bytes` in the allowance tables and `music`
   in `media_charges` (rebuilt as 0032 did).
2. **Board**: `media::kind` knows music; its cover (the embedded picture, read with a pure-Rust
   tag reader, no `ffmpeg`) becomes the thumbnail, and its length the duration;
   `MediaKind::Music` only to 1.2 terminals; streaming music charges `music_bytes`.
3. **Terminal**: the music bar in the Files window with its queue (Play, Play all, next, previous, seek, volume,
   tags from GStreamer, the cover); music tiles and covers in galleries.
4. **Admin**: "Music streamed" in templates (`thea-conf`, `thea-admin`), `user.left.music_bytes`
   in conditions, the starter templates, the guides.

Done 2026-12-15 (#123): the player is a bar in the Files window (see FOR-YOU); covers and
lengths are read with `lofty`; checked on a test board with an MP3 that has a cover and an Ogg
file that has none.

## 11.6c Star ratings (D-105, #124)

Asked for by the admin during M11, priority high.

1. **Store**: migration 0034, `file_ratings(file_id, user_id, stars, at)`, one row per member
   and file; the average and count read with the file.
2. **Board**: `FileAsk::Rate { file, stars }` (0 takes a rating back), refused for guests,
   for the uploader and for files that are not pictures, videos or music; `FileInfo` carries
   the average, the count and the member's own stars.
3. **Terminal**: stars in the details, the viewer and the music bar; a **Rating** column; stars
   on gallery tiles.
4. **Admin**: `thea-admin file ratings` and `file clear-ratings`; the guides.

Done 2026-12-15 (#124). Weighted by stars at the admin's word the same evening (Σ stars² ÷
Σ stars). Ratings travel in tenths of a star, so `FileInfo` keeps `Eq`.

## 11.6d Icon buttons (D-106, #125)

Asked for by the admin during M11.

1. **Icons**: a shared set of symbolic icons drawn for TheaBBS, built into each program, used
   where the icon theme has no fitting standard one; they follow light and dark.
2. **Terminal**: every button of its own windows square and icon-only, with a tooltip and an
   accessible name; bars on as few rows as fit; question boxes show an icon beside the word.
3. **thea-conf** and **thea-build** the same way.
4. **Guides**: say the buttons show icons and the bold names are their tooltips.

Done 2026-12-15 (#125), by four agents in parallel worktrees (the terminal in two halves,
thea-conf, thea-build) on the shared `thea-icons` crate, then one pass to make the same
action take the same icon everywhere (trash for Delete and Remove, × for Cancel, a no-entry
sign for Reject and Turn away).

## 11.7 The guides and the test session

Both guides brought up to date, then a test session by the most capable model working from
them (D-46); its findings filed as grouped issues and fixed before M11 closes.
