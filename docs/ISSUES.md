# RetroBBS issues

A plain-file issue tracker: bugs, gaps between the code and the specs, and
loose ends. It lives in the repository, so every change is in git history.
If the project moves to a private GitHub repository later, each entry below
maps to one GitHub issue (title, labels, body) and can be copied across.

## How to use this file

- **Add** an entry under **Open** with the next free number. Numbers are never
  reused, even when an entry is closed.
- **Fix** it in a commit whose message mentions the number (`Fixes #7`), then
  move the entry to **Closed**, add the date and the commit, and say what was
  done in a line.
- **Kinds** (one per entry):
  - `bug`: the code does the wrong thing;
  - `spec`: the code and a spec disagree, or a spec is silent on something the
    code had to decide;
  - `debt`: works, but is a stand-in or a shortcut that must be replaced;
  - `idea`: an improvement nobody has asked for yet;
  - `test`: something not covered by tests.
- **Priority**: `high` (blocks the current milestone or loses data), `normal`,
  `low`.
- **Where**: the milestone or step it belongs to, such as `M1 1.4` or `M4`.
- Bugs found and fixed in the same sitting go straight under **Closed**, so
  there is a record of what went wrong.

Entry template:

```
### #N Short title
- Kind: bug · Priority: normal · Where: M1 1.4 · Opened: 2026-12-13
- Found: how it showed up.
- Detail: what is wrong, and where in the code (file:line) or spec (§).
- Fix idea: if there is one.
```

## Open

### #72 Questions show in the main window, not the one in use
- Kind: bug · Priority: normal · Where: M4–M5 · Opened: 2026-12-14
- From `tests/m5-guide-test.md` A7. "Not sent yet" when closing the Mail
  window, and the line-dropped dialog, are drawn in the main window;
  Transfers just stalls. Check on KDE whether the main window comes to
  the front; either way the window in use should say it too.

### #73 Lines and counts that go stale
- Kind: bug · Priority: low · Where: M5 · Opened: 2026-12-14
- From A11: an upload's Transfers line still says "waiting for the sysop"
  after approval or removal; a file's details panel keeps the old
  download count; the Mail screen's "N new letters" and a forum's "(1
  new)" after reading through Search; a Files window opened before a
  library was made; Who is on says "moving files" while the Transfers
  window is merely open; after `locked gray` an open main menu waits.

### #74 Things that move or hide under the pointer
- Kind: bug · Priority: low · Where: M4–M5 · Opened: 2026-12-14
- From A11: Send a file re-centers as the size line appears; Find adds a
  Clear button; the board list shifts with "Goodbye"; a Mail row moved
  (Delete instead of Archive). "Protect your keys" floats over every
  screen, Log off's buttons included. Clipped: an archive's listing, the
  Mail editor's Size at 800 px, the play badge over VIDEO.

### #75 Smaller player, chat and guest-menu points
- Kind: bug · Priority: low · Where: M4–M5 · Opened: 2026-12-14
- From A11: seeking while paused shows the new picture only on Play;
  Sound resets for each video; a chat line refused by the flood limit is
  cleared from the box; the guest main menu's Files tile counts new
  files the Files window doesn't show guests, and its Mail and Chat
  tiles look open.

### #76 Downloads keep a photo's camera data
- Kind: idea · Priority: normal · Where: M5 · Opened: 2026-12-14
- From C12. Thumbnails and viewing copies drop EXIF; the original (with
  GPS) is what Download gives. The terminal guide now warns uploaders.
  Idea: offer to strip it when uploading, or a `[files]` setting.

### #77 Members cannot manage their own login
- Kind: idea · Priority: normal · Where: M6 · Opened: 2026-12-14
- From C8 and B4: no way to forget a remembered computer, log in as
  someone else from it, or change one's own password; no "where I am"
  or "about me" for Search to find. Fits the member settings in M6.

### #78 Allowances: units and what is left
- Kind: idea · Priority: low · Where: M6 · Opened: 2026-12-14
- From C5 and C6: amounts are whole bytes (no `5MB`); `user show` lists
  what is allowed but not used or left; no command puts a member back
  in the waiting room (approval tiles test "approved", not the template).

### #62 Commands a sysop will look for
- Kind: idea · Priority: normal · Where: M6 · Opened: 2026-12-13
- Found: test session C7. No way yet to list members, or to remove a
  member, room, conference, template or flag. For the M6 plan.

### #63 Time and download limits are stored but not counted
- Kind: debt · Priority: normal · Where: M5/M6 · Opened: 2026-12-13
- Found: test session B2. The guest template's 30 minutes a call (and
  every other allowance) does nothing yet; the footer no longer claims
  otherwise. Counting comes with allowances and usage (roadmap M6).
