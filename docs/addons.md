# TheaBBS add-ons (draft)

Status: draft, 2026-12-13. Decisions marked **D-nn** are listed in `DECISIONS.md`.

> **Written before M7.** This is the design as first planned. What was built differs in places:
> add-ons are written with the `theabbs-addon` crate (M12), whose Cargo features choose the
> hooks, rather than an SDK that reads `addon.toml`; and a package holds `addon.toml`, its
> component and its own pictures and sounds, but no screens. For how add-ons work now, read
> `guides/addons.md` (the *Writing add-ons* guide) and `addons/theabbs-addon/wit/addon.wit`.

## 1. What add-ons need

- Admins want add-ons for what the base program lacks: games, forms, statistics on screens, the clock in conditions, navigation history, scheduled housekeeping, file search, Internet mail.
- An add-on must never run code on the member's PC, and must not be able to run any program the board sends.
- Add-ons need storage, settings and events of their own, and an interface that does not break when the server changes.

TheaBBS builds the most-wanted features in (forms, placeholders, clock, history, scheduler, search) and gives add-ons a safe, stable way to do the rest.

## 2. The model

**Add-ons run on the server only, inside a sandbox.** The terminal never runs add-on code. An add-on that needs a window gets an `AddOn` slot and draws into it with the same items as screens; the terminal sends back input.

**Format: WebAssembly components** (**D-23**), run by Wasmtime:

- **Sandboxed**: an add-on can do only what the host functions allow, and only what the admin granted it. A buggy add-on cannot crash the server or read the disk.
- **Stable interface**: defined once in a WIT file (`theabbs:addon@1.1.0`) and versioned. Old add-ons keep working when the server changes: each 1.x only adds to the one before, and the board loads an add-on built against any of them (1.1, M12, added pictures and sounds; a 1.0 add-on runs unchanged).
- **Any language** that compiles to WebAssembly components. TheaBBS gives Rust a crate, `theabbs-addon` (M12): one `Addon` trait, a hook per Cargo feature, the board's calls as plain modules, a screen builder, and a pretend board for `cargo test`. Other languages can use the WIT file directly.
- **Hot reload**: drop in a new version and the server loads it after the current users of the old one finish. If the new manifest asks for **any capability the old one did not have**, it is not loaded until the admin grants the new list.
- **Limits**: memory and CPU per call (fuel), so a runaway loop stops instead of stalling every member.

Alternatives considered, in `DECISIONS.md` D-23: native Rust libraries (fast, but unsafe, tied to the compiler version and able to crash the server), separate processes (any language, but more machinery and slower round trips), an embedded scripting language such as Rhai or Lua (easy for small things, but weak for large add-ons and games).

## 3. What an add-on can be

One add-on can do several of these:

| Hook | Called when |
|---|---|
| **Window** | A screen runs `Plugin(name, args)`. The add-on gets an `AddOn` slot, draws items and receives clicks, keys and timer ticks |
| **Shared state** | Every member using the add-on talks to one instance, so multi-user games and chat-like add-ons need nothing special |
| **Screen generator** | A screen contains `Generated(plugin, args)` |
| **Values and functions** | Expressions and placeholders use `<addon>.<name>` |
| **Form handler** | A form is submitted with `Submit(to: "<addon>")` |
| **Event subscriber** | Sign-in, sign-out, new member, upload, download, post, mail, flag change, chat, credit |
| **Scheduled job** | On a timetable |
| **Upload check** | After an upload, before it is accepted: scan, tag, reject |
| **Mail filter** | Before mail is stored |
| **Viewer** | A member views a file whose type the add-on usernames (archive listings, documents) |

## 4. What an add-on is allowed to do

The host exposes functions grouped into **capabilities**. An add-on's manifest declares which it needs; the admin sees the list and grants them when installing.

In M7 (step 7.5), with what each does on the board and the limits the board keeps:

