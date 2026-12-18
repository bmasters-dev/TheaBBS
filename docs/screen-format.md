# TheaBBS screen format, version 1 (draft)

Status: the specification of version 1, written before the code (2026-12-13) and built in M1 to M4. Its open questions are decided or moved to `DECISIONS.md` (section 12). **Not built yet:** `screen pack --embed-shared` (section 3). `thea-admin screen pack`, `screen unpack` and `screen check` came in M10. For running a board, read `guides/admin.md` first; this is the reference behind it.

## 1. Purpose and scope

A TheaBBS screen is what a member sees and clicks: a drawing, buttons, menus and the rules that decide what appears for whom. This document defines how a screen is written down. It is the contract between:

- the **TheaBBS server**, which loads screens, works out the conditions for each member and sends the result;
- the **TheaBBS client**, which draws what it receives and reports clicks and keys;
- **tools** that write screens, such as a future screen editor.

Not covered here: the wire protocol, the client's look, and the plugin interface. Each will get its own document; this one names the hooks they use.

## 2. Design principles

1. **A screen is a sequence.** Items are drawn in list order and there is no separate depth order. The list is the real structure of a screen.
2. **Conditions are decided on the server.** Only the parts a member is allowed to see leave the server, and only the actions a button is allowed to run are run. The client never receives hidden content or the conditions themselves.
3. **A virtual canvas.** Coordinates are in a virtual canvas, 1920 × 1080 by default, scaled to the member's window with the aspect ratio kept. A screen may declare another size, such as 800 × 600. Space left over when the window has another shape is filled by the background, never by black bars (section 6.5).
4. **Readable text files.** A screen is a text file a person can read, diff and keep in git. Binary encodings for the wire are the protocol's business.
5. **Nothing in the format runs code on the member's machine.** Plugins run on the server; the client only draws and reports input.

## 3. Files and encoding