- Progress: downloads are counted since M5 step 5.3 (bytes and files per
  call, day, week, month and ever; `user.left.download_*`). Pictures
  viewed (`view_files`) are counted since step 5.5, and streamed bytes
  (`stream_bytes`) since 5.5b. Time is still to do.

### #1 Field labels are drawn inside the box, not above it
- Kind: spec · Priority: normal · Where: M1 1.4 · Opened: 2026-12-13
- Found: comparing the renderer with my notes for 1.2.
- Detail: `retrobbs-render` shows a text field's `label` as gray hint text
  inside the empty box (and keeps it on tick boxes, beside the box).
  `screen-format.md` §7.3 does not say where the label goes.
- Fix idea: decide in the spec. Either keep the hint style and say so, or add
  `label_at: Inside | Above | Left`.

### #2 Named fill patterns are placeholders
- Kind: debt · Priority: normal · Where: M1 1.2 · Opened: 2026-12-13
- Detail: `Pattern("classic2-01", …)` and the other named patterns draw generic
  8×8 bitmaps (`crates/retrobbs-render/src/paint.rs`, `pattern_bits`); unknown
  names fall back to 50% dots with a warning.
- Fix idea: design our own bitmap for each named pattern, and put them in a
  table in `paint.rs`.

### #4 The bundled fonts are found through the source tree
- Kind: debt · Priority: normal · Where: M8 · Opened: 2026-12-13
- Detail: `Fonts::bundled()` reads `CARGO_MANIFEST_DIR/../../assets/fonts`, so
  an installed `retroview` or `retroterm` finds no fonts.
- Fix idea: embed the fonts in the binary with `include_bytes!`, or look in
  `/usr/share/retrobbs/fonts` first (`.deb`, D-05).

### #5 Review the unmaintained `ttf-parser` warning
- Kind: debt · Priority: normal · Where: before M4 · Opened: 2026-12-13
- Detail: RUSTSEC-2026-0192 (unmaintained, no known vulnerability) is ignored
  in `.cargo/audit.toml`. It comes in through cosmic-text → fontdb. Fonts in
  screen packages come from the board, so the terminal parses untrusted fonts
  with it.
- Fix idea: move to a cosmic-text release that uses a maintained parser; until
  then, consider refusing package fonts in `retroterm`.

### #6 Where board-wide `shared:` assets live is not in the spec
- Kind: spec · Priority: low · Where: M2 · Opened: 2026-12-13
- Detail: `retroview` reads `shared:img/x.png` from `<screen folder>/shared/`
  (`crates/retroview/src/folder.rs`). `screen-format.md` §3 names the prefix
  but not the folder, and the server will need the same rule.
- Fix idea: write `<board>/screens/shared/` into `screen-format.md` §3 and
  `sysop.md`.

### #7 A transition is skipped if the window is resized while it plays
- Kind: bug · Priority: low · Where: M2 (retroterm) · Opened: 2026-12-13
- Detail: a transition blends two pictures of the same size. If the window
  changes size, `transition::frame` jumps straight to the new screen
  (`crates/retroview/src/transition.rs`).
- Fix idea: scale the old picture to the new size and carry on.

### #8 Hot keys do nothing while a field has focus
- Kind: spec · Priority: low · Where: M2 (retroterm) · Opened: 2026-12-13
- Detail: in `retroview`, letters go into the focused field, so a button's
  hot key only works once you press Esc or click elsewhere. That is probably
  right, but `terminal.md` §1 doesn't say.
- Fix idea: write it into `terminal.md`. Perhaps Alt+key should press the
  button even in a field, but Alt belongs to the Go menu (screen-format §7.1).

### #9 No automatic test of the retroview window
- Kind: test · Priority: low · Where: M2 · Opened: 2026-12-13
- Detail: the viewer's logic has unit tests, but the window was tested by
  hand under Xvfb with XTEST input. On a desktop without a window manager,
  keyboard focus must be given to the window first.
- Fix idea: a GTK4 test driver (both programs are on GTK4 since M6 6.0);
  until then, hand runs on Xvfb, cut off from the desktop (no session bus,
  no portals, no keyring).

### #19 Database queries are not checked at build time
- Kind: gap · Priority: low · Where: M2 2.2 · Opened: 2026-12-13
- Detail: `retrobbs-store` uses sqlx's run-time `query()` rather than the
  `query!` macros, which need `sqlx-cli` and a prepared database (or a
  `.sqlx/` cache) for every build. A typo in SQL shows up in the tests, not
  the compiler. Every query has a test in `tests/accounts.rs`.
