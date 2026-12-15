# TheaBBS M6 work plan: the sysop's chair

Status: **agreed** 2026-12-14, every question answered by the sysop. Follows
`roadmap.md` (M6) and builds on M5 (`plan-m5.md`). The shape comes from
**D-64**: moderation in the terminal, setting up in a separate
configuration app (`thea-conf`) on the board's own computer, and
nothing that needs the command line. Specs: `accounts.md` §4.2, §5 and
§6, `data-model.md` §3.3, §3.5 and §3.11, `architecture.md` §3,
`terminal.md` §8, D-15, D-19, D-60.

**M6 is done when**, on this machine: the sysop starts `thea-conf` with
the board stopped, makes a library, a chat room and a template with a
30-minute daily limit, puts Bob on it and changes the board's name,
without typing a command; starts the board; Bob calls, gets the
5-minute warning and is logged off when his time is up; Ann (a sysop)
watches him in **Who is on**, reads it in the **activity log**, and
disconnects Pat; Ann buys "VIP for a month" for 50 credits on a screen;
the nightly job prunes old log rows on its own. Screenshots go to the
sysop.

**D-65** adds a first step: `thea-term` and `thea-view` move from egui
to GTK4 (6.0), so every new window in this milestone is written once,
in GTK4.

Not in M6: add-ons and their scheduled jobs (M7); `thea-conf` over the
network, for a board on a server with no desktop (M8, D-64); packaging
(M8).

## 6.0 `thea-term` and `thea-view` in GTK4 (D-65)

**Done 2026-12-14** (commits "M6 6.0: …", ending with the walk
fixes). The walk on Xvfb covered every window as it was ported, then the
terminal guide's paging, changed keys, private chat, documents, links
and logging off; it found #79 and #80, both fixed. What a test screen
can't show (KDE's dialogs, full screen, sound) is in `FOR-YOU.md`.

- **Keep the logic, replace the windows.** First split each window's
  state and messages (what it asks the board, what it shows) from its
  drawing, where they are still mixed, with the existing tests kept
  green on egui. Then rebuild the drawing in GTK4, window by window.
- **The screen**: `thea-canvas` becomes a GTK drawing area showing
  `thea-render`'s picture, with the same hit areas, hover and press
  effects, keys, tooltips, transitions and fields (fields as GTK
  entries over the picture).
- **Windows, in order**: the main window, board list and login; the
  `thea-view` window; Transfers; Files, gallery and viewer (the player on
  GStreamer); Mail and the rich-text editor (on GTK's text
  view); Forums and the reader; Chat, private chat, Who is on, paging;
  Search; Keys and safety numbers; Settings.
- Each window keeps its behavior and its fixes from the M4 and M5 test
  sessions; the guides' descriptions should still be true.
- **Done when**: every call and unit test passes, egui is gone from the
  workspace, and a walk through both guides on Xvfb finds nothing that
  changed for the caller beyond the look.

**How the port is done** (notes kept while doing it):

- The screen's fields stay drawn by `thea-render`, as before, not
  GTK entries: the canvas core (`thea-canvas`) already does typing,
  selection and focus without a toolkit, and the screen looks the same
  on every terminal that way. `gtk_view::ScreenArea` is the widget.
- Each window's state and outbox stay where they are; only the drawing
  changes. A GTK callback reaches its window's state through a small
  handle (`gtk_ui::Here`) that borrows the app, changes the state, and
  asks for one update pass on the next idle moment. The update pass is
  the old frame: read the network, drain every outbox, then bring each
  window's widgets up to date where its data changed.
- Widgets are built once per window and changed in place; lists are
  rebuilt only when what they show changed, so typing, selection and
  scroll positions survive an update.
- The network thread wakes the GTK main loop through a channel instead
  of asking egui for a repaint.
- Until a window is ported it stays on egui code that is not called, so
  the terminal builds and runs at every step. (All ported; egui, eframe
  and rfd left the workspace with the last, Files.)
- The player keeps its app sink: frames go into a `gdk::MemoryTexture`
  on the viewer's frame clock, rather than GStreamer's GTK sink, so the
  stream from the board (an app source) and the frames stay as they were.
- The gallery is a `GridView` whose tiles ask for thumbnails only when in
  view (and a screen ahead); its most columns are set to what fits,
  since the grid keeps tiles for 30 rows of its most columns.

## 6.1 The activity log

- Migration: `activity_log(id, at, user_id, node, kind, related_id,
  text)` as in `data-model.md` §3.11, indexed by time and by user.
