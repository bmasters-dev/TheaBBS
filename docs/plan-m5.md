# RetroBBS M5 work plan: files

Status: **draft** 2026-12-13, written while the sysop was away; the
recommended answers to its questions are taken for now (standing
instruction, `FOR-YOU.md`) and can be changed. Follows `roadmap.md` (M5)
and builds on M4 (`plan-m4.md`). Specs: `content.md` §5 and §7,
`protocol.md` §8, `accounts.md` §5, `data-model.md` §3.7 and §3.9,
`e2e.md` §4, D-15 and D-50.

**M5 is done when**, on this machine with two `retroterm`s against
`retrobbsd`: the sysop puts a folder of files into a library with
`retrobbs-admin`; Ann browses the library, reads a file's description,
sees a picture's thumbnail and a zip's listing, queues three files and
downloads them, and one download, cut off half way by stopping the
board, resumes from where it stopped after she calls again; Bob uploads
a file, which waits as `pending` until the sysop approves it, and then
Ann finds it with Search and in "new files"; a download over Bob's
allowance is refused before it starts, and his allowance is charged only
for what arrived; Ann mails Bob a letter with two attachments, and the
board's attachment folder holds nothing readable; Bob saves them on
another terminal home. Screenshots go to the sysop.

Not in M5: counting **time** (`ISSUES.md` #63, with the rest of
allowances and usage in M6; download bytes and files are counted here,
Q7), the sysop windows and file approval in the terminal (M6: the admin
tool does it here), virus scanning (an add-on hook, M7; M5 leaves the
place for it), credits and file prices (M6).

## 5.1 Libraries and file records

- Migration 0011: `libraries`, `files`, `file_downloads`,
  `library_seen` as in `data-model.md` §3.7, plus `transfer_progress(user,
  file, confirmed)` for "never charged twice" (`protocol.md` §8) and an
  FTS5 table over file name, title and description (for 5.6).
- Each library is a folder; by default under the board folder's
  `files/<name>` (Q1). Read-only libraries (a mounted archive) are
  allowed.
- `retrobbs-admin library create|list|show|set|remove` (conference,
  title, description, folder, writable, who may see, download and
  upload: access expressions as for conferences) and `library scan
  <name>`, which adds the folder's new files as approved with their size,
  date and BLAKE3 hash, and marks missing ones. `file list|show|set|
  remove|approve|pending` for single files.
- File names are checked (`protocol.md` §11): no path separators, no
  `..`, no control characters, at most 255 bytes; a file on disk whose
  name fails is skipped by `scan` with a note.
- The starter board gets one conference's worth: a **Main** library
  with two small files of our own (a text file and a picture), and an
  **Uploads** library, writable, where uploads land.
- Placeholders: `{bbs.files}`, `{user.new.files}`. (`{library.*}`, where
  a screen names a library, moved to 5.2 with `OpenLibraries`.)
- **Done when**: store tests cover the tables, scanning a folder twice
  adds nothing twice, and a file name with `../` is refused.

## 5.2 The Files window

- `OpenLibraries(conference, title)` opens a `Files` slot: libraries on
  the left (with "N new"), files on the right with sort (name, date,
  size, downloads) and a filter box; a details panel with the
  description (rich text), uploader, date, size, downloads, the
  thumbnail and, for archives, the listing (5.5).
- "New since your last visit" per library (`library_seen`, set when the
  caller opens the library) and a board-wide **New files** list.
- Buttons: **Download** (adds to the queue, 5.3), **Preview** for
  pictures (5.5).
  Built without them; each comes with its step. Until then the details
  say when downloading a file is not open to the caller.
- Files with status `pending` are seen only by their uploader and the
  sysop.
- **Done when**: a call test lists, sorts and opens details; under
  Xvfb the window shows a library of the starter board.

## 5.3 Downloads, the queue, and resume

- The `Transfers` slot (single): a queue of downloads and uploads, each
  with its progress, speed and a Cancel; both directions run at once
  (`protocol.md` §8).
- Chunks of up to 60 KiB with their offset, acknowledged; BLAKE3 of the
  whole file compared at the end. The terminal writes into a partial
  file named for the file's ID and hash, and renames it into place when
  the hash matches.
- **Resume**: in the same session after a dropped line (D-12), or on a
  later call: the queue is kept on the terminal, and a partial file
  restarts from its length (checked against the board's record of what
  was confirmed).
- Where files go (Q2): the computer's Downloads folder, a subfolder per
  board; a name that exists already gets " (2)" rather than being
  overwritten.
- **Allowances** (`accounts.md` §5): before a download starts, its size
  is checked against what the caller has left (bytes and files per
  call, day, week, month, ever, from their template), and refused if it
  would not fit. Bytes are charged as they are confirmed; a resumed file
  is never charged twice; a file counts once, at its last byte. This is
  the download half of #63, brought forward from M6 (Q7).
