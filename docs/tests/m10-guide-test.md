# End-of-M10 test session (D-46)

Fable 5.2 at max effort worked through `guides/admin.md` (above all section 12,
"Screens", and the new section 19, "The screen builder"), `guides/conf.md`,
`guides/terminal.md` and `docs/screen-format.md` on 2026-12-15, on a private test
board of its own (Otter Creek BBS, 127.0.0.1:28840), reading no source code, no
plans and no changelog. This is its report. Its screenshots and logs were in a
temporary folder and are not kept.

What was tested: the programs in `target/debug` as built at 05:20 that morning
(commit 74a5ccc, "The screen builder gets its own chapter in the admin guide"),
against the guides as they stood at that commit. Five later commits changed
section 19 while the session ran. What they describe is not in the build I had; it
is listed under D1 and nothing here is held against it.

## Summary

I set a board up from nothing with `thea-admin init`, ran it, and worked on it as
its admin (Sam) with three members I made: Ann on the `new member` template, Bob
on a `vip` template of my own with an extra flag of his own, and Cy on
`restricted`. Nearly all the time went to the screen builder: opening it every way
the guides give; selecting, moving, resizing, snapping, guides, the grid, zoom,
pan, rulers, point handles and gap lines; every tool in the toolbox; words typed
in place; the Files tab; pictures, sounds and other files dropped from a real file
manager (nemo); Arrange, the Selected panel, the Items list, the history button,
undo and redo, and the docks; snap boxes and layouts (one of my own and the four
that come with TheaBBS); drafts, Publish with the board running and a member
watching, the problem list and Publish anyway, Versions published, Publish at a
set time (with the board open, and with it stopped across the time), Cancel the
set time, and the activity log in thea-admin and thea-conf; See it as and Try it;
the screen reader check and the Tab order, checked in a member's terminal;
`thea-admin screen pack`, `unpack` and `check`, and hand edits while the board
runs. Then I tried to break it: odd names, canvases too big and too small, empty
screens, files a draft uses taken away, two builders on one screen, screens
damaged by hand, undo after publish, and screens changed or deleted under an open
builder. A lighter pass over the rest came last: sign-in and sign-out, the forums
and a post, mail, the libraries, a chat room, a broadcast, every thea-conf page
and a backup.

Most of M10 holds up, and the everyday path is the strong part. In two hours and
twenty minutes of steady use, in a dozen runs of the builder, nothing crashed or
panicked. A published screen reached a signed-in member's terminal within one to
three seconds every time, with no reconnecting. Drafts saved themselves about ten
seconds after a change and on closing; undo, redo and the history list always
agreed with the canvas. Publish at a set time did what the guide says, with the
board open (published 15 seconds after the minute set, as the draft then was) and
with the board stopped across the time (nothing while it was closed, published
when it started). The Tab order set in the builder is the order Tab took in Ann's
terminal. `screen unpack`, a hand edit and `screen pack` went round with comments
kept, while the board ran. Files dropped from the file manager worked for pictures
and sounds, were refused in a plain sentence for everything else, and the same
picture under another name was spotted and stored once. The screen reader check is
thorough and its **Select** button is a pleasure. Most messages are plain and
useful ("That time has passed: choose one to come, or use Publish."). The lighter
pass found nothing that M10 broke.

The most serious findings: two builders open on one screen quietly overwrite and
delete each other's saved work, and thea-conf's **Edit** button starts another
builder at every click (A1); a draft published over a screen that was changed by
hand in the meantime replaces it without a word, and the hand-made version is kept
nowhere (A2); the starter main menu can't be published from the builder at all
until eight of its hotspots are given words, because the board's own starter
screen fails the builder's screen reader check (A3); a button that sets a flag
screens may not set, or one that doesn't exist, passes Publish, `screen check` and
Try it, then does nothing for the member, and the board's log gives a command for
it that doesn't work (A4); `PlaySound` in a button gets the member "That is not on
this board yet." and stops the button's other actions (A5); and after the board
has published a screen at its set time, a builder that was open goes on calling it
a draft with a time set, and will "cancel" the publish that already happened (A6).

