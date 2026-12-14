# Running a RetroBBS board: the sysop guide

This guide is for the **sysop**, the person who runs a board. It covers
RetroBBS 0.1 as of milestone M5: forums, file libraries, search, mail
with attachments, chat rooms, private chat, paging and documents. The
sysop windows in the terminal come in M6. Until then, you run the board from the command
line with `retrobbs-admin`.

Callers use the terminal described in `terminal.md`. Read that guide
too: a sysop is also a caller.

## 1. The programs

| Program | What it is |
|---|---|
| `retrobbsd` | The board itself: the server callers connect to |
| `retrobbs-admin` | Your tool on the board's machine: accounts, settings, rooms, documents |
| `retroterm` | The terminal callers (and you) call the board with |
| `retroview` | A viewer for screens, so you can check them before callers see them |

There are no packages or system service yet (they come in M8). Build
everything from the source: you need Rust (1.99 or newer, from
[rustup.rs](https://rustup.rs)), and on Debian the GStreamer development
packages the terminal's video player builds with
(`libgstreamer1.0-dev` and `libgstreamer-plugins-base1.0-dev`; see the
terminal guide, section 1). In the `RetroBBS` folder:

```
cargo build --release
```

The four programs end up in `target/release/`. The examples in this guide
call them by name alone: either copy them to a folder on your `PATH`
(such as `~/.local/bin`), or type the whole path
(`~/RetroBBS/target/release/retrobbs-admin`).

## 2. Setting up a board

```
retrobbs-admin init ~/myboard --name "Harbor Light BBS"
retrobbs-admin --config ~/myboard user create Sam --sysop
retrobbsd ~/myboard/retrobbsd.toml
```

- `init` makes the board folder: the settings file `retrobbsd.toml`, the
  database, a certificate, and the **starter board**: its screens,
  documents, templates, flags, the **General** forum conference, and the
  **Lobby** and **Games room** chat rooms. It prints the board's **key**:
  publish it where your callers can check it, since their terminals show
  it in their board list.
- `user create … --sysop` asks for the password twice and makes your
  account. The board's first sysop account also posts a **welcome topic**
  in General, signed by you, for the first callers to answer.
- `retrobbsd` runs the board in the foreground and logs to the window it
  runs in (in color there; plain when you send it to a file). The log
  names every login, call ending, page, letter sent and screen problem,
  but never what anyone wrote. `RETROBBS_LOG=debug` shows more of the
  board's own steps. `RETROBBS_LOG=warn` shows only trouble, which is
  quiet indeed: not even the board key. Stop it with Ctrl+C.
- Call it with `retroterm localhost:28800`.

Every `retrobbs-admin` command finds the board with
`--config <file or board folder>`. Without it, the command looks for
`./retrobbsd.toml`, then `/etc/retrobbs/retrobbsd.toml`. The examples below
leave `--config` out. `retrobbs-admin --help` lists every command; a
command it doesn't understand shows the usage of that command only.

Most settings changed with `retrobbs-admin` reach a running board within
a second. Changes to `retrobbsd.toml` itself need `retrobbsd` restarted.

## 3. The settings file, `retrobbsd.toml`

```
[board]
name = "Harbor Light BBS"   # {bbs.name} on screens
sysop = "Sysop"             # {bbs.sysop}: the name callers know you by

[server]
listen = ["0.0.0.0:28800"]  # addresses and ports to listen on
names = ["localhost"]       # host names the certificate is made for
greeting = "This board needs the RetroBBS terminal."
home = "main"               # where the welcome screen leads, and where Home goes
min_terminal = "0.1.0"      # optional: older terminals are told to update

[paths]                     # relative to this file's folder
screens = "screens"
database = "board.db"
certificate = "tls/cert.pem"
key = "tls/key.pem"
secret_key = "keys/secret.key"
documents = "documents"
attachments = "attachments" # mail attachments, sealed

[forums]
edit_minutes = 15           # how long a member may change their own message

[chat]
flood_lines = 5             # at most this many lines from one caller…
flood_seconds = 10          # …in this many seconds

[mail]
max_recipients = 20         # people per letter
max_kib = 256               # largest letter, sealed
per_day = 50                # letters per member per day; 0 = no limit
attachments = 10            # files per letter; 0 = no attachments
attachment_mib = 25         # their size together, sealed

[files]
max_upload_mib = 100        # the largest upload
upload_credit = 0           # percent of a file's size its uploader earns per member who downloads it
credit_cap = 10             # the most members whose downloads of one file earn credit
video_frames = true         # thumbnails of videos, through ffmpeg if installed

[search]
hide_documents = []         # documents (or folders, "staff/") Search never shows
```

- A misspelled setting is refused with its name, so the board doesn't
  start with a setting quietly ignored.
- `greeting` is what a program that isn't the RetroBBS terminal sees
  before the line drops.
- `home`: callers always see the **welcome** screen first; its Continue
  button and its 20-second timer lead to `home`, as does Go → Home.
- `min_terminal` (optional; `init` leaves it out): a terminal older than this is told it should update
  (screens can test `client.current`). You won't need it until there
  are several versions about.
- `sysop` is a display name. On the starter board, **Write to the
  sysop** sends a letter to everyone holding the `sysop` flag, unless
  `sysop` is set to a member's handle.

## 4. Who may call and join

```
retrobbs-admin access [local | internet]
retrobbs-admin join [open | approval | invite | closed]
retrobbs-admin guests [on | off]
retrobbs-admin two-step [none | sysops | everyone]
retrobbs-admin locked [gray | hide]
retrobbs-admin handles [reserve | allow <handle>]
```

Each command with no value after it shows the current setting.

- **access**: `internet` (the default on a new board) lets anyone who can
  reach the server call. `local` allows only this machine and private
  addresses such as 192.168.x.x.
- **join**: `approval` (the default): anyone may join, but new accounts
  are on the `restricted` template until you approve them. Until then
  they can't use Mail, Chat or paging; their **F5 Page sysop** leaves you
  a message instead. `open` approves
  at once; `invite` needs an invitation code; `closed` takes no one new.
- **Approving**: `user pending` lists the accounts waiting.
  `user approve <handle>` puts one on the `new user` template, at once,
  even if they are online: they get a notice saying so, and the board's
  log notes "approved while on". (The launcher, `RetroBBS.sh` in the
  RetroBBS folder, has this in its menu as **Approve a new member**.)
- **Invitations**: `invite create [--uses <n>] [--days <n>]` (one use and
  14 days unless you say otherwise; the code is shown once),
  `invite list`, `invite revoke <number>`. In `invite` mode,
  someone who joins with a code is approved at once (on `new user`).
  Codes work in capitals or small letters.
- **guests**: `on` lets callers visit without an account on the `guest`
  template: read-only, with no mail, chat or paging. A guest's **F5 Page
  sysop** leaves you a message. (The template's 30 minutes a call is
  stored but not counted yet: see section 6.)
- **two-step**: who must use two-step login. `none` (the default) leaves
  it to each member; `sysops` or `everyone` sends those people to set it
  up at their next login. Requiring it for sysops is wise.
- **locked**: what callers see of areas they can't use yet. `gray` shows
  them grayed out ("after approval"); `hide` hides them.
- **handles**: names nobody may join with (`sysop` and the like).
  `handles reserve <handle>` adds one; `handles allow <handle>` removes it.

## 5. Members

```
retrobbs-admin user create <handle> [--sysop]
retrobbs-admin user password <handle>
retrobbs-admin user show <handle>
retrobbs-admin user flag <handle> +<flag> -<flag> ...
retrobbs-admin user template <handle> <template> [--minimum]
retrobbs-admin user two-step <handle> off
```

- **password** sets a temporary password. The member picks a new one at
  their next login. Passwords are never typed on the command line.
- **create** makes an approved account with no template, so no limits.
  The handle rules are the same as for joining (2 to 24 characters,
  starting with a letter).
- **show** prints the account: the real name they gave when joining,
  whether they are approved, template, flags (all, and their own), calls,
  two-step and any limits.
- **flag** gives (+) or takes away (−) a member's own flags. Flags that
  come from their template stay.
- **template** puts a member on a template. Without `--minimum`, their
  own flags and allowances are replaced by the template's. With it, they
  get only what is better than what they have.
- **two-step … off** helps someone who lost their phone. They log in
  with their password alone. A computer where they ticked **Remember this
  computer** still logs them in.
- **password** also signs the member out of every remembered computer
  (a call already on carries on to its end).
- Members waiting for approval appear in `user pending`; a member you
  put on the `restricted` template by hand does not, and keeps whatever
  the screens show members who are approved (on the starter board, Mail
  and Chat): `restricted` only takes their downloads away. Approving
  sends a member who is on a notice, and the closed tiles open.
- There are no commands yet to list all members, or to remove a member,
  room, conference, template or flag. They come with the sysop windows
  (M6).

## 6. Templates and flags

A **template** is a bundle of flags and allowances that accounts are put
on. A **flag** is a named switch that screens and permissions can test
(`flag.games`, `sysop`).

The starter board has these templates:

| Template | Who |
|---|---|
| `new user` | Approved members: everything open |
| `restricted` | Members waiting for approval: no downloads |
| `guest` | Visitors without an account: 30 minutes a call, no downloads |

It also has these flags: `sysop` (every admin power) and `games` (an
example that members turn on and off themselves in Settings).

```
retrobbs-admin template list | show <name>
retrobbs-admin template create <name> [--description <text>]
retrobbs-admin template flags <name> [<flag> ...]
retrobbs-admin template allow <name> <resource> <period> <amount | unlimited>
retrobbs-admin template screens <name> on|off
retrobbs-admin flag list
retrobbs-admin flag define <name> [--description <text>] [--screen-settable] [--everyone]
```

- Allowances are `minutes`, `download_bytes`, `download_files`,
  `stream_bytes` and `view_files`, per `call`, `day`, `week`, `month` or
  `ever`, in the board's time zone (weeks start on Sunday). Amounts are
  whole numbers: bytes for `download_bytes` and `stream_bytes` (5 MiB is
  `5242880`), a count for the others. Downloads are
  counted: a download that would not fit what is left is refused before
  it starts, bytes are charged as they arrive, and a file counts once, at
  its last byte. Watching a video in the viewer counts against
  `stream_bytes` and opening a picture against `view_files`, never
  against the download allowances; downloading either still counts as a
  download. Minutes are stored but not counted yet.
- Guests only ever see file lists: no pictures, videos or downloads,
  whatever the permissions say. New boards give the `guest` template 0 of
  all four file allowances to show it.
- `--screen-settable` lets screens set and clear the flag (`SetFlag`).
  Only such flags can be changed by callers. `--everyone` gives a flag to
  every account.
- `template screens <name> on` lets screens put a caller on that template
  (`ApplyTemplate`). Leave it off for any template that carries power.

## 7. Permissions and forum conferences

```
retrobbs-admin permission [list]
retrobbs-admin permission set <permission> <expression> [--conference <name>]
retrobbs-admin permission clear <permission> [--conference <name>]
retrobbs-admin conference [list]
retrobbs-admin conference create <name> <title> [--description <text>]
retrobbs-admin conference rename <name> <title> [--description <text>]
retrobbs-admin conference order <name> <name> ...
```

- A permission is a **condition**: `sysop`, `sysop or cosysop`,
  `flag.games`, `user.calls >= 10` and so on (see
  `docs/expressions.md`).
- The admin powers (`admin.users`, `admin.files`, `admin.forums`,
  `admin.screens`, `admin.settings`, `admin.chat`, `admin.monitor`) are
  `sysop` unless you set them. Whoever holds `admin.chat` is rung by
  **Page the sysop**. Whoever holds `admin.forums` moderates the forums.
  In the forum window they have, on any topic: **Pin to the top**,
  **Lock** (no more replies), **Rename**, **Move to** another
  conference, and **Change** and **Delete** on anyone's messages.
- `permission list` also shows the file permissions (section 8). In the
  list for one conference, `write` and `add_topic` without a value of
  their own follow `read`.
- For one conference: `read`, `write`, `add_topic`, `delete_own` and
  `delete_any`. A caller who may not `read` a conference never sees it.
  If `write` and `add_topic` aren't set, they follow `read`. So
  `permission set read sysop --conference staff` makes a staff-only room.
- A conference's **name** is what screens use
  (`OpenForums(conference: "main", …)`); its **title** is what callers
  see. The starter board's forums screen opens `main` (General). A new
  conference shows up by itself in the forum window's list of
  conferences, for everyone who may read it.

## 8. File libraries and uploads

```
retrobbs-admin library [list]
retrobbs-admin library create <name> <title> [--conference <name>] [--folder <path>]
    [--description <text>] [--writable yes|no] [--view details|thumbnails]
retrobbs-admin library set <name> [--title <text>] [--description <text>] [--folder <path>]
    [--writable yes|no] [--view details|thumbnails]
retrobbs-admin library show | remove <name>
retrobbs-admin library scan [<name> ...]
retrobbs-admin file list <library>
retrobbs-admin file show <library> <name>
retrobbs-admin file set <library> <name> [--title <text>] [--description <Markdown text>]
retrobbs-admin file pending
retrobbs-admin file approve <library> <name> [--bonus <MiB>]
retrobbs-admin file reject <library> <name> [--reason <text>]
retrobbs-admin file remove <library> <name>
```

- A **library** is a folder: `files/<name>` in the board folder unless
  `--folder` says otherwise (a relative path is under the board
  folder). The starter board has **Main** (`main`, with
  a welcome note and a picture) and **Uploads** (`uploads`, which callers
  may upload to).
- Libraries belong to a forum **conference** (`main` unless
  `--conference` says otherwise). A screen opens the libraries of one
  conference: `OpenLibraries(conference: "main", title: "Main
  libraries")`. A new library shows up there by itself.
- To add files, copy them into the folder and run `library scan`: new
  files come in approved, changed ones are checked again, and ones that
  are gone are marked missing. Hidden files (names starting with a dot) are left out. `file set` gives a file a title and a
  description (Markdown). `library remove` forgets the records but keeps
  the folder; `file remove` deletes the file too.
- `--view thumbnails` shows a library as a picture gallery at first.
  Callers can switch between that and the list, and guests always get the
  list.
- Thumbnails and the large copies for the viewer are made by the board and
  kept in `files/.media/`. Pictures are made again from scratch, which also
  drops whatever else the file carried. Video thumbnails need `ffmpeg`
  installed; `[files] video_frames = false` keeps ffmpeg away from
  uploaded files. Videos are streamed as they are: the caller's computer
  must be able to play them.
- **Uploads** go to libraries made `--writable yes`, up to `[files]
  max_upload_mib`. A file the board already has is refused, with where
  it is. New uploads are **pending**: only the uploader and the
  moderators see them until a moderator approves them. An interrupted
  upload carries on at the next try.
- **Moderators** are whoever holds `admin.files` (you, and anyone you give
  it to, for the whole board or one library). Their own uploads skip the
  wait. In the terminal's Files window they get **Waiting for approval**:
  - Click an upload to check it. **Download**, **View** and **Play** cost
    them nothing while it waits. Pictures and videos are compared with
    what is on the board: **Looks like: main/sunset.png** means it may be
    a resized or re-encoded copy. The board never refuses on its own,
    since look-alikes can be honest.
  - **Approve** publishes it. **Approve with bonus** also gives the
    uploader that many MiB of download allowance at once.
  - **Reject…** deletes it, with an optional **Reason**.
  - Either way the uploader gets a letter from the board, at once if they
    are on, else at their next call.
  - On the command line: `file pending` (with any look-alikes),
    `file approve --bonus 50`, `file reject --reason "…"`.
- **Switching moderation off.** Every library starts moderated. To let
  uploads in at once, with nobody checking:
  `retrobbs-admin library set uploads --moderated no` (`--moderated yes`
  puts it back; `library show` tells you which). To trust a member
  everywhere instead, give them the flag `trusted_uploader`:
  `retrobbs-admin user flag Pat +trusted_uploader` (`-trusted_uploader`
  takes it away). Either way, upload credit is still earned only when
  other members download the file.
- **Upload credit** is earned, not given: with `upload_credit` above 0,
  each time a *different* member finishes downloading an approved upload,
  its uploader earns that percent of its size as download allowance, for
  up to `credit_cap` members. Their own downloads, members waiting for
  approval and files you put in the folder earn nothing. So junk that
  nobody wants (a generated test-pattern video, say) earns nothing,
  however big it is.
- **Who may do what**, per library: `permission set <permission>
  <expression> --library <name>`, with `view`, `download`, `view_new`,
  `download_new`, `upload` and `replace`. Unset ones follow the
  library's conference, then the whole board. A caller who may not
  `view` a library never sees it, in the Files window or in Search.
  `view_new` and `download_new` let callers see and download uploads
  still waiting for approval (closed until you set them: only the
  uploader and moderators see those); `replace` lets them replace or
  delete files (closed until set). `library show` lists them under "who
  may", apart from the library's own settings.
- **Another conference.** `--conference <name>` puts a library in another
  conference. Screens open one conference's libraries at a time, and the
  starter files screen opens `main`'s: add a button with
  `OpenLibraries(conference: "<name>", ...)` for another (callers' **New
  files** and Search cover every conference they may see anyway).
- How much callers may download, stream and view is set per template
  (section 6).
- **Search** finds files, forum messages, documents and members, each
  only for callers who may see it. Documents have no permissions of their
  own, so every document in the documents folder can be found, except
  those listed in `[search] hide_documents`. List there any document
  meant for only some callers (`"sysop"`, or a folder such as
  `"staff/"`); screens can still open them.
- The starter board's main menu shows "N new" on the Files tile
  (`{user.new.files}`). A library counts as seen when the caller opens it.

**Statistics.**

```
retrobbs-admin stats [--days <n>] [--top <n>]
retrobbs-admin stats user <handle> [--days <n>] [--top <n>]
retrobbs-admin stats file <library> <name> [--days <n>] [--top <n>]
```

- `stats` shows pictures viewed, videos streamed and files downloaded
  today, this week, this month and ever (in the board's time zone), with
  the bytes and how many members, then the **most used files** and the
  **most active members**. `stats user` shows one member's totals and
  their files; `stats file` shows one file's and who used it.
- Each counts **once per member, file and day**: a member seeking about in
  a video all evening is one stream, and a download finished on a second
  call is one download. Downloads count when their last byte arrives;
  ones never finished show as **Unfinished**. Bytes are counted exactly.
- `--days 7` limits the lists to the last seven days; `--top 25` makes
  them longer (10 at first).
- Members can see in the starter house rules that you can see what they
  download and watch. Keep that line if you change the rules.

## 9. Chat rooms, paging and broadcasts

```
retrobbs-admin room [list]
retrobbs-admin room create <name> <title> [--topic <text>]
retrobbs-admin room topic <name> <text>
retrobbs-admin room access <name> <expression | everyone>
retrobbs-admin room log <name> on|off
retrobbs-admin paging-hours [always | never | <from>-<to>]
retrobbs-admin sysop-messages [delete <number>]
retrobbs-admin broadcast "<text>" [--to <handle>]
```

- Rooms open from screens with `Chat("lobby")`. Unlike a conference, a
  new room can't be reached until a screen has a button for it (copy the
  Lobby button on `chat.screen` and change the name). A room with a **log**
  keeps its lines and shows latecomers the last 30. Turning the log off
  deletes what was kept. Without a log, nothing said in a room is stored.
- Guests, and members waiting for approval, can't chat or page. The
  flood limit is in `[chat]`.
- **Paging hours**, such as `18:00-23:00` in the board's time zone,
  decide when **Page the sysop** rings. Outside them, or when no one
  holding `admin.chat` is on, callers may leave a message instead. You
  read those messages with `sysop-messages`, and they also arrive as
  system mail to everyone with the `sysop` flag.
- **Broadcast** shows a notice to everyone who is on, or to one member
  with `--to`. Callers who come later don't see it.
- **Private chats** between callers pass through the board sealed. The
  board can't read them and keeps nothing of them.

## 10. Mail, and what you can't see

Mail is **end to end encrypted**. Each caller's terminal makes their
keys, and letters are sealed on the sender's computer for each recipient.

- The board stores each letter sealed. You can see who wrote to whom,
  when, and the size, but **not the subject or the words**. No command
  offers to read them, because none can.
- Each member's key backup is locked with a passphrase only they know.
  **You can't reset it.** A member who forgets both their key passphrase
  and their recovery code can make new keys, but loses their old letters.
- Mail the board writes itself (for example, a message left for you)
  arrives as **system mail**. System mail to a member who has no keys yet
  waits, and is sealed when they get keys at their next call. A
  **member's** letter to someone without keys is refused instead: the
  writer is told to try after the other's next call.
- Limits are in `[mail]`. **Attachments** are sealed on the sender's
  computer like the letter, each with a key of its own that only the
  letter's readers get. The board keeps them in the `attachments` folder,
  named by a hash, as scrambled bytes, and deletes one when no letter
  uses it any more. Saving an attachment doesn't count against the
  download allowance. Files a sender uploaded but never sent with a letter
  are deleted after a day.

## 11. Documents and pictures

Documents are the formatted pages screens open with
`Document(name: "rules", title: "House rules")`. They live in the
documents folder as `.rtext` files: `rules`, `bulletins` and `sysop` on the
starter board.

```
retrobbs-admin doc import <file.md> <name> [--replace]
retrobbs-admin doc check
```

- Write a document in Markdown and `doc import` it. Headings, bold,
  italic, lists, quotes, links, tables and pictures all carry over.
- Placeholders such as `{bbs.name}`, `{user.handle}` and
  `{user.calls:thousands}` are filled in for each caller.
- A **folder** of documents, such as `documents/bulletins/`, takes the
  place of the single document of that name (`bulletins.rtext` is then
  not used). It shows one of its documents at random each time it is
  opened. Put an empty file called `in-turn` in the folder to show them
  in name order instead, one more each call.
- **Pictures** for documents and for the editor's Picture button go in
  `documents/pictures/`.
- `doc check` checks every document, and that its pictures are in
  `documents/pictures/`. Fix what it reports before callers see it.

## 12. Screens

Screens are what callers see between windows: the login, the menus and
the welcome. Each is a folder in the screens folder (`main.screen/`) with
a `screen.ron` file, written by hand. The format is in
`docs/screen-format.md`. The starter screens are a good place to copy
from (`starter/README.md` lists them).

- **Edit them while the board runs.** The board notices a change within
  a second, and callers see the new version at once.
- **Check them first** with `retroview ~/myboard/screens` (or
  `retroview ~/myboard/screens welcome` to start on one screen). It draws
  screens as callers see them, lists each screen's problems, and lets you
  tick conditions on and off to see every version.
- A screen that can't be read (a typing mistake in `screen.ron`, a wrong
  kind of value) is never shown. The board finds that out when a caller
  opens it: they get the `error` screen, and the log names the file, line
  and column. A screen that doesn't exist gives the `missing` screen.
- Smaller problems that `retroview` lists, such as a `Goto` to a screen
  that isn't there, don't stop the screen: only that button fails.
- Screen actions open the windows: `OpenForums`, `Chat("lobby")`,
  `Mail`, `WriteMail("{bbs.sysop}")`, `WhoIsOn`, `PageUser`, `Page`,
  `Document`, `OpenLibraries`, `Upload("uploads")`, `Search`,
  `Transfers`, and so on.
- **Tooltips.** Give a button a `tip` and it shows when the mouse rests
  on it; leave it out (or empty) and nothing pops up. This works for every
  button style, the invisible `Hotspot` over part of a picture included:
  `Button(rect: (150, 180, 160, 120), style: Hotspot, tip: "The tavern",
  actions: [Chat("lobby")])`. Tips can hold placeholders, such as
  `tip: "Ask {bbs.sysop} to chat"`. Menu bar entries take a `tip` too.
- **Icons.** A button can carry a small picture beside or above its
  caption: `icon: Some(Icon(src: "img/icons/files.png", size: 32))`, with
  `place: Above` or `place: Right` to move it (left is the default).
  Put the picture in the screen's `img/` folder; PNG, JPEG, GIF, WebP
  and BMP work, Windows `.ico` files don't (save them as PNG). The size
  is in screen pixels (16, 32, 48, 64…) and scales with the screen. A
  button with an empty caption shows just the icon; give it a `tip` so
  callers know what it does. `retroview` reports an `.ico` or an odd
  size.

## 13. Time zone

```
retrobbs-admin time-zone [<zone> | server]
```

Screens show times in the board's time zone, which is the server's own
until you set it (an IANA name such as `America/Chicago`). The board's
log (what `retrobbsd` prints) always uses UTC, ending in `Z`.

## 14. Backups

There is no backup command yet (it comes in M8). Until then:

1. Stop `retrobbsd` (Ctrl+C).
2. Copy the **whole board folder**. That includes `board.db` (and
   `board.db-wal` and `board.db-shm`, if they are there; a clean stop
   folds them in), the `tls/` and `keys/` folders (`keys/` once members
   have keys), the screens, the documents, the `files/` libraries (and any
   library folder kept elsewhere) and the `attachments/` folder (there
   once a letter has carried a file).
3. Start it again.

Keep the copy private (the board makes `board.db` readable by you
alone, and so should the copy be). Three things in it matter most:

- `tls/key.pem` is the board's identity. If it's lost, the board makes
  a new one when it starts, saying only "board key:" with the new key in
  its log, and every caller sees the red "key has changed" warning. The
  key is printed at each start, so you can always find it there.
- `keys/secret.key` protects members' two-step secrets. If it's lost,
  the board quietly makes a new one, and members with two-step get "The
  board could not check that just now". Turn two-step off for each of
  them (`user two-step <handle> off`).
- The database holds the accounts, forums, rooms and sealed mail. Mail
  in a backup stays sealed: a stolen backup reveals who wrote to whom,
  not what they wrote.
