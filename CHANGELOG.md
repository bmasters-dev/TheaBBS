# Changelog

What changed in each TheaBBS release. Versions are `0.MILESTONE.FIX` while TheaBBS is alpha
(decision D-77): 0.6.0 is the end of milestone M6, 0.6.1 a fix to it, 0.7.0 the end of M7.
The newest is first. While a version is being made, its notes collect under **Unreleased**.

## [Unreleased]

### Added

- **TheaBBS's own add-ons** (D-120), made from `addons/LIST.md` and listed in
  `addons/README.md`, ready-built on the new **TheaBBS add-ons** release on GitHub. They carry
  their release date as their version. So far: **Lucky Draw** (members buy tickets with
  credits, and each night one ticket wins the whole pot), **Strongbox** (turn three dials to
  find the combination; every try feeds the box, and whoever opens it takes everything),
  **Leaderboards** (who posts, uploads, visits and chats most, and the most-fetched files, by
  month and for all time), **In Between** (two cards are dealt; stake credits that the third
  falls between them), **Go Words** (type a word such as `home` or `home.com` to go straight
  to the screen the admin linked it to) and **Frontiers** (two to four members take turns
  claiming the regions of a map, live or a turn a day, with a lobby and "your turn" notices).
- **The Cloud Nine demo has Go Words**: a box under the main menu's tiles; try `chat`, `daily`
  or `home.com`.

### Fixed

- **The SDK's `line()` drew nothing**: it wrote a line's pen as `Some(Pen(...))`, which the
  board refuses, so the add-on's whole screen failed to show. It writes `Pen(...)` now, and a
  test runs every SDK drawing helper through the board's own screen check.
- **`addon install` and `addon check` find a project built in a cargo workspace**: they looked
  only in the project's own `target/` folder, so an add-on inside `addons/` seemed not built.

## [0.13.1] - 2026-12-18

### Security

- **The add-on engine is wasmtime 51.0.2**, which fixes RUSTSEC-2026-0691, -0692 and -0693
  (a guest add-on could make the board panic or, with the Winch compiler, corrupt memory).

## [0.13.0] - 2026-12-18

### Added

- **Add-on boxes** (D-119, protocol 1.5): `AddOn(rect, name, args)` on a screen runs an
  add-on's window live in a box there, so a game is played right on the screen. It opens
  when the member comes to the screen and closes when they leave; a button on it takes it
  out into a window of its own that stays open. The screen builder has an **Add-on box**
  tool. Add-ons need no change.

### Changed

- **The pretend board holds an add-on to its `addon.toml`**: in `cargo test`, a call that
  needs a capability the add-on doesn't ask for fails the test and names the capability to
  add, as a board would refuse the add-on, and only the flags it lists may be set. Before,
  only `thea-admin addon check` found that.
- **Kinder words from `addon check` and `addon install`**: "This add-on uses users.credits,
  which its addon.toml does not ask for", not "This add-on: it uses …". A new project's
  window says "Clicked once." rather than "Clicked 1 times."
- **`screen check` reports a button or field that is off the screen**: one wholly outside
  the screen's canvas, which nobody can see or click, was passed as fine.
- **"+1 credit from …"**: an add-on's credit notice said "+1 credits".
- **The starter News no longer says file libraries open soon**: they are open,
  and it now points members to **Files**.
- **The Cloud Nine demo has all the sample games**: its Games corner now has Five Tricks and
  Daily Code beside Trivia and the poll, and Greeter welcomes anyone who joins. Daily Code
  has a screen of its own, where it plays in an add-on box beside how to play it.
- **The Cloud Nine demo has starter bookmarks**: Favorites and Read and listen, which every
  member, Visitor included, starts with, so the bookmarks sidebar shows what it is for.

## [0.12.0] - 2026-12-18

### Added

