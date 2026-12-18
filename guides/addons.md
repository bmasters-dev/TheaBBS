# Writing add-ons

An add-on brings a board something TheaBBS doesn't have built in: a game,
a poll, a form, values to show on screens, a nightly job. It runs on the
board's computer, in a sandbox: a WebAssembly component that can do only
what the admin grants it, and never runs on a member's computer.

This guide is for people who write add-ons, in Rust. The admin's side
(installing, granting, settings) is in the admin guide, section 18. The
interface itself, with every function, is
`crates/thea-addon/wit/addon.wit`; the design is `docs/addons.md`.

Three add-ons come with TheaBBS to read alongside this guide:

- `addons/hello`: the smallest, which uses every hook but needs only a
  window.
- `addons/trivia`: a game for everyone on at once, with shared state,
  the clock, credits and notices.
- `addons/poll`: a poll, with settings, values, generated items and a
  form handler.

## 1. Setting up

You need Rust (the version in `rust-toolchain.toml`) and its
WebAssembly target:

```
rustup target add wasm32-wasip2
```

For now, write your add-on inside a copy of the TheaBBS repository, in
its own folder under `addons/`, and add it to `members` in
`addons/Cargo.toml`. The add-ons there build in a workspace of their own
and find the interface at `../../crates/thea-addon/wit`. Start from a
copy of `addons/hello`.

```
cd addons
cargo build --release -p myaddon --target-dir ../target/addons
```

The component is then
`target/addons/wasm32-wasip2/release/myaddon.wasm`.

## 2. The folder

An add-on is a folder, or a `.theaaddon` file (the folder, zipped):

```
myaddon/
  addon.toml
  myaddon.wasm
```

The folder and the `.wasm` are named after the add-on (the board looks
for `<name>.wasm`, with the name from `addon.toml`, whatever the folder
is called, unless `wasm = "…"` says otherwise). Its name is at most 32
lower-case letters, digits and `_`, starting with a letter, and can't be
one of the names screens use for themselves (`user`, `session`, `bbs`,
`form` and so on), because screens use it in front of its values:
`{myaddon.score}`.

## 3. `addon.toml`

```toml
name = "trivia"
title = "Trivia"
version = "1.0.0"
author = "Your name"
about = "One or two sentences the admin reads before installing it."
capabilities = ["ui", "users.credits", "notify"]
# flags = ["champion"]     # with users.flags: the only flags it may set

[settings.prize]
kind = "number"            # text, number, yes-no, or choice (with choices = [...])
default = "10"
about = "Credits for the winner."

[values.points]
kind = "number"            # text, number or yes-no
about = "The member's points."

[functions.rank]
args = ["text"]
returns = "number"
about = "A member's place in the table."

[jobs.tidy]
title = "Tidy the scores"
about = "Forgets scores older than a year."
when = "weekly on Sunday at 04:00"
```

- **version** is written `1.2.3` (or `1`, `1.2`, `1.2.3-beta.1`). A
  board replaces an installed add-on only with a newer version by the
  same author; anything else the admin must ask for.
- **title** (at most 40 characters), **author** (60) and **about** (500)
  are one line each: no line breaks, control characters, direction marks
  or zero-width characters. The admin reads them before granting. The
  title signs your add-on's notices and messages, so it may not pass for
  the board (`Board`, `The admin`, `System` and the like), and a board
  refuses an add-on whose title is the board's own name or another
  installed add-on's title.
- **capabilities** lists what it asks to do (section 5). The board reads
  the component's imports when it loads it and refuses it if they ask
  for more than this list, so the list is always honest.
- **settings** are the admin's to change, with `thea-conf` or
  `thea-admin addon set`. The add-on gets them in `init`, and is started
  again when one changes.
- **values** and **functions** are what screens may use. The board checks
  screens against them, so a screen asking for a value you don't declare
  is reported to the admin. Declaring any means exporting `values`.
- **jobs** run on the board's scheduler, beside its own, as
  `trivia.tidy`. The admin can turn them off, move them and run them now.
  Declaring any means exporting `scheduled`.

## 4. The code

The add-on names, in a small WIT world of its own, the capabilities it
imports and the hooks it exports; `wit_bindgen` makes the Rust for them:

```rust
thea_addon_sdk::wit_bindgen::generate!({
    inline: "
        package my:trivia;
        world trivia {
            include theabbs:addon/base@1.1.0;
            import theabbs:addon/ui@1.1.0;
            export theabbs:addon/window@1.1.0;
        }
    ",
    path: "../../crates/thea-addon/wit",
    world: "my:trivia/trivia",
    runtime_path: "thea_addon_sdk::wit_bindgen::rt",
    generate_all,
});
```

`base` brings what every add-on has: the log, the clock, storage, and
the `lifecycle` hook it must export (`init` with the settings, and
`shutdown`). Then one `impl ... Guest for` your type per hook, and
`export!(YourType);`.