How it was run: Xvfb with no window manager, so every window and dialog opened at
0,0 and overlapped, windows could only be closed by sending them the close
message, and all input was synthetic key presses, clicks and drags. With no window
manager the keys sometimes went to a newly opened window instead of the one under
the pointer; I worked round that and do not count it against the programs. The
file manager ran on a private session bus of its own. The terminal ran with sound
and the keyring switched off, and every program with GTK's accessibility bridge
off, so no sound was heard and no real screen reader was used. Where any of that
could matter I say so. Nothing outside my own test folder was changed except this
file.

## A. Program bugs (most serious first)

**A1. Two builders on one screen overwrite and delete each other's saved work, and thea-conf starts a new builder at every click.**
- Where: thea-build, open twice on the same screen; thea-conf, **Documents and screens**, **Screen builder** and **Edit**.
- Did: (a) opened one screen in two builders, changed it in both, saved both, published from one: 2 of 2 (`arr`, then `frm`). (b) In thea-conf pressed **Screen builder** once and **Edit** beside `games` twice: 1 of 1.
- Expected: `admin.md` §19: "Your changes go to a **draft** members don't see …, saved by themselves as you work and when you close it." `conf.md` §7: "**Edit** beside a screen opens it there." A second builder on a screen should at least say the screen is open somewhere else.
- Got: (b) three builders, two of them on `games`, and nothing saying so. (a) Neither builder notices the other. Each saves its draft over the other's, so the draft on disk is whichever saved last: B saved "B title", then A saved "A title" over it. Publishing from B put B's copy in place ("Published frm: members see it now.") and deleted the draft file, which by then held A's saved work. A went on showing "frm (changed) · draft" and "Saved as a draft. Members still see the published screen.", never wrote its draft again, and saved nothing when I closed it. The change made in A was gone, and no version of it is kept anywhere.
- Note: on a real desktop the second window is plain to see, which helps. But a double click on **Edit**, or the builder from the menu plus **Edit** from thea-conf, gets you here. One builder per board (a second click raising the first), or a builder that looks at the draft file before writing over it, would close this.

**A2. Publishing a draft over a screen changed by hand in the meantime loses the hand-made version, without a word.**
- Where: thea-build, **Publish**; a published screen changed with an editor, as `admin.md` §12 describes.
- Did: made a draft in the builder, then changed the published `screen.ron` by hand (the board took the change within a second), then pressed Publish in the builder: 2 of 2 (`arr`, title "Hand edited"; `frm`, title "Hand made" and a text changed to "HAND").
- Expected: §12: "Edit them while the board runs. The board notices a change within a second"; §19: "**Versions published…** lists the last 20 versions of the screen". I expected the builder to say that the published screen is newer than its draft, or at least to keep what it replaces.
- Got: "Published frm: members see it now." No question asked. The hand-made screen is gone: `screen-history/frm/` held three versions afterwards ("Form", "Form two", "Form three"), all of them ones the builder had published. The hand-made one is in none.
- Note: only the builder's and the board's own publishes make a version. A hand edit is a version too, as far as members are concerned. See also C6.

**A3. The starter main menu can't be published from the builder: it fails the builder's own screen reader check.**
- Where: the starter screen `main`; **Publish** and **Screen reader check…**.
- Did: on my board opened `main`, added one text, pressed Publish: 1 of 1. On a second board straight from `thea-admin init`, opened `main` and chose Screen reader check…: 1 of 1. I ran the check on the other 19 starter screens too.
- Expected: §19: "The builder won't publish a screen until it has them". Fair for my own screens; the screens TheaBBS ships should pass.
- Got: "main isn't published yet: 8 things need words for screen readers first (listed in the window)." The window lists eight rows, each reading `Button "hotspot" has nothing a screen reader can say: give it a label`. They are the eight tiles of the main menu, which have tooltips but no words. The other 19 starter screens say "Nothing missing: a screen reader can say every button, field and picture. It can be published."
- Note: the main menu is the first screen a new admin will change, and the first Publish ends in a list of eight identical lines that can only be told apart by pressing **Select** on each. **Put it back as a draft** on the original can't be published again either.

