# Writing add-ons

An add-on brings a board something TheaBBS doesn't have built in: a game,
a poll, a form, values to show on screens, a nightly job. It runs on the
board's computer, in a sandbox: a WebAssembly component that can do only
what the admin grants it, and never runs on a member's computer.

This guide is for people who write add-ons, in Rust, with the
`theabbs-addon` crate. The admin's side (installing, granting, settings)
is in the admin guide, section 18. The interface underneath, with every
function, is `addons/theabbs-addon/wit/addon.wit`; the design is
`docs/addons.md`.

The add-ons that come with TheaBBS are there to read alongside this
guide, in `addons/`:

| Add-on | What it shows |
|---|---|
| `hello` | The smallest: a window, settings, a picture and two sounds |
| `trivia` | A game for everyone on at once: shared state, the clock, credits, notices |
| `poll` | Settings, values, generated items and a form handler; no window |
| `tricks` | Five Tricks, a card game for two to four: the board's playing cards, clickable hotspots, a pot of credits, its own pictures and sounds |
| `daily_code` | Daily Code, a puzzle a day: a scheduled job, the keyboard, members' notes, scores and streaks |
| `greeter` | No window at all: events, mail, credits, flags and notices |

## 1. Setting up

You need Rust (https://rustup.rs) and `thea-admin`, which comes with the
`theabbs` package. Then:

```
thea-admin addon new myaddon window values
cd myaddon
cargo test
```

`addon new <name> [<hook> ...]` makes a folder `<name>` with a project
that builds and passes its own test: `Cargo.toml`, `addon.toml`,
`src/lib.rs`, a `README.md`, a `.gitignore`, and two small files that
set Rust up (`rust-toolchain.toml` asks for the WebAssembly target;
`.cargo/config.toml` adds `cargo board`). The hooks are those of
section 4 (`window` when none are named). The first build fetches
`theabbs-addon` from GitHub, at the tag of your `thea-admin`'s version
(`main` for a development build), and what it needs from crates.io.

```
cargo test                    # on the computer, on the pretend board (section 8)
cargo board                   # for the board: target/wasm32-wasip2/release/myaddon.wasm
thea-admin addon check .      # what a board would make of it
```

`addon check` says in plain words what is wrong (not built yet, a
capability it calls but doesn't ask for, a bad `addon.toml`), what it
asks for, and what it asks for but never calls. It finds the `.wasm`
beside `addon.toml`, in `target/wasm32-wasip2/release/`, or under
`CARGO_TARGET_DIR`.

**Inside the TheaBBS repository**, the samples are a workspace of their
own in `addons/`. Build, lint and test them one at a time
(`cargo build --release -p tricks`, `cargo test -p tricks --target
x86_64-unknown-linux-gnu`): Cargo turns on the features of a crate once
for everything in one command, so built together each add-on would get
the hooks of every other, and the board refuses hooks an add-on doesn't
mean to have. `scripts/build-addons.sh` builds them that way.

## 2. The folder

A project has, beside `Cargo.toml`:

```
myaddon/
  addon.toml          what it is and asks for (section 3)
  src/lib.rs          the code (section 4)
  img/                pictures, if it has any: PNG, JPEG, GIF or WebP
  sound/              sounds, if it has any: WAV, OGG, MP3 or FLAC
```

What a board installs, and what `thea-admin addon pack .` zips into
`myaddon-<version>.theaaddon`, is `addon.toml`, the built
`myaddon.wasm`, `img/` and `sound/`. A board keeps nothing else.

The add-on's name, in `addon.toml`, is at most 32 lower-case letters,
digits and `_`, starting with a letter, and can't be one of the names
screens use for themselves (`user`, `session`, `bbs`, `form` and so on),
because screens use it in front of its values: `{myaddon.score}`. The
board looks for `<name>.wasm` unless `wasm = "…"` in `addon.toml` names
another file beside it.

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

An add-on is one type that implements `Addon`, named once with
`export!`:

```rust
use theabbs_addon::screen::Screen;
use theabbs_addon::{Addon, Input, Session, Settings, Visitor, export, ui};

pub struct Hello {
    greeting: String,
    clicks: u64,
}

impl Addon for Hello {
    fn init(settings: &Settings) -> Result<Hello, String> {
        Ok(Hello { greeting: settings.text("greeting", "Hello"), clicks: 0 })
    }

    fn open(&mut self, visitor: &Visitor, _args: &str) -> Result<(), String> {
        self.draw(visitor.session, visitor.name())
    }

    fn input(&mut self, session: Session, input: Input) {
        if input == Input::Click("again".into()) {
            self.clicks += 1;
            let _ = self.draw(session, "again");
        }
    }
}

impl Hello {
    fn draw(&self, session: Session, name: &str) -> Result<(), String> {
        let mut s = Screen::new("Hello", 640, 240);
        s.text((20, 20, 600, 40), &format!("{}, {name}!", self.greeting), 28, "white");
        s.button((20, 120, 200, 56), "&Again", "again");
        ui::show(session, &s)
    }
}

export!(Hello);
```

**One instance serves everybody.** The board starts the add-on once and
calls it for every visitor, one call at a time, so `&mut self` is all the
state there is: a game is one value that every player's window shows.
What must outlast a restart goes in `storage` (it keeps any value `serde`
can write: numbers, strings, your own structs with
`#[derive(Serialize, Deserialize)]`).

### The hooks

A hook is a Cargo feature of `theabbs-addon`, turned on in your
`Cargo.toml` (`features = ["window", "values"]`; `addon new` writes it).
A hook's methods exist only with its feature, so a hook you write but
forget to turn on doesn't build, rather than never being called.

| Feature | Methods (required in bold) | Called |
|---|---|---|
| (always) | **`init(&Settings)`**, `shutdown()` | at start, with the settings; before it stops or is replaced |
| `window` | **`open(&Visitor, args)`**, `input(Session, Input)`, `close(Session)`, `tick(now)` | `open` when a member presses a `Plugin(name: "myaddon")` button; `input` for `Callback` clicks and keys; `close`; `tick` once a second while any window is open |
| `values` | `value(&Visitor, name)`, `call(&Visitor, name, &[Value])` | for `{myaddon.points}` and conditions; for `myaddon.rank("Bob")` |
| `generator` | **`generate(&Visitor, args)`** | for `Generated(plugin: "poll", args: "...")` on a board's screen |
| `form-handler` | **`submit(&Visitor, &Fields)`** | for `Submit(to: "poll")` |
| `events` | `event(Event)` | when members sign in or out, join, post, upload, download, get mail, chat, or have a flag or credits changed; needs `events` in `capabilities` |
| `scheduled` | **`job(name)`** | for each job of `addon.toml` when it is due |

A `Visitor` is a session number (one visit to the board) and, unless
they are a guest, a `Member`: `id`, `username`, and whether they are an
admin. `visitor.name()` is the username or "guest", `visitor.id()` the
number if it is a member.

Events never carry what a letter or chat line says, or who sent a
letter. Only members' own actions make them, never another add-on's or
the admin's (a flag set with `thea-admin` makes none).

### Details the samples show

- **Settings** arrive in `init`: `settings.text(name, default)`,
  `settings.number(name, default)`, `settings.yes_no(name, default)`. A
  `choice` setting is the word chosen; a `number` may have `min` and
  `max` in `addon.toml`, which the board holds the admin to. A changed
  setting starts the add-on again.
- **`Plugin(name: "trivia", args: "...")`** passes `args` to `open`;
  `Plugin(name: "trivia")` passes "".
- **Keys** reach `input` as `Input::Key(name)` on a screen with an
  `any_key()` item: `Enter`, `Backspace`, `Space`, `F1` to `F24`, and
  letters and digits as themselves (letters in capitals). Daily Code is
  played this way.
- **Errors**: board calls that can be refused return `Result` and say
  why. A window's `ui::show` failing, or a note not kept, is worth a
  `log::warn`, as the samples do; an error from `open` closes the window
  and tells the member why.
- **The board's time zone** is `clock::zone()`; `clock::now()` is UTC
  seconds. Jobs run by the board's clock, so a job `"daily at 00:00"`
  runs at the board's midnight. Hobby boards are often closed then:
  Daily Code also turns the day over when the window is opened a day
  late.

## 5. Capabilities

| Capability | Module | What it lets the add-on do |
|---|---|---|
| `log`, `clock`, `storage` | `log`, `clock`, `storage` | Always granted: write to the server log and the activity log; read the time and the board's time zone; keep notes, for the board and for each member |
| `ui` | `ui` | Draw in its own windows |
| `users.read` | `members` | Look members up by number or username (`members::by_username`) |
| `users.flags` | `flags` | Read members' flags; set and clear the ones `flags` lists in `addon.toml`, never `admin` |
| `users.credits` | `credits` | Read balances; give or take credits, with a reason the member sees |
| `mail.send` | `mail` | Send board mail to a member, signed with the add-on's title |
| `notify` | `notify` | Show a notice to one visitor (a guest too), to a member who is on, or to everyone on |
| `screens.navigate` | `screens` | Send a member to a screen; `Goto`, `Back` and `Home` in its items |

`addon.toml` asks for each one its code calls. The build keeps only the
calls your code makes, and the board refuses an add-on that calls
something it didn't ask for; `addon check` tells you before a board
does. Events also need the `events` capability.

The admin grants all of what an add-on asks for, or nothing. Ask for no
more than you need: every capability is one more reason for an admin to
say no. What changes something (flags, credits, letters) is written to
the board's activity log under your add-on's title.

The board keeps limits whatever is granted: at most 1,000,000 credits at
a time and never below zero; members are sent only to screens that
exist, never to the sign-in screens or `out_of_time`, and only once
signed in.

## 6. Drawing

`ui::show(session, &screen)` shows a whole screen in that visitor's
window. `theabbs_addon::screen` builds one:

```rust
use theabbs_addon::screen::{Look, Screen};

let mut s = Screen::new("Trivia", 800, 520);
s.background("navy");
s.text_with((30, 20, 740, 50), &question, &Look::new(40, "gold").bold().shadow());
s.button((30, 240, 320, 60), "&Start", "start");
ui::show(session, &s)?;
```

Rectangles are `(x, y, width, height)` in the drawing's own units. The
`canvas` (`Screen::new`'s size, 100 to 4000 each way) is scaled to fit
the window, keeping its shape: the window opens at 720 × 480 points, or
the size the member last gave it. The builder has `text` and
`text_with` (a `Look`: size, color, face, bold, italic, center, right,
shadow, one line), `rect`, `round_rect`, `frame`, `line`, `image` and
`image_contained`, `card` (the board's own playing cards: `"QH"`,
`"10S"`, `"BACK1"`), `button`, `flat_button`, `picture_button`, `hotspot`
(an invisible button over any rectangle: Five Tricks makes its cards
clickable this way) and `any_key`. Anything else in the board's screen
format (`docs/screen-format.md`) goes in with `raw`, as RON text;
`screen::quote` writes a string the way RON reads it. The board resolves
the screen for each member, so placeholders such as `{user.username}`
and `If` work in it.

**The item rule.** Buttons an add-on draws may only use `Callback(name)`,
which hands the click back to `input`, and, with `screens.navigate`,
`Goto`, `Back` and `Home`. Anything else could hand out flags or credits
through a button. Windows have no menus, timers (use `tick`), includes,
generated items or `Sound` items, and no `Password` fields: a
password box drawn by an add-on could pass for the board's own sign-in. A
screen is at most 256 KB.

**Pictures and sounds.** Put pictures in `img/` and sounds in `sound/`,
and name them by their path there: `s.image((20, 20, 100, 140),
"img/cards/ace.png")`, `s.background_picture("img/felt.png")`, or a
picture to click, `s.picture_button(at, "img/ace.png", "play")`.
`ui::play_sound(session, "sound/deal.wav")` plays a sound for a visitor
whose window is open. A window may show only its own pictures; the board
checks the files when it installs the add-on (`docs/addons.md` §4 has
the limits), and the terminal fetches each once and keeps it.

To show something to everyone, draw in every open window: that is how
trivia and Five Tricks show the table to all their players at once.

## 7. On the board's own screens

- **Values**: `{trivia.points}` in text, `trivia.points > 100` in
  conditions, answered by `value`. A value you have no answer for
  (`None`) is blank.
- **Functions**: `trivia.rank(user.username)`.
- **Generated items**: `Generated(plugin: "poll", args: "1030 270 780")`
  puts the items `generate` returns (`screen::Items`, built like a
  window's screen) on the screen. They
  follow the item rule; each `Callback` comes back to your
  window hook's `input`, and the screen is shown again after. They may also carry
  `Submit(to: "<your add-on>")`, so an add-on can make its own form (the
  poll does).
- **Boxes**: `AddOn(rect: (980, 160, 880, 600), name: "myaddon")` on a
  board's screen runs your window right there, scaled into the box,
  instead of in a window of its own. Nothing changes for your add-on: it
  is the member's window, opened (`open`, with the box's `args`) when they
  come to the screen and closed when they leave it. Draw for any size:
  the box keeps your canvas's shape and centers it.
- **Forms**: `Submit(to: "poll")` sends the form's fields to `submit`
  (check boxes as `yes` or `no`, a choice as the words picked). Reply
  `Reply::Goto(screen)` to move the member, `Reply::Say(text)` to show a message (the screen is shown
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

## 8. Testing on the pretend board

Built for the computer (`cargo test`), the same add-on runs on a pretend
board, `theabbs_addon::pretend::Board`, with the same rules as a real
one: a window must be open to draw in, pictures and sounds must be in
your `img/` and `sound/`, notes keep the board's limits, credits never
go below zero. It reads your `addon.toml` too: a call that needs a
capability you didn't ask for fails the test, naming the capability to
add, as a board would refuse the add-on; and only the flags `flags`
lists may be set. A test drives it and looks at what happened:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use theabbs_addon::pretend::Board;

    #[test]
    fn says_hello_and_counts() {
        let mut board = Board::<Hello>::start(&[("greeting", "Howdy")]).expect("starts");
        let ann = board.member("Ann");
        let visit = board.visit(&ann);
        board.open(&visit, "").expect("opens");
        assert!(board.screen(&visit).unwrap().contains("Howdy, Ann!"));
        board.click(&visit, "again");
        assert_eq!(board.addon().clicks, 1);
    }
}
```

- **Setting up**: `member`, `admin`, `visit` (a member's visit),
  `guest`, `set_credits`, `set_flag`, `set_now`; the clock starts at
  2026-01-01 00:00 UTC, in "America/Denver".
- **Doing**: `open`, `click` (which fails the test if the screen has no
  such button), `key`, `close`, `wait(seconds)` (ticks once a second
  while any window is open), `value`, `call`, `generate`, `submit`,
  `event`, `job`, and `stop` (runs `shutdown`).
- **Looking**: `screen` (the last one shown, as text), `is_open`,
  `sounds`, `went_to`, `credits`, `has_flag`, `letters`, `notices`,
  `log`, `activity`, `note`, `member_note`, and `addon()` for your own
  type.

The samples' tests are good examples: Five Tricks plays a whole game
with one player letting the clock lay their cards, and Daily Code
solves a code, moves the clock to the next day and runs the midnight
job.

## 9. Limits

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

## 10. Trying it on a board

On a test board (never one people use):

```
cargo board
thea-admin --config ~/testboard addon install .
thea-admin --config ~/testboard addon show myaddon
thea-admin --config ~/testboard addon grant myaddon
thea-admin --config ~/testboard addon on myaddon
```

Run these in your project's folder, naming the test board's folder with
`--config` (or run them in the board's folder, with the project's path
instead of `.`). A running
board picks the add-on up within a second, and a new version (a higher
`version`) when you install it again (once nobody has its window open).
`thea-admin addon list` says why one that is on isn't running. Put a
button on a screen:

```ron
Button(rect: (300, 930, 260, 56), style: Flat(caption: "M&y add-on"), actions: [Plugin(name: "myaddon")]),
```

The rectangle fits the starter screens, whose canvas is 1920 × 1080;
on a screen of another size, place it inside that screen's `canvas`
(`screen check` reports a button that is off the screen). `&` marks the
hot key. Pick a letter the screen doesn't use yet: on the
starter main menu, **M** is already Mail (and A, B, C, E, F, G, I, N, O,
R, S and W are taken too), so this button uses **Y**. Two buttons with one
key leave the second one to the mouse, and `screen check` doesn't warn
about it.

To hand it to an admin, `thea-admin addon pack .` makes
`myaddon-<version>.theaaddon`, which `thea-conf`'s Add-ons page and
`thea-admin addon install` take as it is. Add-ons aren't signed: the
sandbox and the admin's grant are the protection, so say plainly in
`about` what yours does.