- **Done when**: call tests download a file whole, refuse one over the
  allowance, and resume one cut off half way in a new session, charging
  the bytes once; under Xvfb a queue of three completes.

## 5.4 Uploads

- `Upload(library)` from a screen, or **Upload** in the Files window:
  the terminal picks files (a native file dialog through `rfd`, Q3), and
  asks for a title and a description (the rich text editor).
- Checks before a byte is sent: the caller may upload there, the size is
  under the board's limit (`[files] max_upload`, Q4), and the hash is not
  a file the board already has ("That file is here already, in Main").
- The upload lands in a temporary folder, is checked by hash at the
  end, then moved into the library as `pending` (unless the uploader may
  skip approval: a permission, `files.upload.approved`). The place for a
  virus scan hook is between the hash check and the move (M7).
- `retrobbs-admin file pending` and `file approve <id>`; the uploader
  gets a notice when theirs is approved, as with #61.
- Upload credit (a share of the size added to the download allowance)
  works from the template's percentage.
- **Done when**: a call test uploads, sees `pending`, is approved, and a
  second member then sees and downloads it; a duplicate and an oversize
  upload are refused before sending.
- As built: the limit is `[files] max_upload_mib = 100` (a number, like
  `[mail] max_kib`). Skipping approval goes with `admin.files` for now;
  a `files.upload.approved` permission would add to the fixed permission
  list, so it waits until someone needs it. The upload credit is the
  board setting `[files] upload_credit` (percent, default 0; data-model
  §3.4 makes it a board setting, not a template one), given when the
  sysop approves. Uploads also resume: the board keeps the partial file
  in `files/.incoming`, and a later offer of the same bytes goes on from
  there.

## 5.5 Thumbnails, previews and archive listings

- Pictures (PNG, JPEG, GIF, WebP) get a small thumbnail when scanned or
  uploaded, kept as an asset by hash; **Preview** asks for a larger
  scaled copy, sent like an asset (`protocol.md` §8). Decoding runs with
  size limits (pixels and bytes), so a hostile picture can't eat memory.
- Archive listings for `.zip`, `.tar`, `.tar.gz`, `.tar.xz`, `.tar.zst`,
  `.7z` and `.lha`/`.lzh` (Q5): names, sizes and dates only, nothing
  unpacked to disk, entries capped (10,000) and names cleaned for
  display. Made once and kept with the file.