**A4. A button that sets a flag it may not set passes every check and Try it, then does nothing; the log's cure is a command that doesn't work.**
- Where: `SetFlag` in **What it does**; Publish's problem list, `thea-admin screen check`, thea-conf's **Documents and screens**, Try it; the running board.
- Did: gave two buttons `SetFlag("vip")` (a flag I had defined without letting screens set it) and `SetFlag("nosuchflag")` (never defined), then published, checked, tried, and pressed each as a member: 1 of 1 each.
- Expected: `screen-format.md` §11: "Only flags the admin defined as screen-settable"; §19: Publish "checks the draft against the board first. If it finds problems … it lists them".
- Got: Publish lists nothing, `screen check lab` finds no problems, thea-conf says "checks clean". Try it reports "set the flag vip" and "set the flag nosuchflag" as done. On the board the member presses the button and nothing happens, with no message. The server log says `a screen tried to change a flag that is not screen-settable: thea-admin flag define vip --screens`, and the same for the flag that doesn't exist. That command answers "thea-admin: --screens needs a value"; the option is `--screen-settable`.
- Note: §12 lists what the board's check covers (templates, chat rooms, documents, libraries, forums, profile fields, placeholders) and flags aren't in it, so the check does what the guide says. But the board knows its flags, and this is the mistake a flag-setting button invites. Flags screens may set (`beta`, `night`) worked at once, in Try it and for the members.

**A5. `PlaySound` in a button: "That is not on this board yet.", and the button's other actions don't run.**
- Where: a button's **What it does**; the member's terminal.
- Did: one button with `PlaySound("snd/beep.ogg")` followed by four other actions, and one with `PlaySound` alone, each pressed as Ann: 2 of 2.
- Expected: `screen-format.md` §11 lists `PlaySound(src)`, "Play a sound". The builder takes it with no red note, Try it says "On the board this would play snd/beep.ogg", and neither Publish nor `screen check` lists a problem.
- Got: a message box, "That is not on this board yet." On the first button the four actions after it (a document and a mail window among them) were not done.
- Note: my terminal ran with sound switched off (a rule of this session), so I can't say what a terminal with sound does. But the message blames the board, not the sound setting, and a `Sound` item on the same screen brought no message at all. If buttons can't play sounds yet, the builder and the check should say so before a member does.

**A6. After the board publishes at the set time, an open builder still shows a draft waiting for its time, and Cancel the set time "cancels" what already happened.**
- Where: thea-build: the title, the status line and **Cancel the set time**.
- Did: set `lab` to be published three minutes ahead, left the builder open on it, let the board publish, then looked at the builder and chose Cancel the set time: 1 of 1.
- Expected: §19: "The title under the window's name shows the time set; **Cancel the set time** keeps it a draft."
- Got: the board published at 06:59:15 (activity log: "published the screen lab at its set time") and Ann's terminal changed at once. Half a minute later the builder still said "lab · draft, to be published on De…" and "lab will be published on Dec 15, 2026, 06:59." Cancel the set time then answered "lab has no time set any more: it stays a draft." and wrote "canceled the set time to publish the screen lab" to the activity log at 07:00, a minute after the publish. There was no draft any more. Opening another screen and coming back put the builder right.
- Note: the log then tells a wrong story (set, published, canceled).

**A7. In the Items list a plain click adds the row to the selection.**
- Where: thea-build, **Items**.
- Did: clicked one row, then another, with no key held: 10 of 10, in the last two runs of the builder (one of them fresh, on the starter `games`).
- Expected: §19: "Click an item to select it; Ctrl+click or Shift+click adds or takes away".
- Got: the second row is added. **Selected** says "2 items", then 3, and its boxes change them all. A click on a selected row doesn't take it away; only Esc (with the keys on the canvas) or a click on the canvas clears.
- Note: on the canvas a click selects one item, as the guide says. If the list is meant to gather rows like this (for "select several and drag one of them"), the guide should say so. As it is, going down the list to change one item after another changes the earlier ones too.