| Capability | Functions | On the board |
|---|---|---|
| `log` | Server log and activity log lines (always granted) | Activity lines are "<title>: <text>", at most 500 characters |
| `clock` | The time and the board's time zone (always granted) | |
| `storage` | Its own key-value notes, for the board and for each member (always granted) | Removed with the add-on |
| `ui` | Draw in its own windows | The item rule below |
| `users.read` | Look members up by number or username: number, username, whether admin | |
| `events` | Hear what members do (the `events` hook): sign in and out, join, post, upload, download, get mail, chat; never what they write | An export, asked for like the imports so the admin sees it |
| `users.flags` | Whether a member has a flag; set and clear the flags its manifest lists (`flags = ["winner"]`), never `admin` | Logged ("Trivia gave the flag winner"); flags from templates stay; the grant text names the flags |
| `users.credits` | A balance; give or take credits with a reason | Never below nothing; at most 1,000,000 at a time; logged under `credit`, the member sees the reason |
| `mail.send` | Board mail to a member, signed with the add-on's title | Logged with the subject (never the body) |
| `notify` | A notice to a member, to a member if on, or to everyone on | At most 500 characters |
| `screens.navigate` | Send a member to a screen; `Goto`, `Back` and `Home` in its items | Only members who are signed in and have time left; never to the screens of signing in or of running out of time, nor to one that is not there |

Later, where a real add-on needs them: `users.allowances`, `forums.read` and `forums.post`, `files.read` and `files.write`, and `http` (outgoing, to hosts listed in the manifest).

None of these calls makes an event (§5): what add-ons do is never told to other add-ons.

There is no general file system or network access.

**Items an add-on draws** (in its window or through `Generated`) carry only `Callback(name)` actions, which hand the click back to the add-on, plus `Goto`, `Back` and `Home` if it holds `screens.navigate`. The server rejects any other action in add-on items, with one exception: items generated for a board's screen may carry `Submit(to: "<the same add-on>")`, so an add-on can make its own form (M7 step 7.6, for the poll). An add-on that wants to set a flag or apply a template calls the host function, and the capability check applies there. Without this rule an add-on could hand out flags through a button.