- **Galleries (D-54)**: a library shows as **Thumbnails** or **Details**.
  The sysop sets each library's default (`library set <name> --view
  thumbnails|details`); the caller switches with a toggle, and the
  terminal remembers their choice per library.
  - Thumbnails: a grid that scrolls, with thumbnails fetched only as they
    come into view (plus a row ahead), Facebook style; a slider sets their
    size (64 to 320 points, 160 at first, remembered). The board makes
    each thumbnail once, at 320 pixels on the long side, so the slider
    never needs a new one. Files that are not pictures show a plain
    tile with their name.
  - Details: the list as now, with the title (or the description's first
    line), size, uploader and the date uploaded.
  - A line above the grid says where you are ("pictures 301–340 of
    1,600").
- **Allowances (D-57)**: viewing a picture counts against `view_files`,
  streaming against `stream_bytes`, downloading against `download_*`
  only. Guests only see file lists: the guest template gets 0 for all
  three, and their gallery is the Details list.
- **The viewer (D-55)**: clicking a thumbnail shows the picture as large
  as the window allows; F11 full screen and back; ← → previous and next;
  Esc back to the gallery; Download under it. The board makes the large
  copy (up to 1600 pixels) on request and keeps it.
- **Videos (D-55)** get thumbnails (one frame, through `ffmpeg` with a
  time limit, at scan or upload; a film tile when the board has no
  `ffmpeg`) and a place in the viewer; they stream there (5.5b).
- **Done when**: tests list each archive kind from a small fixture we
  make ourselves, refuse a zip bomb's listing past the cap, and thumbnail
  a picture; under Xvfb the details panel shows both, and a library of
  a few hundred pictures scrolls as a gallery.

- As built (2026-12-13, four commits): thumbnails and large copies live
  in `files/.media/<hash>`, named by the hash the terminal asks for;
  pictures are decoded within 20,000 px a side and 512 MiB, and encoded
  again (JPEG, or PNG when see-through), which also drops whatever else
  the file carried. BMP is taken too. Video frames come from `ffmpeg`
  with a 30 s limit and protocol and format whitelists, so a concat list
  or playlist named `.mp4` reads nothing else (a test proves the fence
  holds); `[files] video_frames = false` turns this off. The large copy
  is asked for with `FileAsk::View` and charged to `view_files` once a
  call. The Details list gained **By** and **About** (title, or the
  description's first line). The caller's view per library and the
  slider size are kept per board and user in
  `config/galleries/<hash>.prefs`. Archive listings read zip and LHA
  headers in our own code (no unpacking at all, and no dependency that
  the audit flags), tar through gzip, xz or zstd up to 4 GiB, 7z under a
  64 MiB memory limit; a listing that fails is kept with its reason so
  scans don't retry it. Under Xvfb: a 302-picture gallery scrolled and
  resized (which caught an out-of-range crash, fixed with a test), the
  viewer stepped and went to F11 mode, and a zip made by Python listed
  its 32 files. F11 making the window truly full screen needs a desktop
  (FOR-YOU).

## 5.5b Streaming video (D-56)

- The viewer plays a video while it arrives, with play, pause, a time
  bar to seek, volume, and F11 full screen; **Download** keeps the file.
- The terminal plays through GStreamer, fed from the board by ranges of
  bytes (an `appsrc` that asks for what it needs, so seeking asks for a
  new range). The board sends bytes, never converts them; anything the
  caller's computer cannot decode says so and offers Download.
- The board sends ranges on the Transfers channel's footing (chunks,
  confirmations), behind interactive traffic.
- **Done when**: a call test streams ranges of a file and seeks; under
  Xvfb a short video we make ourselves with `ffmpeg` plays, pauses and
  seeks in the viewer.
- **As built**: `retroterm/src/player.rs`. `playbin` reads from an
  `appsrc` in random-access mode; what arrives goes into a sparse cache
  file (unlinked at once on Unix, so a crash leaves nothing), and seeking
  back over it asks nothing of the board. The board's stream follows the
  first gap at or after where the player reads; the terminal confirms
  only up to 8 MiB past that, so a caller who stops early is charged for
  what was near, not the whole file. Pictures come out of an `appsink`
  as RGBA; `RETROTERM_NO_AUDIO=1` sends sound to a `fakesink` (tests).
  Space plays and pauses; going to another file or back to the gallery
  stops the stream. Checked under Xvfb with two ffmpeg clips (1.4 MB and
  12.4 MB, VP8 + Vorbis): plays, pauses, seeks, ends; a 2.5 s look at the
  12.4 MB clip was charged 9.3 MB (the 8 MiB plus the demuxer's buffer),
  and the rest only once it was watched.

## 5.6 Search

- The `Search` slot: one box, results grouped as **Files**, **Forum
  messages**, **Documents** and **Members** (`content.md` §7), each
  filtered by what the caller may see. Files and forum messages use
  FTS5; documents and members are small enough to search directly.
- Choosing a result opens it: the file's details, the topic at that
  message, the document, the member's profile line.
- **Done when**: a call test finds a file by a word of its description,
  a forum message by a word of its body, and not a file in a library
  the caller can't see.
- **As built** (D-58): `retrobbs-store/src/search.rs` (migration 0014
  adds `messages_fts`; the store indexes forum messages itself, through
  `retrobbs-rtext`'s plain text), `retrobbsd/src/session/search.rs`,
  `retroterm/src/search.rs`. Members are searched by handle, location and
  the first line of "about"; never for guests. Documents are read afresh
  for each search, placeholders filled, except those in `[search]
  hide_documents`. Members show their profile line in the results; the
  others open in their own windows, a forum message with its topic
  scrolled to it and marked. Opening a Files window now has the board
  open the first library itself: the terminal used to ask, and its answer
  could replace a library the board had chosen (Search, `Upload`).
  Call tests `search_finds_what_the_caller_may_see_and_opens_it` and
  `guests_search_without_members`.

## 5.7 Mail attachments (D-50, `ISSUES.md` #33)

- In the letter editor, **Attach** adds files (up to the board's limit,
  Q6). Each is encrypted on the sender's computer with its own random
  key (`e2e.md` §4); the encrypted file goes up through the upload path
  of 5.4 into the board's attachment folder; its name, size and key go
  inside the sealed envelope.
- The board stores only `mail_attachments(mail_id, size, hash)` and the
  encrypted bytes; an attachment goes when the last copy of its letter
  goes.
- The reader shows the attachments under the letter; **Save** downloads
  through the queue of 5.3 and decrypts on arrival. Attachment bytes
  count against the sender's mail limits, not the download allowance.
- **Done when**: a call test sends a letter with two attachments and the
  attachment folder holds nothing but ciphertext; under Xvfb Bob saves
  them on a fresh terminal home and they match.
- **As built** (D-59): `retrobbs-e2e/src/attachment.rs` seals each file
  with its own age hybrid identity (the identity string is the key) and
  hashes the sealed bytes with BLAKE3; `Letter.attachments` carries name,
  size, hash and key. Migration 0015 adds `mail_attachments(id, mail_id,
  size, hash)` and `attachment_uploads` (finished uploads waiting for
  their letter). The terminal seals into a private temp folder, uploads
  with `TransferAsk::Upload { attachment: true }` (no sysop check, no
  library; the board answers `Attached { hash }`), then sends
  `MailAsk::Send { attachments }`, which the board accepts only for
  uploads of that caller that finished. Files live in the board's
  `attachments/` folder named by hash, and go when no letter uses them.
  **Save** downloads attachment `-id` through the Transfers queue,
  without charge, and opens it on arrival into the downloads folder;
  attachments are never kept in the saved queue, since they hold keys.
  Tests: store `tests/attachments.rs`, call test
  `letters_bring_sealed_attachments_the_board_cannot_read`, and the
  terminal's `mail_attachments_are_opened_on_arrival_and_never_kept_in_the_queue`.

## 5.8 Starter board and the end of M5

- The starter board's Files screen works end to end; the library tiles
  open; the main menu's "Files" tile counts new files.
- Then, as after M4 (D-46): the guides brought up to date, a test
  session working only from them, and its fixes before M6.

## Questions (recommendations taken for now; the sysop may change them)

- **Q1 Where libraries live.** Recommended: `files/<library>` inside the
  board folder by default, any folder by `library set --folder`.
- **Q2 Where downloads go.** Recommended: the Downloads folder, in a
  subfolder per board ("Downloads/Castle BBS"), never overwriting.
- **Q3 Choosing files to upload.** Recommended: the desktop's own file
  dialog (`rfd`, through the XDG portal on KDE), with drag and drop onto
  the Transfers window as well.
- **Q4 Upload size limit.** Recommended: `[files] max_upload = "100
  MiB"` by default, per board.