**A8. A screen that can't be opened leaves the list on one screen and the canvas on another.**
- Where: thea-build, **Screens**.
- Did: damaged a published screen by hand (a typing mistake in a folder screen's `screen.ron`; junk bytes in a one-file screen) and clicked it in the list: 2 of 2.
- Expected: a note, and the list staying with the screen that is open.
- Got: a red note at the bottom (for the file: "not a valid zip file: invalid Zip archive: Could not find EOCD"), and the list now highlights the damaged screen while the title, the canvas and Publish still belong to the screen opened before. **Versions published…** works on the open screen only, so the builder offers no way to the last good version of the damaged one, though it is there in `screen-history/`.
- Note: the board itself does as §12 says: the member gets the `error` screen, and the log and `screen check` name the file, line and column.

**A9. The keys stay in the box you left.**
- Where: thea-build, **Selected**: **As screen format**, and **Timers** in the screen's own settings.
- Did: changed one box, clicked into the big As screen format box and typed: 2 of 2. The same into Timers, just after a red note had cleared: 1 of 2.
- Expected: typing goes where I clicked.
- Got: what I typed replaced the text of the box I had left. My screen format landed in **Your note**, and a timer landed in **Menu bar**. Clicking into a one-line box always worked.
- Note: all inside one window, so I don't think the missing window manager is to blame, but the clicks were synthetic.

**A10. The time set doesn't fit in the title.**
- Where: thea-build, the line under the window's name.
- Did: set a time on `lab`, twice: 2 of 2, with the window 1600 wide.
- Expected: §19: "The title under the window's name shows the time set".
- Got: "lab · draft, to be published on De… TheaBBS/m10-test/board/screens". The middle is cut out to make room for the end of the board's folder path, and the time is what goes. The status line says the time once, when it is set, and the next message replaces it.
- Note: my board's path is long (60 characters); `~/myboard/screens` may leave room. The time matters more than the path.

**A11. "Same size as the first" goes by the list, not by what was selected first.**
- Where: **Arrange**.
- Did: selected a rectangle from further down the list first, then earlier ones, with Shift+click and with Ctrl+click: 3 of 3.
- Expected: §19: "makes them the same size as the first one selected".
- Got: all took the size of the one that comes first in the Items list.

**A12. The right dock widens by itself and never goes back, and the window can't be made narrower than about 1,370 pixels.**
- Where: thea-build, the bar between the canvas and **Items** / **Selected**.
- Did: selected items whose panel or name needs more room: seen more than six times (318 → 336 → 389 → 408 pixels in one run).
- Expected: §19: "The docks resize: drag the bar … The builder remembers them".
- Got: the dock grows when a wide panel is shown and stays grown; the canvas jumps and **Fit** changes as the selection changes; the wider dock is what gets remembered. By then the window would not go below 1,371 wide when I asked for 1,060, and GTK complained in the builder's log: "Trying to measure GtkHeaderBar … for width of 1050, but it needs at least 1361".
- Note: 1,361 for the header alone is more than a 1280-wide screen has.

**A13. Number boxes in Selected: the wheel changes them, a word becomes 1, and there is no sensible top.**
- Where: thea-build, **Selected**.
- Did, and got: scrolling the panel with the wheel while the pointer crossed **Outline width** took it from 2 to 21: 1 of 1. `abc` typed in **Width** made the item 1 wide, and so did `-5`, with no red note: 1 of 1 each. **Top** `99999` became 20000, far off any canvas: 1 of 1.
- Expected: §19: "checked as you type, with a short note in red when something isn't right."
- Note: each is one undo away, but the wheel one is easy to do without noticing.

**A14. New screen… takes "Main" beside "main", and a name too long to save.**
- Where: thea-build, **New screen…**.
- Did: typed `Main`: 1 of 1. Typed a name of 300 letters: 1 of 1.
- Expected: `screen-format.md` §3: "Names are lower case: letters, digits, `-`, `_` and `/`." The dialog itself: "Letters, digits, _ and -, with / for a folder."
- Got: `Main` was made, and later published beside `main` without a question (the log: "published the screen Main"). The 300-letter name was made too ("Made qqq…"), then could not be saved: a red "Saving the draft: /…/screen-drafts/qqqq…" whose reason is pushed off the end by its own path. The screen then vanished without a word when I made another.
- Note: the dialog rightly refuses an empty name, `x/`, `/x`, `.hidden`, `a//b`, `../evil`, `a..b`, `x.screen` and names already taken.

**A15. The Condition dialog takes a condition that doesn't parse.**
- Where: the Condition tool's dialog.
- Did: with two items selected, typed `user.aproved and (`: 1 of 1.
- Expected: §19: "conditions, checked as you type".
- Got: the group is made. **Selected** shows the broken condition with no red note until something is typed in its box; then the notes are good ("the expression stops too early", "user.aproved is not a name TheaBBS knows").

**A16. Tab and Ctrl+A leave items out.**
- Where: thea-build, the canvas.
- Did: with **As: nobody** and some items drawn faded, pressed Ctrl+A, and stepped through a screen with Tab: 1 of 1 each.
- Expected: §19: "Ctrl+A selects all; Tab and Shift+Tab step through them"; and of faded items, "you can still click it to change it".
- Got: Ctrl+A selected 21 of 23 items; Tab stopped on 28 of 36. Faded items are skipped by both, Tab from a faded item jumps to the first item, and Tab never stops on a sound or an include.

**A17. A sound file is never looked at.**
- Where: **Files**, **Add…**, and dropping from the file manager.
- Did: added `broken.wav` (12 bytes of junk) both ways, and published the screen: 2 of 2.
- Expected: the care pictures get. A text file named `fake.png` is refused with "fake.png isn't a picture the board can show."
- Got: taken, put on the screen as a Sound, published. No check mentions it.
- Note: with sound off I could not hear what a terminal makes of it.

**A18. A font added to the screen can't be chosen.**
- Where: **Files** and **Selected**, **Typeface**.
- Did: added `dejavusans.ttf` in Files (listed as `fonts/dejavusans.ttf`): 1 of 1.
- Expected: §19: Files "lists the screen's pictures, sounds and fonts"; the status line itself says "A font is used by a text's face, not put on its own."
- Got: **Typeface** offers the seven built-in faces (sans, serif, mono, symbol, dingbats, script, logotype) and nothing else. The font travels in the published screen, unused. The status line on adding it says "Double-click it to put it on the screen.", which a font can't be. I did not try naming the font by hand in As screen format.

**A19. A line drawn by dragging can come out mirrored.**
- Where: the Line tool.
- Did: dragged from (1100, 60) down and right to (1400, 160): 1 of 1.
- Got: a line from (1100, 160) to (1400, 60). The box is right; the slope is the other way.
- Note: one try, with a synthetic drag. The other three directions weren't tried.

**A20. Small things.**
- What the builder writes can be read by everyone on the computer: published screens, drafts, kept versions and layouts are 664, and their folders 775, in a board folder where everything else is 660 and 770. A folder screen made with `screen unpack` (770) turned 775 at the next Publish. The versions the board itself wrote at a set time are 660.
- The **Publish at a set time…** dialog says the log will say so if the board was closed at the time. The entry is "published the screen lab at its set time" both ways; nothing tells the two apart.
- The screen reader check window says "fill in its Label or Alt text in the Selected panel". The panel has no boxes of those names (B2).
- Old messages stay in the status line after later things went well (seen five times or more): "When pressed: Expected string" after the next change was accepted; "main isn't published yet…" after the check said "Nothing missing"; "Nothing to publish…" under the problem list.
- "Published arr: members see it now." is said with the board stopped, and the same is said of a screen no button leads to.
- `thea-admin screen check`: "1 screen of 23 have problems."
- Several rows dragged together in **Items**: once in six tries they landed in reverse order, and once in four only one row was left selected. Synthetic drags.
- A text placed by a click in a narrow snap box cell landed in the next cell: the cell is picked by the middle of the new item, which hangs right and down from the pointer (1 of 2).
- The title keeps "(changed)" after the draft has been saved, by itself or with **Save draft**.
- The Screens list is read again only when a screen is opened, so a screen made by hand or by another builder shows up late. With no screen open the first row looks selected.
- The As screen format box shows a change made in **What it does** only after the pointer has left that box.
- **Replace…** keeps the old name whatever the new file is: `img/harbor.jpg` held BMP bytes afterwards. The builder and the terminal both showed it, so no harm came of it.

## B. Guide errors (the program is right, the guide is wrong)

**B1. `admin.md` §19: "what a button does (one action a line, such as `Back` or `Go("games")`)".** The word is `Goto`. `Go("games")` gets the red note `line 2: "Go" isn't one of the words that go here`. The working copy of the guide has been corrected since.

**B2. §19: "needs a **Label** … **Alt text** … marking as **Decoration**".** The Selected panel has no boxes of those names. Buttons, fields and pictures all have **Said by screen readers**, and a picture has the tick box **Only decoration**.

**B3. §19, snap boxes: "columns, rows" and "four buttons dropped one after another make a tidy column".** The settings are called **Across** and **Down**, and a box fills row by row: four buttons in a box split two by two make two rows. They make a column only in a box that is one across.

**B4. §19, Items: "onto a condition group's **then** or **else**".** A group whose else is empty has only a "then" row, so there is nothing to drop on. I found no way to start an else from the list.

**B5. §15: "a flag that a purchase sets needs `flag define <flag> --screens`".** The option is `--screen-settable`, as §6 and `thea-admin --help` say. `--screens` answers "--screens needs a value". The board's log repeats the wrong one (A4).

**B6. §12, tooltips and icons: "give it a `tip` so members know what it does".** For the builder a tip isn't enough: a hotspot or an icon-only button with a tip and no caption fails the screen reader check until **Said by screen readers** is filled in. All eight starter tiles are hotspots with tips (A3).

**B7. §14, what a backup holds.** "the settings, a snapshot of the database …, the screens, documents, certificates, mail attachments and installed add-ons" leaves out the builder's three folders, which are in it. My backup held `board/screen-drafts` (6 files), `board/screen-history` (17) and `board/screen-layouts` (2).

**B8. `conf.md` §7: "one file (as the screen builder keeps it)".** The builder keeps a screen as it finds it. A screen that is a folder stays a folder when published, with a `builder.ron` beside its `screen.ron`; only screens the builder makes are single files.

**B9. `conf.md` and `terminal.md` still open with "as of TheaBBS 0.7 (milestone M7)"**, though `admin.md` says M10 and `conf.md` now describes the builder's buttons.

**B10. §19 leaves out** things I found by trying. Ctrl+S saves the draft (the **Save draft** tooltip says so). An action with more than one part needs its names: `Document(name: "rules", title: "House rules")` works, `Document("rules", "House rules")` gets "line 4: Expected identifier". In Try it, going back works but Forward is only described ("On the board this would run Forward."), where the guide says the buttons "go to other screens …, go back, and set flags". A set time is acted on within about 15 seconds of the minute.

**B11. `screen-format.md` §6.4 lists SVG among the picture formats; the builder refuses it.** Dropped or added, `star.svg` gets "a screen holds pictures (PNG, JPEG, GIF, WebP, BMP), sounds (Ogg, WAV, MP3, FLAC) and fonts (TTF, OTF)." One of the two is wrong. I did not try an SVG in a hand-made screen.

## C. Confusing or missing (suggestions)

**C1. Red notes are the parser's own words.** "Expected identifier", "Expected string", "Unexpected char ']'", "Unexpected missing field named `font` in `Text`", "Expected opening `[`", "not a valid zip file: invalid Zip archive: Could not find EOCD". Next to the notes written for people ("That time has passed: choose one to come, or use Publish.") they read like another program.

