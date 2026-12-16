# End-of-M11 test session (D-46)

Four testers, each Fable 5.2 at max effort, worked at the same time on 2026-12-15,
19:55 to about 21:50, each on a private board, display and ports of its own, from the
guides as they stood at commit 2ef6f5e (`guides/`, `docs/screen-format.md`,
`docs/expressions.md`) and the programs built from it, reading no source code, plans
or changelog. One area each: the screen builder, the member's terminal, running a
board with thea-admin and thea-conf, and add-ons, connections and security. These are
their four reports, as written. Their screenshots and logs were in a temporary folder
and are not kept.

98 findings in all, filed as grouped issues #126–#145 (milestone 11).


## Tester 1: The screen builder (issues #141–#145)

Tested 2026-12-15, 19:42 to 21:35, with the programs in `m11test/bin` (commit 2ef6f5e),
reading only `guides/admin.md` (mostly sections 12 and 19), `guides/conf.md`,
`guides/terminal.md`, `docs/screen-format.md` and `docs/expressions.md`.

### Summary

I made a board from nothing with `thea-admin init` (port changed to 127.0.0.1:28840 before
the first start), an admin (Sam) and a member (Ann), and then worked `thea-build` for about
two hours on display :92: a scratch screen `lab` with one of everything, a second screen
`menus/shop` from the Menu layout, and a changed `main`. I published `lab` six times
(once at a set time, once over a hand change, once over a damaged file, once after deleting
it), and checked the result as Ann in `thea-term`, with `thea-admin screen check/unpack/pack`
and briefly with `thea-view`.

How it held up: well for building. Nothing crashed or lost work in two hours, every tool
made its item, undo and the history list were dependable, and the words on screen are
plain almost everywhere. The trouble is at the edges where the builder promises that what
you see or check is what members get: the set-time publish skips the screen reader check,
See it as / Try it get `session.` conditions wrong, and Try it and the terminal disagree
about overlapping buttons. Those three are the ones to fix first.

All input was synthetic (python-xlib under Xvfb). Where that may matter I say so.
The terminal ran with `THEA_TERM_NO_AUDIO=1`, so I could not hear screen sounds; the
terminal did fetch `snd/owl.mp3` for the Sound item (it is in its cache).

### Findings

Severity: **bug**, **guide** (the guide is wrong or unclear), **small** (polish).

#### The three that matter most

**B1. Publish at a set time publishes a screen the screen reader check refuses.** (bug)
- Did: set the `lab` draft to be published at 21:05. At 21:01 added a hotspot with no
  words and saved. The builder warned in red: "This draft is set to be published on Dec 15,
  2026, 21:05, but 1 thing needs words for screen readers (Screen reader check…)." I left it.
- Happened: at 21:05 the board published it anyway. Builder: "The board published lab at its
  set time: members see it now." Activity log: "published the screen lab at its set time".
  The published `screen.ron` holds the hotspot with no `label`. A minute later, Publish
  (Ctrl+Shift+P) of the same screen (one button nudged three pixels, to have a draft) was
  refused: "lab isn't published yet: one thing needs words for screen readers first (listed
  in the window)."
- Also: the four ordinary problems of that draft (a button to a screen that doesn't exist,
  a flag screens may not set, a bad pattern name, a missing picture) went live too. Setting
  the time never showed the problem list, so "Publish anyway" was never asked; they appear
  only as warnings in the server log.
- Guide (19, Drafts and publishing): "A screen with buttons, fields or pictures a screen
  reader can't speak isn't published at all until they have words"; (19, For screen readers)
  "The builder won't publish a screen until it has them." Nothing says a set time is exempt,
  or that problems are not checked then.
- Evidence: `shots/b361.png`, `shots/b365.png`, `tmp/pub1/screen.ron` (line 290), `logs/server.log`.

**B2. See it as / Try it treat every condition with a `session.` fact as false, even `not session.guest`.** (bug)
- Did: opened the starter `main` with As: Ann (a member by username), As: admin, and
  As: new member; then Try it as Ann. Compared with Ann signed in at `thea-term`.
- Happened: in the builder Mail, Chat and Settings are drawn faded ("what they don't see")
  for Ann and for the admin, and Try it shows a main menu without them. The real Ann sees
  all three. To be sure, on `lab` I put one item in "Show only when `session.guest`" and
  another in "`not session.guest`": as Ann both were faded.
- Guide (19, Seeing it as members will): See it as "draws the screen as someone sees it…
  Their flags and the board's settings decide the screen's conditions"; Try it "shows the
  screen as that person sees it". The starter's own main menu is drawn wrong for everybody.
- Evidence: `shots/b388.png` (Try it as Ann), `shots/t003.png` (the real Ann),
  `shots/d399.png` (as the admin), `shots/b403.png` (both test conditions faded).

**B3. Try it and the terminal disagree on which of two overlapping buttons takes the click.** (bug, and guide)
- Did: the published `lab` had the hotspot "The second row" lying over the button
  "Flat one" (hotspot later in the list). Clicked Flat one in Try it and in Ann's terminal.
  Then sent the hotspot to the back, published, and did both again.
- Happened: hotspot on top: Try it says "Nothing happens: the button has no actions."
  (the hotspot took it); the terminal runs Flat one ("Flag switched"). Hotspot at the back:
  Try it runs Flat one; in the terminal the click does nothing. Same on `main`: I drew a
  button "The Lab" that partly covers Chat. In the terminal, pointing at the visible
  "The Lab" lights up Chat under it, and the click opens Chat.
- Guide: `screen-format.md` 7.1 says "where buttons overlap, the one **earlier** in the
  list wins", so the terminal follows the format and Try it doesn't ("makes the buttons
  work as they would for them", section 19). Section 19 never mentions the rule. It
  matters for snap boxes: "A hotspot is the one thing that may share a cell… it covers it
  exactly", but a hotspot dropped on a button's cell is later in the list, so on the board
  it never gets the click. The builder gives no hint when one button covers another.
- Evidence: `shots/b380.png`, `shots/t014.png`, `shots/b385.png`, `shots/t025.png`, `shots/t008.png`.

#### Other bugs

**B4. Files-tab changes are outside undo.** (bug)
- Did: Replace… on a picture, then Ctrl+Z; Replace that changes the file's name
  (cover.png to cover.jpg), then went back in the history list; deleted a picture item,
  removed its file, then Ctrl+Z.
- Happened: Ctrl+Z after Replace undoes the step before it. Going back in history
  brings back items that name a file that is gone (drawn empty, and saved so). After the
  third, Picture "img/photo.jpg" is back with no file, and nothing in Items marks it; only
  Publish says so.
- Guide (19): silent on what undo covers in the Files tab.

**B5. The "Show only when…" dialog offers an example that is refused.** (bug)
- Did: Ctrl+G (Put in a condition…), typed the dialog's own example `user.is_admin`.
- Happened: "That condition can't be read: at character 1: user.is_admin is not a name
  TheaBBS knows", and the message shows in the main window's status bar, behind the dialog.
- Guide: `expressions.md` 3.1 has no `user.is_admin`.