**Windows** (M7 step 7.2): a member's window on an add-on is an `AddOn` slot (`protocol.md` §6). The add-on knows each member by a session number (their connection) and draws a whole screen in the board's format with `ui.show(session, screen)`; the screen is checked against the rule above when drawn, then resolved for that member like any screen (placeholders and `If` see the member's facts). Menus, timers, `Include`, `Generated` and `Sound` items are refused; the add-on's `tick`, once a second while any window is open, takes the place of timers. Since one instance serves everybody, drawing in another member's window is how a game shows a move to the other players.

**Boxes** (D-119): a board's screen can hold `AddOn(rect, name, args)`, and the member's window on that add-on then shows in that box, live, instead of in a window of its own. To the add-on it is the same window: `open` when the member comes to the screen, the same `ui.show`, input and ticks, and `close` when they leave it. A window the member already has open moves into the box; the box's button takes it out again into a window that stays.

**Pictures and sounds** (interface 1.1, M12): a window may show the add-on's own pictures, the files in its package's `img/` folder, named by their path there: `Image(src: "img/cards/ace.png")`, an image background, an `ImageButton`'s pictures (a card to click) and button icons. Nothing else is allowed: no `shared:` or `generated:` pictures, and nothing the add-on doesn't carry. `ui.play-sound(session, "sound/deal.ogg")` plays one of the files in its `sound/` folder for a member whose window is open; there are no `Sound` items, as a window's sounds come when the add-on says. The board reads both folders when the add-on loads (PNG, JPEG, GIF or WebP pictures; Ogg, WAV, MP3 or FLAC sounds; at most 8 MB a file, 2,000 files and 64 MB in all; names of letters, digits, `-`, `_` and `.`; no links), and refuses the add-on, saying which file, if one is wrong. The terminal fetches each by hash and caches it, as for screens. Items generated for a board's screen show no pictures of the add-on's.

### 4.1 Interface draft

The interface is in `addons/theabbs-addon/wit/` (M7, `plan-m7.md`). Three rules shape it:

- **One imported interface per capability.** When the server loads a component it reads the component's imports and refuses it if any is not granted. The manifest's capability list cannot understate what the add-on uses, and no call is denied at run time.
- **One exported interface per hook.** An add-on exports only the hooks it implements (`window`, `generator`, `values`, `form-handler`, `events`, `scheduled`, `upload-check`, `mail-filter`, `viewer`), plus `lifecycle` (`init` with the settings, `shutdown` before a reload).
- **Screen items cross as RON text** (**D-35**), checked by the screen parser and the add-on item rule above.

The `theabbs-addon` crate imports every capability, and the build drops the imports an add-on never calls, so its component asks for exactly what its code uses. `thea-admin addon check` compares that with the capabilities `addon.toml` lists before a board does, and names any it lists but doesn't use.

## 5. Package

An add-on is a directory or a `.theaaddon` archive (a zip of the directory, D-80):

```
trivia/
  addon.toml        name, version, author, description, capabilities, settings schema, hooks
  trivia.wasm       the component
  img/              its pictures, shown in its windows (interface 1.1)
  sound/            its sounds, played with ui.play-sound (interface 1.1)
```

`thea-admin addon pack <project>` makes the archive from a built project (M12); `addon install` and `addon check` take the project's folder as it is, finding the component in its build folder. A board keeps nothing else in the package.

An add-on's name is lower-case ASCII (`[a-z][a-z0-9_]*`) and may not be one of the reserved names of `expressions.md` §2 (`user`, `session`, `client`, `bbs`, `time`, `date`, `form`, `flag`, function names, keywords), because its values appear in expressions as `<name>.<value>`. The manifest also declares the **types** of the values and functions it provides, so expressions using them are checked when they load.

`addon.toml` declares typed **settings** (with defaults and descriptions), which the admin edits from the admin screens.

Values and functions (M7 step 7.3) are declared the same way; kinds are `text`, `number` and `yes-no`:

```toml
[values.score]
kind = "number"
about = "The member's score."

[functions.rank]
args = ["text"]
returns = "number"
about = "A member's place in the table."
```

An add-on that declares any must export the `values` hook. Before a screen is resolved, the board asks the add-ons for every value and function answer it uses (its includes too, at most 64 asks a screen): placeholders and conditions see them like built-in names, and a value the add-on has no answer for is blank. `Generated(plugin, args)` items are asked for at the same time and checked by the item rule; each `Callback` in them is handed to the add-on's `window` hook as `on-input`, and the screen is shown again after. `Submit(to: "<add-on>")` sends the form's fields (check boxes as `yes` or `no`) to its `form-handler`: `goto` moves the member, `say` shows a message, and a refusal shows on the form as `{form.error}`, with what was typed kept. The board's screen check knows the installed add-ons' names: a value, function, `Generated`, `Plugin` or `Submit` naming an add-on that is not installed, or a value it does not declare, is reported.

Events and jobs (M7 step 7.4). An add-on that exports `events` hears what members do (sign in and off, join, upload, download, post, get mail, talk in chat, a flag changed, credits): who, and the forum and topic, library and file, or room, but never what a letter or chat line says or who sent a letter. Only members' own actions make events, so add-ons can't set each other off. One that exports `scheduled` may declare jobs:

```toml
[jobs.tidy]
title = "Tidy the scores"
about = "Forgets scores older than a year."
when = "weekly on Sunday at 04:00"
```

The board's scheduler runs them as `<add-on>.<job>` beside its own; the admin sees them, turns them off, retimes them, and asks for a run now. The job's answer (`ok` or `err`, at most 300 characters) is its last run and goes in the activity log.

## 6. Built in, not add-ons

Chat, who's-online, chat requests, mail, forums, file libraries, the transfer manager, announcements/documents, bookmarks and history, the scheduler, forms and search are part of TheaBBS.

## 7. Later

- **Door games** (**D-21**): a bridge that runs a classic DOS or Linux door game in an emulator and shows its text screen in an `AddOn` window with an ANSI renderer.
- **Outside programs**: a local automation API (a socket with the same capabilities) for scripts on the host.