**C2. The problem list names items by their place in the file.** `items[0].then[0].actions[0]: screen "nowhere" does not exist`, in the builder's own **Publish with problems?** box as well as in thea-conf and thea-admin. The builder knows it is the button "Go Away" and could offer **Select**, as the screen reader check does.

**C3. Menu bar and Timers are screen format in square brackets**, while **What it does**, two boxes up, takes one action a line. I got both wrong first.

**C4. See it as and Try it don't fill in the words.** Drawn as Bob, and tried as Bob, a text still reads "Hello, {user.username}!" and a message box says "Hello {user.username}", though the builder knows who Bob is. Ann's terminal shows "Hello, Ann!".

**C5. The Screen reader check window lives its own life.** It doesn't follow the screen that is open: the title and the list stay as they were until **Check again**. It doesn't notice a label typed in the panel until Check again, and after **Only decoration** the list jumps back to the top. On the starter main menu its eight rows are identical (A3).

**C6. Nothing says a draft has fallen behind, or that part of it is missing.** Opening a screen that has a draft shows the draft, even when the published screen was changed later (A2). A draft whose included part has been deleted opens without the footer and without a word; Publish does list it (`items[23]: screen "parts/footer" does not exist`).

**C7. thea-conf's Documents and screens page.** After **Make one file** or **Make a folder** the list jumps back to the top, far from the row you pressed. Drafts aren't shown, so a screen not yet published is not on the page at all. Neither button writes to the activity log (nor does `thea-admin screen pack` or `unpack`), though `conf.md` §1 says "What you change is written to the activity log". The round trip itself is sound: `welcome` made one file and a folder again was exactly as before, comments kept.