**B6. Undoing a reorder moves the selection to another item; Delete then removes it, locked or not.** (bug)
- Did: selected the Rectangle, Send to back (Ctrl+Shift+[), Ctrl+Z, Delete.
- Happened: after the undo, Selected shows the text "Hello lab" (the selection is kept by
  place in the list, not by item). Delete removed that text ("Deleted 1 item") though it
  was locked. Ctrl+A and the Items list also select locked items.
- Guide (19, Arranging and changing): "the lock keeps clicks, dragging and the arrow keys
  off it". It says nothing of Delete or Select all; a new admin will expect a locked item
  to be safe from Delete.

**B7. Resizing a snap box re-flows what is in it.** (bug)
- Did: a 2×2 box with a button in cell 1 and a hotspot covering the same cell; dragged the
  box's handle.
- Happened: the hotspot moved to cell 2 on its own ("3 of 4" became "4 of 4 cells full");
  seen twice. In the first try an item I had kept out with Ctrl, but lying over the box, was
  pulled into a cell, the card moved to another cell, and "Flat one" fell out of its cell
  and kept its old place and size.
- Guide (19, Snap boxes): "drag its handles to resize (what's in it follows)".

**B8. A "Kept between visits" screen that includes the footer is cached again for every minute.** (bug)
- Did: `lab` is "Kept between visits" and includes `parts/footer` (which shows
  `{user.username} · on for {session.minutes} min`). Visited it as Ann several times, signed
  out and in, and looked at the terminal's cache folder (`~/.cache/theabbs/screens`).
- Happened: every visit with a new minute count stored a new copy. After twenty minutes
  there were eleven copies of `lab`, holding "Ann · on for 1 min", "2 min", "4 min", "7 min"
  … "15 min", then "0 min" and "1 min" after signing in again. Some differ because I
  published in between, but the last two differ only in the minute (same size, a minute
  apart, nothing published). A copy is reused only when the same text comes up again, so
  the setting saves almost nothing for any screen with the standard footer. Members
  notice nothing; the cost is the sending and a cache that grows.
- Guide: `screen-format.md` 4.1: "Only the parts that do not depend on the member can be
  cached." The builder's Kept by members choice gives no hint either way.

#### Guide

**B9. Section 12 lists actions bare that need parts.** (guide)
- Did: typed `OpenForums` in What it does, as section 12 lists it.
- Happened: "line 1: an opening ( is missing", which doesn't say what goes inside. It needs
  `OpenForums(forum: "main", title: "…")`; the Add a step dialog also wants a window title.
  `Document` and `OpenLibraries` are listed the same way.

**B10. Try it and See it as show placeholders as written.** (guide)
- Did: Try it as Ann on `main` and `lab`.
- Happened: `{BBS.NAME}`, `{date.weekday} {date.today}`, `{user.username} · on for {session.min…`
  stay as they are, though the board name and the member are known. `thea-view` has
  "Sample values in placeholders"; the builder has nothing like it.
- Guide (19): Try it "shows the screen as that person sees it". Say that placeholders stay
  as names, or fill them in.

**B11. A photo's camera notes go to members with the screen.** (guide)
- Did: added `photo.jpg` (with camera notes) in the Files tab.
- Happened: stored unchanged in the screen and sent to members; no warning.
- Guide: `conf.md` 2 says uploads leave camera notes out by default; section 19 is silent.

**B12. "Selected shows every setting", but text has no Shadow there.** (guide)
- Did: looked for a text shadow; had to write `shadow: Some(Shadow(depth: 3, color: "black"))`
  under As screen format (which worked: "Changed. Ctrl+Z takes it back.").
- Guide (19): says Selected "shows every setting", then that As screen format is "for
  anything the fields don't cover".

**B13. Small things in sections 2 and 12.** (guide)
- Section 12 points to `starter/README.md`; a board folder has no such file.
- `init` prints `thea-server <folder>/thea-server.toml`; the guide gives the folder form.
  `init` has no port option, so a second board on one machine means editing the file first.

**B14. "Drag the tool onto the canvas" did nothing for me.** (small; not confirmed)
- Did: dragged the Text tool from the toolbox onto the canvas, fast and slow.
- Happened: nothing was made. This is very likely the synthetic drag (GTK's drag and drop
  seldom starts from injected events); please try it once by hand. Guide: 19, Making things.

#### Small

**B15. A fifth item dropped in a full 2×2 snap box** is put on top of an occupied cell with
no message, though "A hotspot is the one thing that may share a cell" (19). (small)

**B16. Fill patterns are drawn differently in each program.** (small)
`Pattern("bricks", "firebrick", "white")`: right in the terminal; in the builder at Fit (the
default zoom) it looks like plaid, right at 100 %; `thea-view` draws flat white. A bad
pattern name is a red checkerboard in the builder at Fit, gray at 100 %, a fine red checker
in the terminal, half red and half white in `thea-view`. The pictures in Versions
published… showed the bricks the first two times and flat white later, when the window
came up wider. Evidence: `shots/p_all.png`, `shots/b451.png`, `shots/v001.png`,
`shots/c413.png`, `shots/c421_422.png`.

**B17. Shown when → Choose… with no tests** says "Reads: Always shown" and "OK replaces
it", but OK leaves the box empty with a red "at character 1: empty" and the item keeps its
old condition. (small)

**B18. Menu bar dialog:** one click on a row opens its Change… dialog at once, though the
dialog says "Choose a menu to add items to it; choose an item to add after it". Choosing a
row always means cancelling a dialog first. (small)

**B19. Selected panel.** (small)
- At first start (1600 wide) the right dock is too narrow: words and Choose… buttons are cut off.
- The boxes for the looks, Kind of field and What it does are too narrow for their text
  (`Tint("#ffd70060")` shows as `int("#ffd70060")`).
- The panel keeps its scroll position when the selection or the screen changes, so
  Select in the screen reader check doesn't bring "Said by screen readers" into view.
- Left/Top/Width/Height show the old numbers during a drag, until release.
- "Kind of button" for a Raised and a Flat button selected together showed "Raised"
  grayed, not "(they differ)" (seen once; not checked again).
- The tip on "Said by screen readers" is cut off at the screen edge.

**B20. Items list.** (small)
- Fields are named only by id (Field "field1"), with no kind; a hotspot is Button "hotspot";
  three picture buttons using one file can't be told apart, there or in the check list.
- A picture whose file is missing, or a bad pattern name, has no mark; only Publish tells.
- Include's Screen is a plain text box, not a list of screens.
- After undoing a delete the item isn't selected again; after dragging two selected rows
  only one stays selected.

**B21. History list** opens at the oldest step, with "← now" out of sight at the bottom,
and some step names are stiff ("Change kept by members", "Change as screen format"). (small)

**B22. Canvas.** (small)
- Clicking the empty part of an arc's bounding box selects the arc; a polygon's point
  handles sit over its resize handles.
- The right-click menu near the bottom of the canvas is cut off.
- Ctrl+wheel zoom isn't anchored at the pointer sideways.
- A card dropped in a snap box is stretched to the cell although the box says
  "Pictures: Keep their shape".
- In Set the Tab order, an item hidden with the eye gets no number, though members tab to it.

**B23. Wording.** (small)
- "points" in the builder ("Sell something for points") where the admin guide (15) says credits.
- "lab isn't published yet: one thing needs words…" for a screen that is published; it
  means this draft. Likewise "Saved as a draft. Members still see the published screen."
  for a screen never published.
- The problem list says "is not in the package", a word the guide doesn't use; it shows
  captions with the ampersand (`the button "&Lab"`) while Items says Button "Lab"; and it
  says `screen "lab" does not exist` for a screen that exists as a draft not yet published.
- "Nothing happens: the button has no actions." doesn't name the button (it was a hotspot
  I couldn't see; see B3).
- `thea-admin screen check` on a damaged file: "not a valid zip file: invalid Zip archive:
  Could not find EOCD". The builder says it far better: "lab.screen is damaged: it isn't a
  screen file the board can read any more."
- A bad value in a color box shows escaped quotes (`"Pattern(\"brix\", …)" is not a color`);
  a bare pattern name typed in Fill says only "is not a color".
- Wipe names mix capitals ("Scroll, Up", "Uncover, up").
- In Versions published…, the version that was changed by hand is listed only as
  "1 item changed"; two entries had the same minute and nothing told them apart.
- After deleting the open screen the window title still says "lab — TheaBBS Screen Builder"
  while the header says "No screen open".
- After undoing every change the title still says "(changed)".

**B24. Layouts and New screen.** (small)
Save as layout turns "My Lab Layout" into `My_Lab_Layout` without saying so (New screen
lower-cases a name and says so first). The New screen dialog widens when a long layout
name is chosen, so Cancel lands where Make it was.

**B25. Toolbox:** the More row (Sound, Include, Condition) needs scrolling at the default
pane height on a 1000-pixel-high screen. (small)

**B26. Terminal:** a hotspot that has the keyboard focus shows nothing, so the fourth Tab
on `lab` seemed to go nowhere. (small)

### What worked well

- Making and changing things: every tool, words in place (Enter keeps, Esc doesn't),
  snapping with guide and distance lines, a run of arrow nudges as one undo step with
  Ctrl+S and the autosave ending the run, the history list both ways.
- The Files tab refuses fonts, fake pictures and sounds, SVG and ICO with clear words, and
  Replace… updates every use.
- Plain words: steps ("1. Opens the screen nowhere"), conditions ("Reads: Shown when the
  member is approved, or…"), the menu bar and timers, and status lines that end
  "Ctrl+Z takes it back."
- The screen reader check: Select, Use its tip, Only decoration, checking again as you
  type, and the contrast warning ("its contrast with what's under it is 1.2 to 1 (3 is the
  least)"). The Tab order mode is clear, and the terminal followed the order I set.
- The problem list names items in words and gives the command that fixes a flag.
- Publishing: Publish grayed with nothing to publish; Versions published… with pictures and
  Put it back as a draft; the hand-change warning and "Replace a screen changed elsewhere?";
  the damaged-file offer; Delete naming the screens that lead to it, refusing `main`, and
  the put-back path; one builder per board ("it is brought forward there"); set and
  cancel a time, both in the activity log.
- `thea-admin screen check`, `unpack` and `pack` did what section 12 says, by name and by
  path, with members seeing the change at once.
- In the terminal: the wipe, the timer message, the menu bar, conditions, the flag button,
  the missing-screen page and the instant reload on publish all worked.

### Left behind

All my processes are stopped, each by its PID (Xvfb 955428, kwin 955498, thea-server
955633, thea-build 956399, thea-term 1101840; I closed the viewer by its window, and the
second builder exited by itself, as one builder per board should). Everything I made is in `m11test/t1` (board, `shots/`, `logs/`, `scripts/`,
`tmp/`). `gterm-n.sh 92` made `scratchpad/home-92` and `scratchpad/run-92`. Nothing in
`/home/me/TheaBBS`, `~/myboard` or on port 28800 was touched.


## Tester 2: The member's terminal (issues #127, #130, #138–#140 and others)

Tested 2026-12-15, about 19:41 to 21:25, programs from `m11test/bin` (commit 2ef6f5e).
Read only `guides/terminal.md`, `guides/admin.md` and `guides/conf.md`.

### Summary

I set up a board from nothing as admin.md says ("Owl Hollow BBS", 127.0.0.1:28850, join by
approval, guests on, four libraries: Main, Uploads, Music, Pictures; two chat rooms) and was four
people on four terminals under Xvfb: Sam the admin, the members Ann and Bob, and a guest (plus a
24-letter member who joined by accident and came in handy for the approval tests).

I worked through all 17 sections of terminal.md: the board list (add, edit, export, import, remove),
signing in and joining, waiting for approval, two-step sign-in, Remember this computer, keys and
recovery, the main menu, forums and the editor, mail with attachments, search, Who's online, chat
requests, private chat, chat rooms, broadcasts, the libraries (list, gallery, details, downloads,
viewer, uploads with camera notes, approval), music, ratings, allowances, settings and About you,
the games corner, what guests get, the admin's windows in the terminal, and then the breaking:
odd input, the same member on two terminals, an admin disconnect, and a board that stops.

**How it held up: well.** Nothing crashed, nothing hung, no letter or post was lost, and almost
every message the terminal gave me was clear and matched the guide. What I found is one privacy
slip in the starter board (T1), a layout bug that defeats "click the same stars again" (T2), a
video picture fault that needs a look on a real desktop (T3), a few places where the guide and
the program disagree (T6 to T11), and a long tail of polish.

**What I could not hear or do.** There is no sound card: the terminal started without
`THEA_TERM_NO_AUDIO=1` (one ALSOFT/PipeWire error in its log, nothing more), but music, video
sound and screen sounds were silent. I judged music by the bar's clock, the queue and the
allowance counters, and screen sounds only by the Terminal menu's **Play sounds** tick. All input
was synthetic (XTEST under Xvfb with kwin_x11); where that may matter I say so.

Screenshots are in `shots/` (names below), working notes in `notes.md`, my scripts in `scripts/`.

### Findings

#### Bugs

**T1. bug. The starter board lets every member and guest read "Admin notes" through Search.**
Did: on the fresh board, as Ann, searched for "waiting"; as a guest, searched for "admin".
Happened: both got **Documents (1): Admin notes**, and a click opened it in a window. The fresh
`thea-server.toml` has `[search] hide_documents = []`. Guide: terminal.md §8 says Search finds
"only what you may see"; admin.md §8 says every document can be found unless it is listed in
`hide_documents`, and even gives `"admin"` as the example, but the starter board ships with the
list empty. A new admin will not know to do this before writing notes there. Shot s21 (member), OCR u09 (guest).

**T2. bug. Rating stars move once a file has a rating, so "the same stars again" hits other stars.**
Did: in the viewer, clicked star 1 of an unrated picture, then clicked the same spot again.
Happened: the text beside the stars grows from "not rated yet" to "★ 1.0 (1) · yours: 1" and the
stars shift about 32 px left; the second click landed on star 3 and made it a 3, not "taken
back". The music bar does the same when the Files window is wide (seen at 1400 px). In a window
of the default width the bar squeezes the **Sound** label instead (it turns into a lone "…"),
the stars stay put, and taking back works (3 stars, same star again, "not rated yet"). In the
details pane the stars are at the left with the text after them, so they never move, and taking
back works there too. Guide: §7 Ratings, "Click the same stars again to take your
rating back." Shots d05, d06, d08 (viewer), e04 (music bar).

**T3. bug, to be confirmed on a real desktop. H.264 videos play with green blocks across the
bottom fifth of the picture.** Did: viewed three H.264 clips I made with ffmpeg (320x240 high
profile, a baseline one, 640x480) and one VP8 WebM. Happened: all three H.264 clips showed the
bottom fifth as green blocks all through playback; the WebM was clean, the board's thumbnails of
the same clips were clean, and ffmpeg decodes the files cleanly. Space, seeking, F11 and Esc all
worked. This is under Xvfb (no real screen), so it may come from the decoder or drawing path
used there; the machine has the va, nvcodec, vulkan, openh264 and libav GStreamer plugins. Guide:
§7 viewer. Shots d10, d11, d13.

**T4. bug or decision. One song can run far past the music allowance.**
Did: gave members a music allowance (`music_bytes`, admin.md §6) of 250 KB a day; with 40.1 KB
left, played a 141.5 KB song. Happened: it played in full; the counter then read "250.0 KB allowed, 351.4 KB
used, 0 bytes left". Only a *new* song started at 0 left is refused; songs already played that
day replay free, even at 0 left. Guide: §7 Allowances says a download that would go past what is
left "is refused before it starts" and that music is "refused politely when used up": true to
the letter, but a reader expects music to be held to its number as downloads are, and the free
replays are not mentioned. With real songs (5 to 10 MB) the overshoot is a whole song. Shot e16.
Also: `thea-admin stats` shows no music figures, so the admin cannot see any of this.

**T5. bug (looks). A long "A line about you" is drawn outside its box on the Settings screen.**
Did: Settings, About you, typed a line of the full 160 characters and saved. Happened: the limits
(40 and 160 characters) hold and "Saved. Members can find you by these in Search." shows, but
back on the Settings screen the line runs past the right edge of its field, across the gap and
on to the right of the next panel. Guide: §15. Shots g03, g04.

#### The guide is wrong or unclear (and one message that misleads, T10)

**T6. guide. §4 names two main-menu keys that do nothing.** The guide says "**B** Announcements
and **L** Sign out". On the starter board the tile is **News** with key **N** (tip:
"Announcements from the admin (key N)") and **Sign out** is key **S** (tip: "Leave the board
(key S)"). B and L do nothing. F, I, M, C, W, R are right. The guide also says "Announcements"
where the screen says "News".

**T7. guide. "Click a song … to play it" is true only in the gallery.** In the Thumbnails view a
click on a song starts it at once (the queue then holds the whole library, standing at that
song). In the Details list a click only opens the song's details; you then press **Play**
there. §7 Music reads as if a click plays in both views. One more thing the guide leaves open:
**Play** with a queue already there replaces the queue.

**T8. guide/small. Music "waits while a video plays", but then stays stopped.** Music paused when
I opened a video, as §7 says; after I closed the viewer it did not start again until I pressed
play. Either resume it or say "pauses".

**T9. guide/small. A found forum message is not "framed in yellow".** §8 says a forum result
opens "scrolled to the message and framed in yellow". It opens and scrolls rightly, but the
frame is a thin gray line on white (pixel color #CDC7C2), looked at 0.6 s and 2.5 s after
opening. Easy to miss which message was meant.

**T10. small. With the board down, "Connect again" blames the address.** Did: stopped my board
with four terminals on it, then pressed **Connect again** before starting it. Happened: "Could
not connect to localhost:28850: this computer could not use that address. If it is localhost,
try 127.0.0.1." The address was fine; nobody was answering. A member would start doubting their
board list. (The first dialog, "The board closed the line. Come back soon…", is good.) Shot w02c.

**T11. guide. Small gaps and mixed words.**
- §11 does not say a key passphrase needs at least 12 characters (the dialog tells you).
- "Call" and "visit" are mixed, in the guide and on the screens: §2 "the windows of the old
  call", §7 "your next call", §8 "last called"; Search shows "1 call · last visit 2026-12-15";
  Mail says "They will at their next call."; the Forums screen says "since your last visit".
- §8 says a hidden profile shows the username "and nothing else"; it also shows the
  member-since line and **Write to …**.
- §8 names only the Files screen's **Search for a file**; the Forums screen has **Search the
  forums** too.

#### Small things (polish)

**T12. small. Guests (§3, §7).** The Mail and Chat tiles are gray ("for members"), but **F3** still opens
the Mail screen with live-looking buttons; **Open my mail** then says "Guests have no mail. Join
the board to write to the members." The News document, as a guest's search finds it, reads
"visit number 0". The status bar shows **Do not disturb** for a guest, who cannot be invited
anyway. **Visit as a
guest** works even with a username typed in (the guide says "left empty"; harmless).

**T13. small. Music bar and queue (§7).** Queue rows show file names (owl.mp3) while the bar shows
the song's name (Owl Song), and each row has a lone "…" before the ✕ (shots e06, e10, e12).
After the queue ends the bar shows the file name with no title or artist (e13). The refusal
text is cut off with no tooltip: "You have played as much music as your allowance gives for
now. Downl…" (e19, e20). The Files window makes itself wider (1000 to 1069 px) when the bar
first appears.

**T14. small. Files window (§7).** At its first size (1000 px) the **About** column shows only "A"
(d02, w11). "waiting for ap…" is cut off in the list. An approved upload does not show as
approved until **Refresh**. The window opens the first library by itself, which marks its files
as seen. Opened from a search result the window is titled "General files · …", from Browse
"Main libraries · …". A member's own upload simply has no stars; a word saying why would help.
"By" says "admin" where the CLI says "the admin".

**T15. small. Board list and sign-in (§2, §3).** Pasting a URL into **Add a board** answers "put an IPv6
address in brackets: [::1]:28800" (wrong advice for a URL). A board added by address on the
command line is named by its address though its name is known. Empty sign-in says 'Please fill
in "Your username".' (the placeholder, not the label "Username"). On screens with fields, plain
letters are hot keys whenever no field has the focus: typing after a click that missed the
field pressed **New member** on the sign-in screen and turned on the Games corner in Settings
(my synthetic clicks, but a real member can miss a field too). A 24-letter username clips the
bottom bar's "on for N min".

**T16. small. Forums and editor (§6, §14).** The word counter leaves out one-letter words ("Half a
thought" is "2 words") and says "0 words" when you open **Change** on a message until you type.
A deleted message still offers **Reply** and **Quote**. The forum is "General discussion" on
the screen and "General" in the window. The Forums screen keeps saying "3 new messages since
your last visit" after all are read.

**T17. small. Search and profiles (§8).** **Report** with an empty box does nothing and says nothing.
After the "Thank you" dialog the Search window drops behind the main window. The News document
is found with personal text in it ("Welcome, Ann. This is visit number 1…").

**T18. small. Chat (§9, §10, §13).** A line refused by the flood limit comes back into the box, and the next
refused line is added to it (seen at machine typing speed). A 1200-character line in private
chat is cut to about 500 with no word said. The notice popup covers the **Note** box of the
small Who's online window for a few seconds. Turning a room's log on does not tell members
already inside. With two terminals, the list offers **Invite** on your own other session, and
you can hold a private chat with yourself (it works, which is the odd part).

**T19. small. Uploads and approval (§7; admin.md §8, §16).** The camera-notes tick box also
shows for a JPEG that carries only an encoder comment. The waiting list says "oldest first" but
is in name order. The bonus field says "MiB", the letter to the uploader "2.0 MB". At 800 px
window height the confirmation row is clipped. The mail attachment row says "21 bytes",
Transfers says 1.7 KB for the same file (the sealed size).

**T20. small. Settings and games corner (§15).** An impossible date (1990-02-30) gets the format hint
"Birthday: a date as year-month-day, like 1984-03-14." though the format was right. With the
games off, the Games corner shows "Playing now:" and "Your points:  · games won:" with nothing
filled in, and **Play trivia** says "That is not running on this board just now."

**T21. small, admin side, seen in passing.** admin.md §8's command block leaves out `file
ratings` and `file clear-ratings`. `file pending` prints "looks like and 3 more". The starter News says "File
libraries open soon" after libraries exist. The activity log files broadcasts and admin
messages under the kind "chat request". The profile-field synopsis says `--shown-to
members|admins`, the example uses `admin` (it worked). `user list` prints "1 visits". The
main window is titled with the program file's name ("… — thea-term", or just "thea-term" on the
board list). A guest's message to the admin shows its `<b>` and
`{user.name}` as typed in `thea-admin admin-messages` (right, I think; I did not see it in
Sam's mail).

### What worked well

Setting the board up from admin.md went without a hitch. Joining, the waiting state (gray tiles
"after approval") and approval while online (tiles open at once, with a notice) are clear. The
forum editor, spelling, "Not sent yet" on closing, mail with attachments and folder search,
letters from the board with reasons, private chat with its history and "kept only on this
computer", safety numbers that match on both sides, key recovery with the code (old passphrase
and code stop working, as promised), two-step with a wrong and a right code, Remember this
computer (skips password and code) and **Forget this one too** (the board list loses **Someone
else**, and the next sign-in asks for password and code again), Change your password (wrong
old one, too short, two that differ: each refused in a plain sentence), the Terminal, Go
and Window menus (with **Try the editor**), **What it holds** for a zip, Do not disturb, the "rings for a minute" request to the
admin, chat rooms with @mentions and the flood limit, broadcasts to all and to one, the gallery,
the viewer, downloads and the Transfers window, camera notes left out or kept (checked with
exiftool; the member's own file is never touched), duplicate refusal, rating weights (5, 5, 1
gives ★ 4.6 (3)), no stars on your own upload, profile reports and hiding (the open Search
window follows at once), export and import of the board list: all did what the guide says, and
the words on the screen were plain and kind throughout.

Breaking things was dull, in the good way. The same member on two terminals: both listed, both
get notices, keys come over with "Bring your keys to this computer". Admin disconnect: the guest
lands on the board list with "The admin disconnected you: Closing the guest desk for tonight."
A stopped board: every terminal says "The line dropped … Come back soon, and the board takes you
back to where you were. Later, or after the board restarts, you sign in again."; after the
restart **Connect again** gives the sign-in screen with "The board did not keep your place: sign
in again", the old windows are gone, and a remembered member is let straight back in. Wrong
names, empty forms, bad dates, unknown commands and over-long text were all refused with a
sentence that says what to do.

### Not tested

- "A visit that comes back within about a minute carries on where it was" (§2): I had no way to
  drop a line without stopping the board (no root).
- Hearing anything: music, video sound, screen sounds.
- Running out of time (guest's 30 minutes, "when the time is up"), invitation codes, ratios.
- **Someone else** (seen on the board list, not pressed), the key-changed warning and **Trust
  the new key**, **Upload a file** as a guest.
- H.264 playback on a real desktop (T3).

### Housekeeping

Everything I made is in this folder (`board/`, `home-*/`, `dl-*/`, `shots/`, `logs/`,
`scripts/`, `exports/`, `media/`, `made/`, `up/`); the helper `gterm-n.sh` keeps its own
`run-93` and `home-93` in the scratchpad. I changed nothing else, never touched port 28800 or
the real board, and stopped my own processes by PID at the end (four terminals, the board,
kwin_x11 and Xvfb :93); nothing of mine is left running.


## Tester 3: Running a board (issues #130–#134, #137, #139, #140)

Programs from commit 2ef6f5e (`thea-admin 0.8.0-dev`), tested from `guides/admin.md` and
`guides/conf.md` only, with `guides/terminal.md` and `docs/expressions.md` to check the
members' side. No source, plans, decisions or earlier reports were read.

### Summary

**What I did.** Made a board from nothing with `thea-admin init` ("Harbor Light BBS", port
28860), ran it as its admin for about two hours, and did each job both ways where the guides
offer both: `thea-admin` and `thea-conf`, each time checking in a member's terminal that it
took effect. Covered: the settings file (good and deliberately wrong), access / join modes /
invitations / guests / walled garden / two-step / locked tiles / reserved usernames, members
(create, approve, wait, templates, flags, credits, last day and `expired`, temporary
password, remove, remove and erase, reports, pictures, profile fields), templates and flags
with allowances (time, downloads, music), permissions, forums, libraries (scan, uploads and
approval, camera notes both ways, ratings and `clear-ratings`, prices), chat rooms, mail,
documents, time zone and chat hours, backups and restore (both tools), credits, all four
Admin-menu windows in the terminal, the activity log and scheduled jobs. Then the breaking:
bad settings, odd names, removing things in use, two admins at once, changes under members
who are signed in.

**How it held up.** Well. No crash, no panic, nothing in any log but three expected
warnings. Nearly every bad value is refused with a sentence a person can act on. The
only-admin guard held against everything I threw at it but one (A6). Removing forums,
templates and flags says first what goes with it, keeps what must stay, and members who are
on at the time are let down gently. Restore does what the guide says, to the letter.
The real problems are few: one instruction that can't be followed (A1), a music allowance
that leaks (A2), two wrong things after an account is removed (A3, A4), and a board that
starts happily with no home screen (A5).

**Worked well** (a sentence or two each, as asked):
- *Removing things.* Forum with libraries: refused in both tools. Forum with a topic: "Its 1
  topic and 1 message go with it, and can't be brought back. Type games to go on". Template in
  use: asks, with `--yes` for scripts; `new member`, `restricted`, `guest` and the `expired`
  template each refused with its own reason. Flag in use: "1 member and 1 template have it
  now, and nothing remembers which"; the admin flag stays ("gives every admin power, so it
  stays"). A member with the removed forum or room open gets "That topic is no longer there"
  (typed text kept) or "That chat room is gone".
- *Two admins at once.* Five races, all handled: thea-conf rejecting an upload approved a
  second earlier on the command line ("is approved already: remove it instead"), a member
  removed elsewhere ("that member is no longer on the board"), a report answered elsewhere, a
  template removed elsewhere ("that template is no longer on the board", and not brought
  back), and the board started behind thea-conf's open Restore question (refused).
- *Backups and restore.* Every command in section 14 works as written; `keys/secret.key`
  really is never in the zip and is untouched by a restore; `before-restore-<time>` holds what
  was replaced; later backups don't swallow those folders; scheduled backups honor folder,
  keep and library files ("Deleted 1 older one").
- *Erase.* Lists the files first, wants the exact username on a terminal, refuses without
  `--yes` in a script; afterwards the erased words are not in `board.db` or its `-wal`.
- *Settings file.* A misspelled setting, unknown section, bad port, text for a number or
  broken TOML stops the start and points at the line; port in use, a second server on the same
  board and `init` on an existing board are all refused clearly.
- *Live changes.* Approval, flags, credits, prices, permissions (Admin-menu items vanish at
  once), camera notes, time limits and removal all reach a signed-in member within a second
  or at the next minute.

### Findings

Severity: **bug** (program wrong), **guide** (guide wrong or unclear), **small** (polish).
Most important first.

#### Bugs

**A1. "Move them to another forum" can't be done.** *bug (and guide)*
- Did: `thea-admin forum remove main`. Then tried to do what it said.
- Happened: "It still has 4 file libraries: move them to another forum or remove them first."
  But `library set uploads --forum puzzles` answers "give --title, --description, --folder,
  --writable yes|no, --moderated yes|no or --view details|thumbnails", and thea-conf's
  library page has no forum setting either. The only way is `library remove` and `library
  create … --forum`, which forgets titles, descriptions, download counts, ratings and
  permissions.
- Guide: admin.md s7 ("move them to another forum, or remove them, first"), s8 ("**Another
  forum.** `--forum <name>` puts a library in another forum"), conf.md s5 ("move or remove
  them first"). `--forum` exists on `library create` only.

**A2. The music allowance can be overrun by a whole song.** *bug*
- Did: `template allow "Zoë's" music_bytes day "250 KB"`; Carl played owl.mp3 (166.1 KB),
  then third.mp3 (169.1 KB).
- Happened: both played in full. `user show Carl`: "music streamed per day: 250.0 KB allowed,
  335.2 KB used, 0 bytes left". Same earlier with 100 KB a day: 198.4 KB used. Only the next
  new song is refused. A member with one byte left can still start any song.
- Guide: s6 promises "a download that would not fit what is left is refused before it
  starts"; for music it says only that it counts against `music_bytes`. Either refuse before
  the song starts, or say that a started song runs to its end.

**A3. A removed member's uploads become the admin's.** *bug*
- Did: Ann uploaded harbor-photo.jpg, I approved it, then `user remove Ann`.
- Happened: members' Files window shows "By: admin"; `file show uploads harbor-photo.jpg`
  says "uploaded by: the admin". Her forum posts and log entries do say "a former member".
  (`file show` also says "the admin" after `file uploader … nobody`.)
- Guide: s5, "What they wrote for others stays, shown as by 'a former member': posts,
  uploads, chat lines"; s15 says files with nobody "have nobody".

**A4. Erase rewrites the username wherever the word appears in the log.** *bug*
- Did: `user remove Pat --erase`; then made a member called `Uploads` and erased it.
- Happened: "pat-notes.txt approved" became "a former member-notes.txt approved". After
  erasing Uploads: "harbor-photo.jpg to a former member, waiting for approval", "camera notes
  in a former member left out", and my own notice reads "Hello a former member, the admin
  here". Case is ignored. A member called The, Main or Chat would wreck the log.
- Guide: s5, "other entries that named them say 'a former member' instead": names, not words.

**A5. The board starts with no home screen, or no screens at all, and says nothing.** *bug*
- Did: in thea-conf's settings-file part set home to `nosuchscreen`; separately put
  `screens = "nosuchfolder"` in `[paths]`.
- Happened: thea-conf: "Saved server.home. The board uses it from its next start." `screen
  check` found nothing wrong, the board started without a warning, and every member landed on
  "Screen missing … The admin has been told" after signing in (the log warns only then). With
  the screens folder misspelled the board also starts and listens, silently. (A missing
  documents folder does produce "screen problem" warnings at start.)
- Guide: conf.md s2 says a setting "is checked the way the board checks the file".

**A6. The only admin can be locked out by a last day.** *bug*
- Did: `user expires Sam 2026-12-01`, `expired refuse`.
- Happened: no warning from either; Sam refused at sign-in: "Your account has expired. The
  admin is told you came by, and can renew it." (The admin was not available to tell.) Fixed
  with `user expires Sam never` on the board's computer.
- Guide: s5, "The board's only admin can't be removed, and can't lose `admin` either". Every
  other route is guarded: `user flag -admin`, `user template`, `user wait`, `user remove`,
  `template flags`, `template remove`, thea-conf's Remove, and `expired <template>` at
  sign-in (the board logs why and lets the admin in).

**A7. On the command line, rooms, libraries, members and profile fields are removed without a word.** *bug / small*
- Did: `room remove lobby` (Pat was in it, it kept a log), `library remove music` (3 files,
  a rating), `user remove Ann` (she was on), `profile-field remove age` (1 answer).
- Happened: each done at once: no question on a terminal, no `--yes` needed in a script.
  thea-conf asks for the first three ("Members in it are put out, and its log goes too.";
  "The board forgets it, its files' titles, descriptions and download counts, and its
  permissions…"; a three-button dialog for a member). Forums, templates and flags do ask on
  the command line. Also: a flag made `--everyone` is removed without asking though every
  member holds it, and `trusted_uploader`, which the board itself acts on, goes like any
  other.
- Guide: s9's synopsis has no `--yes` for `room remove`, so the guide matches the program; the
  two tools don't match each other. One typo in a username is an account gone.

**A8. Making an admin through a template leaves almost no trace in the activity log.** *bug / small*
- Did: `template create powerful`, `template flags powerful admin`, `user template Carl
  powerful --minimum`; also `template allow …` several times and `user password Carl`.
- Happened: the log has only "gave Carl at least what powerful gives". `template create`,
  `template flags`, `template allow` and `user password` write nothing. Everything else I
  tried is logged.
- Guide: s17, the log holds "settings you changed".

**A9. Two backups in the same second: one fails with a raw database error.** *small*
- Did: two `thea-admin backup` at once.
- Happened: one made its file; the other: "copying the database: database: error returned
  from database: (code: 5898) disk I/O error". Nothing was damaged.
- Guide: s14 says backups are taken "safely while the board runs".

#### Guide

**A10. Section 5 still says removal doesn't exist.** *guide*
- admin.md s5 ends: "Rooms, forums, templates and flags can't be removed yet." Sections 6, 7
  and 9 describe removing each of them.

**A11. The guide's own examples fail as printed, because of spaces.** *guide*
- `template allow club ratio_free_bytes ever 10 MB` (s6) → "is not a command this tool
  knows", followed by the whole usage. `"10 MB"` or `10MB` works. The same for the template
  `new member`: `template show new member`, `user template Pat new member`, `expired new
  member` all fail the same way, and no passage says to quote it. (`job at backup weekly on
  Sunday at 04:00` does work unquoted, which makes it harder to guess.) A one-line hint
  ("put names and amounts with a space in quotes") in the error would save a new admin an
  evening.

**A12. Removing a template with limits sets its members free.** *guide*
- Did: removed a template that allowed 5 MB a day; its member then had no limits at all.
- Guide: s6 and both tools say members "lose its flags and allowances", which reads as losing
  something. Say that limits go too. Also conf.md s4: the Remove… question "says first who is
  on it"; it gives a count ("1 member on it loses…"), never names, and a flag's removal
  doesn't name the screens that test it.

**A13. thea-conf can't make an account, and nothing says how the joining template is chosen.** *guide*
- conf.md opens with "set up the whole board without typing a command", and the walled-garden
  text says only you make accounts; the Members page has no way to make one (`user create`
  only). And `template remove "new member"` says "choose another for that first": no command
  or passage tells how.

**A14. Music is in no statistic.** *guide (or bug)*
- Did: Carl played two songs; ran `stats`, `stats user Carl`, `stats file music owl.mp3`,
  `activity`.
- Happened: all zeros, "Most used files, ever: none", nothing in the log. Only `user show`
  knows (bytes used).
- Guide: s8 lists "pictures viewed, videos streamed and files downloaded" and the house rules
  tell members the admin sees what they "download and watch". Count songs, or say they aren't
  counted.

**A15. Guests already on stay on.** *guide*
- `guests off` and `walled-garden on` leave a guest who is on the board on it until their
  visit ends. s4 doesn't say (it does say so for `access local`).

**A16. Small errors of fact and leftovers in the guides.** *guide*
- All three guides say "as of milestone M10".
- admin.md s1: "The five programs end up in `target/release/`": there are six (`thea-build`).
- s6: "these flags: `admin` … and `games`": the board also has `trusted_uploader` (s8 uses it).
- s6: "0 of all four file allowances": there are five now (`music_bytes`).
- s8 synopsis lacks `library set --moderated`, `file ratings`, `file clear-ratings`, and
  `permission … --library`, all used in the text below it.
- s8: "Libraries belong to a forum **forum**"; s7 and s8 say "a staff-only room" of a forum.
- s9: "Turning the sign out deletes what was kept." (meant: turning the log off)
- s17: "sign-ins and logoffs". s16 and terminal.md s4: "a **Admin** menu".
- conf.md s6: 'nobody answered "Page the admin"' (the button is "Ask the admin to chat").
- conf.md s2: the new invitation code is "shown at the top"; it is under "Make an invitation".
- terminal.md s4: "**B** Announcements"; the starter tile is "News", key N.
- docs/expressions.md: `<period>` is `call` (the guide says `visit`; both work).
- s5 profile fields: synopsis `--shown-to members|admins`, example `--shown-to admin` (both
  work). Examples use "machine / Europe/London" in places, "computer / America/Chicago" in others.
- s14: after `backup folder`, automatic backups left in the old folder are never pruned; not said.
- s5 `user show`: a per-visit allowance shows only "1 minute allowed", not used and left.

#### Small

**A17. A member on the out_of_time screen can't be rescued.** *small*
- Did: Carl ran out of time (the whole sequence matched s6 to the minute); I then set his
  template's minutes to `unlimited`.
- Happened: he stayed on "Time is up" and was signed out two minutes later anyway. Not in the guide.

**A18. The admin can hand out a held or reserved username at once.** *small*
- `user create Ann` straight after `user remove Ann`: "Made Ann." The hold stays listed
  ("Held after removals: ann (until 2027-03-15)"). `user create admin` works too, though
  reserved. With the new Ann, the old Ann's letter in Pat's inbox reads "From Ann".
- Guide: s5, held "so nobody can pass for them". A warning would do.

**A19. A letter from a removed member checks its signature for ever.** *small*
- Pat's inbox after `user remove Ann`: "Checking Ann's signature…", never resolved.

**A20. `flag define` on an existing flag quietly drops "screens may set it".** *small*
- `flag define badge --description "…"` → "Defined badge.", and the flag is no longer
  screen-settable (on `games` this breaks the Settings switch; `screen check` then reports two
  problems). An omitted description is kept; an omitted switch is not. The guide doesn't say
  `flag define` changes an existing flag at all.

**A21. thea-conf's settings-file boxes accept nonsense.** *small*
- Number boxes: "abc" saves 0, -7 saves 0, a huge number saves 1000000, each "Saved …". The
  listen box answers a bad address with the raw "invalid socket address syntax". A red
  message stays in the status bar after the value is put right, and when Reports… is
  opened on the same page. In the file itself `upload_credit = 5000` (a percent) is accepted, and a typo in
  `paths.database` silently starts a new, empty board.

**A22. A library's folder can be anywhere.** *small*
- `library create etclib "Etc" --folder /etc` → "Made the library … folder /etc. Put files
  there and run: library scan etclib". `--folder ../../outside-board` makes that folder
  outside the board at once. A question for folders outside the board would be kind.

**A23. Times come in three zones.** *small*
- thea-admin, thea-conf and the screens use the board's zone (22:35 EST). The terminal's Admin
  → Activity log window and the chat rooms use the computer's (20:35). Backup file names and
  their "made" times use the server's ("theabbs-auto-2026-12-15-201532.zip", "-07:00") while
  `backup schedule` says of the same file "The last ran at 2026-12-15 22:15 EST".
- Guide: s13 speaks of screens only.

**A24. The Admin menu outlives the sign-in.** *small*
- After the line drops and the terminal reconnects to the Sign in screen, the Admin menu is
  still there with all four items. They do nothing (the board logs "ignored: an Admin window
  before signing in"), which is right, but the menu should go.

**A25. Messages that say the wrong thing.** *small*
- `file approve`: "Ann hears by mail at their next visit" while Ann was on and had the letter
  within a second. Broadcast to one offline member: "Sent to Bob".
- `usernames` ends "`handles allow <handle>` lets one go early." (old words; the alias works).
- The board's start-up warning says 'conference "main" does not exist'.
- `invite create --days -1`: "an invitation lasts 1 to 3650 days"; `--days 0` is accepted
  ("no end date").
- `flag remove admin` on a terminal asks "Type admin to go on:" and only then refuses;
  thea-conf's Remove… for the only admin shows the whole dialog and then refuses.
- Restore of a wrong file: "not a zip file: invalid Zip archive: Could not find EOCD",
  "(os error 2)". `report fine` on an unreported profile: "shown again; 0 reports cleared".
- Plurals: "1 visits", "1 files", "after 1 reports", "1 join(s)".

**A26. Wording that drifts from the guides' modern words.** *small*
- thea-admin says "no user called …" where the guides say member; thea-conf's Members page
  has "Last call"; Search shows "6 calls"; the activity kind for admin messages and
  broadcasts is `chat_request` (and `--kind "chat request"`, as the windows show it, is
  refused); the `admin.chat` description says "page and break into chat"; thea-conf says
  "bonus MB", thea-admin `--bonus <MiB>`.

**A27. Activity entries filed where `activity user` won't find them.** *small*
- Flag changes ("gave the flag logflag to Carl"), template changes ("put Carl on logtest")
  and "removed Carl's picture" are filed under "-", so `activity user Carl` misses them;
  thea-conf files its flag changes under the member. Last-day entries double the name:
  "Carl: Carl: works through 2027-01-01".

**A28. Small things in thea-conf.** *small*
- Flags tab hint: 'conditions test (user.flags has "vip")', which the board refuses as an
  expression (`"vip" in user.flags` or `flag.vip` work).
- "Their own flags": "NoSuch Flag" becomes two flags without a word.
- Within Areas, a forum's detail pane still listed a library just removed on the next tab,
  until another forum was chosen (the guide says only that a page you *stay on* doesn't change).
- `attachment_mib` has no description.
- In the terminal's Waiting for approval window, "Clear what they wrote" is cut off at the
  window's first size.

**A29. Checks that could say more.** *small*
- `permission set read flag.nosuch` is accepted with no note that no such flag is defined.
- `doc check` and thea-conf pass unknown placeholders (`{user.nosuchthing}`) and formats
  (`{bbs.name:shout}`).
- A room's title can't be changed after it is made, in either tool.
- `activity --top 0` shows everything (not in the guide).
- A username with "ë" is refused with "only letters, digits, spaces, _ - and ." (a letter,
  to its owner); templates may be called "Zoë's".
- The music bar cuts its refusal off ("You have played as …") at the Files window's first width.
- An already open Send a file dialog keeps the old camera-notes text after the setting
  changes; the next one opened is right.

### Housekeeping

- All my processes are stopped, by PID: thea-term (several), thea-conf, thea-server, kwin_x11,
  Xvfb :94. Nothing of mine is listening on 28860–28869.
- Everything I made is in this folder: `board/` (the test board, with four
  `before-restore-…` folders from the restore tests), `elsewhere/` (the backup-folder test),
  `shots/` (254 screenshots), `logs/`, `scripts/`, `notes.md` (raw notes, N1–N71) and this
  report. The provided launcher made `run-94` and `home-94` beside `m11test/` for my display.
  A folder I made outside by a `--folder ../..` test was removed again.
- I changed nothing in `/home/me/TheaBBS`, and never touched `~/myboard`, the installed
  programs or port 28800. (`git status` there shows `docs/DECISIONS.md` and
  `docs/plan-m11.md` modified at 20:57 by someone else, while I was only stopping processes.)


## Tester 4: Add-ons, connections and security (issues #126, #128, #129, #133, #135–#137, #139, #140)

End-of-milestone test (D-46), programs built from commit 2ef6f5e, tested from the guides only.
2026-12-15, 19:43 to 21:20 MST. Everything is in this folder (`m11test/t4`).

### Summary

I set up three boards from `guides/admin.md` (ports 28870 to 28872), drove the terminal and
`thea-conf` on display :95, and went through: the board list and the identity check (first
visit, changed key, certificate by name with my own test CA, expired and wrong-name
certificates), `access local` (with made-up outside addresses in a private network
namespace), the walled garden, joining, two-step sign-in, wrong passwords and lockouts,
dropped lines and board restarts, backups and restore, then the add-ons guide from end to end
(build, install, grant, on/off, settings, versions, removing, screens, jobs, the misbehaving
`hello` modes, packages, `thea-conf`'s pages), and last some small attacks from outside
(silent clients, garbage, long and odd names).

How it held up: **well where it matters most.** I could not crash or hang the board, nothing
I sent from outside got past the door, the add-on sandbox stopped a runaway add-on in a third
of a second, two-step refused a replayed code, the walled garden and `access local` are
enforced by the board and not just by the screens, and backups restore cleanly. The guides
were right far more often than not.

The weak spots are around the edges of sign-in and identity: a pinned board key can be
replaced without a warning by anyone who gets a certificate for the board's name (S1); any
stranger can lock any member or the admin out by name, and no guide mentions lockouts (S2);
and the activity log is silent about exactly the events an admin would want after a break-in
attempt (S6). Three smaller impersonation gaps (S3 to S5) are cheap to close.

27 findings: 5 security, 5 bug, 8 guide, 9 small.

### What worked well

- **Identity.** First visit pins the key quietly; a changed key gives the red warning with
  both keys, Enter and Esc both mean "don't connect", and the warning also comes on "Connect
  again". By name: checked against the authority, renewal with a new key gives no warning,
  and an expired, self-made or wrong-name certificate is refused with a clear sentence.
- **`access local`.** Accepted: 127/8, 10/8, 172.16/12, 192.168/16, 169.254/16, ::1, fd00::/8,
  ::ffff:127.0.0.1. Refused without even the greeting: 172.32.5.5, 100.64.1.1, 203.0.113.9,
  198.51.100.7, 11.22.33.44, 2001:db8::9, ::ffff:203.0.113.9. Switching to `local` ended an
  outside member's visit within a second, and told them why, as the guide says.
- **Walled garden.** "Visit as a guest" disappears, New member says "This board is not taking
  new members just now…", and a join form that was already open and filled in is refused
  when sent. An invitation code that is good is refused too while it is on, and is not used
  up. `off` brings the old settings back.
- **Invitations.** A code works in small letters, approves the newcomer at once, and is
  refused the second time ("That invitation code is not right, or has been used up.").
- **Two-step.** Set-up, a wrong code at set-up, the code from the step before (accepted), a
  code five steps old (refused), the same code twice ("That code has been used. Please wait
  for the next one."), five wrong codes (15 minutes), forced set-up for admins (function keys,
  Go → Home/Back/Forward cannot skip it), `user two-step … off`, and a lost `keys/secret.key`
  (exactly the message section 14 promises).
- **Remembered computers.** The token sits in `boards.ron`, mode 600; `user password` ends
  it at once ("a remembered sign-in is no longer valid").
- **Temporary passwords.** After `user password` the member lands on "Choose a new password"
  and cannot get past it (Esc, F2, F3); a short one is refused ("A password has 10 to 1024
  characters.") and so is the temporary one itself ("That is the password you have now.").
- **Sessions.** Line dropped through a relay: back within 12 seconds, same page, "Back on the
  line"; after 76 seconds, the sign-in screen and "The board did not keep your place: sign in
  again". Board stopped: clear "The line dropped" box, also with add-on windows open, and
  **Back to the board list** closes the add-on window with it (shot `x16`).
- **Backups.** Zip is mode 600 in a 700 folder, no `secret.key` in it, restore refused while
  the board runs, broken and missing files refused cleanly, replaced files kept in
  `before-restore-<time>`. `thea-conf`'s Backups page does the same and says what was left out.
- **Add-ons.** The guide's build command works offline (6.6 s); install, show, grant, on, off,
  set, remove and the version rules all behave as section 18 says; a manifest that asks for
  less than the component uses is refused, and one that asks for more is listed honestly.
  `spin` was stopped in 0.3 s and `grow` at 64 MB, each with a notice to the member, a line
  in the activity log and a restart 30 seconds later. Removing deleted the files, settings,
  notes and jobs, and the screens' problems were reported at once. Both ways of zipping a
  `.theaaddon` install.
- **Trivia with two players** (two terminals, Sam and Pat): both got the same question and
  clock, the question closed when both had answered, and at the end Sam had 10 credits, a
  notice "+10 credits from Trivia: won a game of trivia", everyone got "Trivia: Sam won a game
  of trivia with 105 points.", and `activity --kind credit` has the line. A changed setting
  (`seconds`) waited until the last window closed, exactly as the command said it would.
  Shots `w17` to `w25`.
- **From outside.** Plain-text garbage gets the greeting and the door; a silent client is
  dropped after 3 s (plain) or 10 s (TLS); garbage, HTTP and an oversized frame inside TLS get
  `Bye: "Expected Hello."`; 64 silent connections at once did not keep a real visitor out.
  Usernames with accents, Cyrillic look-alikes, a zero-width joiner, a direction override, a
  no-break space or 42 characters are all refused, by the join form over the wire and by
  `thea-admin` alike.

### Findings

#### Security

**S1. A pinned board key is replaced without a warning by any certificate that is valid for the name.**
- Did: added `board.localhost:28871` while board2 had its self-made certificate (key `ce5a…`
  pinned). Then gave board2 a certificate for that name from my test CA with a *different*
  key (`624f…`) and connected again.
- Happened: no warning at all. The entry silently became "checked by name" (`pin: None,
  by_name: true` in `boards.ron`). Shots `b10`, `b11`. Done a second time at 20:56 with a
  fresh entry and another key (`86dd…`), same result: straight to the sign-in screen (shots
  `q05` to `q07`). A third time with **Remember this computer** ticked on the pinned entry:
  the terminal also handed the new server the remembered sign-in at once, and I was looking
  at "Welcome back, Victim!" without typing anything (board log: "token sign-in user=Victim";
  shots `t03`, `t04`).
- Guide: terminal.md section 2: the terminal "learns the key the first time it connects and
  checks it on every visit after that", and "If a board ever shows a different key, you get
  a red warning".
- Why it matters: hobby boards live on dynamic-DNS names. If such a name lapses or is taken
  over, the new holder gets a free certificate for it, and every member's terminal hands
  over the password, or the remembered sign-in, without a word. (Remembered computers skip
  the two-step code, so if that token can be used again elsewhere, two-step does not help
  here; I could not check that without the protocol.) The pin was the only thing standing in
  the way. A pinned entry should stay pinned, or at least ask, when the key changes, whatever
  signs the new one.
- Severity: **security**.

**S2. Anyone can lock any member, or the admin, out by name; lockouts are in no guide and have no unlock.**
- Did (board3): five wrong passwords for `Outsider`, then the right one; the same from another
  address; ten wrong tries with made-up usernames from one address; then looked for a way out.
- Happened: after 5 failures the account refuses every password sign-in for 15 minutes ("Too
  many tries. Please wait 15 minutes."), **from every address**, with the right password too.
  A stranger who knows a username (Who's online, the forums) can repeat that forever. After
  10 failures from one address, *everything* from that address is refused, the admin
  included, which behind a tunnel or web server on the same computer means everybody.
  `user show` shows no lock, `user password` does not lift it, there is no unlock command;
  restarting the board clears it (found by trying). The lock ends 15 minutes after the
  failures, and refused tries do not extend it. A right password before the fifth failure
  clears the count (4 wrong, 1 right, 1 wrong, 1 right: in). A computer that was told to
  remember the member still gets in during the lock (tried on board1), which softens this
  for regulars.
- Guide: nothing in admin.md, terminal.md or conf.md mentions tries, locks or waiting.
- Severity: **security** (denial of sign-in), and **guide**. Suggest: count failures per
  account *and* address so the real member's own address is not shut out, an unlock command,
  the lock shown in `user show`, and a paragraph in admin.md section 4 and terminal.md section 3.

**S3. A stranger can join as "Board" or "a former member".**
- Did: on board2 (join `open`), joined through the terminal as `Board`, then as
  `a former member`.
- Happened: both accepted. The terminal titles the board's own notices "Board" ("Board:
  Hello was switched off on this board."), and section 5 says removed members' posts are
  shown as by "a former member". The status bar then reads "By Name BBS | Board | Main
  menu". `The admin` can be taken too.
- Guide: admin.md section 4, "usernames: names nobody may join with (`admin` and the like)".
  The list on a new board is sysop, guest, admin, administrator, root, system, theabbs,
  thea, nobody.
- Severity: **security** (low: impersonation). Add `board`, `a former member`, `the admin`,
  `moderator`, `support`, `staff` and the board's own name to the starter list.

**S4. Direction marks and invisible characters are kept in what members write about themselves.**
- Did: joined with a real name containing U+202E (right-to-left override), U+202C and U+200D;
  put the same into **Where you are** and **A line about you** on the Settings screen.
- Happened: stored as typed (`thea-admin user show … | cat -v` shows the raw bytes) and
  drawn by the terminal with the override applied: I stored "nimda eht ma I" and the screen
  shows "I am the admin really" (shot `n09`). "Saved. Members can find you by these in
  Search." So a member's line can read as one thing and be stored, searched and reviewed as
  another; an override left open at the end can flip whatever is drawn after it in the same
  label.
- Guide: addons.md section 8 has the rule for add-ons ("line breaks and direction marks are
  taken out"); usernames are strict. Member text is the gap.
- Severity: **security** (low: spoofing). I did not check forum posts, chat lines or mail
  subjects (not my area); worth one look each.

**S5. An add-on replaced by another author's inherits the old one's settings and notes, and the old code runs on meanwhile.**
- Did: with `hello` by TheaBBS on, granted and holding a setting and notes (clicks, sign-ins),
  installed a `hello` by "Somebody Else" with `--replace` (and again with `thea-conf`'s
  **Install anyway**), then granted it.
- Happened: before the grant, `addon list` says "The version that ran before keeps running."
  (the old author's code, with its old grants, though its files are gone). `addon show`
  already lists the new one with my setting (`greeting = "Old author's setting"`), and once
  granted it had the old add-on's notes too (clicks=3, sign_ins=2, the last member seen).
- Guide: admin.md section 18 and conf.md section 12 say only that another author's "starts
  with nothing granted".
- Severity: **security** (low: an admin must agree twice) and **guide**. Another author's
  add-on should start with empty notes and default settings, or the question should say that
  it gets them; and the old one should stop when it is replaced.

#### Bugs

**S6. The activity log is silent about the sign-in events an admin most needs.**
- Did: typed wrong two-step codes after the right password; ran `two-step admins` and `none`;
  `user two-step Sam off` (twice); `user password` for two members; had a member change a
  password and turn two-step on; triggered lockouts.
- Happened: none of these is in the activity log. `activity --kind setting` on board1 holds
  only my backup. Wrong passwords are there (`bad_sign_in`); wrong *codes* (which mean
  somebody has the password) are only in the server's own log ("two-step code refused"), as
  are the tries refused during a lock; that a lock began is nowhere.
- Guide: admin.md section 17 lists "bad sign-ins" and "settings you changed"; section 4 says
  of the walled garden "The activity log notes each change" (true for that, `access`,
  `usernames` and removals).
- Severity: **bug** (security logging).

**S7. A lost `tls/key.pem` stops the board from starting, and the error names no file.**
- Did: moved only `tls/key.pem` away (then only `cert.pem`), and started the board.
- Happened: `ERROR thea_server: certificate: connection: No such file or directory (os error
  2)` and the board does not start. A new pair is made only when *both* files are missing.
- Guide: admin.md section 14: "`tls/key.pem` is the board's identity. If it's lost, the board
  makes a new one when it starts".
- Severity: **bug** (or fix the sentence), plus a message that names the file.

**S8. Two connection errors that mislead.**
- Did: (a) clicked **Connect again** while the board was stopped; (b) connected from an
  outside address to a board on `access local`.
- Happened: (a) "Could not connect to localhost:28870: this computer could not use that
  address. If it is localhost, try 127.0.0.1." The board was simply not running (shot `a13`).
  (b) "Could not connect to 203.0.113.9:28872: TLS: tls handshake eof".
- Guide: terminal.md section 2 promises nothing here; admin.md section 4 says outside
  members are told why when the switch is made (true), not afterwards.
- Severity: **bug** (small). (a) should say the board may not be running; (b) could say the
  board is not taking calls from outside its own network, or at least speak plain words.

**S9. The Admin menu stays in the menu bar after the line drops, before signing in again.**
- Did: signed in as an admin, restarted the board, chose Connect again, gave the password and
  stood at the two-step prompt ("not signed in").
- Happened: the menu bar still had **Admin** (Who's online (admin), Activity log, Waiting for
  approval, Broadcast). Choosing one does nothing on screen; the board logs "ignored: an
  Admin window before signing in". Shots `k20` to `k23`.
- Guide: none.
- Severity: **bug** (small, terminal only; the board holds the line, as it should).

**S10. After `addon remove`, the page a member is on keeps the add-on's last values.**
- Did: removed `hello` while a member sat on a screen with its values, a condition and a
  `Generated` part.
- Happened: the window closed and the notice came ("Hello was switched off on this board",
  though it was removed), but the page kept showing clicks=3, the old greeting and the
  generated button until I left and came back; after that members see the names as typed,
  `clicks={hello.clicks}` (shots `i02`, `i06`). The admin is told at once (log and `screen
  check`), which is the part the guide promises.
- Guide: admin.md section 18, "a screen naming one that is gone shows its problem at once".
- Severity: **bug** (small). Blank would be kinder to members than `{hello.clicks}`.

#### Guide

**S11. A backup carries the board's identity key; the guide calls it "certificates".**
- Did: listed a backup zip.
- Happened: `board/tls/key.pem` (and `privkey.pem` for a board with a certificate by name)
  are in it. `keys/secret.key` is not, as promised.
- Guide: admin.md section 14 says the backup holds "certificates", explains why the two-step
  key is kept out ("a stolen backup mustn't carry both"), and that sealed mail stays sealed.
  It does not say that whoever has a backup can pass for the board to every terminal that
  pinned its key.
- Severity: **guide** (one sentence in "Three things matter most").

**S12. Certificates by name: several things an admin and a member need are unsaid.**
- Did: the by-name tests, plus dialing the same board by IP address, plus an expired certificate.
- Happened and missing: (a) the terminal trusts the computer's own list of authorities (it
  honors `SSL_CERT_FILE`, which is how I tested); no guide says where trust comes from.
  (b) A member who dials the board by IP address, or by a name the certificate does not hold,
  gets a pinned key, and so the red warning at each renewal that changes the key. (c) The
  board starts with a certificate that ran out two weeks ago without a word in its log, and
  members are then refused. (d) Section 3 asks for a restart after each renewal; with
  certificates that last 90 days or less, that is easy to forget.
- Guide: admin.md section 3 "The certificate", terminal.md section 2.
- Severity: **guide**, and (c) **small**: a warning at start, and some days before, would help.

**S13. `{form.error}` shows as typed until a form is refused.**
- Did: made a form with `Submit(to: "hello")` and a text `"form error: {form.error}"`, as
  addons.md section 7 describes.
- Happened: members see the words `{form.error}` until the add-on refuses something. The
  starter screens wrap it in `If(when: "form.error != blank")`.
- Guide: addons.md section 7 says the form shows the reason "as `{form.error}`", no more.
- Severity: **guide**.

**S14. The add-ons guide's example button takes a hot key the starter main menu already uses.**
- Did: pasted the button from addons.md section 9 (`caption: "&My add-on"`) onto the starter
  main menu.
- Happened: **M** opens Mail; the new button answers only to the mouse. `screen check` says
  "no problems".
- Guide: addons.md section 9.
- Severity: **guide**; `screen check` warning about two buttons with one key would be a nice
  **small** extra.

**S15. `listen` and `access local`: three surprises.**
- Did: tried the `listen` lines a careful admin would write; tested what counts as local.
- Happened: `["0.0.0.0:P", "[::]:P"]` fails with "Address already in use (os error 98)"
  (`[::]` alone takes both); `"[::1]:P"` on a computer with IPv6 off fails with "Cannot
  assign requested address". 100.64.x.x (carrier NAT, and what Tailscale gives out) counts
  as outside, so `access local` shuts out friends on such a network.
- Guide: admin.md section 3 shows only `listen = ["0.0.0.0:28800"]`; section 4 says "this
  machine and private addresses such as 192.168.x.x".
- Severity: **guide**.

**S16. Walled garden: what the guide leaves out, and two slips in the text.**
- Did: switched it on with a guest inside; made an invitation while it was on.
- Happened: the guest stays for the rest of the visit (up to 30 minutes). `invite create`
  hands out a code without saying it will not work.
- Guide: admin.md section 4. The bullet also carries an internal note, "(D-84)", and the
  guests bullet says "`on` lets members visit without an account" (visitors).
- Severity: **guide** (compare `access local`, which ends outside visits at once and says so).

**S17. Restore moves newer library folders away even for a backup made without library files.**
- Did: made a backup without `--library-files`, added a library folder `files/newlib`,
  restored.
- Happened: `files/newlib` went to `before-restore-<time>`.
- Guide: admin.md section 14 says this only of "a backup made with library files".
- Severity: **guide** (or a bug, if it is not meant).

**S18. "Letters" in a username means A to Z only.**
- Did: tried `Renée` and others in the join form and with `thea-admin`.
- Happened: refused with "A username has only letters, digits, spaces, _ - and ..", which
  puzzles someone whose name has an accent (é is a letter where they live).
- Guide: terminal.md section 3 and the join form say "letters".
- Severity: **guide** ("the letters A to Z, without accents"); the message's "and .." could
  lose a dot.

#### Small

**S19. Old words that slipped through.**
- `addon list`, the server log and the activity log say "which the **sysop** has not
  granted" (admin.md section 18 quotes the same line with "admin"; the starter `games`
  screen has "sysop" in a comment). `usernames` ends "`handles allow <handle>` lets one go
  early." A chat request without keys says "then **page** again". admin.md section 17 says
  "logoffs", section 18 "sign in and off".
- Severity: **small**.

**S20. Doubled words about notices.**
- `addon show trivia`: "asks to show notices to members, to members and to everyone on
  (notify)". addons.md section 5: "Show a notice to a member, to a member, or to everyone on".
- Severity: **small**.

**S21. Add-on titles and messages: room to pass for the board.**
- An add-on may be titled "Board", or carry the title of another installed add-on (two
  "Trivia" in the list). What an add-on says with `say`, or its reason for refusing ("not
  today"), comes in a box titled with the board's name and no add-on name. A stopped add-on
  gives the member two differently worded messages at once.
- Guide: addons.md section 3 limits a title's length and characters only.
- Severity: **small** (an admin installs add-ons knowingly; still cheap to tighten).

**S22. `init` promises something the terminal does not do.**
- `thea-admin init` prints the key "(visitors see this the first time they connect)". The
  terminal shows nothing on the first visit; the key appears afterwards in the board list
  (its start, the rest in the tip). admin.md section 2 has it right.
- Severity: **small** (showing the key once on the first visit would make the advice to
  "compare the key" something a member actually does).

**S23. Three messages that could say more.**
- The server log writes "sign in user=Sam" when the password is accepted, before the
  two-step code (the activity log waits for the code, rightly). With a lost `secret.key` the
  member is told "The board could not check that just now. Please try again", though trying
  again never helps (ask the admin). `thea-conf`'s Add-ons page says "Waits for you to grant
  it." but not that the old version runs on (the command line does).
- Severity: **small**.

**S24. Add-on packaging odds and ends.**
- "zip the folder as `myaddon.theaaddon`": a fresh Debian 13 has no `zip` (I used Python).
  A name is at most 32 characters, which section 2 does not say. A folder named differently
  from the add-on gets "has no hello.wasm beside its addon.toml", which does not point at
  the folder's name.
- Severity: **small**.

**S25. Seen in passing, outside my area.**
- The starter main menu's seventh tile is **News**, key **N**; terminal.md section 4 lists
  "**B** Announcements". The Forums tile has an envelope and the Mail tile a writing hand
  (swapped?). The board list says "Last visit: never" for a board I had reached several times
  without signing in. The Who's online screen says the list shows "where they are"; it shows
  what they are doing.
- Severity: **small**.

**S26. Two things worth a look by someone with the code.**
- Each time `grow` was stopped at 64 MB the board's own memory rose and stayed about 1.5 MB
  higher (114 MB before the first, 180 after it, then 181.6, 183.2, 184.9). Not a flood, but
  an add-on that misbehaves every 30 seconds for a month would add up.
- Silent and garbage connections leave nothing in the log at the usual level, and I saw no
  limit per address up to 64 at once (I did not go further). Each is held for 10 seconds.
- Severity: **small**.

**S27. Guests and add-ons: the guide is silent, and trivia promises a guest credits.**
- Did: switched `guests on`, came in as a guest, and reached trivia through a button of my
  own (the starter main menu hides the Games corner from guests, since they have no `games`
  flag). Played a game against Sam and won.
- Happened: the guest plays like anybody ("Playing: Sam, Guest 2"), everyone on gets the
  notice "Trivia: Guest 2 won a game of trivia with 113 points.", and the window ends with
  "10 credits to Guest 2." Nothing is given, rightly (a guest has no account, and the
  activity log has no credit line), so the sentence is wrong. The starter games screen does
  the right thing for the poll: a guest sees the bars and "Members vote." (shots `x07`,
  `x13`, `x15`).
- Guide: admin.md section 4 calls guests "read-only, with no mail, chat or chat requests";
  addons.md section 4 tells authors a visitor may be a guest. Neither tells the admin that a
  guest can use any add-on a screen offers them, or how to keep them out (`If(when: "not
  session.guest", …)`, as the starter main menu does for Settings).
- Severity: **small** (trivia's sentence) and **guide** (one line in section 18).

### Not tested, and how I tested

- **Not tested:** a purpose-built hostile add-on or crafted package (a safety check stopped
  that line of work early, so misbehaviour is limited to `hello`'s own `spin`, `grow` and
  `refuse`, and to plain `addon.toml` mistakes); `mail.send`, `users.flags` and
  `screens.navigate` in action (no add-on the guide names uses them); theft of a resume or
  remember token; anything like a flood; a real network (IPv6 is off on this machine, so
  IPv6 came from the namespace only).
- **Certificate by name:** my own CA under `ca/`, trusted by the terminal through
  `SSL_CERT_FILE`. Nothing left localhost.
- **Outside addresses:** a private network namespace made without root (`unshare --user
  --net`), with a dummy interface holding the test addresses; board3 ran only in there.
- **Line drops:** a 30-line TCP relay on port 28873 (`scripts/relay.py`), stopped and started.
- **Add-on author's view:** I read `addons/hello`, the SDK and `addon.wit`, as addons.md
  directs, and built `hello` in a copy (`repo-copy/`). No other source was read.
- Nothing in `/home/me/TheaBBS` was changed; port 28800 and `~/myboard` were never touched.
  All my processes were stopped by PID at the end.

### Where things are

- `notes.md`: raw running notes. `shots/`: screenshots (a… identity, b… by name, c… and g…,
  i… add-ons, d… access local, e… lockouts, f… and k… two-step, h… sessions, j… joining and
  walled garden, m… thea-conf, n… odd names, o… expired certificate, p… remembered computers,
  q… and t… S1 done again, r… invitations, s… games corner, u… the failure count, v… and w…
  trivia with two players and the new-password page, x… a guest and the board stopping).
- `logs/`: every board's and program's log. `scripts/`: the drivers and probes.
- `board1/` (Tester Four BBS, 28870), `board2/` (By Name BBS, 28871), `board3/` (Namespace
  BBS, 28872, namespace only). `ca/`: the test CA. `keep/`: originals I replaced.
- The boards are left as the tests left them, not as new: board1 has `guests on`, my test
  screen `t4`, two extra buttons on its main menu, and a `hello` by another author waiting
  for its grant; board2 presents a certificate from my test CA and holds the odd test
  accounts.