- The board writes it from one place (`thea_server::activity`): logins and
  logoffs, lost lines, bad logins, new members and approvals, uploads,
  downloads, posts, mail sent (never its words), pages, kicks,
  out-of-time, credits, settings changed. Which kinds are kept is a
  board setting (all, at first).
- Old rows are pruned by the scheduler (6.6; Q4).
- **Done when**: a call test sees each kind written once, and a kind
  switched off is not written.
- **Done** (2026-12-14): every kind the board can produce yet is written
  and tested (`calls.rs`, `admin.rs`). `kicked` and `out_of_time` are
  in the list now and get written by 6.5 and 6.2, which make them
  happen. A bonus with an approval is the only `credit` so far.

## 6.2 Time, and the rest of allowances (`ISSUES.md` #63, #78)

- **Time**: minutes per call, day, week, month and ever counted while
  the caller is on (`accounts.md` §5). Warnings at 5 minutes and 1
  minute; at zero, the board's minimum time to finish, then the
  `out_of_time` screen (new in the starter board), then logoff. "Stop
  the clock while uploading" is a setting.
- **Ratios and carry-over** (Q3).
- **Expiry**: an account past its date gets the board's expired template.
- `user.left.*` placeholders for time; amounts typed as `5 MB` or `30
  min` as well as whole numbers (#78).
- **Done when**: a call test (with a fast clock) gets both warnings and
  the logoff, and a store test covers each period's reset.
- **Progress** (2026-12-14): time is counted (`time_used`, the session's
  clock in `session/clock.rs`), with both warnings, the minutes to
  finish, the `out_of_time` screen the caller cannot leave, logoff, and
  the `out_of_time` activity entry; both done-when tests pass. Ratios
  with a free start and carry-over are in too (D-72).
- **Done** (2026-12-14): expiry (`user expires`, `expired`), amounts
  typed as `5 MB`, `30 min` or `3:1` (`thea_server::amounts`), `user
  show` with what is used and left, and `user wait` (#78).

## 6.3 Credits

- Migration: `credit_ledger` (`data-model.md` §3.5). A balance of whole
  points, changed only by ledger rows: a template's starting balance,
  sysop grants, `Purchase` actions on screens (asked to confirm, then
  the `then` actions run), and file prices (Q7).
- `{user.credits}` for screens.
- **Done when**: a call test buys a template with a `Purchase` button,
  and a purchase without enough credits is refused before anything
  changes.
- **Done** (2026-12-14): the ledger (0022, `thea_store::credits`),
  `Purchase` with a confirmation, file prices with a confirmation and an
  uploader's share (D-73), and `thea-admin credits`, `credits
  give|take`, `library price`, `file price`, `file uploader` and
  `template balance`. Screens read the balance as `user.balance`, the
  name `expressions.md` already had, not `user.credits`.

## 6.4 Moderation windows in the terminal (D-64)

**Progress.** Done. The terminal's **Sysop** menu has four windows,
each shown only to a member holding its power: **Who is on (sysop)**
(node, member, address, screen, windows, minutes on and left, with
**Message** and **Disconnect**, never your own call), **Activity log**
(newest first, filtered by kind, member and days, following new rows
within a second), **Waiting for approval** (new members to approve or
turn away, and pending uploads in libraries the sysop moderates) and
**Broadcast**. A window closes when its power is taken away. Two call
tests cover it, the first being the done-when below. Moderating topics
and rooms stays where it was, in the Forums and Chat windows.

A **Sysop** menu for members holding admin powers, each item its own
desktop window, beside the caller's own windows:

- **Who is on**: every caller, node, where they are and what each
  window is doing, how long on, time left; **Disconnect** (with a
  reason they see) and **Send a message** (`admin.monitor`).
- **Activity log**: newest first, filter by member, kind and day; follows
  new rows live (`admin.monitor`).
- **Waiting**: new members to approve or turn away (`admin.users`), and
  uploads (the Files window's list from D-61, linked here).
- **Broadcast** to everyone on (`admin.chat`), moderation of forum topics
  and chat rooms as now.
- **Done when**: a call test has Ann see Bob in Who is on, read his login
  in the log, and disconnect Pat, who sees why.

## 6.5 `thea-conf`, the configuration app (D-64)

**Progress.** Part 1 is done: the app, the **Board** page and the
**Members** page, the launcher's option 7, and the test that every
`thea-admin` command maps to a page. Part 2 is done: **Templates and
flags** (templates with their flags, allowances, ratios, starting
credits and screen use; flag definitions; the whole board's permissions
and powers, checked as typed) and members' own flags. Allowances are set
on templates only, as in the admin tool. Part 3 is done: **Areas**
(conferences in order, libraries with their folders, scans in the
background, files, prices and uploaders, uploads waiting for approval,
chat rooms, and the permissions each conference and library sets for
itself); removing a library, a file or a room's log asks first. Part 4
is done: **Messages** (a broadcast to everyone who is on or to one
member, and the messages callers left for the sysop). Part 5 is done:
**Documents and screens** (every screen checked as `thea-view` checks
it, with a button to open `thea-view`; every document checked; Markdown
imported as a document, the import and check now shared with
`thea-admin` in `thea_server::documents`). Part 6 is done:
**Statistics** (the `stats` numbers as tables: by period, then the most
used files and most active members, for the whole board, one member or
one file, over the last 7, 30 or 365 days or ever). Part 7 is done:
**Activity log** (newest first, by kind, member and days, with the
board running or stopped; which kinds it keeps). Part 8 is done:
**Backups** (Q9: **Back up now** into one zip file while the board
runs, optionally with library files; the backups in a folder; **Restore**
with the board stopped, setting aside what it replaces; the same as
`thea-admin backup`, `backup list` and `restore`; `thea-server` now holds
a lock on its board folder, so a second server or a restore is refused;
the two-step key stays out of backups, sysop.md §2a). Every page is
built. Part 9 is done: **removing a member** (#62, D-74, accounts.md
§8): Remove keeps what they wrote for others, shown as by a former
member; Remove and erase, for a data-protection request, deletes that
too. The handle is held for 90 days, the only sysop stays, and a member
who is on is logged off. Also `thea-admin user remove <handle>
[--erase]`. Still open from #62: removing conferences, templates and
flags.

A GTK4 desktop program (Q8) for the board's own computer. It opens the board
folder (the last one used, or one chosen), reads and writes the board's
database and settings file directly, and works with the board stopped.
Changes reach a running board at once, as the admin tool's do now.

Everything `thea-admin` does gets a place here (D-64), as pages in
one window:

- **Board**: name, sysop, time zone, joining (open, approval, invite,
  closed), invitations, guests, two-step rules, who may connect
  (`access`), paging hours, reserved handles, `thea-server.toml`'s
  settings (with the same checks the board makes when it starts).
- **Members**: list and search, show (flags, template, allowances, usage
  and what is left, credits, calls), approve, set a temporary password,
  two-step off, flags, template, allowances, grant credits, remove a
  member (#62).
- **Templates, flags and permissions**: create, edit, remove; the admin
  powers (`admin.*`) with the expressions checked as they are typed.
- **Areas**: conferences, file libraries (with scan, moderation,
  look-alikes, pending files), chat rooms; create, edit, order, remove.
- **Documents and screens**: import a document, check screens (the
  problems `thea-view` lists), open `thea-view` on them.
- **Statistics** (D-60): the `stats` numbers as tables, by period, file
  and member.
- **Activity log** too, for reading it with the board stopped.
- **Backups** (Q9).
- **Done when**: the opening "done when" works without a command, and
  every `thea-admin` command has a page (a test lists the commands
  and checks each is mapped).

## 6.6 The scheduler

**Progress.** Done. `thea_server::scheduler` runs five built-in jobs:
pruning the activity log, folding time records older than 100 days into
days (so "ever" allowances stay exact), applying end dates (the rule is
now shared with login in `thea_server::expiry`), clearing unsent
attachments, stray sealed files and half-done uploads, and clearing
expired records (remember-me tokens, login attempts past the log's
days, used-up invitations, held handles). Their timetables and last runs
are in the `jobs` table (0024). `thea-conf` has a **Scheduled jobs** page
and a "keep entries for" box on the Activity log page; `thea-admin` has
`job list|on|off|at|run` and `activity days`. The done-when test walks a
day on a fast clock in Chicago's time zone.

- Built-in jobs on a simple timetable (Q5): prune the activity log and
  old usage rows, expire accounts, clean unsent attachments (now an
  ad-hoc check), and later backups. Each job can be turned off or run
  now from `thea-conf`; the log says when each ran and how it went.
- Add-ons' jobs come in M7.
- **Done when**: a test with a fast clock sees the nightly jobs run once
  each.

## 6.7 Members' own settings (`ISSUES.md` #77, Q6)

**Progress.** Done. The Settings screen has four panels: games, two-step,
**About you** ("where you are" and a line about you, which Search
finds) and **Your login** (change your password on the new `password`
screen, which asks for the one in use; the computers that remember you,
with Forget the others and Forget this one too). Fields may now open
with a `value:` (placeholders filled). The terminal's board list has
**Someone else**, a call without the remembered login, and a member
found in Search has **Write to …**. Two call tests cover it.

Added on the sysop's request: **profile fields** the sysop defines
(text, paragraph, number, date, yes or no, a choice), each seen by every
member or only the sysop. Members fill them in from **More about you…**
on Settings (the new About you window); Search shows and finds the ones
the caller may see. `thea-conf` has Members → Profile fields…, and
`thea-admin` has `profile-field` and `user field`. Then **profile
pictures**, seen at once, and **reports** (D-75): a Report… button on
each member in Search; enough reports (3, a setting) hide the profile
until the sysop looks, in Waiting for approval or `thea-conf`'s
Reports…. Reports are stored by kind, for community moderation of other
things later. Friends, followers and a wall are a later wish (#82).

- Change one's own password; see and forget remembered computers; log
  in as someone else from a remembered computer; "where I am" and an
  "about me" line, which Search finds (B4).

## 6.8 Guides and the end of M6

**Progress.** The guides are up to date: the terminal guide (time on
the board, credits, ratios, the new Settings, members in Search with
Report…), the sysop guide (thea-conf and the Sysop menu, time,
ratios, carry-over, last days, removing members, profile fields,
pictures and reports, credits, the activity log, scheduled jobs and
backups), and a new **configuration guide**, `guides/conf.md`, page by
page. Writing it found that thea-conf could not make invitations; the
Board page now has an Invitations section. The test session's report
is `docs/tests/m6-guide-test.md` (28 program bugs, 13 guide errors, 28
suggestions); every finding is fixed (below), and v0.6.0 is ready
(D-77).

Fixed so far:
- **A1** the terminal crashed when Upload was clicked: the screen's
  hover handlers now wait when the view is busy drawing another window.
- **A2** the terminal could crash after a window closed with the mouse
  over the menu bar (a GTK 4.18 fault when the bar's items are rebuilt
  under the mouse): the menu bar is now replaced whole.
- **A3** fields on board screens dropped punctuation, on real keyboards
  too: every printable key now types its character.
- **A4** a library in a staff-only conference was open to everyone:
  unset `view` and `upload` now follow the conference's own `read`.
- **A5** closing a chat room left those inside talking: after a change
  to the board, each caller is put out of rooms no longer open to them.
- **A6** the only sysop could lose `sysop`: the store refuses any change
  that leaves a board with no working sysop.
- **A7** seven things that can't be undone acted at once: Turn away,
  Turn down, Remove the picture and Clear what they wrote in the
  terminal; Remove picture, Clear words, a member's picture and an
  invitation's Revoke in thea-conf; and `user remove --erase`, which now
  lists the files and asks for the handle (or `--yes`).
- **A11** erasing left the member's name behind: other log entries and
  the jobs' last results say "a former member", deleted rows are
  overwritten (`secure_delete`), the terminal no longer calls an erased
  member's letters a forgery, and thea-conf lists the files that go. The
  sealed letters others hold keep their words: the board can't read or
  change them, and the guide says so.
- **A12** a stale Settings screen saved back what the sysop cleared:
  clearing a profile (and removing a picture) is announced like an
  account change, so open screens are drawn again.
- **A13** members without keys never heard what became of an upload:
  each board letter waiting for their keys is said once as a notice.
- **C7** members are told when the sysop removes their picture or
  clears what they wrote, from the terminal or thea-conf.
- **A14** thea-conf's pages showed old values: each page is built again
  from the board every time it is shown, and the status bar is cleared
  (A28's red error that stayed).
- **A8** restore put an unreadable database in place: a backup whose
  database is not one is refused before anything is touched.
- **A9** thea-conf went on changing the replaced database after a
  restore made with thea-admin: it notices and opens the board again.
- **A10** a purchase took the credits when what it gave could not be
  given: such a purchase is refused before anything is spent.
- **A17** a message after a flag or template change could vanish: it
  now comes after the screen is drawn again.
- **B10** the guide's month of VIP: a purchase has no end of its own.
- **A15** changes missing from the activity log: thea-admin's
  `permission`, `user flag`, `user template`, `template screens` and
  `balance`, `file uploader`, `guests`, `handles`, `flag define` and
  `activity keep all`; thea-conf's settings file, broadcast, deleted
  messages and moved profile fields; a password change, Forget the
  others, the sysop's Message to one caller, and flags and templates
  set by screens now all write an entry. `credits take` logs what was
  really taken, and says when that is less than asked (half of C16).
- **A16** the sysop was not told of profile reports: whoever may look
  after members, and is on, gets a notice for each report and for a
  profile that reports hid.
- **A18** a changed profile field left answers the board then refused:
  answers are checked again, those that no longer fit are cleared (and
  thea-conf asks first), the rest are kept.
- **A19** values that made no sense were saved: the settings file
  refuses percents over 100, a flood limit or mail limit of 0 and an
  empty `listen`, at the board's start as in thea-conf; a library's
  folder may not be, hold or sit in another library's (it is made when
  new); reserved handles must be possible handles. A 0:1 ratio stays
  allowed and now reads "nothing beyond the free amount"; a number box
  that can't go below 0 is how GTK spin buttons work.
- **A20** the screen check missed broken references: screens are
  checked against the board too (templates, rooms, documents,
  libraries, conferences, profile fields, and placeholder names against
  the built-in list), in thea-conf and in the board's log at start and
  on every reload.
- **A21** the Waiting for approval window never refreshed: it follows
  joins, uploads, decisions and reports as they happen (from other
  windows and tools too), and choosing it again brings it up to date.
- **A22** out of time, other windows kept working and an accepted page
  was cut off: running out closes every other window and refuses all
  but logging off and reaching the sysop; a private chat with the sysop
  keeps the call on, which ends a minute after the chat does.
- **B1** "two minutes later": the starter Out of time screen no longer
  logs off after one minute itself, so the guides are right.
- **A23** `help` anywhere on a thea-admin line printed the usage: only
  `help` as the command (or `--help`, `-h`) does now, so a field's help
  line or a broadcast can say "help".
- **A24** a changed timetable gave a next run in the past and ran the
  job at once: the next run counts from the change (and from turning a
  job back on), never from the last run under the old timetable.
- **A25** a remembered login ended elsewhere said nothing: a computer
  still on hears it was forgotten, drops its token and offers "Forget
  them all"; a dead token tried at Connect is dropped, logged, and the
  caller told why the board asks for the password.
- **A26** joining again with a handle whose old key file was on the
  computer reused it silently: the terminal asks, "Keys from before on
  this computer", and making new keys puts the old file aside.
- **A27** an upload notice reached the wrong member: a file turned down
  is deleted and its number given to the next upload, so a session
  still waiting on the old number heard of someone else's file. Only
  the member's own upload is announced now (reproduced in a test).
- **A28** small display errors: the sysop's Who is on said "just came
  left" and "on just came" and never ticked (now "no time left", "just
  came", and the minutes count on); Statistics counted fewer members
  than "most active" listed (removed accounts and unfinished downloads
  now count); a file's "Uploaded by" follows a change at once; the log
  says what changed ("retitled X \"T\"", a room's new topic), writes
  nothing for an unchanged description, and keeps "Press Scan" advice
  out; thea-admin's conference, library, file and room changes are
  logged too; "1 credit", "1 file", "1 post", "No one can join as Cat
  for 90 days".
- **B2–B7, B9, B11–B13** the guides now say what the program does: one
  "ran out of time" entry; a library's folder is set on its page; what
  a hidden profile still shows; the Board and Window menus; a called
  address keeps its name; a backup with files replaces `files`; when
  Restore is grayed out; `help` and a command's own usage. Two were the
  program's: a member's refused flags now leave the box showing what is
  kept (B5), and the starter welcome screen no longer says areas are
  closed when a membership runs out (B11).
- **C4, C8, C14–C18, C21, C22, C26** (part of the suggestions): a sent
  message or a done turn-down clears the sysop's box; your own profile
  in Search offers no Report or Write to; an empty report or broadcast
  says why nothing happened; `user field <h> <key>` alone shows the
  answer ("" clears it); `handles` lists the handles held after
  removals, until when; the ledger says "given" and "taken"; `user
  show` gives the last day itself and no longer blames reports for a
  hand-hidden profile; invitations keep their numbers (`--days 0` is
  no end date, and `invite create` says the number); `thea-server`
  takes the board folder; `activity days` alone says the value; an
  approval no longer shows the sysop's node as the member's, and
  broadcasts and turn-aways are logged as pages and new-user entries
  (thea-admin's broadcasts are logged too). A second report after
  **Looks fine** stays possible on purpose: the sysop looked at the
  earlier ones.
- **C12, C13, C18, C19, C23, C24, C27**: allowances have people's names
  everywhere ("bytes downloaded per week", "free start (files)", and
  thea-admin's `template show` formats amounts); a refusal in Transfers
  wraps instead of being cut off; thea-conf keeps a new invitation's code
  (with its number) until you leave the page; a member refused at login
  as expired is told the sysop hears of it, and a sysop who is on does;
  Profile fields' **Change** brings its form into view and moving a field
  says so; an import keeps your place on Documents and screens; the
  starter Sysop notes name thea-conf.
- **C5, C9, C10**: only a sysop can disconnect a sysop (a helper with
  `admin.monitor` is told so); a member sent back to the waiting room
  and approved again keeps their template and own flags; a removed
  member's activity-log entries read as by "a former member" instead of
  as the board's own (migration 0027 marks them), and `activity user`
  says so for a removed handle.
- **C11**: the remembered computers mark "(this computer)", and Forget
  the others / Forget them all ask first (a `Confirm` around the
  `Submit` on the starter settings screen).
- **C1, C25**: the terminal's file list and details show a file's price
  (its own or its library's; nothing for its uploader) in a Price column,
  and `file list`, `file show` and `library
  show` do too; viewing and streaming stay free, as the guides now say.
  The library list says how many of the caller's own uploads wait for
  approval there.
- **C2, C16**: a purchase says what was bought and what is left; one
  that gives only what the caller has already is not sold again; a
  balance on screen follows credits given or taken while it shows. The
  ledger says "taken" (thea-admin) and thea-conf's **Take** says how much
  was really taken.
- **C20**: notices pop up in every window, not only the main one; the
  starter footer says the time left (`{session.time_left}`, which ticks
  like `{session.minutes_on}`); a caller who logs in with 5 minutes or
  less is told at once; logging off from Out of time leaves "Your time
  was up." on the board list.
- **C28**: Search sets each field's name apart, in gray over the answer,
  and the guides and thea-conf say a name reads best as a label ("Age",
  not "Your age"); an open Search window searches again when a profile
  is hidden, shown or cleared, and redraws only if that changed it.
- **C6**: Waiting for approval shows a new member's real name, when
  they joined and where from, and an upload's title with **Open** (a
  Files window on it); a turn-down's reason is in the activity log;
  thea-conf's Reports shows what the member wrote, and its **Reject…**
  question names the file.
- **C3**: buttons no longer move under the pointer: the Sysop window's
  status line always has its place, a reported profile's buttons are
  always there (grayed when they don't apply) in both programs, a list
  that changes after an action takes no clicks for 0.6 s (Waiting for
  approval, thea-conf's Reports and Waiting files), and **Make an
  invitation** comes before the invitations.

- Both guides brought up to date, with a third part, or a new guide, for
  `thea-conf`; then the test session (D-46).

## Questions (asked one at a time)

- **Q1 Where `thea-conf` runs** (D-64): on the board's computer, on the
  board folder, running or not. *Answered 2026-12-14.*
- **Q2 Its name**: `thea-conf`, window title "TheaBBS Configuration".
  *Answered 2026-12-14.*
- **Q3 Ratios and carry-over**: both, off until set. *Answered.*
- **Q4 How long the activity log is kept**: 90 days, a setting.
  *Answered.*
- **Q5 The scheduler's timetable**: plain choices (hourly, daily at a
  time, weekly on a day, monthly on a day), not cron lines. *Answered.*
- **Q6 Members' own settings in M6**: yes, all of 6.7. *Answered.*
- **Q7 File prices in credits**: yes, per file or per library, 0 by
  default; downloading asks to confirm the cost, and a resumed download
  is never charged twice. *Answered.*
- **Q8 How `thea-conf` looks**: a modern desktop app in **GTK4**, like
  the sysop's other programs (Leah). *Answered 2026-12-14.*
- **Q9 Backups in `thea-conf`**: **Back up now** (a consistent
  snapshot of the database plus the board's folders, in one file) and
  **Restore**, in M6; nightly backups through the scheduler in M8 (brought forward: done after 0.6.0).
  *Answered 2026-12-14.*

## Order

6.0 (the terminal and viewer in GTK4) → 6.1 → 6.2 → 6.3 → 6.5 (the
app's frame and its Board and Members pages first, then the rest) →
6.4 → 6.6 → 6.7 → 6.8.