**C8. Words from the file format in the panel.** **Kept by members** offers None, Session and Persistent; **Arrives with** offers SweepVertical and its kin. The toolbox says "Curve" and the Items list "Bezier". The zoom button says "66 %" where its menu says "67 %". **As:** offers both "A visitor" and "A member: guest".

**C9. "Fill the cell" doesn't.** With a snap box set to Fill the cell, the picture's box fills the cell but the picture inside still keeps its shape (its Fit stays Contain), so the bars remain.

**C10. Hotspots can't be seen on the canvas unless selected.** The starter main menu has eight. A faint outline, as snap boxes have, would do.

**C11. Each press of an arrow key is its own undo step**: ten nudges, ten undos, while ten clicks on a spinner in Selected are one, as the guide promises.

**C12. Versions.** The picture of each version leaves out what "nobody" doesn't see, so a screen that is mostly conditions looks half empty. Each version is a whole copy: `lab`, with one 7.8 MB picture, cost 8.3 MB a version, and after three publishes `screen-history` was 24 MB of a 40 MB backup. Twenty of those is 166 MB for one screen.

**C13. Menu entries that can do nothing aren't grayed.** **Cancel the set time** with no time set, **Throw the draft away…** with no draft, and Publish on an unchanged screen. The last one answers well: "Nothing to publish: arr hasn't changed since it was published."