- **Pictures and sounds in add-on windows** (M12, add-on interface 1.1, #149): an add-on's
  package may carry `img/` and `sound/` folders. Its windows show its own pictures (`Image`
  items, image backgrounds, `ImageButton` cards, button icons), and `ui.play-sound` plays one
  of its sounds for a member. The terminal fetches and caches them by hash, like a screen's.
  Add-ons built against interface 1.0 load and run unchanged.
- **The `theabbs-addon` crate** (M12): add-ons in plain Rust. One `Addon` trait, a hook per
  Cargo feature (`window`, `values`, `generator`, `form-handler`, `events`, `scheduled`),
  the board's calls as modules (`storage` keeps any `serde` value), a small screen builder,
  and `export!`. Built for the computer, the same add-on runs on a pretend board in
  `cargo test`, which a test drives (members, visits, clicks, keys, time, events, jobs) and
  inspects (the screen shown, sounds, credits, flags, mail, notices, notes, logs).
- **`thea-admin addon new`, `addon check` and `addon pack`** (M12): `addon new <name>
  [<hook> ...]` starts a Rust project for an add-on that builds and passes its own test on
  the pretend board; `addon check` says in plain words what a board would make of one (what
  is wrong, what it uses, what it asks for and never uses); `addon pack` makes the
  `.theaaddon` file to share. `addon install`, `check` and `pack` take a built project's
  folder as it is.
- **Three new sample add-ons** (M12), installed with a new board and off until the admin
  grants them: **Five Tricks** (`tricks`), a card game for two to four with a pot of credits,
  played with the board's own cards, with its own felt, chip and sounds; **Daily Code**
  (`daily_code`), a four-digit lock with a new code each day at midnight (a scheduled job),
  clues after each try, scores and streaks, played with buttons or the keyboard; and
  **Greeter** (`greeter`), which has no window and welcomes new members with a letter,
  credits and a flag, and members back after a long time away.
- **Bookmarks** (D-118, protocol 1.4): members keep bookmarks on each board, in a sidebar on
  the left of the terminal's main window, in categories they make, accordion style. A screen
  (Ctrl+D), a forum, a topic, one forum message, a file library, a file, a document or a
  chat room can be bookmarked, and opens where it was. Bookmarks are dragged between
  categories and into order, renamed and removed; the board keeps them under the account,
  so they follow the member to any computer and each board has its own. Ctrl+B shows or
  hides the sidebar, and **Terminal → Bookmarks sidebar** puts it beside the screen, over
  it, or hidden until the pointer reaches the window's left edge. The admin sets the
  starter bookmarks new members begin with, in `thea-conf` (Members, **Starter
  bookmarks…**) or with `thea-admin bookmarks starter`. Screens' `Bookmark` and `Bookmarks`
  actions now work.
- **Animated pictures play** (GIF, PNG and WebP): on screens, in add-on windows, as
  backgrounds and on picture buttons, over and over, as web browsers play them. Each
  picture's new **Animation** setting in the screen builder (`animate: Hover` in the screen
  file) can make it play only while the pointer is over it. A desktop with animations
  turned off keeps them still. They are decoded a frame at a time, so a long animation
  costs one frame of memory, and still pictures are now scaled once and kept, so a screen
  that is drawn again for each frame stays light. Before this, only the first frame
  showed, though the screen format said GIFs were animated.
- **Pictures dragged from a web browser into the screen builder**: drop a picture from
  Firefox, Brave, Chrome and the like onto the canvas, and the builder fetches it, checks
  it is a picture, adds it to the screen's files named after its address, and puts it where
  it fell, as a file from the file manager. A picture that is also a link comes in as the
  picture, not the page it links to; `data:` pictures and pictures other programs hand over
  as themselves work too.

### Changed

- **The sample add-ons use `theabbs-addon`** (M12): hello, poll, trivia and the board's test
  add-on are written on the new crate, each with its own test on the pretend board; the bare
  `thea-addon-sdk` is gone. What they keep in their notes reads the same as before.
- **The *Writing add-ons* guide is rewritten** (M12) for `theabbs-addon`: setting up with
  `addon new`, the hooks as features, the screen builder, pictures and sounds, testing on the
  pretend board, and trying and packing an add-on with `thea-admin`.
- **A perpetual alpha, as is** (D-117): TheaBBS stays at `0.x` with no 1.0, and is offered
  without support; the README, CONTRIBUTING.md and SECURITY.md say so, and that forks are
  welcome. The planned plumbing for others' payment, age and legal add-ons is dropped.

### Fixed