**One instance serves everybody.** The board loads the add-on once and
calls it for every member, one call at a time, so its state is plain
Rust data (a `thread_local!` holding a `RefCell`, as the samples do). A
game is one value that every player's window shows. What must outlast a
restart goes in storage.

### The hooks

| Hook | Called | For |
|---|---|---|
| `lifecycle` | at start, with the settings; before it stops | every add-on |
| `window` | `open` when a member presses a `Plugin(name: "trivia")` button; `on-input` for clicks and keys; `close`; `tick` once a second while any window is open | games, anything with its own window |
| `values` | `get` for `{trivia.points}` and conditions; `call` for `trivia.rank("Bob")` | screens |
| `generator` | `generate` for `Generated(plugin: "poll", args: "...")` | items made for each member |
| `form-handler` | `submit` for `Submit(to: "poll")` | forms |
| `events` | `happened` when members sign in or off, join, post, upload, download, get mail, chat, or have a flag or credits changed; needs `events` in `capabilities` | keeping track |
| `scheduled` | `run` for each job when it is due | nightly work |

A visitor is a session number (their connection to the board) and,
unless they are a guest, a member: number, username, and whether they
are an admin.

Events never carry what a letter or chat line says, or who sent a
letter. Only members' own actions make them, never another add-on's or
the admin's (a flag set with `thea-admin` makes none).

### Details the samples show

- **`Cargo.toml`**: copy `addons/hello/Cargo.toml` and change the name;
  it builds a `cdylib` with `thea-addon-sdk`.
- **The Rust names**: hooks are under `exports::theabbs::addon::…`
  (`exports::theabbs::addon::window::Guest`), capabilities under
  `theabbs::addon::…`, with `-` as `_`: `users.read` is
  `theabbs::addon::users_read`.
- **`wasm`** in `addon.toml` names the component when it isn't
  `<name>.wasm`; it must be a file beside `addon.toml`.
- **Settings** arrive in `init` as text: a number as digits, a yes-no
  setting as `yes` or `no`, a choice as the word chosen. A `choice`
  needs `choices = ["easy", "hard"]`; a `number` may have `min` and
  `max`, which the board holds the admin to.
- **`Plugin(name: "trivia", args: "...")`** passes `args` to
  `window.open`; `Plugin(name: "trivia")` passes nothing.
- **Keys** reach `on-input` by name: `Enter`, `Backspace`, `Space`,
  `ArrowUp` and the other arrows, `F1` to `F12`, and letters and digits
  as themselves (letters in capitals). A window may hold fields; what is
  typed comes with the form, as for board screens.
- **A package** (`.theaaddon`) is at most 64 MB.

## 5. Capabilities

| Capability | What it lets the add-on do |
|---|---|
| `log`, `clock`, `storage` | Always granted: write to the server log and the activity log; read the time and the board's time zone; keep notes, for the board and for each member |
| `ui` | Draw in its own windows |
| `users.read` | Look members up by number or username (`by-username`) |
| `users.flags` | Read members' flags; set and clear the ones `flags` lists in `addon.toml`, never `admin` |
| `users.credits` | Read balances; give or take credits, with a reason the member sees |
| `mail.send` | Send board mail to a member, signed with the add-on's title |
| `notify` | Show a notice to one visitor (a guest too), to a member who is on, or to everyone on |
| `screens.navigate` | Send a member to a screen; `Goto`, `Back` and `Home` in its items |

The admin grants all of what an add-on asks for, or nothing. Ask for no
more than you need: every capability is one more reason for an admin to
say no. What changes something (flags, credits, letters) is written to
the board's activity log under your add-on's title.

The board keeps limits whatever is granted: at most 1,000,000 credits at
a time and never below zero; members are sent only to screens that
exist, never to the sign-in screens or `out_of_time`, and only once
signed in.

## 6. Drawing

`ui.show(session, screen)` shows a whole screen in that member's window,
written in the board's screen format (`docs/screen-format.md`) as RON
text:

```rust
let screen = format!(
    "Screen(format: 1, title: \"Trivia\", canvas: (800, 520), background: Solid(\"navy\"), items: [\
     Text(rect: (30, 20, 740, 50), text: {line:?}, font: Font(face: \"sans\", size: (0, 40), style: []), color: \"gold\", wrap: true), \
     Button(rect: (30, 240, 320, 60), style: Raised(caption: \"&Start\"), actions: [Callback(\"start\")])])"
);
ui::show(session, &screen)?;
```

The `canvas` is the drawing's own size in units (100 to 4000 each way):
the window opens at 720 × 480 points, or the size the member last gave
it, and the drawing is scaled to fit, keeping its shape. Rust's `{:?}`
writes a string the way RON reads it. The board resolves
the screen for each member, so placeholders such as `{user.username}` and
`If` work in it.

**The item rule.** Buttons an add-on draws may only use `Callback(name)`,
which hands the click back to `on-input`, and, with `screens.navigate`,
`Goto`, `Back` and `Home`. Anything else could hand out flags or credits
through a button. Windows have no menus, timers (use `tick`), includes,
generated items or `Sound` items, and no `Password` fields: a
password box drawn by an add-on could pass for the board's own sign-in. A screen is at most 256 KB.