- One screen per file, extension `.screen`, written in **RON** (Rusty Object Notation, UTF-8), read with `serde`. RON keeps order, has comments, and maps one-to-one onto Rust types. (Decided 2026-12-13.)
- **A screen carries its own images, sounds and special fonts** (**D-39**), so copying, moving or sharing one file can never break it. A `.screen` is a **package** in one of two forms, which the loader treats the same:
  - **Packed**: a single zip file. At its root, `screen.ron` (the screen) and the folders `img/`, `snd/` and `fonts/` (fonts in a package aren't drawn yet: faces are the bundled ones, §6.3). Images and sounds are stored without recompression, since they are already compressed.
  - **Unpacked**: a folder named `main.screen/` with the same contents, for hand-editing and live reload. `thea-admin screen pack` and `screen unpack` switch between the two, in place; the screen builder saves packed files (D-96).
  - The screen builder also keeps a `builder.ron` at the package's root: its own marks (items hidden or locked in the builder, folded groups), the grid, guides and snap boxes. The board and the terminal ignore it, and a screen without one opens in the builder all the same.
- Asset paths in a screen (`img/main-bg.jpg`) are **inside the package**. The only exceptions are the bundled fonts and an explicit `shared:` prefix (`shared:img/logo.png`) for board-wide assets that the admin chooses to keep in one place. They live in the `shared/` folder of the board's screen folder: `shared:img/logo.png` is `screens/shared/img/logo.png`. That folder is not a screen. `thea-admin screen check` reports every `shared:` link that does not resolve, and `screen pack --embed-shared` copies them in.
- Duplicates cost nothing on the wire: assets travel by content hash (`protocol.md` §7), so a logo carried by fifty screens is sent to a terminal, and cached there, once.
- Package safety: no paths with `..`, no links, size caps for the whole package (64 MiB) and each entry, and the zip is read with the `zip` crate (9.9.0).
- A screen is referred to by its **name**: the file name without extension, relative to the screen directory. `main` means `screens/main.screen`; `games/chess` means `screens/games/chess.screen`. Names are lower case: letters, digits, `-`, `_` and `/`.
- Every file starts with `format: 1`. A loader rejects any version it does not know.
- Any field shown with a default in this document can be left out. `Option` fields default to `None`, lists to empty.
- Required screens: `sign_in` (first screen of a session, configurable per listener), `new_member` (joining), `totp`, `totp_setup` and `change_password` (sign-in steps, `protocol.md` §5), `out_of_time`, `missing` (shown when a named screen does not exist) and `error`. The starter board supplies them all.

## 4. Top-level structure

```ron
Screen(
    format: 1,
    title: "Main menu",                 // window title and history label
    canvas: (1920, 1080),               // optional, default (1920, 1080)
    background: Solid("#000040"),       // Solid(color) or Image(...), see 6.5
    cache: Session,                     // see 4.1
    transition: Fade,                   // see 4.2; default None
    transition_ms: Some(400),           // optional duration
    menus: [ ... ],                     // see 8
    timers: [ ... ],                    // see 9.3
    items: [ ... ],                     // drawing order, see 5
)
```

### 4.1 Caching

There are three kinds of screen:

| `cache` | Meaning |
|---|---|
| `None` | Sent each time it is shown |
| `Session` | Sent once per session, then reused |
| `Persistent` | Kept on the member's machine between sessions and reused until it changes |

There is no screen ID or revision number to keep up: TheaBBS uses a content hash, computed by the server, so nobody has to bump numbers. Only the parts that do not depend on the member can be cached. Conditions are resolved per member, so the server caches each distinct result, not the source. Text with a placeholder that changes by the minute (`time.*`, `date.*`, `session.minutes_on`, `session.time_left`) is the exception: in a `Session` or `Persistent` screen it is sent with those placeholders left empty, and the board fills it in right after the screen shows (and each minute after), so a footer with the clock does not make a new copy every minute. Other placeholders (`{user.username}`) are filled in before the hash, so such a screen is kept once per member.

### 4.2 Transitions

A transition plays when the screen replaces the previous one. The values are the 41 wipes:

`None` (the default), `Random`, `SweepVertical`, `SweepHorizontal`, `BigBlock`, `SmallBlock`, `Venetian(Horizontal | Vertical)`, `Scroll(Up | Down | Left | Right)`, `Uncover(dir)`, `Cover(dir)` (dir is one of 8 compass directions), `Clockwise`, `CounterClockwise`, `Fade`, `ToBlack`, `ToWhite`, `ShutterOut(Horizontal | Vertical)`, `ShutterIn(Horizontal | Vertical)`, `RectangleOut`, `RectangleIn`, `QuartersOut`, `QuartersIn`.

The optional `transition_ms` sets the duration. Without it the terminal uses its default.

## 5. Items

`items` is an ordered list. Each entry is one of the kinds below. The list is drawn top to bottom.

| Item | What it is |
|---|---|
| `Line`, `Rect`, `RoundRect`, `Ellipse`, `Arc`, `Pie`, `Chord`, `Polygon`, `Bezier`, `Dots` | Shapes (6.2) |
| `Text` | Text, plain or styled, with per-language variants (6.3) |
| `Image` | A picture from the assets (6.4) |
| `Video` | A video from one of the board's file libraries, in a box, with a poster (6.8) |
| `AddOn` | An add-on's window, live, in a box on the screen (6.9) |
| `Card` | A playing card (6.6) |
| `Button` | A clickable area with actions (7) |
| `If` | Conditional group (9.1) |
| `Include` | Another screen's items, inserted at load time (9.2) |
| `Generated` | Items produced by a server plugin at send time (9.2) |
| `Sound` | Plays a sound when the screen is shown (6.7) |
| `Field` | An input field, for forms (7.3) |

Any item may carry an `id: "name"` so actions can refer to it (`SetText`, `Select`), and a `note: "..."` for the designer that is never sent.

## 6. Drawing

### 6.1 Coordinates, colors, pens and fills

- **Points** are `(x, y)` in canvas units, from the top left. **Rectangles** are `(x, y, w, h)`.
- **Spelling**: the format uses American English (`color`, `Center`). Files written with the older British keywords (`colour`, `Centre`) still load the same.
- **Colors** are `"#rrggbb"` or `"#rrggbbaa"`, `"transparent"`, or any of the 148 CSS (web) color names, case ignored: `"gold"`, `"skyblue"`, `"darkslategray"` and so on, with both spellings of gray (`"gray"` and `"grey"`), as in CSS. They include the 16 classic names: `black`, `maroon`, `green`, `olive`, `navy`, `purple`, `teal`, `silver`, `gray`, `red`, `lime`, `yellow`, `blue`, `fuchsia`, `aqua`, `white`.
- **Patterns** (our own tiles, #2): dots `dots-sparse`, `dots-12`, `dots-25`, `dots-50`, `dots-75` and `confetti`; `checker` and `checker-small`; lines `grid`, `grid-dotted`, `stripes-horizontal`, `stripes-vertical`, `stripes-diagonal` and `stripes-diagonal-back`; and `bricks`, `weave`, `basket`, `zigzag`, `diamonds`, `scales`, `waves`, `crosses`, `rings`, `hearts` and `triangles`. Names are lowercase; another name is a problem when the screen is checked (and is drawn as a 50 % checker of its two colors). A tile is 8 canvas units square; on a screen drawn smaller than the canvas, each dot is kept one pixel, so a pattern looks the same at any size instead of breaking up. For more colors, use a picture (`Image`, §6.4).
- **Pen**: `Pen(color: "...", width: 1, style: Solid)`. Styles: `Solid`, `Dash`, `Dot`, `DashDot`, `DashDotDot`. Width 0 draws nothing; width 1 always shows at least one pixel; wider lines scale with the window.
- **Fill**: `None`, `Solid(color)`, `Hatch(kind, color, background)`, where `background` is a color or `None` (six kinds: `Horizontal`, `Vertical`, `ForwardDiagonal`, `BackwardDiagonal`, `Cross`, `DiagonalCross`; no background means transparent), `Pattern(name, fg, bg)`, one of the named 8×8 patterns below in two colors, and `Gradient(...)` (D-31): `Linear(from: (x, y), to: (x, y), stops: [(0.0, "navy"), (1.0, "black")])` or `Radial(center: (x, y), radius: r, stops: [...])`.

### 6.2 Shapes

```ron
Rect(rect: (20, 20, 200, 80), pen: Some(Pen(color: "white", width: 2)), fill: Solid("navy")),
RoundRect(rect: (...), radius: (12, 12), pen: ..., fill: ...),    // radius = corner radius (x, y); Windows gives the diameter
Ellipse(rect: (...), pen: ..., fill: ...),
Arc(rect: (...), start: (x, y), end: (x, y), pen: ...),          // also Pie and Chord, which take a fill
Polygon(points: [(...), ...], winding: false, pen: ..., fill: ...),
Bezier(points: [(...), ...], winding: false, pen: ..., fill: ...),
Line(points: [(x1, y1), (x2, y2)], pen: ...),                   // more than two points draws a polyline
Dots(points: [...], color: "..."),
```

Arcs use the Windows convention: start and end points on rays from the center. Polygons and curves have no 255-point limit.

### 6.3 Text

```ron
Text(
    rect: (240, 80, 1440, 120),
    text: "Welcome to {bbs.name}, {user.username}!",
    font: Font(face: "sans", size: (0, 64), style: [Bold]),
    color: "yellow",
    align: Center,              // Left | Center | Right
    wrap: true,                 // wrap inside rect
    shadow: Some(Shadow(depth: 2, color: "black")),
    relief: None,               // None | Raised | Lowered (a chiseled look)
    angle: 0,                   // degrees, anticlockwise
    lang: { "de": "Willkommen bei {bbs.name}, {user.username}!" },
),
```

- **Size** is `(width, height)` in canvas units; a width of 0 means "natural for this height".
- **Style**: any of `Bold`, `Italic`, `Underline`, `Strike`.
- **`&` hot keys**: in a button caption, `&` before a letter underlines it and makes it the key (`&&` is a literal `&`); on a screen with a field to type in, the key is Alt+letter there, so letters typed outside a field press nothing. In other text `&` is literal.
- **Faces** are logical names that TheaBBS maps to bundled fonts, so every member sees the same thing: `serif`, `sans`, `mono`, `symbol`, `dingbats`, `script`, `logotype`, plus any font the admin installs in `assets/fonts/`. The bundled fonts (`assets/fonts/README.md`): Liberation Serif, Sans and Mono; Noto Sans Math for `symbol`; Noto Sans Symbols 2 for `dingbats`; Great Vibes for `script`; Cinzel for `logotype`.
- **Placeholders** in `{...}` are filled in on the server before sending (section 10). `{{` and `}}` are literal braces.
- **Languages**: `text` is the system default; `lang` gives translations by language tag. The member sees their own language when there is one.
- No length limit.

### 6.4 Images

```ron
Image(rect: (0, 0, 1920, 1080), src: "img/main-bg.jpg", fit: Stretch),   // Stretch | Center | Tile | Contain | Cover
```

- Optional `radius: 16` (rounded corners) and `opacity: 0.8` (D-31).
- Optional `alt: "A map of the village"`: what a screen reader says for the picture (D-95). `alt: ""` marks it as only decoration, not to be read; left out, it is neither, and the screen builder asks.
- Optional `animate: Hover`: an animated picture plays only while the pointer is over it, from its first frame each time, and shows its first frame otherwise. The default, `Always`, plays it all the time. A still picture is the same either way. Terminals before 0.12 play it always.

- Formats: PNG, JPEG, GIF, WebP and BMP. Animated GIF, PNG (APNG) and WebP pictures play in the terminal (0.12 on), over and over, as web browsers play them; a frame said to last 10 ms or less lasts 100 ms, as in browsers. Backgrounds and picture buttons play too, always. They show their first frame in the screen builder while you arrange things, and in thumbnails; the builder's preview plays them. A terminal whose desktop has animations turned off shows first frames only. SVG is not drawn: save it as PNG.
- Images are sent once and then cached by the client, keyed by content hash, so stale copies never need cleaning up by hand.

### 6.5 Background

`Solid(color)` or `Image(src: "...", fit: ..., opacity: ..., color: ...)`. A background image is not part of the item list and is always drawn first.

- `fit`: `Stretch` (default), `Cover`, `Contain`, `Center` or `Tile`, as for images (6.4).
- `opacity`: optional, 0 to 1 (default 1). Below 1, `color` shows through the image.
- `color`: optional, default black. Drawn under the image: it shows through faded and transparent parts, and around a `Contain` or `Center` image.

```ron
background: Image(src: "img/castle.jpg", fit: Cover, opacity: Some(0.35), color: Some("navy")),
```

When the window's shape differs from the canvas, the canvas is scaled to fit and centered, and the background fills the margins: a solid color extends, tiles run on, and any other background picture carries its own edges outward (D-109): each row of a margin at the side, or column of one above or below, takes the color along the canvas edge beside it, softened along that edge and a little darker toward the window's side, so every screen's margins match its own picture. Items never draw into the margins. Optional `margin: Some(Solid("#101010"))` on the screen overrides what fills them.

### 6.6 Cards

`Card(rect: (...), card: "QH")`: the 52 cards as rank+suit (`A`,`2`–`10`,`J`,`Q`,`K` and `S`,`H`,`D`,`C`), `"JOKER1"`, `"JOKER2"`, and backs `"BACK1"` to `"BACKn"`. Card games are a natural TheaBBS plugin.

### 6.7 Sound

`Sound(src: "snd/welcome.ogg", repeat: false)`. Formats: Ogg Vorbis, WAV, MP3, FLAC. The file does not have to exist on the member's machine already: it is sent and cached like an image.

The terminal plays a screen's sounds while it is shown, each once, or over and over with `repeat: true`; they stop when another screen comes. The same screen drawn again (a count on it changed) keeps them going rather than starting over. `PlaySound(src)` in a button, menu item or timer plays one of the screen's own sounds once and goes straight on to the next step. At most eight sounds play at once. A member can turn sounds off (**Terminal → Play sounds**), and terminals older than protocol 1.2 play none; the steps after a `PlaySound` run either way.

A file in `snd/` must really be one of the four formats: one that isn't is a problem when the screen is checked.

### 6.8 Video

```ron
Video(rect: (640, 200, 640, 360), file: "skies/drifting-clouds.mp4", poster: "img/clouds-poster.jpg",
      fit: Contain, autoplay: false, repeat: false, muted: false, no_controls: false, alt: "Clouds drifting by")
```

A video in a box (D-113). The video itself is **not in the screen**: `file` names one in the board's file libraries, as the library's short name (the one `Upload` uses), a slash, and the file's name. When the member plays it, the terminal asks the board for it by that name and streams it, as the Files viewer does: it starts at once, sends only what is watched, and counts against the member's streaming allowance. Only members who may see that library can play it; for anyone else, and for guests, it stays its poster, and the terminal's status bar says why.

- `poster`: a picture in the screen's `img/` folder, shown until the video plays, fitted by `fit`. Without one, the box is dark with a play sign.
- `fit`: how the poster fills the box (as for images); the video is always shown whole inside it.
- `autoplay: true` starts it when the screen opens (the first such video, if there are several).
- `repeat: true` starts it again at the end.
- `muted: true` starts it without sound; the member can turn the sound on.
- `no_controls: true` hides the bar along its bottom (play and pause, a line to seek on, and a speaker to mute); a click on the box still plays and pauses.
- `alt`: what a screen reader says for it (D-95).

One video plays at a time: starting another stops the one before (the board streams one file at a time). Videos play on the main screen; in an add-on's window they show their poster. Terminals older than protocol 1.3 are sent the poster as a plain picture, or a dark box where there is none.


### 6.9 Add-on boxes

```ron
AddOn(rect: (980, 160, 880, 600), name: "daily_code", args: "")
```

An add-on's window, running in a box on the screen (D-119): what the add-on draws in its
window is drawn here instead, scaled to fit the box and centered, with its clicks, keys,
sounds and ticks, so a game is played right on the screen. `args` goes to the add-on's
`open`, as `Plugin(name, args)` does.

- The box is the member's window for that add-on: one is never open twice. Coming to the
  screen opens it, or moves a window the member already has open into it; going to a screen
  without that box closes it.
- A small button in its top right corner takes it out into a window of its own, which stays
  open on any screen and comes back into the box the next time the member comes to this one.
- An add-on that isn't installed, isn't running or has no window leaves the box an empty,
  shaded panel, without a message. Show something else in its place with `If` on one of its
  values, which are blank then (`If(when: "daily_code.streak != blank", ...)`).
- One box per add-on on a screen: a second for the same add-on is left out. Add-ons can't
  put boxes in what they draw, and terminals before protocol 1.5 show the empty panel.

## 7. Buttons and forms

### 7.1 Buttons

```ron
Button(
    id: "files",
    rect: (40, 960, 240, 80),
    style: Raised(caption: "&Files"),     // see below
    key: Some(Key("F")),                   // optional; AnyKey = any key
    tip: "Browse the file libraries",      // shown on hover; none when left out
    label: "File libraries",               // optional: what a screen reader says; the caption if left out
    tab: Some(1),                          // optional: its place in the Tab order
    icon: Some(Icon(src: "img/icons/files.png", size: 32)),   // optional, see below
    on_hover: Some(Glow),                  // optional effect while the mouse is over it
    on_press: Some(Darken),                // optional effect while pressed; on_hover if not given
    actions: [ OpenLibraries(forum: "main", title: "Main file libraries") ],
),
```

- **Styles**: `Hotspot` (invisible: the drawing under it is the button), `Raised(caption)` (a 3-D button), `Flat(caption)`, `ImageButton(normal: src, hover: Option<src>, pressed: Option<src>)`.
- **Key**: `None`, `AnyKey`, or `Key(name)`. Names: a letter or digit (`"F"`, `"7"`), `"F1"` to `"F24"`, `"Enter"`, `"Space"`, `"Backspace"`, `"Delete"`, `"Insert"`, `"PageUp"`, `"PageDown"`, `"Home"`, `"End"`. By default the `&` letter of the caption is the key. Esc and every Alt combination belong to the terminal's Go menu, F11 to its full screen, and Tab and the arrow keys move between buttons (`docs/terminal.md` §1), so none of them can be a button key. Enter in a one-line field presses the screen's first button that sends the form.
- **Pointer**: the mouse pointer always turns into a pointing hand over a button, a hotspot included, so clickable areas can be found even when nothing is drawn. Fields you type into show a text cursor; tick boxes and choices show the hand.
- **Effects** (optional): `on_hover` and `on_press` draw over the button's rectangle, with softly rounded corners: `Glow` (a white wash), `Darken` (a dark wash), `Outline(color)` (a line round the edge) or `Tint(color)` (a wash of that color; give it an alpha, such as `"#ffd70060"`). Without `on_press`, a pressed button shows its `on_hover` effect. A selected button (`Select(id, on: true)`) counts as pressed. They work on every style but are meant for `Hotspot`, which shows nothing by default:

```ron
Image(rect: (100, 100, 800, 600), src: "img/map.jpg"),
Button(rect: (150, 180, 160, 120), style: Hotspot, tip: "The tavern",
       on_hover: Some(Outline("#ffd700")), on_press: Some(Tint("#ffd70060")), actions: [Goto("tavern")]),
```
- **Tip** (optional): shown when the mouse rests on the button. Left out or empty, nothing pops up.
- **Icon** (optional): `Icon(src, size, place)`. `src` is a picture in the package's `img/` folder (or `shared:`): PNG, JPEG, GIF, WebP or BMP. Windows `.ico` files are not taken; save the icon as a PNG. `size` is its width and height in screen pixels (default 32; 8 to 512; 16, 24, 32, 48 and 64 are usual), so it grows and shrinks with the screen like everything else. A picture that isn't square keeps its shape inside that square. `place` is `Left` (the default), `Above` or `Right` of the caption; the caption is centered in the room left. With no caption (`Raised(caption: "")`, `Hotspot`) the icon sits in the middle. An icon too big for the button shrinks to fit, with a small margin. A pressed `Raised` button moves its icon with the caption. `ImageButton` is a picture already and draws no icon. If the picture is missing, the button shows without it.

```ron
Button(rect: (40, 960, 240, 80), style: Raised(caption: "&Files"),
       icon: Some(Icon(src: "img/icons/files.png", size: 32)), actions: [OpenLibraries(forum: "main")]),
Button(rect: (300, 940, 140, 120), style: Flat(caption: "Chat"),
       icon: Some(Icon(src: "img/icons/chat.png", size: 48, place: Above)), actions: [Chat("lobby")]),
Button(rect: (460, 960, 64, 64), style: Raised(caption: ""), tip: "Mail",
       icon: Some(Icon(src: "img/icons/mail.png", size: 32)), actions: [Mail]),
```
- **Label** (optional, D-95): what a screen reader says for the button. Left out, a captioned button is read by its caption; a `Hotspot` or `ImageButton` has nothing to read, so give it one. The screen builder won't publish a screen with a button or field it can't read out, and neither does the board when a draft's set time comes.
- **Tab order** (optional, D-95): `tab: Some(n)` gives the button its place when Tab moves between buttons and fields, lowest first; those without one come after, in list order. Fields take `tab` too.
- **Overlap**: where buttons overlap, the one **earlier** in the list wins, even where a later one is drawn over it (the builder's Try it does the same).
- **Actions** run in order when the button is pressed. They may contain `If` groups, which the server checks at the moment of the press.
- A button may be inside an `If`. Then it exists only for members for whom the condition holds.

### 7.2 Button state

`Select(id, on)`, `SetText(id, text)` and `Repaint` change a shown screen without reloading it.

### 7.3 Forms

Forms are built in:

```ron
Field(id: "realname", rect: (...), kind: Text(max: 60), label: "Real name", required: true),
Field(id: "agree", rect: (...), kind: Check, label: "I agree to the rules"),
Field(id: "color", rect: (...), kind: Choice(["Red", "Green", "Blue"])),
```

A field's `label` is also what a screen reader says for it, and `tab: Some(n)` gives it a place in the Tab order (section 7.1).

Where the label shows: a `Check` field draws it beside its box, inside the field's `rect`; every other kind shows it in gray inside the empty box, as a hint, and hides it once something is typed or chosen. A label that should stay in view goes in a `Text` item beside the field.

Kinds: `Text(max)`, `Password`, `Number(min, max)`, `Check`, `Choice([...])`, `MultiLine(max)`. A field may open with something in it: `value: "{user.location}"` (placeholders filled; never for `Password` fields). A button submits the form with `Submit(to: "<handler>")`. The handler is a server add-on, or one of the built-in handlers `sign_in`, `guest` (a guest visit, if the board takes guests; the form may be empty), `new_member`, `totp`, `totp_setup`, `change_password` (after a temporary password; for a member already in, the field `current` must hold the password in use), `profile` (fields `location` and `about`, at most 40 and 160 characters), `forget_computers` (every computer that remembers the member but this one) and `forget_this_computer` (all of them; the terminal drops its token too). Field values are visible to conditions and placeholders of the next screen as `form.<id>` (section 10), **except `Password` fields**, which are passed only to the handler and are never shown, stored in `form.*` or logged.

## 8. Menus

Pull-down menus appear in the client's menu bar and replace earlier ones:

```ron
menus: [
    Menu(title: "&Go", items: [
        Item(text: "&Main menu", tip: "Back to the main menu", actions: [Goto("main")]),
        Separator,
        Submenu(title: "&Games", items: [ ... ]),
    ]),
],
```

Menu items take the same actions as buttons. A menu may be inside an `If` in the same way.

## 9. Logic and composition

### 9.1 Conditions

```ron
If(when: "session.new_member", then: [ ... ], else: [ ... ]),
If(when: "flag.admin and not session.local", then: [ ... ]),
If(when: "user.visits > 50 or user.age >= 21", then: [ ... ]),
```

- `then` and `else` hold items (in an item list) or actions (in an action list). `If`s nest.
- **Expressions** are text in a small language (full grammar in a separate document):
  - names of **user flags**: `admin`, `games`, or explicitly `flag.games`;
  - **run-time facts**: `session.new_member`, `session.local`, `session.expired`, `session.adult`, `session.out_of_time`, `session.new_mail`, `client.current`, `client.version`, … (full list in `expressions.md` §3);
  - **values** for comparison: `user.*` (every account field: calls, uploads, downloads, balance, allowances and what is left of them, dates, the name), `bbs.*`, and the **clock**: `time.hour`, `time.minute`, `date.weekday`, `date.month`, `date.day`;
  - operators `and`, `or`, `not`, parentheses, `== != < <= > >=`, `in` for lists, string matching that ignores case, and `blank` for an empty value (which is not zero);
  - date literals: `date("2027-01-31")`; durations `days(7)`.
- Unknown flags are simply not set (false). Unknown `session.`, `user.` or `date.` names are an **error** when the screen loads, so typos show up at once.

### 9.2 Include and Generated

- `Include("parts/common-buttons")` inserts another screen's items when the screen is loaded. Shared parts can be changed in one place. The included items take their images and sounds from the **included** screen's package, so a shared part carries its own pictures. Includes may nest 16 deep; a cycle is reported by `check` and skipped when shown.
- `Generated(plugin: "stats", args: "top10")` asks a server plugin for items at send time. The plugin returns items in this format, which the server validates before sending. Items from add-ons (here and in `AddOn` windows) may carry only the `Callback(name)` action, which hands the click back to the add-on, plus `Goto`, `Back` and `Home` if the add-on holds the `screens.navigate` capability. Any other action from an add-on is rejected, so an add-on cannot hand out flags, templates or credits through a button (`addons.md` §4).
- One generator is built into the server: `Generated(plugin: "totp_qr", args: "x y width height")` on the `totp_setup` screen draws the member's two-step QR code in that rectangle (`accounts.md` §2). It returns an `Image` whose `src` is `generated:totp_qr`: a `generated:` asset is made by the server for one member, so a screen file may not name one itself.

### 9.3 Timers

```ron
timers: [ Timer(after: 5, actions: [Goto("welcome")]) ],
```

A timer runs its actions after `after` seconds; 0 means at once. A screen may have several. Showing another screen cancels them.

## 10. Placeholders

`{name}` in text, tips, captions and messages is replaced on the server. Initial set:

- `{user.username}`, `{user.real_name}`, `{user.visits}`, `{user.last_visit_at}`, `{user.left.minutes}`, `{user.left.download_bytes}`, `{user.balance}`, … (any value under `user.`);
- `{bbs.name}`, `{bbs.admin}`, `{bbs.users}`, `{bbs.visits_today}`, `{bbs.online}`, `{bbs.files}`, …;
- `{time.now}`, `{date.today}`, `{date.weekday}` (formatted for the member's language);
- `{form.<id>}` (the previous form's values, never passwords) and `{<addon>.<name>}` (a value an add-on provides).

The names are the value names of `expressions.md` §3. Formatting: `{user.balance:thousands}`, `{user.last_visit_at:date}`, `{user.last_visit_at:relative}`, `{bbs.users:thousands}`, `{bbs.files:count(file)}` (the full list is in `expressions.md` §4). An unknown placeholder shows as itself and is logged.

**Text that keeps time.** A `Text` item using a placeholder that changes on its own, any `time.*` or `date.*` name, `{session.minutes_on}` or `{session.time_left}`, is filled in again just after each whole minute while the screen is shown, and the board sends the new text (`Patch::SetText`). The rest of the screen stays as it was drawn: conditions (`If(when: "time.hour < 12", …)`), captions and tips are worked out once, when the screen is shown.

## 11. Actions

Actions appear in buttons, menu items, timers and `If` blocks inside them.

| Action | Does |
|---|---|
| `Goto(screen)` | Show another screen; pushes history |
| `Back`, `Forward`, `Home` | Move through the session's screen history |
| `Bookmark`, `Bookmarks` | Bookmark the screen on display; show the member's bookmarks sidebar (members only; D-118) |
| `Jump` | Ask for a keyword and go to its screen (keywords in the screen index) |
| `Message(text)` | A message box with OK |
| `Confirm(text: "Sure?", yes: [...], no: [...])` (`no` may be left out) | Yes/no question, then actions |
| `Document(name, title)` | Open an announcement/document in a viewer window |
| `SetFlag(name)`, `ClearFlag(name)`, `ToggleFlag(name)` | Change one of the member's own flags (takes effect at once). Only flags the admin defined as screen-settable (**D-41**); a flag from the member's template cannot be cleared this way |
| `OpenLibraries(forum, title)` | Open a forum's file libraries |
| `OpenForums(forum, title)` | Open a forum's message topics |
| `Mail` | Open the mail window |
| `WriteMail(to)` | Open the mail window with a new letter to `to` (usernames separated by commas; placeholders such as `{bbs.admin}` are filled in) |
| `WhosOnline` | Open the who's-online list |
| `ChatWithAdmin` | Asks the admin to chat |
| `Download(file)`, `Preview(file)` | Queue a file, or preview it |
| `Plugin(name, args)` | Start a server plugin in its own window or slot |
| `Purchase(item, price, then: [...])` | Spend `price` credits (points) after a confirmation, then run the `then` actions (for example `ApplyTemplate`) |
| `Chat(room)` | Open a chat room window |
| `ChatWithMember` | Ask for a username and page that user |
| `Search` | Open the search window |
| `Profile` | Open the About you window, where a member fills in the board's profile fields (`accounts.md` §2) |
| `Transfers` | Open the transfer queue |
| `Upload(library)` | Open the upload dialog for a library |
| `Callback(name)` | Hand the click back to the add-on that drew the item (add-on items only) |
| `ApplyTemplate(id, Absolute \| Minimum)` | Apply a membership template; only templates the admin marked screen-applicable (**D-41**) |
| `PlaySound(src)` | Play one of the screen's sounds once (§6.7) |
| `Submit(to)` | Send the form's fields to a handler |
| `Select(id, on)`, `SetText(id, text)`, `Repaint` | Change the shown screen |
| `SignOut` | Asks, then ends the session |

**Old names.** Screens written before 0.7 keep working (D-83): the actions `WhoIsOn`, `Page`, `PageUser` and `Logoff` read as `WhosOnline`, `ChatWithAdmin`, `ChatWithMember` and `SignOut`; `OpenForums` and `OpenLibraries` take `conference:` as well as `forum:`; the screens `login`, `logoff`, `newuser` and `whoison` are `sign_in`, `sign_out`, `new_member` and `whos_online`, and a board whose folder still has `login.screen` uses it as its sign-in screen; `Submit(to: "login")` and `Submit(to: "newuser")` go to `sign_in` and `new_member`. Names in conditions and placeholders are in `expressions.md` §3.6.

## 12. Open questions

- **Q1 File syntax.** Decided 2026-12-13: RON.
- **Q2 Canvas.** Decided 2026-12-13: default 1920 × 1080; per-screen canvas allowed (for example 800 × 600); the background fills the margins. Reflowing layouts are left to a later modern project.
- **Q3 Client.** Decided 2026-12-13: a dedicated native graphical terminal (desktop program), not a web browser, for the retro version.
- **Q4 Modern extras.** Moved to `DECISIONS.md` as D-31.
- **Q5 Forms.** Moved to `DECISIONS.md` as D-32.
- **Q6 Text-only members.** Decided 2026-12-13: no text view of screens. A plain telnet/SSH member gets a short text greeting saying where to get the TheaBBS terminal (protocol document).
- **Q7 Wire encoding.** Answered in `protocol.md` §4 and §7: resolved screens travel as CBOR (D-10).

## Appendix A. Small complete example

```ron
// screens/welcome.screen/screen.ron  (the package also holds img/castle.jpg)
Screen(
    format: 1,
    title: "Welcome",
    background: Image(src: "img/castle.jpg", fit: Cover),
    cache: Session,
    transition: Fade,
    timers: [ Timer(after: 20, actions: [Goto("main")]) ],
    items: [
        Text(
            rect: (160, 90, 1600, 140),
            text: "Welcome back, {user.username}!",
            font: Font(face: "script", size: (0, 96), style: []),
            color: "yellow", align: Center, wrap: false,
            shadow: Some(Shadow(depth: 3, color: "black")),
        ),
        If(when: "session.new_mail", then: [
            Button(
                rect: (760, 520, 400, 90),
                style: Raised(caption: "You have &mail!"),
                actions: [ Mail ],
            ),
        ]),
        If(when: "session.new_member", then: [
            Button(rect: (760, 640, 400, 90), style: Raised(caption: "&New here? Start"), actions: [ Goto("new_member") ]),
        ], else: [
            Button(rect: (760, 640, 400, 90), style: Raised(caption: "&Continue"), actions: [ Goto("main") ]),
        ]),
        If(when: "flag.admin", then: [
            Button(rect: (1720, 1010, 180, 50), style: Flat(caption: "Admin"), actions: [ Goto("admin/console") ]),
        ]),
    ],
)
```