**C14. `thea-admin screen unpack` with no name** answers `"screen unpack" is not a command this tool knows`. It does know it; the name is what's missing.

**C15. A space in a new screen's name becomes "_" without a word.** "a b" made `a_b` (2 of 2). The status line names it ("Made a_b from a layout…"), but the dialog's rule is letters, digits, _ and -, and other wrong names are refused.

**C16. A screen's own menu can take a name the terminal has.** I called mine "&Go"; the terminal then showed two Go menus side by side. The check could warn about Terminal, Go, Window and Board.

**C17. Where new things land.** A picture dropped from the file manager isn't snapped to the grid (962, 222), though everything else is. Things placed by a click near the edge can land partly off the canvas: a polygon reached x = 2000 on a 1920 canvas, a picture y = 1160 on 1080.

**C18. Dragging a tool from the toolbox onto the canvas** did nothing in the first run of the builder (0 of 5: no drag picture, no item, and the tool button stayed looking pressed) and worked in a later run (2 of 2). The snap box tool can't be dragged at all. Synthetic drags without a window manager; I can't say which side was at fault.

**C19. A timer's message and a Confirm box.** Once in two tries a Confirm box that was open went away when the screen's 30-second timer put up its "Still there?" message, and the click meant for **Yes** was lost. I could not make it happen to order, and am not sure of this one.