- **Add-on windows no longer drop quick clicks and keys** (#150): a click or key made just
  before the window's next screen arrived (games redraw every second) was lost, and counted
  against the visit as a message that made no sense; enough of them ended it. Input on the
  window's last few screens now counts, and older input is let go quietly.
- **"database is locked" now and then** (#147): every database transaction takes the write
  lock as it starts, so one that read first and wrote later waits for another writer instead
  of failing.
- **An add-on that keeps running away no longer costs memory each restart** (#146, S26): its
  compiled code is kept and reused instead of compiled again.

## [0.11.1] - 2026-12-17

Fixes to 0.11.0 (D-111), found by following the install steps on a fresh Debian 13, each
program's own icon (D-112), video boxes on screens (D-113) and checking for updates from the
apps (D-114).

### Added

- **Videos on screens** (D-113, protocol 1.3): a `Video` item plays a video from one of the
  board's file libraries in a box on a screen. The screen carries only its name and a poster
  picture the admin chooses; the video streams when played, as in Files, and counts against
  the member's streaming allowance. A bar along the bottom plays, pauses, seeks and mutes;
  `autoplay`, `repeat`, `muted` and `no_controls` change how it starts. The screen builder's
  toolbox has a **Video** tool. Older terminals are sent the poster as a picture.

- **Check for updates** (D-114): the terminal's new **Help** menu, and the main menu (☰) of
  TheaBBS Configuration and the screen builder, ask GitHub for a newer TheaBBS when chosen and
  show what's new. **Update** downloads its packages, checks them against GitHub's checksums,
  installs them with the system's installer (asking for the password), and offers **Reopen
  now**. Never in the background; off on a walled-garden board. What's new in TheaBBS
  Configuration moved into the same menu.

### Changed

- **No package source** (D-115): TheaBBS installs from the release page and updates with
  **Check for updates**; the signed apt source on GitHub Pages, its key and `install.sh`,
  which were waiting for that key, are dropped. `sudo theabbs-setup --undo-update` now finds
  the version before in what **Check for updates** kept of it, and **Check for updates**
  doesn't offer a version an undo took away.

### Fixed

- **`thea-admin` opens the packaged board** without `--config`: it found the board through
  `/etc/theabbs/thea-server.toml` but looked for the database beside that link, and failed with
  "Permission denied".
- **TheaBBS Configuration says what's missing** when no board opens: run `sudo theabbs-setup`,
  sign out and in again after it, or join the `theabbs` group; or open a board folder such as
  the Cloud Nine demo's. It used to give the source folder's commands. `thea-admin` says how to
  join the group when the board keeps it out.
- **Each program has its own icon** (D-112): Thea on the program's own color with a badge (a
  gear for the admin app, a pencil for the screen builder, a power sign for the board, an eye
  for the viewer), so the menu and the panel tell them apart. The terminal keeps the plain one.
- **Seeking in a video lands where you click.** It snapped to the nearest key frame, which in
  a short clip can be ten seconds away.
- **The README's install steps** say there are two packages, that signing out and in after the
  setup matters, and how to open the demo in the admin app.

## [0.11.0] - 2026-12-16

Milestones M8 to M11 (D-108): Debian packages, the board window, the screen builder and many
loose ends, plus the Cloud Nine demo board. Versions 0.8 to 0.10 were never released.

### Added

- **The Cloud Nine demo board** (`demo/cloud-nine/`, D-108): a showcase board in clouds, torn
  paper and glossy 2007 glass, with every screen restyled and every feature filled: 35 made-up
  members, six forums of threads, picture, song, video and document libraries with ratings,
  chat history, a poll and trivia scores, reports for the admin and six months of activity.
  `demo/cloud-nine/build.sh` makes it; `thea-demo` (a new program for this only) fills a fresh
  board. The art, songs and videos were made with Flux, ACE-Step and Wan; the scripts that made
  them are kept beside it. Screenshots of all of it are in `screenshots/`.
- **Full screen** (D-109): **Window → Full screen** (F11) gives the whole display to the board's
  screen, with no menu bar or status bar. F11 can no longer be a button key.
- **Icon buttons** (#125, D-106): the buttons of the terminal's own windows, `thea-conf` and the
  screen builder are small squares with an icon; resting the pointer on one shows its name, what
  it does and its shortcut, and screen readers say the name. Bars take fewer rows. Boxes that
  ask before something hard to undo keep their words, with an icon beside each. The icons
  follow the desktop's light or dark look; where the icon theme has a fitting one it is used,
  and 55 more are drawn for TheaBBS and built into the programs (`thea-icons`).
- **Star ratings** (#124, D-105): members give pictures, videos and songs 1 to 5 stars from the
  details, the viewer or the music bar; files show their rating and how many rated them, with a
  **Rating** column to sort by. Ratings are weighted by their stars, so a few 1-star ratings can't
  sink a file most members like. `thea-admin file ratings` and `file clear-ratings`.
- **Music** (#123, D-103): songs in the libraries play in a music bar along the bottom of the
  Files window, with **Play all**, **Add to queue**, a queue, the song's cover (from its tags,
  as its thumbnail) and its title and artist. Music counts against its own allowance,
  `music_bytes`, not the video one. The next `thea-admin library scan` finds songs already in a
  library.
- **Camera notes left out of uploads** (#76): **Send a file** offers to leave out the notes a
  camera writes into a photo (where and when it was taken), ticked by default; the picture is
  copied, not encoded again. An admin can keep them board-wide (`thea-admin camera-notes keep`,
  or **Board → Uploads** in `thea-conf`); members are then warned before sending one.
- **Removing forums, chat rooms, templates and flags** (#62): `thea-admin forum|room|template|flag
  remove` and **Remove…** in `thea-conf`, each saying first what goes with it.
- **Fill patterns** (#2): 25 named two-color patterns of our own (`dots-25`, `bricks`, `waves`,
  `hearts`…) in place of numbered sets that were never drawn; an unknown name is a problem when
  the screen is checked.
- **Sounds** (#121): the terminal plays a screen's sounds (once, or looping with **Over and
  over**) and the sounds of **Play a sound** steps, through GStreamer; **Terminal → Play sounds**
  turns them off. A file in `snd/` that isn't really a sound is a problem when a screen is checked.
- **Screens kept between visits** (#22): a screen marked `cache: Persistent` is shown from the
  terminal's cache on later visits instead of being sent again (protocol 1.2).
- **Certificates checked by name** (#20, D-08): a board with a certificate for its name from an
  authority the computer trusts (Let's Encrypt and the like) is checked the usual way, not pinned,
  so a renewal with a new key doesn't warn; the board list says "checked by name". Such a board
  that later can't show a valid certificate is refused rather than learned afresh.
- **Export and import the board list** (#26): Export… saves the names and addresses in a
  `.theaboards` file to give a friend, never sign-ins or keys; Import… adds the boards that aren't
  on the list yet.
- **Update notices** (M9, D-90): when a newer TheaBBS is installed while the board is open, the
  board says, once, to close it and open it again: in its window, to admins signed in, in the
  activity log, and as a bar in `thea-conf`. TheaBBS never looks for updates itself.
- **What's new** (M9): `thea-conf` carries the changelog of its own version. The first time
  it opens after an update it shows what changed since the version you had, once; the
  **What's new** button shows this version's changes again.
- **Undoing an update** (M9): before an update the package notes its backup with the version
  it was taken from. If the new version can't open the board, TheaBBS Board's window says so
  and names `sudo theabbs-setup --undo-update`, which puts the earlier version back (both
  packages), restores that backup, and keeps the failed version from being installed again.
  From the source folder, the launcher names the newest backup and `thea-admin restore`.
- **Screens for screen readers** (M10, D-95): buttons take a `label` (what a screen reader says;
  a captioned button is read by its caption) and pictures an `alt` (`""` for decoration); buttons
  and fields take `tab`, their place in the Tab order, which the terminal follows.
- **The screen builder, under way** (M10, D-91): `thea-build` (**TheaBBS Screen Builder**,
  and **Screen builder** and **Edit** in `thea-conf`) opens a board's screens and makes new
  ones as drafts members don't see, draws them at any zoom with a grid, and lists their items.
  On the picture: select by clicking or with a rubber band, drag to move, eight grab handles to
  resize, snapping to the grid, other items and guides dragged out of the rulers, arrow keys to
  nudge, Delete, Tab through items, and the middle button to pan. A toolbox makes every kind of
  item (drag out a box, click, or drag the tool onto the canvas); text is typed in place and
  double-clicked to change; pictures and sounds dropped from the file manager join the screen;
  a Files tab lists, adds, replaces and removes them. The toolbox is square icon buttons with
  each tool's name and use in its tooltip. **Snap boxes** (the admin's idea) are drawn on the
  canvas, split into columns and rows, and say what they hold; buttons, pictures and text
  dropped in snap into their cells, and move and resize with the box. Any screen can be saved as
  a **layout** in `screen-layouts/`, and new screens start from one of the board's or from four
  built in (Menu, Gallery, Form, Welcome). The docks beside the canvas resize, and the builder
  remembers them and its window size. An Arrange menu (also on a right-click) cuts, copies,
  pastes and duplicates (pictures and sounds come along to another screen), lines up, spreads,
  sizes, centers and orders items; a history list goes back or forward to any step. The Selected panel changes every
  setting of what's selected (several items at once where they share one), with color pickers,
  the screen's pictures, button actions and conditions checked as you type, and the item as
  screen format for the rest. Items are dragged to a new place in the list or into a condition
  group, groups fold away, and an eye and a lock hide an item on the builder's canvas or keep the
  mouse off it. With nothing selected, the panel changes the screen's own settings. Points of
  lines, polygons, curves and arcs have handles of their own (double-click adds or removes one),
  gaps to the neighbors show while dragging, space+drag pans, and the rulers stay in view. Changes save by themselves, with undo and redo. **Publish** checks a draft
  against the board and puts it live in one step; the last 20 versions of each screen are kept
  in `screen-history/`, listed with what changed and a picture, and any can be put back as a
  draft. A draft can be published at a set time (by the board, while it's open; a time missed
  while it was closed is caught up when it opens) or thrown away. The activity log has a new
  kind, **screen**, for these. **See it as** draws a screen as a visitor, a member of
  any template, a named member or the admin would see it, with what they don't see faded;
  **Try it** shows the screen clean, as members see it (no grid, snap boxes, guides, rulers or
  faded items), and makes its buttons work (going to other screens and back, setting flags).
  A hotspot dropped on a full snap-box cell covers what is there instead of moving on.
  **Choose…** beside a button's **What it does** picks its steps from lists in plain words
  ("Open another screen", "Ask yes or no first", "Set a flag"…), the board's screens, flags,
  forums, rooms, documents, add-ons and sounds offered for each; the look fields are now
  **Look when pointed at** and **Look when pressed**. The looks, **Kind of field** and a
  condition's **Shown when** have a **Choose…** of their own: looks and field kinds from a list,
  conditions built from tests (a flag, a fact, a value compared) and read back in words. A
  screen's **Menu bar** and **Timers** have one as well: the menus as an indented list to add
  menus, items, lines, submenus and "only when" groups to, and timers in words.
  One builder is open per board (a second start brings it forward); it notices screens
  changed by hand and drafts the board published at their set time, asks before publishing
  over a screen changed by hand, keeps that one in the history, and offers the last good
  version of a screen that is damaged.
  The starter main menu's tiles have words for screen readers, so it can be published from
  the builder; the screen reader check names each button by its tip, offers **Use its tip**,
  checks again as you work and follows the screen you open; hotspots have a faint outline.
  The board's check (Publish, `screen check`, thea-conf) reports a button that sets a flag
  that doesn't exist or that screens may not set, or applies a template screens may not apply;
  the log's advice names `--screen-settable`. `PlaySound` no longer stops a button's other
  steps (the terminal plays no sounds yet).
  In **Items** a condition group's empty else has a row to drag items onto.
  Fixes from the end-of-M10 test (#116): a plain click in **Items** selects one row; **Same
  size** goes by the first picked; typing goes where you click; number boxes take digits only
  and the wheel scrolls the panel past them; the right dock no longer widens itself; **New
  screen…** makes names lower case and says so, and refuses one too long; the Condition tool
  checks the condition first; Ctrl+A and Tab take faded items; a line goes the way it's
  dragged.
  The **Files** tab looks at a sound before taking it, refuses fonts (a screen's own fonts
  aren't drawn yet), and puts a dropped picture on the grid and on the canvas; a tool placed by
  a click near the edge stays on the canvas.
  **Delete the screen…** takes a screen off the board after asking, naming the screens that
  lead to it; the screens the board needs can't be deleted, and the published versions are
  kept, so a deleted screen can be put back.
  A **screen reader check** lists buttons and fields without words and pictures without alt
  text (publishing waits until there are none) and text hard to read; the Tab order shows as
  numbers on the canvas and is set by clicking the items in turn.
- **`thea-admin screen pack`, `screen unpack` and `screen check`** (M10): a screen turns into one
  file or a folder in place, and every screen (or one) is checked against the board.
- **Debian packages, under way** (M8, D-86): `scripts/build-debs.sh` makes `theabbs` (the
  board, which runs in a sandbox only while its window, **TheaBBS Board**, is open: nothing
  starts with the computer (D-89); with `thea-conf`, `thea-admin` and `sudo
  theabbs-setup` to make the board or move one in with `--from`) and `theabbs-terminal`
  (which adds the package source itself, so a downloaded `.deb` keeps itself up to date,
  D-87), a one-line `install.sh`, and `scripts/apt-repo.sh` a signed package source for GitHub Pages, which
  `scripts/release.sh publish` now updates. The admin and terminal guides have install
  chapters. Not published yet.

### Changed

- **Installing** (D-110): the Debian packages install from the release page with
  `sudo apt install ./theabbs-terminal_0.11.0_amd64.deb` (and `./theabbs_0.11.0_amd64.deb` for a
  board). Until the release key exists they carry no package source, so a newer version is
  installed the same way. amd64 only for now. The README's Install section says how, and
  each release carries the Cloud Nine demo board, ready to open.
- **Screen margins** (D-109): when the window's shape differs from the screen, a picture
  background carries its own edge colors out into the margins, instead of being drawn again
  at another size behind the screen.
- **Wrong sign-in tries** (#128): five wrong passwords or codes lock a username only from the
  address that tried them, so a stranger can no longer lock a member or the admin out by name;
  twenty from one address, over any usernames, stop that address. Locks are kept in the
  database (migration 0035), last across a restart, show in `thea-admin user show`, and
  `thea-admin user unlock` lifts them. The activity log notes each lock as it starts, wrong
  two-step codes, temporary passwords, two-step turned off and the two-step rule changed.
- **A remembered board key is never replaced without the red warning** (#126), even by a
  certificate valid for the board's name; trusting the new key moves the board to being
  checked by name.
- **Search never shows the admin notes** (#127), on any board.
- **Lines and counts that kept old values** (#73): an upload's Transfers line changes when the
  admin approves or takes it away (protocol 1.2); a file's download count after downloading it;
  a forum's and a topic's "new" after reading through Search or opening the topic; the Mail
  screen's "N new letters" when mail comes or is read; a Files window hears of libraries made,
  changed or removed; Who's online says "moving files" only while a file moves; `locked gray`
  and `hide` redraw open screens at once.
- **Smaller points** (#74, #75): the board list no longer moves when a notice appears; a video
  tile's word sits below its play badge; a seek while paused shows the new picture at once; the
  sound level stays from one video to the next; a chat line refused for coming too fast goes back
  in the box; guests see no new-file count and gray Mail and Chat tiles ("for members").
- Questions such as "Not sent yet" open over the window they are about (Mail, when Mail asks),
  which stays in front, instead of over the main window (#72). A transition carries on when the
  window changes size while it plays (#7).
- **Local-only ends outside connections** (#27): switching the board to `access local` ends the
  connections from outside its own network at once, telling each member why; before, they stayed
  until they left.
- A board notices a screen replaced by an older file of the same name and size (as when a
  version is put back), not only newer files.
- The launcher (`TheaBBS.sh`) runs the board in a window of its own that shows its log.
  Closing that window stops the board cleanly and closes every TheaBBS program the launcher
  opened; the menu can be closed and opened again freely, and "Restart" keeps the terminals
  open. `thea-server` now stops cleanly on a hang-up (its window closing), as on Ctrl+C.
- Jobs run only inside the running board. **Run now** in `thea-conf` and `thea-admin job
  run` ask the board to run the job (built-in jobs included), and are refused while the board
  is stopped, instead of running it themselves.
- Every program makes new files readable and writable by their group and closed to others
  (umask 007). A board's private files (the database, keys, backups) stay their owner's
  alone, except in a board folder shared with a group (set-group-ID, as the packaged board
  in `/var/lib/theabbs`), where the group, the board's admins, shares them.
- `thea-conf` opens the packaged board in `/var/lib/theabbs` when no other board is named or
  remembered.

### Fixed

- **What the end-of-M11 test found** (#129–#145; report in `docs/tests/m11-guide-test.md`):
  - *Builder*: publishing at a set time runs the same checks as **Publish** (a screen with
    problems stays a draft); **See it as** and **Try it** treat `session.` facts, overlapping
    buttons and placeholders as the terminal does; the Files tab is in undo; locked items stay
    out of Select all and Delete; snap boxes keep their cells when resized; a kept screen with
    the clock is kept once, not every minute; the Selected panel fits its dock.
  - *Members*: names that pass for the board's own voice ("Board", "The admin"…) can't be
    joined with; direction marks and invisible characters are taken out of what members write;
    the music allowance stops a song that doesn't fit before it starts, and every play counts,
    with music in the statistics; rating stars stay put; H.264 videos play without blocks; music
    paused for a video plays on; clearer connection errors; the Admin menu goes with the
    session; F3 Mail is gray for guests.
  - *Running a board*: `thea-admin library set <name> --forum <forum>` (and in thea-conf)
    moves a library; every removal on the command line asks first (or `--yes`); removed
    members' uploads say "a former member" (migration 0036); erasing a member no longer
    rewrites other words in the log; the board warns at start about a missing home screen or
    screens folder and a certificate about to run out; the only admin can't be locked out by
    a last day; a missing `tls/key.pem` is named; every template change is in the activity log,
    filed under the member; two backups in one second no longer clash; backups use the
    board's time zone; `join template`.
  - *Add-ons*: one from another author starts afresh, switched off and with nothing of the
    old one's; a page drops a removed add-on's values at once; titles may not pass for the
    board.
  - Guide errors throughout. Leftovers are in #146.
- The builder's small things from the end-of-M10 test (#117): problems name the item in words
  ("the button "Play", step 2 of what it does"); RON errors and choice lists use plain words;
  Publish and its menu are grayed when there is nothing to publish; a run of nudges is one undo
  step, ended by saving; **Replace…** with a file of another kind renames it everywhere it is
  used; the Screens list refreshes when the window comes back; old status messages clear; the
  publish message says whether members can reach the screen yet; the snap probe is centered on
  the click; the guest template isn't offered under **As**.
- Guide errors found by the end-of-M10 test (#118): the screen reader words are **Said by
  screen readers** and **Only decoration**, snap boxes split **Across** and **Down** and fill
  row by row, `--screen-settable`, a backup holds the builder's folders, SVG isn't drawn, and
  more.
- Old words left in the programs (#120): `thea-admin init` and `--help`, minutes per visit,
  the terminal's keys dialog, the starter Chat screen's count (people, not visitors), the
  House rules signature and the Main library's welcome note.
- "Wrong username or password" (and any other error under a form) no longer vanishes a second
  later when an account changes anywhere on the board: the refresh that follows drew the
  screen without the error, thought it had changed and sent it again (#111).

## [0.7.0] - 2026-12-14

Milestone M7, "Add-ons".

### Added

- **The walled garden** (D-84): one switch, off by default (`thea-admin walled-garden on|off`,
  or **Walled garden** on `thea-conf`'s Board page). While it is on, only the admin makes
  accounts: joining, invitation codes and guests are off whatever their own settings say, and
  the board never connects out to anything, updates included. Turning it off brings joining
  and guests back as they were. Each change is in the activity log.

- **Add-ons, the first steps** (M7): add-ons are installed from a folder or a `.theaaddon`
  file with `thea-conf`'s new Add-ons page or `thea-admin addon`, read out what they ask to
  do, and run only once granted, in a sandbox, on the board's computer. New versions are
  picked up without a restart. A screen button with `Plugin` opens an add-on's own window;
  one add-on serves every caller, so a game shows each player's move to the others.
  Terminals need this version to open add-on windows (protocol 1.1). Screens can show an
  add-on's values (`{trivia.score}`), use its functions in conditions, hold items it makes
  (`Generated`), and send it forms (`Submit(to: "trivia")`). Add-ons can hear what members
  do (log in, post, upload and so on; never what a letter or chat line says) and bring
  scheduled jobs of their own, listed with the board's jobs in `thea-conf` and
  `thea-admin job`. What add-ons change on the board (flags, credits, letters) is in the
  activity log; they give or take at most 1,000,000 credits at a time, and can't send callers
  to the login screens or keep them on the out-of-time screen.
  An add-on sets only the flags its `addon.toml` names, never `sysop`; it can't draw password
  boxes or move a member more than three times before the member does something. Installing
  replaces an add-on only with a newer version by the same author, unless you say
  `--replace` (or **Install anyway** in `thea-conf`). Long text in the activity log, job
  results and add-on problems is shortened, so one huge line no longer locks up `thea-conf`.
  Switching an add-on off closes members' windows of it, and tells them; its values show
  blank, not as `{braces}`. A changed setting or new version that waits for windows to close
  says so in `addon list` and `thea-conf`. Add-on notices start with the add-on's name, and
  members hear of credits an add-on gives them. Add-ons keep at most 16 MB of notes, are told
  when a note is refused, and are limited in letters, notices, log lines and credit changes
  a minute. Buttons an add-on generates can't cover the screen's own. An add-on that listens to
  what members do asks for it (`events`), so you see it before granting; number settings can
  have a `min` and `max`.

- **Two sample add-ons**: **Trivia**, a game for everyone on at once with credits for the
  winner, and a **Poll** the sysop sets up. A new board has both installed but off; once
  granted, members with the games corner on reach them from the main menu. A new guide,
  *Writing add-ons*, is for people who make their own.

- **Nightly backups**: a new scheduled job, on from the start, backs the board up every night
  at 04:00 and keeps the newest 7. The number kept, library files and the folder are set on
  `thea-conf`'s Backups page or with `thea-admin backup keep|library-files|folder`, and
  `thea-admin backup schedule` says what it does. Backups made by hand are never deleted.

### Changed

- **Modern words** (D-83): the names screens, permissions and jobs use now say `admin`,
  `username`, `visits`, `new_member` and `connection`: `{user.username}`, `user.visits`,
  `user.first_visit_at`, `user.last_visit_at`, `session.new_member`, `session.connection`,
  `{bbs.admin}`, `bbs.admin_available`, `bbs.visits_today`, and the flag `admin`. The old
  names still work and read as the new ones (`expressions.md` §3.6). Updating a board
  renames its stored `sysop` flag to `admin`.
- The built-in screens are `sign_in`, `sign_out`, `new_member` and `whos_online` (and their
  form handlers `sign_in` and `new_member`); the actions `WhosOnline`, `ChatWithAdmin`,
  `ChatWithMember` and `SignOut`; `OpenForums(forum: …)`. In `thea-server.toml` the admin's
  name is `admin =`. `thea-admin` says `--admin`, `--forum`, `forum`, `usernames`,
  `chat-hours`, `admin-messages` and `two-step admins`; a profile field is shown to
  `admins`. The old names all still work, and a board's `login.screen` stays its sign-in
  screen (`screen-format.md` §11).
- The add-on interface (still unreleased) says `visitor` for who is asking, a member's
  `username` and `admin`, `users-read.by-username`, `notify.visitor`, and the events
  `sign-in` and `sign-out`. Add-ons built for an earlier 0.7 test build must be rebuilt.
- Everything the programs and the starter board say uses the new words: admin, username,
  member (visitor where guests count), visit, sign in and out, chat request ("Ask the admin
  to chat", "Invite someone to chat"), who's online, announcements, forum and connection.
  The terminal's Sysop menu is the Admin menu. A new board's documents are `announcements`
  and `admin`; on its main menu, News is key N and Sign out key S.
- The database uses the new words too (migration 0032): `users.username` and `visits`,
  `forums` (was `conferences`), `admin_messages`, `sign_in_attempts`, the allowance period
  `visit` (was `call`; `user.allow.minutes.call` still reads), the permission scope `forum`,
  the activity kinds `sign_in`, `sign_out`, `bad_sign_in`, `new_member`, `chat_request` and
  `admin_chat_request` (`--kind login` still works), the settings `chat.hours`,
  `board.new_member_template` and `board.reserved_usernames`, and the starter template
  "new member". Updating a board renames all of these.
- The source code uses the new words as well: types, functions, fields and comments say
  admin, username, visitor, forum, connection, sign in and chat request. The protocol keeps
  its old wire names, so a 0.6 terminal still talks to a newer server and the other way
  around. Saved window sizes of the who's-online and admin windows carry over.
- The guides and specifications use the new words. The admin guide is now `guides/admin.md`
  (the wiki page "Admin Guide"), and the design notes `docs/admin.md`. The starter screens say
  "first visit", the welcome post and the new `thea-server.toml` say forum, member and visit,
  and the terminal's reconnect button says **Connect again**. The `hello` sample add-on's
  value is `hello.sign_ins` (was `hello.logins`).

### Fixed

- `thea-conf` showed no forum-level permissions after the database update to 0032.

## [0.6.0] - 2026-12-14

Milestone M6, "The sysop's chair".

### Added

- **The configuration app, `thea-conf`**: the whole board set up from pages, with no command
  line needed: the board's settings and invitations, members (with templates, flags,
  permissions, profile fields and reports), areas, messages, documents and screens,
  statistics, the activity log, scheduled jobs and backups.
- **The Sysop menu in the terminal**: who is on, approvals, the activity log and reported
  profiles, without leaving the board.
- **Time and downloads**: time on the board is counted per call and per day; download ratios
  with a free start and carry-over; accounts that expire.
- **Credits**: members earn and spend them, and uploaders get a share of what their files
  sell for.
- **An activity log** of what happens on the board, and **a scheduler** that runs five
  clean-up jobs at night.
- **Members' own settings**: about you, profile fields the sysop defines, a profile picture,
  changing your password, and the computers that remember you. **Someone else** logs in as
  another member without forgetting your remembered login.
- **Community moderation**: any member can report a profile; after enough reports it is hidden
  until the sysop looks at it (D-75).
- **Removing a member**, with what they wrote kept or removed.
- **Versions**: every program answers `--version`; releases with a ready-to-run Linux build
  (D-77).
- **The guides** brought up to date, and a new guide to the configuration app.

### Changed

- The terminal and the screen viewer are GTK4 programs now (D-65).
- The project is called TheaBBS, with Thea as its mascot (D-70, D-71), and the repository is
  public (D-76).

### Fixed

Everything a full test session of the three guides found (`docs/tests/m6-guide-test.md`: 28
program bugs, 13 guide errors and 28 suggestions), among them:

- The terminal no longer crashes when **Upload** is clicked, or when a window closes with the
  mouse over the menu bar.
- What can't be undone asks first, in both programs, and buttons no longer move under the
  pointer after an action.
- Notices pop up in every window, the footer shows the time left, and a caller who starts
  with little time is told at once.
- Waiting for approval says who a new member is, when they joined and where from, and an
  upload can be opened before it is judged.
- File prices show in the file list, a file is never sold twice, and a balance on screen
  follows credits given or taken.
- Search follows a profile as it is hidden or shown, and sets field names apart.
- The activity log names former members, keeps a turn-down's reason, and says what changed.
- A screen with a clock no longer redraws in full when the minute turns just as the account
  changes; only the clock moves.

## Before 0.6.0

There were no releases before 0.6.0. The milestones that led up to it:

- **M5, Files**: file libraries with a download queue that resumes, uploads the sysop
  approves, previews, thumbnails, archive listings, search, and mail attachments.
- **M4, Talk**: forums, mail, live chat and paging, with private mail and private chat sealed
  end to end; who is on, notifications, and a rich-text editor.
- **M3, Who you are**: joining, two-step login, conditions and placeholders on screens,
  templates and permissions.
- **M2, First call**: the server and the terminal over TLS, logging in and clicking through
  a board's screens.
- **M1, Screens on screen**: the screen format, its renderer and the screen viewer.
- **M0, Foundations**: the workspace, its checks and its documents.
