# TheaBBS M10 work plan: the screen builder

Status: **done** 2026-12-15 (the test session's findings fixed: #112 to #116, #118, #120; #117
and #119 stay open, low priority). Agreed 2026-12-15, the roadmap's M10 questions answered by the
admin (D-91 to D-97). Follows `roadmap.md` (M10) and builds on `thea-view` and the screen format
(`screen-format.md`). Within D-89: the builder runs on the board's own computer, only while the
admin has it open.

**M10 is done when** an admin who has never seen RON makes a new screen in the builder, from
a layout with snap boxes or from a blank canvas, with pictures, text, buttons and a condition, lays it out with the grid and the alignment tools,
checks it "as a visitor" and "as a member", fixes the labels it asks for, publishes it, sees it
in a terminal at once, changes their mind and puts the previous version back: all without a
text editor. And the guides say how.

Not in M10: editing from the terminal or another computer (D-91, perhaps later); a first draft
from a description (D-97, with the AI sysbot); themes shared between boards (later).

## Answers

1. **Where it lives** (D-91): a window of its own, `thea-build` ("TheaBBS Screen Builder"),
   grown from `thea-view`, opened from `thea-conf`'s Documents and screens page, on the
   board's computer, working on the board's screen folder.
2. **How a screen is edited** (D-92): on the picture, like a form designer, with a properties
   panel and the item tree beside it. Feature-packed: the full list is in D-92 and below.
3. **Drafts and publishing** (D-93): drafts members never see; Publish in one step; the last
   20 published versions of each screen kept; publishing at a set time as a job.
4. **See it as** (D-94): a visitor, a member of each template, a real member, or the admin.
5. **Accessibility** (D-95): labels required to publish; the Tab order shown and changed by
   clicking in turn.
6. **Packed** (D-96): the builder saves `.screen` zips; `screen pack` and `unpack` for
   hand-editing.
7. **First draft from a description** (D-97): later, with the sysbot.

## What the code means for it (found 2026-12-15)

- **Buttons have no label for screen readers**: `tip` is a tooltip, and hotspot and image
  buttons have no caption at all. Fields have `label`. → format 1 gains `label` on buttons
  (defaulting to the caption) and `alt` on pictures, both optional so every screen still
  loads.
- **No Tab order in the format**: Tab follows the item list. → an optional `tab: u32` on
  buttons and fields; the terminal follows it, items without one coming after in list order.
- **The builder writes RON fresh**, so comments in a hand-written `screen.ron` are lost on its
  first save. `note:` on items survives (it's data). The builder says so once, when it opens a
  screen with comments, and the original stays in the history (10.7).
- **Items form a tree**: `If { when, then, else }` holds items; `Include` and `Generated`
  stand for items from elsewhere. The item panel is a tree; included and generated items are
  shown, but edited where they come from.
- **Lines, polygons, Béziers and dots are points**, not boxes: they get a handle on each point
  as well as the eight-handle box around them.
- **Packed screens already load** (`thea-screen` `package.rs` reads and writes zips).
- **What the builder alone needs** (locks, items hidden in the builder, the grid, guides,
  snap boxes) goes in a `builder.ron` inside the package, which the board ignores.

## 10.1 Foundations

- The format additions above (`label`, `alt`, `tab`), in `screen-format.md`, the checker, the
  server (sends them) and the terminal (Tab order; labels and alt text for the screen
  reader).
- Writing screens: `Screen` to pretty RON in a stable order, tested to read back identical
  for every starter screen.
- `thea-admin screen pack <folder>`, `screen unpack <file>`, `screen check <file or folder>`
  (named in the spec, never built).
- Live reload follows a packed file replaced (tested), so Publish shows at once.
- **Done** (2026-12-15): `label`, `alt` and `tab` (wire and terminal Tab order);
  `thea_screen::write::to_ron` (defaults left out; every starter screen and the kitchen sink
  read back the same); `pack_in_place` and `unpack_in_place` with `thea-admin screen pack`,
  `unpack` and `check`; the screen folder's fingerprint now covers every entry's name, size,
  time and file number, so a screen put back by renaming an older file is noticed too.
  Still for the terminal: reading labels and alt text out (with 10.9's Orca work).

## 10.2 The builder window

- `thea-build [board folder] [screen]`, GTK4, opened from `thea-conf` (an **Edit** button by
  each screen and **New screen…**) and from the menu.
- Layout: the toolbox on the left; the canvas in the middle with rulers; on the right the item
  tree above the properties panel; a status bar with the pointer's position and the
  selection's position and size.
- A screen list to open another; **New screen** from a blank canvas, a copy of another
  screen, or a starter screen.

- **Done** (2026-12-15): `crates/thea-build`, with `doc` (the document, drafts in
  `screen-drafts/`, `builder.ron` extras, undo of whole-screen steps), `tree` (item paths into
  condition groups, the item list's rows, what shows for the sample values) and `geom`
  (boxes, picking the top item). The window: the screens (drafts marked), the canvas drawn
  with the real renderer at any zoom (fit, steps, Ctrl+wheel) with grid and handles, the item
  list (groups indented, hidden items dimmed), the selected item's place and size, the
  pointer's position; New screen, Save draft (and by itself every 20 seconds and on close),
  undo and redo. `thea-conf`: **Screen builder** and **Edit**; the launcher's 8; the package
  and its menu entry. `Package` keeps `builder.ron` apart from the assets; thea-view's sample
  values moved to `thea_screen::samples` for both.

## 10.3 The canvas: selecting, moving, resizing

- Click to select, Ctrl+click to add or take away, a rubber band for several; Tab and
  Shift+Tab step through items; Esc clears.
- **Eight grab handles** on the selection, the size shown as you drag; Shift keeps a picture's
  proportions, Alt resizes from the center; point handles for lines, polygons and curves.
- Drag to move; arrow keys nudge one unit, Shift+arrow by the grid.
- **Grid**: shown or hidden, its size chosen (8, 10, 16, 20, 32… or typed), **snap to grid** on
  or off (and held off while Ctrl is down).
- **Smart guides**: snap to other items' edges and centers and to the canvas middle, with guide
  lines as things line up, and the distances between items shown.
- **Rulers**, and guide lines of your own dragged out of them.
- **Zoom**: fit, 100 %, steps, Ctrl+wheel; pan with the middle button or space+drag. The
  canvas edge and the margin the background fills shown.

- **Done** (2026-12-15): `edit` (the handles, resizing with Shift and Alt, snapping a move or
  a resize to the grid and to lines from other items, the canvas and guides; what moving and
  resizing do to each kind of item) and `canvas.rs` in the window: drag to move, the eight
  handles with the cursor for each, the position or size beside the box while dragging,
  magenta lines for what it lines up with, Ctrl held to place freely; a rubber band (it
  starts on a background, an item over the whole canvas, which a click still selects);
  Ctrl/Shift+click; arrows nudge (Shift by the grid) as one undo step each; Delete; Ctrl+A;
  Tab and Shift+Tab; rulers with guides dragged out of them and back to remove; the **Grid**
  menu (show, snap, snap to items, size), kept in `builder.ron`; the middle button pans.
  `Document::change` says whether it kept a step, so a drag's first frame that moves nothing
  never joins the step before.
  Left for 10.6: point handles for lines, polygons and curves; distances between items;
  space+drag; rulers that stay in view when scrolled; the zoom menu following Ctrl+0 and
  Ctrl+1.

## 10.4 Making things

- A **toolbox** of every item kind: picture, text, button (raised, flat, picture, hotspot),
  field (text, password, check, choice, multi-line), card, shapes (line, rectangle, rounded,
  ellipse, arc, pie, chord, polygon, curve, dots), sound, condition group, include.
- Draw one by dragging out a box (or clicking points); it gets sensible defaults.
- **Pictures dropped in** from the file manager are added to the screen's package and placed
  where they're dropped.
- **Text edited in place** by double-clicking it.
- An **assets panel**: the package's pictures, sounds and fonts, what uses each, the ones
  nothing uses, add, replace and remove.

- **Done** (2026-12-15): `make` (the 26 tools in five groups, each new item read from
  screen-format text the way a screen is, so a tool can't make what the board won't load;
  fresh field ids; safe, free names for files from the computer; how often a screen names a
  file; words of texts and captions; condition groups from a selection) and `tools.rs` in the
  window: the toolbox under the screens (Pointer, Basics, Buttons, Fields, Shapes, More); a
  tool draws by dragging out a box (snapped to the grid) or clicking for its usual size, or is
  dragged out of the toolbox onto the canvas; pictures and picture buttons ask for a file
  first; text and captioned buttons open their words in place at once, and a double-click on
  any (through a hotspot over it) does too, Esc leaving them as they were; Sound, Include and
  Condition act at once. Files dropped from a file manager are added and placed where they
  fall (pictures at their own size, shrunk to fit). The **Files** tab beside **Items**: each
  file with its kind, size, picture size and how often it's used; Add, Put on screen (or a
  double-click), Replace, and Remove (only for files nothing uses). The same file twice
  stays one file. Drafts carry their files.
  Not tried on Xvfb: a drop from a real file manager (the same drop handler as the toolbox's,
  which was); in the 10.10 session. Points clicked one by one for lines, polygons and curves
  come with point handles in 10.6; shapes start from their box.

## 10.5 Snap boxes and layouts (the admin's idea, D-92)

- A **snap box** is a box drawn with its own tool (dashed, with a name). An item dropped or
  dragged into it **snaps to it**: a button or text fills it, a picture fits inside it with
  its shape kept, centered (or fills it, or sits at one of nine anchors: each box says how),
  with padding of the box's choosing.
- A box may be split into **rows and columns** with a gap, so a column of four menu buttons
  or a row of pictures snaps into place one after another.
- A box may say what it's for (anything, a button, a picture, text); the wrong kind won't
  snap there. Items keep to their box: moving or resizing the box moves and resizes what's in
  it, and the box shows when it's empty or full.
- Snap boxes belong to the builder (`builder.ron` in the package): members never see them.
- **Layouts**: any screen can be saved as a layout: its background, snap boxes and whatever
  else should be on every screen made from it (a title, a frame, the menu bar). **New screen**
  offers the layouts, and the admin only drops buttons and pictures into the boxes. Layouts
  are packed `.screen` files in `screen-layouts/` in the board folder, so they can be copied
  between boards; TheaBBS comes with a few to start from (a menu, a picture gallery, a form,
  a welcome).
- A screen keeps the snap boxes it started with, so its layout can still be adjusted later.

- **Done** (2026-12-15): `snap` (snap boxes: name, rows and columns, gap, padding, what each
  holds, pictures keeping their shape at one of nine anchors or filling the cell; which box and
  cell an item lands in; reflowing members in reading order) and `layouts` (four built in:
  Menu, Gallery, Form, Welcome) in the library; `boxes.rs` in the window. The **Snap box**
  tool sits beside the pointer; boxes are drawn orange and dashed, with a name tab (name and
  columns×rows) and empty cells tinted. An item dragged, drawn or put on screen over a box that
  takes it snaps into the cell under it (or the first free one), with an orange outline showing
  where while dragging; Ctrl places freely. Click a tab to choose a box: drag the tab to move it
  with what's in it, its handles to resize (members reflow), Delete to remove it (members
  stay); a double-click on the tab opens its settings, and changes re-place its members. Undo
  covers boxes and items together. **Save as layout…** writes the screen to
  `screen-layouts/<name>.screen`; **New screen** offers Blank, the board's layouts and the
  built-in ones. The toolbox became square icon buttons (drawn, so they follow the theme), with
  each tool's name and what it does in the tooltip and as its screen-reader label. Names typed
  with spaces become `_`.
  Afterwards, at the admin's asking: the four dividers (Screens over Toolbox, left dock,
  right dock, Items over Selected) have wide handles, and they and the window's size are kept
  in `~/.config/theabbs/thea-build-window.ron` on close and put back on opening (the right
  dock by its distance from the right edge, so a bigger window grows the canvas).

## 10.6 The panels and arranging

- **Item tree**: the drawing order (top of the list drawn first, or as the admin prefers), drag
  to reorder, condition groups folded and unfolded, an eye to hide an item in the builder only,
  a lock to stop it moving.
- **Properties**: every field of the selected item, edited in place, with color pickers, font
  choosers, a picture picker from the package, the actions of a button as a list, and
  conditions written with checking as you type (the expression checker); several items edited
  together where they share a field.
- **Arranging**: align left, right, top, bottom, centers; spread evenly across or down; same
  width, height or size; center on the canvas; bring forward, send back, to front, to back;
  group into a condition group.
- **Editing**: cut, copy, paste (between screens too), duplicate, delete; **undo and redo** for
  everything, with a history list you can step back through.
- **Screen settings**: title, canvas size, background, margin, transition, menus and timers.

- **Done, first part** (2026-12-15): `arrange` in the library (line up on an edge or middle,
  to the canvas for one item and to the box round them for several; spread three or more
  evenly; same width and/or height as the first selected; center on the canvas; forward,
  backward, front and back within each list; copy and paste carrying the files the items name,
  a same file kept once and a different one under a taken name renamed, clashing ids made
  fresh) and `menus.rs` in the window: the actions behind an **Arrange** menu in the header and
  the same menu on a right-click on the canvas (which selects what's under it first), turned
  on and off for what's selected; Ctrl+X/C/V/D, Ctrl+G, Ctrl+[ and ], with Shift for back and
  front. Paste on the screen copied from steps a grid square aside, further each time; on
  another screen it lands in the same place. Copy also puts the items' screen-format text on
  the desktop clipboard. The **history** button beside undo and redo lists every step since
  opening, and the ones undone, dimmed; a click goes back or forward to any. The canvas's
  keys now ask whether it is the window's focus, not whether the window is active (after a
  dialog closed, an unmanaged window stayed inactive and the keys did nothing).
- **Done, second part** (2026-12-15): `props` in the library: a table of every item field
  (its key, label, kind and tooltip), reading one as text and setting it back with checks
  (numbers in range, colors, the words a choice allows, files that exist, conditions through the
  expression checker, actions one a line, a field's name never empty, a pattern's brackets
  balanced, a picture button needing a picture), and an item read from and written back as
  screen format, errors naming the line. `panel.rs` in the window: the Selected pane lists the
  fields the selection shares, each with the right control (spin, check, drop-down, file with
  **Add…**, color entry with a color button, multi-line box, checked entry); live notes in red
  under a field; a change commits on Enter, focus leaving or a click, and repeated changes to
  one field join into a single undo step (`Document::change_joining`); the panel keeps the
  focused field and its scroll place when it redraws. Numbers that differ across the selection
  show an empty box saying "(they differ)", not a made-up 0. **As screen format** (an expander)
  edits the one selected item whole. A click in the gray round the canvas gives the keys back
  to the canvas (Ctrl+Z had stayed with the field's own text undo).
- **Done, third part** (2026-12-15): in the library, `tree::move_to` (items to a place in any
  list, into a condition group or out, kept in their order, never a group into itself),
  `tree::without`, and `Mark`s (hidden, locked, folded) kept in `builder.ron` and moved after
  every change, undo and redo to where their items went (the same item at the same place, else
  an equal item elsewhere, else the same kind at the same place); `settings` for the screen's
  own fields (title, canvas size, background color and picture with its fit and opacity,
  margin color, how members keep it, every wipe and direction as one list, wipe time, menu bar
  and timers as screen format). `itemlist.rs` in the window: rows with a fold arrow on groups,
  an eye and a lock (dim until set, brighter on hover), rows dragged before, after or into a
  group (a line or a tint shows where), the whole selection if the row is in it. Hidden items
  aren't drawn; hidden and locked ones aren't picked, banded, moved, resized or nudged, and a
  locked one selected from the list gets its box but no handles. With nothing selected the
  Selected panel shows the screen's settings; a refresh sizes the canvas again, so undoing a
  size works. The RON word `None` no longer shows as `r#None`. Left for 10.6d: the drawing
  order shown the other way round, if the admin prefers.
- **Done, fourth part** (2026-12-15), the leftovers from 10.3 and the parts above, which ends
  10.6: `edit::points`, `set_point`, `remove_point` and `insert_point`, and `geom::gaps`, in
  the library. One line, polygon, curve, arc, pie or chord selected shows a round handle on
  each point (a curve's control points joined by dashes to the points they bend); dragging
  one moves it, on the grid unless Ctrl is held; a double-click on a point takes it out (a line
  keeps two, a polygon three) and on an edge of a line or polygon puts one in. A line alone
  has no box handles. While moving or resizing, pink lines measure the gap to the nearest item
  on each side, or to the canvas's edge. Space held turns the left button into a pan (a
  capture-phase gesture on the scroller claims it before the canvas's drag). The rulers stay
  at the view's top and left edges when scrolled. The zoom is a menu button whose label is the
  zoom now (Ctrl+wheel shows the in-between value, Ctrl+0 Fit, Ctrl+1 100 %). The Items list
  scrolls to a new or newly selected item once it is laid out, and keeps its place when it is
  built again. **List what's on top first** in the Arrange menu turns the Items list round
  (drops still land where they show), kept with the window's size.

## 10.7 Drafts, publishing and history

- The builder saves to the screen's **draft** in `screen-drafts/` in the board folder (outside
  the screen folder: never served, never watched); it saves by itself as you work, so nothing
  is lost.
- **Publish** checks the screen (problems and missing labels, 10.9), then puts it in the screen
  folder in one step; live reload shows it to members at once. A draft can be thrown away.
- **History**: each published version goes to `screen-history/<screen>/`, the last 20 kept;
  the history list shows when and what changed, opens any one to look at, and puts one back
  (as a draft, to publish).
- **Publish at a set time**: a one-off scheduled job, run only while the board is open (D-89);
  if the board was closed at that time, it publishes when next opened and says so.
- In the activity log: published, put back, scheduled.
- **Done** (2026-12-15). The board side is `thea_server::publish`: `Places` (screens, drafts,
  history), `publish` (writes the screen in the form it has, a packed file renamed into place
  or a folder swapped in with `RENAME_EXCHANGE`; the version it replaces goes into the
  history first, the first time; the history keeps 20; the draft and its set time go), the
  history list, and set times kept as `screen-drafts/<screen>.publish-at`. `publish_due` runs
  on each scheduler tick, the first as the board opens, so a time missed while it was closed
  is published then and the log says so; a draft that can't be published loses its set time
  and the log says why. `screen_check::check_draft` checks a screen not yet in the folder.
  Activity kind `screen` (added to the end of the terminal's list). In the builder: a Publish
  button (Ctrl+Shift+P) that checks first and lists problems with Publish anyway; its menu
  has Publish at a set time… (calendar and clock, this computer's time), Cancel the set time,
  Versions published… (each with when and what changed, `changes::summary`, and a picture;
  Put it back as a draft, asking first if it replaces one) and Throw the draft away… (says
  when that deletes a screen never published). The subtitle says draft, and the set time.
  Missing labels block publishing in 10.9.

## 10.8 See it as

- A **See it as** menu: a visitor, a member of each of the board's templates, a real member
  chosen by username, or the admin; the board's own templates, flags and settings, with
  `thea-view`'s sample values for the rest.
- Items hidden for that viewer are shown faded (or not at all, a switch), so they can still be
  selected and edited.
- **Try it**: a mode where buttons work as in the terminal (going to other screens, setting
  flags), without the board.
- **Done** (2026-12-15). `seeas.rs` in the library: a `Viewer` (nobody in particular, a
  visitor, a member of a template, a real member, the admin) sets the builder's sample
  values: the flags (the template's, the flags granted to all), a few values (`user.template`,
  `user.username`, `user.approved`, `session.guest`) and the admin powers worked out from the
  board's own expressions, as the session does. `seeas::run` runs a button's actions for Try
  it: `Goto`, `Back`, `Home`, `If`, `Message`, `Confirm` and the flags; the rest say what
  they would do on the board, in the words `thea-view` uses (`describe` moved to
  `thea_screen::describe` so both share it). `tree::not_showing` gathers what the viewer
  doesn't see, which the canvas draws at 30 % over the screen, and a click can select it (a
  switch in the menu leaves it out instead, remembered between runs). In the window: an
  **As: …** menu button (templates read from the board when the builder opens; a member by
  username), and a **Try it** switch: a click presses the button under it in the screen as
  drawn (buttons from included screens too), going to another screen opens it (its draft if
  it has one), Back goes back through them, and Esc goes back to building.

## 10.9 Accessibility

- Every button and field needs a label (and every picture that isn't only decoration, its
  alt text, or marked as decoration). The builder lists what's missing, jumps to each, and
  **won't publish** until none is.
- **Tab order mode**: the order shown as numbers on the canvas; click the items in turn to set
  it.
- Contrast: a warning when text is hard to read against what's under it.
- The builder itself works from the keyboard, with labels for Orca.
- **Done** (2026-12-15). `access.rs` in the library: `missing` (a button with neither label
  nor caption words, a field without a label, a picture with no `alt`, in condition groups
  too), `tab_order` (places first, then list order, as the terminal goes), `set_tab` and
  `clear_tab_order`, and WCAG luminance and contrast ratio. In the window (`checking.rs`):
  **Screen reader check…** in the Publish menu lists what's missing (Select; for a picture,
  Only decoration) and text hard to read, measured against the screen drawn without its text
  for the viewer chosen in As: (under 3 to 1 warns, never blocks). Publishing and setting a
  time are refused while anything is missing, and the check opens; saving a draft that has a
  time set says so if something went missing since. **Set the Tab order** (Arrange menu)
  numbers the buttons and fields on the canvas (pink: a place of its own; gray: list order);
  clicks give places 1, 2, 3… (the first click starts afresh; one undo step), Esc ends it;
  **Clear the Tab order** goes back to list order. Icon-only buttons get their tooltip as the
  name Orca says, and the canvas a name and a description.

## 10.10 The guides and the test session

- The admin guide gets a chapter on the builder (the screens chapter points to it); the
  configuration guide its button; `screen-format.md` its new fields. A test session from the
  guides (D-46). It includes dropping pictures and sounds from the file manager (10.4).

**Asked for along the way (2026-12-15):** Try it now shows the screen clean, as members see it:
no grid, snap boxes, guides, rulers, faded or hidden items. A hotspot dropped on a full snap-box
cell covers what is in it (or stays as drawn when it lies all inside it) instead of jumping to the
next free cell.
The admin found the Properties panel hard going for a beginner ("When pressed" read as what a
button does): **Choose…** beside What it does opens a step list in plain words
(thea_build::steps, helpers.rs), each kind asking only for its parts, with the board's names in
lists; the look fields were renamed. The looks, field kinds and conditions got helpers too
(thea_build::plain), and so did the menu bar and timers (thea_build::menutree).
The admin asked how to delete a screen: **Delete the screen…** (beside Publish) asks first, names
the screens that lead to it (thea_build::links), refuses the ones the board needs
(thea_server::publish::needed: sign-in-free screens, welcome, out_of_time, home), keeps the
published versions in screen-history (Places::delete) and logs it.

**The test session (2026-12-15):** a Fable session worked through the guides on its own board
(`docs/tests/m10-guide-test.md`): 20 program bugs, 11 guide errors, 21 suggestions, no crash.
Filed as #112 to #120 and fixed the same day: one builder per board and a builder that watches
the board folder (#112, watch.rs, `Places::changed_since_published`); the starter main menu's
words and a check window that follows the screen (#113); flags and screen templates in the
board's check, PlaySound passed over (#114); the Files tab (#115); the editing bugs (#116); the
guide errors (#118); old words (#120). Two things the test found are features for later:
sounds played by the terminal (#121) and a screen's own fonts (#122).