**Pictures and sounds.** Put pictures in an `img/` folder beside
`addon.toml` and sounds in `sound/`, and name them by their path there:
`Image(rect: (20, 20, 100, 140), src: "img/cards/ace.png")`, or a card
to click, `Button(..., style: ImageButton(normal: "img/cards/ace.png"),
actions: [Callback("play")])`. `ui::play_sound(session, "sound/deal.ogg")`
plays a sound for a member whose window is open. The board checks the
files when it installs the add-on (`docs/addons.md` §4 has the limits).
`ui.show` says why it refused one; log it, as the samples do.

To show something to everyone, draw in every open window: that is how
trivia shows a question to all its players at once.

## 7. On the board's own screens

- **Values**: `{trivia.points}` in text, `trivia.points > 100` in
  conditions. A value you have no answer for (`None`) is blank.
- **Functions**: `trivia.rank(user.username)`.
- **Generated items**: `Generated(plugin: "poll", args: "1030 270 780")`
  puts the items `generate` returns (a RON list) on the screen. They
  follow the item rule; each `Callback` comes back to your window hook's
  `on-input`, and the screen is shown again after. They may also carry
  `Submit(to: "<your add-on>")`, so an add-on can make its own form (the
  poll does).
- **Forms**: `Submit(to: "poll")` sends the form's fields to `submit`
  (check boxes as `yes` or `no`, a choice as the words picked). Reply
  `goto` to move the member, `say` to show a message (the screen is shown
  again first), or refuse with a reason, which the form shows as
  `{form.error}`. Until a form has been refused, `{form.error}` is shown
  as typed, so put it inside a condition, as the starter screens do:
  `If(when: "form.error != blank", then: [Text(…, text: "{form.error}", …)])`.

A screen asks the add-ons at most 64 things; the board asks before it
shows the screen, so the member never waits on a slow add-on. Past 64,
the rest go unasked: values show blank and conditions take their `else`.

Functions work in conditions only; in text, give a value. Buttons you
generate come after the screen's own buttons, so you can't cover the
board's footer. When your add-on is off, stopped or removed, its values
are blank and its generated items are left out; a member's open page
is drawn again at once.

## 8. Limits

- Each call may use 64 MB of memory and a fixed budget of work. An
  add-on that runs past either is stopped, the activity log says so, and
  it starts again 30 seconds later; its windows close and their members
  are told.
- No files, no network, no programs: only the board's functions.
- A job's answer, and an activity log line, are kept short (300 and 500
  characters).
- Notes: a key of 1 to 200 bytes, a value of at most 64 KB, and all of
  an add-on's notes together at most 16 MB. `storage::set` says why when
  it refuses; check it, as the samples do.
- In a minute, at most 10 letters, 30 notices, 30 activity lines, 60
  credit changes and 60 flag changes; past that the call is refused (or,
  for notices and log lines, dropped and logged).
- `ui::show` refuses a member who doesn't have your window open.
- Text values are shown on one line: line breaks and direction marks are
  taken out.
- When the board stops, or a new version or a changed setting replaces
  the running one, `shutdown` runs first: notes kept there are there for
  the next `init`.

## 9. Trying it

On a test board (never one people use):

```
cp target/addons/wasm32-wasip2/release/myaddon.wasm addons/myaddon/
thea-admin addon install addons/myaddon
thea-admin addon show myaddon
thea-admin addon grant myaddon
thea-admin addon on myaddon
```

The folder needs the built `.wasm` beside `addon.toml` (the first line
copies it there); the board keeps only those two files. A running board
picks it up within a second, and a new version (a higher `version`) when
you install it again (once nobody has its window open). `thea-admin addon
list` says why one that is on isn't running. Put a button on a screen:

```ron
Button(rect: (300, 930, 260, 56), style: Flat(caption: "M&y add-on"), actions: [Plugin(name: "myaddon")]),
```

`&` marks the hot key. Pick a letter the screen doesn't use yet: on the
starter main menu, **M** is already Mail (and A, B, C, E, F, G, I, N, O,
R, S and W are taken too), so this button uses **Y**. Two buttons with one
key leave the second one to the mouse, and `screen check` doesn't warn
about it.

The add-on host's tests (`crates/thea-addon/tests/`) load add-ons
without a board, with a pretend board behind the capabilities; that is
the quickest way to try a game's rules. `crates/thea-addon/tests/samples.rs`
does it for trivia and the poll.

To hand it to an admin, zip the folder as `myaddon.theaaddon`. A fresh
Debian has no `zip` program: `sudo apt install zip`, then
`cd addons/myaddon && zip ../../myaddon.theaaddon addon.toml myaddon.wasm`;
or, with nothing to install,
`python3 -m zipfile -c myaddon.theaaddon addons/myaddon/addon.toml addons/myaddon/myaddon.wasm`.
Add-ons
aren't signed: the sandbox and the admin's grant are the protection, so
say plainly in `about` what yours does.