- Fix idea: once the schema settles (after M3), install `sqlx-cli`, commit
  `cargo sqlx prepare` output, and move to `query!`/`query_as!`.

### #20 Boards with a real certificate are pinned, not checked by name
- Kind: gap · Priority: medium · Where: M2 2.3 · Opened: 2026-12-13
- Detail: D-08 says a certificate valid for the dialed name is checked
  the usual way and not pinned. `retrobbs-net` pins every board for now, so
  a board that renews a Let's Encrypt certificate with a new key would
  trigger the "key changed" warning.
- Fix idea: try `rustls-platform-verifier` (or webpki roots) first; fall
  back to pinning only when that fails. Needed before any board uses a
  domain certificate (M8 at the latest).

### #22 Screens are cached only for one connection
- Kind: gap · Priority: low · Where: M2 2.3 · Opened: 2026-12-13
- Detail: the server sends `ShowCached` only for screens it sent on the
  same connection, so a terminal's `Persistent` cache never saves anything
  across calls.
- Fix idea: the terminal lists the hashes it holds in `Hello` (capped), or
  the server sends `ShowCached` and the terminal asks for the screen when
  it does not have it.

### #26 The terminal still lacks parts of terminal.md
- Kind: gap · Priority: low · Where: M2 2.4 · Opened: 2026-12-13
- Detail: no Window menu yet (nothing to put in it before M4's windows);
  no export or import of the board list; the key-change warning is not
  modal (the list behind it can still be clicked); "Call again" after a
  dropped line is tested only at the protocol level
  (`a_dropped_line_resumes_within_the_minute`), not in the window.

### #27 Local-only mode: two limits
- Kind: gap · Priority: low · Where: D-40 · Opened: 2026-12-13
- Detail: switching to local-only turns away new calls (and resumes) from
  the internet, but callers from the internet already on stay on until
  they hang up. And behind a reverse proxy or tunnel on the same machine,
  every caller looks local, so the switch cannot tell them apart.
- Fix idea: end non-local sessions when the switch goes on (with a short
  message), when sysop broadcasts exist (M6); document the proxy case in
  the sysop guide.

## Closed

### #79 F10 opened the menu bar instead of logging off
- Kind: bug · Where: M6 6.0 · Opened and closed: 2026-12-14 · Commit: "M6 6.0: walk fixes: screen keys at the window, chat history note"
- Found in the guide walk after the GTK4 port (§16). After a menu or a
  status bar button had the focus, F10 went to GTK's own binding and
  opened the Terminal menu; Tab and Enter could go astray the same way.
  The screen now takes its keys at the window, before its other widgets,
  except while a text field or an open menu has the focus.

### #80 "Earlier lines are above" over nothing
- Kind: bug · Where: M4 · Opened and closed: 2026-12-14 · Commit: "M6 6.0: walk fixes: screen keys at the window, chat history note"
- Found in the guide walk (§13). A private chat that never got going
  (here: refused because the other side's keys had changed) is kept with
  no lines; the next chat said "Earlier lines are above" with none above.
  An empty history is now shown as none.

### #81 Letters lost while typing in Find and Mail's search
- Kind: bug · Where: M6 6.0 · Opened and closed: 2026-12-14 · Commit: "M6 6.0: Files, gallery and player on GTK4"
- Found testing the Files port: typing "demo" quickly left "o". The search
  entry reports changes after a pause, and meanwhile the update pass put
  the older text back. Both search boxes use the immediate change signal.

### #70 Guides and tool wording after the M5 test session
- Kind: docs · Where: M5 · Opened and closed: 2026-12-14 · Commit: "Fixes from the end-of-M5 test session: batch 2"
- From `tests/m5-guide-test.md` B1, B2, B4 to B9 and C1 to C4, C7, C9 to
  C11, C13 to C18: approval does send a notice; what Cancel does and
  that refused transfers wait for Retry; what Search shows of members;
  the title is optional; `--help` lists all five allowances and says
  amounts are bytes; `user password` and `user two-step off` say what
  happens to remembered computers; `min_terminal` is optional; building
  needs the GStreamer dev packages; what `view_new`, `download_new` and
  `replace` do; `library show` keeps settings and permissions apart;
  the launcher is named; another conference needs its own button;
  invitations approve at once; `RETROTERM_DOWNLOADS`, `.part` files,
  binary MB, UTC log times, the board-list entry `retroterm host` adds,
  Forward and attachments, backups' optional files, the `count(...)`
  format, and relative `--folder`. EXIF: see #76.

### #71 Small terminal and board fixes (batch 2)
- Kind: bug · Where: M5 · Opened and closed: 2026-12-14 · Commit: "Fixes from the end-of-M5 test session: batch 2"
- B3: By, About and (in New files) Library sort too.
- A11: `library scan` leaves hidden files out; a wrong attachment path
  says "There is no file at …"; a line dropped without TLS's goodbye is
  logged as an ordinary drop, without a web address; `invite` says "1
  day"; the Files and Mail windows keep a line for their notice, so
  nothing jumps, and good news fades after six seconds.

### #64 A duplicate upload's refusal named hidden files
- Kind: bug · Priority: high · Where: M5 5.4 · Opened and closed: 2026-12-14 · Commit: "Fixes from the end-of-M5 test session: batch 1"
- From `tests/m5-guide-test.md` A1. "That file is here already, as … in
  …" named files in libraries the caller may not see and other members'
  waiting uploads. Now it says where only if the caller sees the file
  there (`files::sees`); otherwise "The board has that file already."

### #65 `bbs.files` counted hidden libraries
- Kind: bug · Where: M5 5.8 · Opened and closed: 2026-12-14 · Commit: "Fixes from the end-of-M5 test session: batch 1"
- From A10. Now `files::file_count` counts the approved files of the
  libraries the caller may see.

### #66 Refused transfers ran by themselves at the next call
- Kind: bug · Where: M5 5.3 · Opened and closed: 2026-12-14 · Commit: "Fixes from the end-of-M5 test session: batch 1"
- From A2 and C19. The terminal's queue files did not keep why an item
  was refused, so it came back waiting and spent allowance unasked. A
  refused item now stays refused until Retry, and the Transfers window
  no longer opens for it.

### #67 The other computer kept the old key passphrase
- Kind: bug · Where: M4 · Opened and closed: 2026-12-14 · Commit: "Fixes from the end-of-M5 test session: batch 1"
- From A3. After a passphrase was chosen on another computer (after the
  recovery code), Unlock here refused it. Unlock now also tries the
  board's backup with what was typed and, if that opens, locks this
  computer's copy with it.

### #68 "New files (N)" disagreed with its list
- Kind: bug · Where: M5 5.2 · Opened and closed: 2026-12-14 · Commit: "Fixes from the end-of-M5 test session: batch 1"
- From A4. The label added up this conference's libraries; the list
  covers the board. The board now sends `FileNews::NewTotal` after the
  libraries.

### #69 Small fixes from the M5 test session (batch 1)
- Kind: bug · Where: M5 · Opened and closed: 2026-12-14 · Commit: "Fixes from the end-of-M5 test session: batch 1"
- A5: a screen's Upload button tells a guest (or anyone who may not
  upload there) at once, instead of after the form.
- A6: Call again sends the remembered-computer token, so a session the
  board forgot logs in without asking.
- A8: `retrobbs-admin … | head` ends quietly (status 141).
- A9: on stop, the board sends no more file bytes and waits half a
  second, so what was sent is charged before the database closes.

### #33 Mail attachments, left out of M4 on purpose
- Kind: debt · Where: M5 5.7 · Opened and closed: 2026-12-13 · Commit: "M5 5.7: mail attachments"
- Letters carry up to 10 files, 25 MiB together (D-59), each encrypted
  on the sender's computer; the board keeps only ciphertext and Save
  opens them on arrival. See `plan-m5.md` 5.7.

### #61 Approving a member told nobody
- Kind: idea · Where: M3 · Opened and closed: 2026-12-13 · Commit: "Tell a member when they are approved (#61)"
- From the test session (C8). The board already re-reads accounts when
  the admin tool changes one; now a member approved while on gets a
  notice ("The sysop approved your account…") and the log a line
  (`approved while on`). The cached account is updated with it.

### #60 The terminal knew boards by address, not by key
- Kind: debt · Where: M2 · Opened and closed: 2026-12-13 · Commit: "File keys under the board's key, not its address (#60)"
- From the test session (B9). Keys, contacts, private chat histories
  and window sizes are now filed under the board key the call found
  (`Online::board_key`); files filed under the address move across on
  the next login. `localhost` and `127.0.0.1` are one board.

### #58 Smaller terminal glitches from the end-of-M4 test session
- Kind: bug · Where: M2–M4 · Opened and closed: 2026-12-13 · Commits: "Small terminal fixes from the test session, part 1 (#58)" and "part 2"
- From `tests/m4-guide-test.md` A20 and C16. The letter editor's toolbar
  is four fixed rows (no tall empty band; the paragraph menu ends its
  row, so nothing jumps). The Color menu shows filled swatches. Ctrl+A
  selects a screen field. A join refused for something else keeps the
  passwords (`Patch::KeepSecrets`; the board never sends passwords).
  Pressing Bulletins again brings its window forward. The board list
  keeps its columns still and drops an old error once the entry is
  saved. Form errors on the starter screens wrap inside their panels. A
  forum reply shows the topic above the editor. Changing the key
  passphrase asks for the current one, checked against the backup.

### #57 Screens didn't change by themselves
- Kind: idea · Where: M2 · Opened and closed: 2026-12-13 · Commit: "Clocks and minutes on keep time on the screen (#57)"
- From the test session (A20). Text items using `time.*`, `date.*` or
  `session.minutes_on` are kept by the resolver (`Resolution::ticking`);
  just after each whole minute the session fills them in again and sends
  them as `SetText` patches. Conditions, captions and tips still are
  worked out once (`screen-format.md` §10).

### #28 Key dialogs froze the window for a second or so
- Kind: debt · Where: M4 4.7 · Opened and closed: 2026-12-13 · Commit: "Key dialogs work on their own thread (#28)"
- Save, Unlock and Restore now run scrypt on a thread of their own,
  with a spinner and "Locking your keys…", "Unlocking your keys…" or
  "Opening the backup…" in the dialog; the window keeps drawing. Saving
  works on a copy of the keys (`Identity::duplicate`), so open keys stay
  in use meanwhile.

### #59 Disconnecting lost an unsent letter without asking
- Kind: bug · Where: M4 4.8 · Opened and closed: 2026-12-13 · Commit: "Ask before throwing away an unsent letter (#59)"
- Found in the test session (A18). Log off, Terminal → Disconnect,
  closing the main window and closing a Mail or Forums window now ask
  "Not sent yet" when an editor was typed into: Go back to it (or
  Escape) or Throw it away. The board marks buttons and menu items that
  may log off (`leaves`, beside `submit`), so the terminal knows which
  presses end the call.

### #54 The admin tool's rough edges
- Kind: bug · Where: M2–M4 · Opened and closed: 2026-12-13 · Commit: "Fixes from the end-of-M4 test session: batch 3"
- Found in the test session (A15–A17, B16, C8). A command it doesn't
  understand now shows that command's usage, not all hundred lines;
  `--help` and `--version` work; outside a board folder it says how to
  name one. `user flag` and `template flags` note a flag nobody defined;
  `template flags <name>` alone shows the flags (`none` clears them);
  `handles` notes a member's handle and refuses to allow one that wasn't
  reserved. `doc check` reports pictures missing from `documents/pictures/`.
  `user show` shows the real name and whether the member is approved.
  The usage text lost its stale lines. The log names the caller in
  "session ended", has no color codes in a file, and `RETROBBS_LOG=debug`
  no longer prints every database query.

### #55 Small things callers met
- Kind: bug · Where: M2–M4 · Opened and closed: 2026-12-13 · Commit: "Fixes from the end-of-M4 test session: batch 3"
- Found in the test session (A20, B3, B5, B6, B19). "On for" in Who is on
  counts up; the welcome screen leads to the `home` screen and greets a
  guest as one; its "You have mail!" button is no longer under the keys
  dialog; the main menu's tips name each tile's key; a forum window is
  titled after the conference it shows; an unticked box says "Please
  tick"; the Keys window opens below the menu bar; "/me" alone and other
  slash words are not sent to a chat. The Sysop notes document and the
  Sysop button's tip no longer mention commands and menus that don't exist.

### #56 The guides and specs disagreed with the program
- Kind: docs · Where: M4 · Opened and closed: 2026-12-13 · Commit: "Fixes from the end-of-M4 test session: batch 3"
- The test session's section B and C, item by item, in `guides/` and
  `docs/screen-format.md` (whose status line still said nothing was
  built). `starter/gen_starter.py` is marked out of date: the screens in
  `starter/screens/` are the source now.

### #47 Network errors were shown as library text with a web link
- Kind: bug · Where: M2 · Opened and closed: 2026-12-13 · Commit: "Fixes from the end-of-M4 test session: batch 2"
- Found in the test session (A17): "peer closed connection without
  sending TLS close_notify: https://docs.rs/…". The terminal now says what
  happened in plain words ("the board closed the connection without
  saying goodbye", "try 127.0.0.1", and so on) and never shows a link.

### #48 After a lost session, its windows stayed open and swallowed input
- Kind: bug · Where: M4 · Opened and closed: 2026-12-13 · Commit: "Fixes from the end-of-M4 test session: batch 2"
- Found in the test session (A5, B20). When the board does not take the
  call back (too late, or restarted), the terminal now closes the old
  call's windows, forgets its login and keys, and says to log in again.
  The line-dropped dialog no longer promises a minute it can't keep.

### #49 A private chat one side refused left the other on "Connecting…"
- Kind: bug · Where: M4 4.9 · Opened and closed: 2026-12-13 · Commit: "Fixes from the end-of-M4 test session: batch 2"
- Found in the test session (A11). A terminal that gives up on the
  handshake now says so to the other (`Wire::GaveUp`), which stops
  waiting and says why.

### #50 Signature verdicts were wrong after accepting new keys
- Kind: bug · Where: M4 4.8 · Opened and closed: 2026-12-13 · Commit: "Fixes from the end-of-M4 test session: batch 2"
- Found in the test session (A10). Verdicts were judged once, when a
  letter was opened, so in the same call the new keys still looked wrong.
  On the next call every older letter looked forged, because the old keys
  were forgotten. The terminal now remembers keys accepted before a
  change, and judges again whenever the contacts change.

### #51 Pictures in letters were never shown
- Kind: bug · Where: M4 4.8 · Opened and closed: 2026-12-13 · Commit: "Fixes from the end-of-M4 test session: batch 2"
- Found in the test session (A6). The board can't see inside a letter, so
  it can't name its pictures as it does for forum topics. The letter view
  now takes the names from the board's picture list. The editor's Picture
  chooser also asks for that list each time, so new pictures show up
  without logging in again (C12).

### #52 Pages without keys opened chats that could never connect
- Kind: bug · Where: M4 4.9 · Opened and closed: 2026-12-13 · Commit: "Fixes from the end-of-M4 test session: batch 2"
- Found in the test session (A8). A page now needs keys on both sides:
  without them the board says why. Page the sysop rings only sysops who
  have keys, and offers a message when none can be rung.

### #53 `user template … --minimum` changed nothing for a limitless template
- Kind: bug · Where: M3 · Opened and closed: 2026-12-13 · Commit: "Fixes from the end-of-M4 test session: batch 2"
- Found in the test session (A9). It only looked at the template's own
  rows, and `new user` has none (no limits). It now weighs each of the
  member's limits against the template, where no row means no limit.

### #37 Tab and Enter on the login screen went to the menu bar
- Kind: bug · Where: M2 · Opened and closed: 2026-12-13 · Commit: "Fixes from the end-of-M4 test session: batch 1"
- Found in the end-of-M4 test session (`tests/m4-guide-test.md` A4). egui
  moved its own focus to the Terminal menu on Tab, so the password typed
  next was lost and Enter opened the menu. The terminal now gives Tab to
  the screen while none of its own fields has focus, and Enter in a
  one-line field presses the screen's first form button.

### #38 Approval did not close Mail, Chat and paging
- Kind: bug (security) · Where: M3 · Opened and closed: 2026-12-13 · Commit: "Fixes from the end-of-M4 test session: batch 1"
- Found in the test session (A2): only the main menu's tiles were hidden.
  F3 and the Board menu still reached Mail and Chat, and a waiting member
  could write to members and talk in the lobby. The board itself now
  refuses mail, chat rooms and pages until the account is approved (read
  from the database, so approving works while they are on).

### #39 Changing the key passphrase left this computer on the old one
- Kind: bug · Where: M4 4.7 · Opened and closed: 2026-12-13 · Commit: "Fixes from the end-of-M4 test session: batch 1"
- Found in the test session (A1): only the board's backup took the new
  passphrase, so the next call's Unlock wanted the old one. Without a
  keyring the key file is now locked again with the new passphrase. The
  dialog also says the old passphrase and code stop working, confirms
  the change in the Keys window, and has its own title.

### #40 "Visit as a guest" needed a handle and a password
- Kind: bug · Where: M3 · Opened and closed: 2026-12-13 · Commit: "Fixes from the end-of-M4 test session: batch 1"
- Found in the test session (A3). A button for a formless handler
  (`guest`) no longer asks the terminal to check the form's required
  fields (`retrobbs_screen::FORMLESS`).

### #41 A member could keep the sysop's temporary password
- Kind: bug · Where: M3 · Opened and closed: 2026-12-13 · Commit: "Fixes from the end-of-M4 test session: batch 1"
- Found in the test session (A13). A new password must now differ from
  the current one.

### #42 `board.db` could be read by every account on the machine
- Kind: bug (security) · Where: M1 · Opened and closed: 2026-12-13 · Commit: "Fixes from the end-of-M4 test session: batch 1"
- Found in the test session (A14): made with mode 0644. It is now made
  0600, and an existing board's database is made private when it is next
  opened.

### #43 No way to set up or unlock keys after "Later" or "Not now"
- Kind: bug · Where: M4 4.7 · Opened and closed: 2026-12-13 · Commit: "Fixes from the end-of-M4 test session: batch 1"
- Found in the test session (A7). The Keys window now offers **Unlock my
  keys**, **Bring my keys here** or **Set up my keys**, and the status bar
  says "Keys locked" rather than "No keys on this computer".

### #44 The terminal warned that your own keys had changed
- Kind: bug · Where: M4 4.8 · Opened and closed: 2026-12-13 · Commit: "Fixes from the end-of-M4 test session: batch 1"
- Found in the test session (A12), after making new keys on another
  computer and restoring them. Your own handle's keys are now taken from
  the keys open on this computer.

### #45 A guest's page opened a private chat that could never connect
- Kind: bug · Where: M4 4.9 · Opened and closed: 2026-12-13 · Commit: "Fixes from the end-of-M4 test session: batch 1"
- Found in the test session (A8). Guests (and members waiting for
  approval) have no usable keys; their F5 now offers to leave the sysop a
  message, and they can't page other callers. A member who has no keys
  yet paging someone is still open, in the second batch.

### #46 "Change the key passphrase" said nothing of the recovery code
- Kind: bug · Where: M4 4.7 · Opened and closed: 2026-12-13 · Commit: "Fixes from the end-of-M4 test session: batch 1"
- Found in the test session (A1, A19). The dialog now says the old code
  stops working, and that unticking the box leaves no code at all. "I
  forgot it" no longer says the keys are on another computer.

### #34 "Write to the sysop" opened the Mail window without the sysop filled in
- Kind: idea · Where: M4 · Opened: 2026-12-13 · Closed: 2026-12-13 · Commit: "M4 step 4.10: starter board and the end of M4"
- A new screen action, `WriteMail("{bbs.sysop}")`, opens mail with a new
  letter. The board's sysop name is not always a handle, so a name that is
  no member's handle but is the sysop name becomes everyone holding the
  `sysop` flag.

### #35 The Page button in Who is on could fall off the window
- Kind: bug · Where: M4 4.5 · Opened and closed: 2026-12-13 · Commit: "M4 step 4.10: starter board and the end of M4"
- Found in the end-of-M4 check: with long "doing" text ("in the forums,
  looking at who is on, chatting") the button sat past the window's
  right edge. It now comes right after the handle.

### #36 Clicking a toolbar button took the keyboard away from the editor
- Kind: bug · Where: M4 4.3 · Opened and closed: 2026-12-13 · Commit: "M4 step 4.10: starter board and the end of M4"
- Found in the end-of-M4 check: after "• List" (or any toolbar change),
  typing went nowhere until the text was clicked. A toolbar change now
  hands the keyboard back to the text.

### #29 Typing in the terminal's own windows also pressed hot keys
- Kind: bug · Where: M4 4.7 · Opened and closed: 2026-12-13 · Commit: "M4 step 4.7: keys for private messages"
- Typing a key passphrase over the main menu opened Files and Mail. The
  screen read every key even while a key dialog, a chat line or a page note
  had the keyboard. It now reads keys only when none of the terminal's own
  text fields has focus.

### #30 The terminal froze while the system keyring did not answer
- Kind: bug · Where: M4 4.7 · Opened and closed: 2026-12-13 · Commit: "M4 step 4.7: keys for private messages"
- The keyring was asked on the drawing thread; a keyring waiting for its
  unlock prompt froze the window. It is now asked on its own thread at
  start, and the key steps wait for it ("Waiting for the system keyring").

### #31 A slow or busy computer could not open its own keys
- Kind: bug · Where: M4 4.7 · Opened and closed: 2026-12-13 · Commit: "M4 step 4.7: keys for private messages"
- age's scrypt refuses work factors more than 4 above what it measures this
  computer can do in a second, so under load "That is not the key
  passphrase" could come up for the right one. The limit is now fixed at
  our own work factor (18), and a file asking for more counts as damaged.

### #32 After restoring with the recovery code, the keys were locked with the code
- Kind: bug · Where: M4 4.7 · Opened and closed: 2026-12-13 · Commit: "M4 step 4.7: keys for private messages"
- Without a keyring, the copy on the computer was locked with whatever
  opened the backup, so the next call's "Unlock" wanted the code, not the
  passphrase. A code restore now asks for a new passphrase at once, which
  also makes a new backup and code and retires the old ones.

### #24 Two "Go" menus in the terminal
- Kind: design · Priority: medium · Where: M2 2.4 · Opened: 2026-12-13
- Detail: `retroterm` has its own Go menu (Back, Forward, Home, as
  terminal.md says), and the starter screens add their own `&Go` menu
  beside it, so the menu bar reads "Terminal  Go | Go".
- Choices: rename the starter's menu (for example "Board"); or let the
  terminal merge a screen menu with the same title into its own. Needs a
  decision.
- **Closed 2026-12-13 (M3 step 3.8, Q3):** the starter screens' menu is
  now "Board"; the terminal's Go menu stays as `terminal.md` describes it.

### #16 How the QR code reaches the `totp_setup` screen is not specified
- Kind: spec · Priority: normal · Where: M3 · Opened: 2026-12-13
- Detail: the QR code is different for every caller. The starter screen uses
  `Generated(plugin: "totp_qr", args: "")` and shows the secret as
  `{totp.secret}`; neither name exists in the specs.
- Fix idea: a built-in generator (not an add-on) that returns an `Image` item
  made on the server, and the placeholder `{totp.secret}` defined in
  `expressions.md` §3, visible only on this screen.
- **Closed 2026-12-13 (M3 step 3.6):** as the fix idea. `totp_qr` is a
  generator built into the server; `Generated(plugin: "totp_qr", args:
  "x y width height")` becomes an `Image` whose `src` is
  `generated:totp_qr`, a kind of asset only the server makes (a screen file
  that names one is refused). `totp.secret` is in `expressions.md` §3.5.

### #17 Screens cannot tell the board's join mode
- Kind: spec · Where: M3 · Opened: 2026-12-13 · Closed: 2026-12-13 · Commit: e8db5ca
- `bbs.join_mode` exists; the starter `newuser` screen shows the
  invitation field only in invite mode.

### #25 "1 members" on the login screen
- Kind: bug · Where: starter board · Opened: 2026-12-13 · Closed: 2026-12-13 · Commit: e8db5ca
- The count format: `{bbs.users:count(member)}` gives "1 member"; the
  starter screens use it for every count.

### #21 Times and dates on screens are UTC
- Kind: gap · Where: M2 2.3 · Opened: 2026-12-13 · Closed: 2026-12-13 · Commit: 39d771a
- Times are in the caller's time zone: their own, else the board's
  (`retrobbs-admin time-zone`), else the server's.

### #23 `client.current` is not worked out
- Kind: gap · Where: M2 2.3 · Opened: 2026-12-13 · Closed: 2026-12-13 · Commit: 39d771a
- `client.current` compares the terminal's version with
  `server.min_terminal`.

### #18 retroview could show sample values instead of placeholder names
- Kind: idea · Where: M1 · Opened: 2026-12-13 · Closed: 2026-12-13 · Commit: e1a15ab
- The side panel has editable samples for every name a screen's conditions
  use, and a "Sample values in placeholders" switch that shows them in text.

### #15 How a form handler reports an error was not specified
- Kind: spec · Where: M2 · Opened and closed: 2026-12-13
- Decided: the same screen comes back with `form.error` set and the
  non-password fields kept; written into `protocol.md` §5. No new message.

### #3 Only the Liberation fonts were bundled
- Kind: debt · Where: M1 1.4 · Opened and closed: 2026-12-13 · Commit: c9098bc
- Added Cinzel (`logotype`), Great Vibes (`script`), Noto Sans Math
  (`symbol`), Noto Sans Symbols 2 (`dingbats`) and Noto Sans Symbols as a
  fallback, all OFL; see `assets/fonts/README.md`.

### #10 Transitions jumped between screens with and without menus
- Kind: bug · Where: M1 1.3 · Opened and closed: 2026-12-13 · Commit: 11fea82
- The menu row came and went, so the picture changed size and the wipe was
  skipped. The menu row is now always shown.

### #11 The first letters typed into a field were lost
- Kind: bug · Where: M1 1.3 · Opened and closed: 2026-12-13 · Commit: 11fea82
- Keys were handled before the click that focused the field, in the same
  frame. Clicks are now handled first.

### #12 Debug builds drew too slowly to use
- Kind: bug · Where: M1 1.3 · Opened and closed: 2026-12-13 · Commit: 11fea82
- Unoptimized tiny-skia, cosmic-text and egui. Dependencies now build with
  `opt-level = 2` in the dev profile (`Cargo.toml`).

### #13 Tiled backgrounds broke at the window margins
- Kind: bug · Where: M1 1.2 · Opened and closed: 2026-12-13 · Commit: 0f9be08
- The margins drew one stretched copy instead of continuing the tiles.

### #14 Only 16 color names
- Kind: idea · Where: M1 · Opened and closed: 2026-12-13 · Commit: c8dfb5a
- `"gold"` was refused. All 148 CSS color names and `"transparent"` now work.