**C20. GTK's complaints in the builder's log.** No crash, but 14 times `gdk_drop_set_actions: assertion 'priv->state == GDK_DROP_STATE_NONE' failed` while files were dragged in from the file manager (every drop still worked), and 5 times `gtk_adjustment_get_step_increment: assertion 'GTK_IS_ADJUSTMENT (adjustment)' failed`. The first may be down to my synthetic drags.

**C21. Old words left in the programs** (from the lighter pass; none of it is M10's). `thea-admin init` prints "callers see this the first time they connect" and "user create <your handle> --admin". `thea-admin --help` has "sysop", "new-user template" and "accounts.md section 8". `template allow` answers "minutes per call", and the terminal's Protect your keys dialog says "once per call". The starter Chat screen says "1 visitor online" when the one online is a signed-in member. The House rules document is signed "Admin, your admin" on a board whose admin is Sam.

## D. Not tried, and why

**D1. What the later commits describe.** While the session ran, five commits (8c39873 to 7742a10) added to section 19: **Choose…** helpers for a button's steps, looks, a field's kind and a condition, helpers for the menu bar and timers, a hotspot sharing a snap box cell with a picture, a cleaner Try it, and **Delete the screen…**. None of it is in the build I was given, so none of it was tried. The helpers may well answer C3.

**D2. The desktop menu entry.** §19's "**TheaBBS Screen Builder** in the menu" needs an installed package and a desktop. I started the builder from the command line (with and without a screen, and with no board at all) and from thea-conf's two buttons.

**D3. Sound, a real screen reader and the keyring.** The terminal ran with sound and the keyring off and every program with the accessibility bridge off. So `Sound` items and `PlaySound` were never heard (A5, A17), the words the check asks for were never spoken by anything, and mail was opened but not written: the Mail window rightly said the keys aren't open on this computer.

**D4. A real window manager, keyboard and mouse.** Everything was synthetic on Xvfb. Drag-and-drop from the file manager worked there, but it is worth one try on a real desktop, and so are A9, A19, C18 and the row drags in A20.

**D5. The wipes.** I set **Arrives with** to Fade and 400 ms and it was stored and published; a screenshot can't show a fade.

**D6. The limit of 20 versions, and set times further off.** I published one screen five times at most. Set times were minutes ahead on the same day, one screen at a time; a time days ahead, several screens waiting at once and a change of the computer's time zone weren't tried.

**D7. A layout copied to another board.** §19 says layouts "are single files, so you can copy them to another board". I saved one and made a screen from it on the same board only.

**D8. Add-on items in the builder.** The starter `games` screen opened and its **Play trivia** button answered in Try it ("On the board this would start the add-on trivia."), but I did not make a `Plugin` button or a `Generated` item in the builder.

**D9. Two members online at once.** Ann and Bob were signed in one after the other in one terminal, so a screen published while several members watch was seen by one at a time.

**D10. thea-view, uploads, downloads and restoring a backup.** **Open thea-view** in thea-conf was not pressed. In the lighter pass I browsed the libraries without sending or fetching a file, and made a backup (B7) without restoring it.

**D11. The internet.** Everything ran on 127.0.0.1; the board's `listen` was moved to port 28840 for this session.