- **Q5 Archive kinds.** Recommended: all seven listed, each through a
  maintained Rust crate that passes `cargo audit`; any that doesn't is
  dropped and noted in `ISSUES.md`.
- **Q6 Attachments per letter.** Recommended: up to 10 files and 25 MiB
  together, set in `[mail]`.
- **Q7 Download allowances in M5, not M6.** The roadmap puts allowances
  and usage in M6, but `protocol.md` §8 has the transfer itself check
  and charge them (refuse before starting, charge confirmed bytes once).
  Recommended: build that download half in M5 with the transfers, so the
  transfer code is written once; time limits, ratios, carry-over and the
  sysop's view stay in M6.

## Order

5.1 → 5.2 → 5.3 → 5.4 → 5.5 → 5.5b → 5.6 → 5.7 → 5.8, then 5.9 (added). Attachments come after
the transfer code they stand on, and before the end of M5 (D-50).

## Added: statistics for the sysop (D-60, asked 2026-12-13)

- `retrobbs-admin stats`, `stats user <handle>`, `stats file <library>
  <name>`: views, streams and downloads, counted once per member, file
  and day, from the charges the allowances already record. The counting is
  `retrobbsd::stats`, ready for the M6 Statistics window.
- The starter house rules tell members the sysop can see what they
  download and watch.
- **As built**: `retrobbs-store/src/stats.rs` (`file_use`), migration 0016
  (indexes), `retrobbsd/src/stats.rs` (with unit tests for the counting
  and the board's days), `retrobbs-admin/src/stats.rs`; store test
  `tests/stats.rs`.

## 5.9 Upload moderation and earned credit (D-61, asked 2026-12-13)

- Upload credit is earned per different downloading member (percent of
  the size, capped per file), only after approval.
- Moderators check pending uploads in the Files window (free to fetch,
  view and play), see look-alikes, and approve (with an optional bonus)
  or reject with a reason; the uploader hears by mail. The admin tool
  gets `file approve --bonus` and `file reject --reason`.
- **Done when**: a call test has a moderator list, check (free), approve
  with a bonus and reject an upload, and the uploader reads both letters;
  a store test shows credit once per member up to the cap and never for
  the uploader's own downloads.
- **As built**: migration 0017 (`files.look`, `upload_credits`);
  `Store::{approve_file, reject_file, earn_credit, credits_earned}`;
  `retrobbsd::files::{approve, reject, looks_like, waiting}` shared by
  the board and the admin tool; `media::look_of` (a 64-bit difference
  hash, alike within 10 bits); `session/moderate.rs`; board-written mail
  now also goes out at login and when accounts change, to members with
  keys. Tests: store `tests/moderation.rs`, `media` unit test, call test
  `moderators_check_approve_and_reject_uploads`.
- **Then (D-62)**: the sysop can switch moderation off per library
  (`library set --moderated no`, migration 0018 `libraries.moderated`)
  and trust members with the flag `trusted_uploader`; `LibraryInfo`
  gains `straight_in` so the upload dialog says which applies. Call test
  `unmoderated_libraries_and_trusted_members_skip_moderation`.
