# Running a TheaBBS board: the admin guide

This guide is for the **admin**, the person who runs a board. It covers
TheaBBS as of milestone M11: forums, file libraries, search, mail
with attachments, chat rooms, private chat, chat requests, documents, time
limits, credits, members' profiles, add-ons, the screen builder, and the
admin's own tools.

You run the board three ways, and can mix them freely:

- **`thea-conf`**, the configuration app, on the board's own computer:
  every setting, member, template, area and backup, in one window, with
  the board running or stopped. It has its own guide, `conf.md`.
- The **Admin menu** in the terminal, for the day-to-day work while you
  are on the board: who's online, the activity log, what waits for your
  approval, broadcasts (section 16).
- **`thea-admin`** on the command line. Everything `thea-conf` does,
  `thea-admin` does too; this guide gives the commands, since they are
  short to write down.

Members use the terminal described in `terminal.md`. Read that guide
too: an admin is also a member.

## 1. The programs

| Program | What it is |
|---|---|
| `thea-server` | The board itself: the server members connect to |
| `thea-conf` | The configuration app: the board's settings, members and areas in a window |
| `thea-admin` | The same on the command line, plus `init` |
| `thea-term` | The terminal members (and you) call the board with |
| `thea-view` | A viewer for screens, so you can check them before members see them |

### Installing on Debian 13

TheaBBS comes as two Debian packages for 64-bit PCs (amd64), on the
[latest release](https://github.com/bmasters-dev/TheaBBS/releases/latest)
page under **Assets**:

| Package | What's in it |
|---|---|
| `theabbs` | The board: `thea-server`, `thea-admin`, `thea-conf`, `theabbs-setup`, `theabbs-board`, and the starter board. Needs the terminal package |
| `theabbs-terminal` | For members: `thea-term`, `thea-view`, the fonts and icons |

Download both, open a terminal in your Downloads folder, and install
them together:

```
sudo apt install ./theabbs-terminal_0.11.0_amd64.deb ./theabbs_0.11.0_amd64.deb
```

apt fetches the libraries they need. For a newer version, download its
two `.deb`s and install them the same way: your board and its settings
stay as they are.

Installing `theabbs` adds a system user and group called `theabbs`
and an empty board folder, `/var/lib/theabbs`. It doesn't start anything
by itself. Make the board with:

```
sudo theabbs-setup
```

It asks for the board's name, your username and password, how people
join (by your approval, unless you choose otherwise) and who may connect
(this computer and your own network, unless you choose the whole
internet), and adds you to the
`theabbs` group. **Sign out and in again** after setup, so your account
picks up the group.

### Running the board: its window

TheaBBS is made for hobby boards on your own computer, so **the board
runs only while you have it open**. Nothing starts with the computer,
and nothing keeps running in the background without you knowing. Open
**TheaBBS Board** from your menu (or type `theabbs-board`): a window
opens, showing the board's log as it happens, and the board is running.
**Close that window, or press Ctrl+C in it, and the board stops**,
cleanly, and nothing of it is left. Its scheduled jobs (section 17) run
only while it is open too. Playing a game with a friend this evening?
Open the board for the evening, and close it after.

Inside the window, the board runs in a sandbox (systemd's): it can
change only its own folder, `/var/lib/theabbs`, can't gain any
privileges, and can use only the system calls a server needs. To pick
up a change to `thea-server.toml`, close the window and open it again.

`thea-conf` (**TheaBBS Configuration**, in the Settings part of your menu)
and `thea-admin` work on the board without being told where it is, and
without `sudo`, whether it is open or not.

**Already have a board in a folder of your own?** Stop its
`thea-server`, then move it in with:

```
sudo theabbs-setup --from ~/myboard
```

That makes a backup of it first (in the board's own `backups` folder),
and copies it to `/var/lib/theabbs`; open TheaBBS Board to run it there.
The old folder is left as it was; delete it yourself once you are happy.

`sudo apt remove theabbs` keeps the board;
`sudo apt purge theabbs` deletes the board as well, backups and all, so
copy the backups somewhere else first.

**Walled garden and firewall.** The package doesn't touch your firewall.
If you want the computer itself to turn away other networks as well as
the board (section 4), allow port 28800 only from your own network, for
example with `nftables`:

```
table inet theabbs {
  chain input {
    type filter hook input priority 0; policy accept;
    tcp dport 28800 ip saddr != 192.168.1.0/24 drop
  }
}
```

Change `192.168.1.0/24` to your own network.

### Updates

**Check for updates…**, in the main menu (☰, at the right of the
header bar) of TheaBBS Configuration and of the screen builder, asks
GitHub whether a newer TheaBBS is out, and shows what's new in it. Its
**Update** button downloads the new version's packages, checks that
they arrived exactly as GitHub lists them, and installs them; your
computer asks for your password. Then close the program and open it
again (**Reopen now** does both). It updates all the TheaBBS packages
on the computer, the terminal's included. TheaBBS only looks when you
choose it, never by itself; on a walled-garden board (section 4) it
doesn't look at all, and you install new versions by hand.

By hand: download the new version's two `.deb`s from the releases page
and install them as above. TheaBBS doesn't come through your system's
own updater; these are the two ways. Before a new version is unpacked, the package makes a backup of the board (section
14), and refuses to go on if it can't.

If the board is open during an update, it goes on with the old version.
Within a minute it notices the new one and says, once, "TheaBBS 0.12.0
is installed: close the board and open it again to use it": in its
window, to admins signed in, in the activity log, and as a bar at the
top of `thea-conf`. Close the board's window and open it again when it
suits you.

The next time you open `thea-conf` after an update, it shows what
changed in the new version, once; **What's new**, in the main menu,
shows it again.

**Undoing an update.** If a new version can't open the board (its
database update fails, say), TheaBBS Board stops at once and its window
says so, with the one command that undoes the update:

```
sudo theabbs-setup --undo-update
```

With the board's window closed, that puts back the version you had
before, restores the board from the backup taken just before the
update, and says what it did. What the restore replaced is kept in a
`before-restore-<time>` folder, as with any restore (section 14). The
version that failed isn't offered again by **Check for updates**, but
the next newer one is. Running a board from the TheaBBS source folder instead? There
is no package to go back to: the launcher's board window names the
newest backup and the `thea-admin restore` command for it. Go back to
the version you had first, then restore.

The old version has to come from somewhere: **Check for updates** keeps
the packages of the version it updated from (in
`~/.cache/theabbs/updates`), and the undo finds them there. After an
update installed by hand, keep the old `.deb`s until the new version
works. If the undo says it can't find the old version, download that
version's two `.deb`s from the releases page, put it back with
`sudo apt install --allow-downgrades ./theabbs-terminal_OLD_amd64.deb
./theabbs_OLD_amd64.deb`, and restore the newest backup (section 14).

TheaBBS never updates by itself: it changes only when you choose
**Update** or install a newer `.deb`.

### Building from the source

On other systems, or to try the newest code, build everything from the
source: you need Rust (1.99 or newer, from
[rustup.rs](https://rustup.rs)), and on Debian the GStreamer development
packages the terminal's video player builds with
(`libgstreamer1.0-dev` and `libgstreamer-plugins-base1.0-dev`; see the
terminal guide, section 1). In the `TheaBBS` folder:

```
cargo build --release
```

The six programs (`thea-server`, `thea-admin`, `thea-conf`, `thea-term`,
`thea-view` and `thea-build`) end up in `target/release/`. The examples in this guide
call them by name alone: either copy them to a folder on your `PATH`
(such as `~/.local/bin`), or type the whole path
(`~/TheaBBS/target/release/thea-admin`). Section 2 sets up a board in a
folder of your own.

## 2. Setting up a board in a folder of your own

With the packages, `sudo theabbs-setup` (section 1) does this for you.
Built from the source, or for a second board to try things on:

```
thea-admin init ~/myboard --name "Harbor Light BBS"
thea-admin --config ~/myboard user create Sam --admin
thea-server ~/myboard
```

(`init` prints the last line as `thea-server ~/myboard/thea-server.toml`:
the folder and the settings file in it do the same.)

- `init` makes the board folder: the settings file `thea-server.toml`, the
  database, a certificate, and the **starter board**: its screens,
  documents, templates, flags, the **General** forum, and the
  **Lobby** and **Games room** chat rooms. It prints the board's **key**:
  publish it where your members can check it, since their terminals show
  it in their board list. Every new board listens on port 28800: for a
  second board on the same computer, change `listen` in its
  `thea-server.toml` (section 3) to another port, such as
  `["127.0.0.1:28840"]`, before you start it.
- `user create … --admin` asks for the password twice and makes your
  account. The board's first admin account also posts a **welcome topic**
  in General, signed by you, for the first members to answer.
- `thea-server` runs the board in the foreground and logs to the window it
  runs in (in color there; plain when you send it to a file). The log
  names every sign-in, visit ending, chat request, letter sent and screen problem,
  but never what anyone wrote. `THEABBS_LOG=debug` shows more of the
  board's own steps. `THEABBS_LOG=warn` shows only trouble, which is
  quiet indeed: not even the board key. Stop it with Ctrl+C, or by
  closing its window: either way it stops cleanly.
- Call it with `thea-term localhost:28800`.
- Open the configuration app with `thea-conf ~/myboard`. With no folder,
  it opens the last board it had, or asks for one.

The launcher in the TheaBBS folder, `TheaBBS.sh`, does all of this from
a menu: it makes the board the first time, starts it, opens a terminal,
and has entries for another terminal, `thea-view`, approving a member,
the board's log, restarting, and **7) Configuration** for `thea-conf`.

The board runs in **a window of its own**, titled "TheaBBS board", which
shows its log as it happens. **Closing that window stops the board**, and
with it every TheaBBS program the launcher opened: the terminals, the
viewer, `thea-conf` and the menu. So there's never a board left running
that you've forgotten about: if its window is gone, so is the board. Menu
choice **6** does the same. The menu window itself can be closed at any
time; run `TheaBBS.sh` again to get it back, and it finds the board
already running.

Every `thea-admin` command finds the board with
`--config <file or board folder>`. Without it, the command looks for
`./thea-server.toml`, then `/etc/theabbs/thea-server.toml`. The examples below
leave `--config` out. `thea-admin help` (or `--help`) lists every
command; a word it doesn't understand after a command, such as
`user bogus`, shows the usage of that command only. A name or an
amount with a space in it (the template `new member`, `10 MB`) needs no
quotes when it is the last thing on the line; anywhere else, put it in
quotes.

Most settings changed with `thea-admin` reach a running board within
a second. Changes to `thea-server.toml` itself need `thea-server` restarted.

## 3. The settings file, `thea-server.toml`

```
[board]
name = "Harbor Light BBS"   # {bbs.name} on screens
admin = "Admin"             # {bbs.admin}: the name members know you by

[server]
listen = ["0.0.0.0:28800"]  # addresses and ports to listen on (see below)
names = ["localhost"]       # host names the certificate is made for
greeting = "This board needs the TheaBBS terminal."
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
addons = "addons"           # installed add-ons

[forums]
edit_minutes = 15           # how long a member may change their own message

[chat]
flood_lines = 5             # at most this many lines from one member…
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

carry_over_percent = 0      # percent of unused download bytes that carries into the next period
carry_over_cap_mib = 0      # the most that carries over; 0 = no cap
credit_share_percent = 0    # percent of what members pay for a file that goes to its uploader

[search]
hide_documents = []         # documents (or folders, "staff/") Search never shows

[time]
finish_minutes = 2          # minutes to finish after time runs out
stop_for_uploads = true     # the clock stops while a member uploads
```

- A misspelled setting is refused with its name, so the board doesn't
  start with a setting quietly ignored.
- `greeting` is what a program that isn't the TheaBBS terminal sees
  before the line drops.
- `home`: members always see the **welcome** screen first; its Continue
  button and its 20-second timer lead to `home`, as does Go → Home.
- `min_terminal` (optional; `init` leaves it out): a terminal older than this is told it should update
  (screens can test `client.current`). You won't need it until there
  are several versions about.
- `admin` is a display name. On the starter board, **Write to the
  admin** sends a letter to everyone holding the `admin` flag, unless
  `admin` is set to a member's username.
- **The certificate.** A new board makes its own, and terminals remember
  its key the first time they connect. If the board has a domain name and
  a certificate for it from an authority such as Let's Encrypt, point
  `certificate` at the full chain (`fullchain.pem`) and `key` at its key
  (`privkey.pem`). Terminals that dial that name then check it the usual
  way instead of remembering a key, so a renewed certificate never
  warns them. Members who visited before the switch remembered the old
  key, so they see the red **"this board's key has changed"** warning
  once: tell them beforehand, with the new key (the board's window
  shows it as **board key:** when it opens), so they can choose **Trust
  the new key**. The board reads
  the files when it opens: after a renewal, close the board and open it
  again. Certificates from such authorities last 90 days or less, so it
  is easy to forget: when the board opens, its window warns if the
  certificate has run out or runs out within 14 days, and while it is
  out of date, terminals that check it by name refuse the board.
- Terminals trust the authorities this computer's system trusts (on
  Debian, the `ca-certificates` package; `SSL_CERT_FILE` points at
  another list). Only members who dial a name the certificate holds get
  the check by name. One who dials the board by its IP address, or by
  another name, remembers its key instead, and sees the red warning
  whenever a renewal brings a new key; give members the name to dial.

**listen** takes one or more `address:port`. `"0.0.0.0:28800"` takes calls
on every IPv4 address; `"[::]:28800"` alone takes IPv6 *and* IPv4 on most
Linux systems, so don't list it beside `0.0.0.0` with the same port (the
board then stops with "Address already in use"). `"127.0.0.1:28800"`
takes calls from this computer only. An IPv6 address such as `"[::1]:28800"`
fails with "Cannot assign requested address" on a computer with IPv6
switched off.

## 4. Who may connect and join

```
thea-admin access [local | internet]
thea-admin join [open | approval | invite | closed]
thea-admin join template [<template>]
thea-admin guests [on | off]
thea-admin walled-garden [on | off]
thea-admin two-step [none | admins | everyone]
thea-admin locked [gray | hide]
thea-admin usernames [reserve | allow <username>]
```

Each command with no value after it shows the current setting.

- **access**: `internet` (the default on a new board) lets anyone who can
  reach the server connect. `local` allows only this computer and private
  addresses: 127.x.x.x, 10.x.x.x, 172.16–31.x.x, 192.168.x.x, 169.254.x.x,
  and for IPv6 `::1`, `fc00::/7` and `fe80::/10`. Carrier-grade addresses,
  100.64.x.x to 100.127.x.x (what some providers and Tailscale hand out),
  count as *outside*, so `local` shuts out friends who reach you that way.
  Switching to `local` ends the connections
  from outside at once, and tells each member why. A member who calls
  from outside afterwards is turned away without a greeting; their
  terminal says the board hung up and may take calls only from its own
  network. Behind a web server or
  tunnel on the same computer (one that passes connections on to the board)
  every connection looks local, so `local` can't tell them apart.
- **join**: `approval` (the default): anyone may join, but new accounts
  are on the `restricted` template until you approve them. Until then
  they can't use Mail, Chat or chat requests; their **F5 Chat with admin** leaves you
  a message instead. `open` approves
  at once; `invite` needs an invitation code; `closed` takes no one new.
- **Approving**: `user pending` lists the accounts waiting.
  `user approve <username>` puts one on the `new member` template
  (`join template <template>` chooses another; it also goes to those who
  join in `open` and `invite` mode), at once,
  even if they are online: they get a notice saying so, and the board's
  log notes "approved while on". (The launcher, `TheaBBS.sh` in the
  TheaBBS folder, has this in its menu as **Approve a new member**.)
- **Invitations**: `invite create [--uses <n>] [--days <n>]` (one use and
  14 days unless you say otherwise, `--days 0` for no end date; the
  code is shown once, with its number),
  `invite list`, `invite revoke <number>`. In `invite` mode,
  someone who joins with a code is approved at once (on `new member`).
  Codes work in capitals or small letters.
- **guests**: `on` lets visitors in without an account on the `guest`
  template: read-only, with no mail, chat or chat requests. A guest's **F5 Chat
  with admin** leaves you a message. The template gives them 30 minutes a
  visit. `off` lets no new guests in; a guest already on stays until their
  visit ends (at most those 30 minutes). Guests can use any add-on a screen
  offers them (section 18).
- **walled-garden**: `on` makes the board private and self-contained.
  Only you make accounts: nobody can join, invitation codes stop
  working and guests can't come in, whatever `join` and `guests` say.
  And the board never connects out to anything, updates included.
  (**Check for updates** in TheaBBS Configuration and the screen builder
  says updates are off, and every later feature that would connect out
  checks the switch too.)
  `off` brings joining and guests back exactly as they were. The
  activity log notes each change. Unlike `access local`, switching it on
  doesn't end visits: a guest already on stays until their visit ends.
  `invite create` still makes codes while it is on (and says that they
  work only once you turn it off).
- **two-step**: who must use two-step sign-in. `none` (the default) leaves
  it to each member; `admins` or `everyone` sends those people to set it
  up at their next sign-in. Requiring it for admins is wise.
- **locked**: what members see of areas they can't use yet. `gray` shows
  them grayed out ("after approval"); `hide` hides them.
- **usernames**: names nobody may join with (`admin` and the like).
  `usernames reserve <username>` adds one; `usernames allow <username>` removes it.
  Besides that list, nobody may ever join with a name that would pass for
  the board itself: `Board`, `a former member`, `The admin`, `moderator`,
  `staff`, `support` and the like, the board's own name, or a guest's
  name such as `Guest 2`. `usernames` lists them. You can still make such
  an account yourself with `user create`.

## 5. Members

```
thea-admin user list [<search>]
thea-admin user create <username> [--admin]
thea-admin user password <username>
thea-admin user show <username>
thea-admin user flag <username> +<flag> -<flag> ...
thea-admin user template <username> <template> [--minimum]
thea-admin user two-step <username> off
thea-admin user unlock <username>
thea-admin user expires <username> <YYYY-MM-DD | never>
thea-admin expired [<template> | refuse | keep]
thea-admin user wait <username>
thea-admin user remove <username> [--erase] [--yes]
```

- **password** sets a temporary password. The member picks a new one at
  their next sign-in. Passwords are never typed on the command line.
- **create** makes an approved account with no template, so no limits.
  The username rules are the same as for joining (2 to 24 characters,
  starting with a letter). You may make a username nobody may join with:
  a reserved one, or one held after a removal. `create` says so first,
  and a held one is no longer held once it is taken.
- **list** lists members by username, or those whose username or name
  contains a word.
- **show** prints the account: the real name they gave when joining,
  whether they are approved, template, flags (all, and their own), calls,
  two-step, credits, what they wrote about themselves, their last day,
  and each allowance with what is used and left (a per-visit allowance
  shows only its amount: what a visit used is counted while it lasts,
  in **Who's online (admin)**).
- **flag** gives (+) or takes away (−) a member's own flags. Flags that
  come from their template stay.
- **template** puts a member on a template. Without `--minimum`, their
  own flags and allowances are replaced by the template's. With it, they
  get only what is better than what they have.
- **two-step … off** helps someone who lost their phone. They sign in
  with their password alone. A computer where they ticked **Remember this
  computer** still logs them in.
- **Wrong tries.** Five wrong passwords (or two-step codes) for one
  username from one address lock that username *from that address* for
  15 minutes; the real member signing in from somewhere else isn't
  affected, so a stranger can't lock them out. Twenty wrong tries from
  one address, over any usernames, stop that address for 15 minutes. A
  computer the member told to remember them still gets in. **show**
  lists a lock with its address and the minutes left, **unlock** lifts
  it at once, and the activity log notes each lock as it starts, and
  each wrong two-step code. Locks last across a restart. If members
  reach the board through a tunnel or a web server on the same
  computer, they all share one address, and a lock there stops
  everyone until you `unlock` the username.
- **password** also signs the member out of every remembered computer
  (a visit already on carries on to its end).
- Members waiting for approval appear in `user pending`; a member you
  put on the `restricted` template by hand does not, and keeps whatever
  the screens show members who are approved (on the starter board, Mail
  and Chat): `restricted` only takes their downloads away. Approving
  sends a member who's online a notice, and the closed tiles open.
- **expires** gives an account a **last day**, in the board's time zone
  (`never` takes it away). What happens after it is the board's choice,
  `expired`: put the account on a template (it then no longer expires,
  so a lapsed club member drops back to `new member`, say), `refuse` it at
  the door, or `keep` it as it is (the default; screens can test
  `session.expired` and say something). Each is in the activity log.
- **wait** puts a member back in the waiting room, as if new, until you
  approve them again; approving them then gives back what they had
  (their template and their own flags), not the `new member` template.
- **remove** closes an account. It first says what goes and asks you to
  type the username back (a script gives `--yes` instead), so a typo
  can't close the wrong account. They can no longer sign in, and if they
  are on they are signed out within a second. What they wrote for others
  stays, shown as by "a former member": posts, uploads, chat lines, and
  their entries in the activity log. What
  was theirs alone goes: their copies of mail, keys, flags, allowances,
  credits and remembered sign-ins. **`--erase`** is for a member who asks
  you to erase their data (the GDPR, and laws like it, give people that
  right): it also deletes their posts (each keeps its place in the
  thread, empty), uploads and files, chat lines, the messages they left
  you and their activity-log entries; other entries that named them say
  "a former member" instead, and what was deleted is overwritten in the
  database file, not just marked free. Letters are sealed, so the board
  can't change them: the copies others hold (the board's letters that
  passed on the messages they left you too) keep what was written in
  them, but the board no longer names the sender. Only the username as
  a name counts: inside a word or a file name (`pat-notes.txt`) it stays.
  It first lists the files that will go and asks you to type the
  username; a script gives `--yes` instead.
  Either way nobody may join with the
  username for 90 days, so nobody can pass for them (`usernames` lists the
  usernames held and until when; `usernames allow <username>` lets one go
  sooner). The board's only admin can't be removed,
  and can't lose `admin` either: taking the flag away, a template without
  it, or sending them back to the waiting room is refused until someone
  else is an admin too.
  Backups made before still hold the member. (Forums, rooms, templates
  and flags are removed in sections 6, 7 and 9.)

**What members say about themselves.** Each member has **where they
are** and **a line about them**, set on the Settings screen. You can add
**profile fields** of your own: a line of text, a paragraph, a number, a
date, yes or no, or a choice from a list, each seen by every member or
only by you. Changing a field's kind or choices clears the answers that
no longer fit it, and says how many.

```
thea-admin profile-field list
thea-admin profile-field add <key> <kind> <name> [--choices <a>,<b>,...] [--shown-to members|admin]
thea-admin profile-field set <key> name|kind|help|choices|shown-to <value>
thea-admin profile-field up|down <key>
thea-admin profile-field remove <key> [--yes]
thea-admin user field <username> <key> [<value>]
```

- `user field <username> <key>` shows a member's answer, with a value
  sets it, and with `""` clears it. `user show` lists every answer.
- Kinds are `text`, `paragraph`, `number`, `date`, `yes-no` and
  `choice`. For example: `profile-field add computer choice "First
  computer" --choices "Amiga,Atari ST,C64"`, or `profile-field add
  birthday date Birthday --shown-to admin`.
- The **key** is how screens show an answer (`{user.field.computer}`). It
  can't change later. Up to 40 fields.
- The **name** shows over the box as a member fills it in, and over
  their answer in Search, so give it as a label ("Age", "First
  computer") rather than a question to the member ("Your age").
- Members fill them in from **Settings → More about you…**. All are
  optional. Search shows and finds the ones every member may see; fields
  only you see are shown and searched for members holding `admin.users`,
  marked "admin only". A Search window that is open follows a profile
  as it is hidden, shown again or cleared.
- Removing a field removes every member's answer to it. When someone
  has answered it, `remove` says how many and asks you to type the key
  back (a script gives `--yes`).

**Pictures and reports.** Members can give themselves a **picture**, and
it shows at once: in their About you window and beside them in Search.
The board makes a 256-pixel square of the middle of whatever they send,
and keeps nothing else of the file (no camera notes, no GPS position).
Since nobody checks pictures first, every member's profile in Search has
**Report…**: a member says what is wrong. Whoever holds `admin.users`
and is on sees a notice at once, with the reason, and another when
reports hide a profile; later, **Admin**, then **Waiting for approval**,
lists every report. A member
reports a profile once, never their own. When **3** different members
have reported a profile, it is **hidden**: other members see the
username, when they joined and called, a line saying it is hidden until
you look at it, and **Write to**, but not the picture, the words or the
answers; Search no longer finds them by what they wrote. Its member
sees a note in their About you window.

```
thea-admin report list
thea-admin report fine|hide <username>
thea-admin report limit [<n>]
thea-admin user picture <username> <file> | remove
```

- `report list` shows the reported profiles, with each reason.
- `report fine` means you have looked and it's fine: the reports go and
  the profile is shown again. `report hide` hides one yourself.
- `report limit` sets how many reports hide a profile; `0` means reports
  never hide anything, and you decide alone.
- `user picture … remove` takes a picture away; `user picture <username>
  <file>` gives a member one.
- The same is in the terminal's **Admin → Waiting for approval**
  (section 16) and in `thea-conf`'s Members page (**Reports…**), with
  **Clear what they wrote** as well. Every report, hiding and answer is
  in the activity log.

**Starter bookmarks** (D-118). Each member keeps bookmarks on the board,
in a sidebar in their terminal (the terminal guide, section 4). A new
member begins with a copy of the starter set; members who joined before
keep their own.

```
thea-admin bookmarks starter [list]
thea-admin bookmarks starter from <username>
thea-admin bookmarks starter clear
thea-admin bookmarks starter rename <number> <name>
thea-admin bookmarks starter remove <number>
```

- Arrange your own bookmarks in the terminal, in categories, then
  `bookmarks starter from <your username>` copies them as the starter
  set, in place of the one before. **list** shows it, each bookmark with
  its number; **rename** and **remove** take that number; **clear**
  empties it. `thea-conf` does the same on the Members page (**Starter
  bookmarks…**), with moving too.
- A starter bookmark to something a new member may not see (a forum
  only moderators read, say) stays in their sidebar but says it isn't
  open to them when they click it.

## 6. Templates and flags

A **template** is a bundle of flags and allowances that accounts are put
on. A **flag** is a named switch that screens and permissions can test
(`flag.games`, `admin`).

The starter board has these templates:

| Template | Who |
|---|---|
| `new member` | Approved members: everything open |
| `restricted` | Members waiting for approval: no downloads |
| `guest` | Visitors without an account: 30 minutes a visit, no downloads |

(30 minutes a visit is the only time limit on the starter board.)

It also has these flags: `admin` (every admin power), `trusted_uploader`
(their uploads skip approval, section 8) and `games` (an
example that members turn on and off themselves in Settings).

```
thea-admin template list | show <name>
thea-admin template create <name> [--description <text>]
thea-admin template flags <name> [<flag> ...]
thea-admin template allow <name> <resource> <period> <amount | unlimited>
thea-admin template balance <name> <credits>
thea-admin template screens <name> on|off
thea-admin template remove <name> [--yes]
thea-admin flag list
thea-admin flag define <name> [--description <text>] [--screen-settable [yes|no]] [--everyone [yes|no]]
thea-admin flag remove <name> [--yes]
```

- **Removing** (also **Remove…** in `thea-conf`): a template's members
  lose its flags and its allowances, and with them its limits: a member
  on a template that allowed 5 MB a day has no download limit at all
  afterwards, unless their own allowances set one. They keep their own
  flags and allowances. The templates for joining, approval and guests,
  and the one ended accounts move to, stay. A flag removed goes from its
  definition and from every member and template that has it; the `admin`
  flag stays. Both ask first when someone has it, saying how many (type
  the name, or give `--yes`); a flag given to everyone, or
  `trusted_uploader`, which the board itself looks at, is always asked
  about.

- Allowances are `minutes`, `download_bytes`, `download_files`,
  `stream_bytes`, `music_bytes` and `view_files`, per `visit`, `day`, `week`, `month` or
  `ever`, in the board's time zone (weeks start on Sunday). Amounts can
  be typed the way you'd say them: `30 min`, `2 h`, `5 MB`, `1.5 GB`, or
  a plain number of files. `unlimited` takes a limit away. Downloads are
  counted: a download that would not fit what is left is refused before
  it starts, bytes are charged as they arrive, and a file counts once, at
  its last byte. Watching a video in the viewer counts against
  `stream_bytes`, playing music against `music_bytes` (its own, so a
  board can be generous with one and not the other) and opening a picture
  against `view_files`, never against the download allowances;
  downloading any of them still counts as a download. A song that would
  not fit what is left of `music_bytes` is refused before it starts, and
  each play of a song is charged again; a video is charged as it is
  watched, and seeking back in it is free.
- **Minutes** are counted while the member is on (not while they upload,
  unless `[time] stop_for_uploads` is false). They are told at 5 minutes
  and at 1 minute left. At zero they get `[time] finish_minutes` (2) to
  finish, then the **out_of_time** screen (with Sign out and Ask the
  admin to chat) that they can't leave; their other windows close. If you
  give them more time meanwhile (their template's minutes, say), the next
  board minute tells them so and takes them back to the home screen. Two minutes
  later they are signed out, or a minute after a private chat with you
  ends, if you took their chat request. The activity log gets one "ran out of
  time" entry when the screen appears; the sign-out that follows is a
  plain "signed out". **Who's online
  (admin)** shows each member's minutes left.
- **Ratios** ask for uploads in return, for the period `ever` only:
  `template allow <name> ratio_bytes ever 3:1` lets a member download 3
  bytes for each byte of their approved uploads (`ratio_files` counts
  files). Before that bites, they have a free start:
  `ratio_free_bytes ever 10 MB` and `ratio_free_files ever 10`.
- **Carry-over**: with `[files] carry_over_percent` above 0, that percent
  of a day's, week's or month's unused download bytes is added to the
  next one, up to `carry_over_cap_mib`.
- **balance** is the credits a new account on the template starts with
  (section 15).
- Guests only ever see file lists: no pictures, videos or downloads,
  whatever the permissions say. New boards give the `guest` template 0 of
  all five file allowances to show it.
- `--screen-settable` lets screens set and clear the flag (`SetFlag`).
  Only such flags can be changed by members. `--everyone` gives a flag to
  every account. `flag define` on a flag that exists changes it: what you
  leave out stays as it was, and `--screen-settable no` or `--everyone
  no` turns a switch off.
- `template screens <name> on` lets screens put a member on that template
  (`ApplyTemplate`). Leave it off for any template that carries power.

## 7. Permissions and forums

```
thea-admin permission [list]
thea-admin permission set <permission> <expression> [--forum <name> | --library <name>]
thea-admin permission clear <permission> [--forum <name> | --library <name>]
thea-admin forum [list]
thea-admin forum create <name> <title> [--description <text>]
thea-admin forum rename <name> <title> [--description <text>]
thea-admin forum order <name> <name> ...
thea-admin forum remove <name> [--yes]
```

- `forum remove` takes the forum's topics and messages with it, after
  asking. A forum that still has file libraries can't go: move them to
  another forum (`library set <name> --forum <forum>`, section 8), or
  remove them, first.

- A permission is a **condition**: `admin`, `admin or coadmin`,
  `flag.games`, `user.visits >= 10` and so on (see
  `docs/expressions.md`).
- The admin powers (`admin.users`, `admin.files`, `admin.forums`,
  `admin.screens`, `admin.settings`, `admin.chat`, `admin.monitor`) are
  `admin` unless you set them. Whoever holds `admin.chat` is rung by
  **Asks the admin to chat**. Whoever holds `admin.forums` moderates the forums.
  In the forum window they have, on any topic: **Pin to the top**,
  **Lock** (no more replies), **Rename**, **Move to** another
  forum, and **Change** and **Delete** on anyone's messages.
- `permission list` also shows the file permissions (section 8). In the
  list for one forum, a `write` or `add_topic` you haven't set shows
  as `true`, but it follows `read` all the same.
- For one forum: `read`, `write`, `add_topic`, `delete_own` and
  `delete_any`. A member who may not `read` a forum never sees it.
  If `write` and `add_topic` aren't set, they follow `read`. So
  `permission set read admin --forum staff` makes a staff-only forum,
  and closes the forum's file libraries too (section 8).
- A forum's **name** is what screens use
  (`OpenForums(forum: "main", …)`); its **title** is what members
  see. The starter board's forums screen opens `main` (General). A new
  forum shows up by itself in the forum window's list of
  forums, for everyone who may read it.

## 8. File libraries and uploads

```
thea-admin library [list]
thea-admin library create <name> <title> [--forum <name>] [--folder <path>]
    [--description <text>] [--writable yes|no] [--moderated yes|no] [--view details|thumbnails]
thea-admin library set <name> [--title <text>] [--description <text>] [--folder <path>]
    [--forum <name>] [--writable yes|no] [--moderated yes|no] [--view details|thumbnails]
thea-admin library show <name>
thea-admin library remove <name> [--yes]
thea-admin library scan [<name> ...]
thea-admin library price <name> <credits>
thea-admin file list <library>
thea-admin file show <library> <name>
thea-admin file set <library> <name> [--title <text>] [--description <Markdown text>]
thea-admin file ratings | clear-ratings <library> <name>
thea-admin file uploader <library> <name> <username | nobody>
thea-admin file price <library> <name> <credits>
thea-admin file pending
thea-admin file approve <library> <name> [--bonus <MiB>]
thea-admin file reject <library> <name> [--reason <text>]
thea-admin file remove <library> <name>
thea-admin camera-notes [keep | leave-out]
```

- **Camera notes.** Phones and cameras write notes into photos, often
  where the photo was taken. Usually members' terminals leave them out of
  uploads: **Send a file** has **Leave out the camera's notes** ticked
  whenever the photo has some, and the member may untick it. With
  `camera-notes keep` (or **Board → Uploads → Keep the camera's notes**
  in `thea-conf`) uploads keep them, and the terminal warns the member
  before they send a photo that has them, saying so when it gives a
  place. Files already in the libraries aren't changed either way.

- A **library** is a folder: `files/<name>` in the board folder unless
  `--folder` says otherwise (a relative path is under the board
  folder). A folder outside the board folder is asked about first
  (`--yes` in a script): members may download whatever is put there,
  and backups never take its files. The starter board has **Main** (`main`, with
  a welcome note and a picture) and **Uploads** (`uploads`, which members
  may upload to).
- Libraries belong to a **forum** (`main` unless
  `--forum` says otherwise). A screen opens the libraries of one
  forum: `OpenLibraries(forum: "main", title: "Main
  libraries")`. A new library shows up there by itself.
- To add files, copy them into the folder and run `library scan`: new
  files come in approved, changed ones are checked again, and ones that
  are gone are marked missing. Hidden files (names starting with a dot) are left out. `file set` gives a file a title and a
  description (Markdown). `library remove` forgets the records but keeps
  the folder; it says how many files' records go and asks you to type
  the name (a script gives `--yes`). `file remove` deletes the file too.
- `--view thumbnails` shows a library as a picture gallery at first.
  Members can switch between that and the list, and guests always get the
  list.
- Thumbnails and the large copies for the viewer are made by the board and
  kept in `files/.media/`. Pictures are made again from scratch, which also
  drops whatever else the file carried. Video thumbnails need `ffmpeg`
  installed; `[files] video_frames = false` keeps ffmpeg away from
  uploaded files. Videos are streamed as they are: the member's computer
  must be able to play them.
- **Ratings** (D-105): members give pictures, videos and songs 1 to 5
  stars, never their own uploads. A file's rating is weighted by stars
  (Σ stars² ÷ Σ stars), so a 1-star counts a fifth of a 5-star and a few
  "1-star bandits" can't sink a well-liked file. `file ratings <library>
  <name>` shows who gave what; `file clear-ratings` takes them all away.
- **Music** (mp3, ogg, opus, flac, wav, m4a, aac) plays in the terminal's
  music player, with **Play all** for a library's songs and a queue. A
  song's length and its cover picture (from the file's own tags) are read
  when it is scanned or uploaded; the cover becomes its thumbnail. Songs
  already in a library before this version are found by its next
  `library scan`.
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
    are on, else at their next visit. A member who hasn't set up keys yet
    gets a notice with what happened; the letter waits for their keys.
  - On the command line: `file pending` (with any look-alikes),
    `file approve --bonus 50`, `file reject --reason "…"`.
- **Switching moderation off.** Every library starts moderated. To let
  uploads in at once, with nobody checking:
  `thea-admin library set uploads --moderated no` (`--moderated yes`
  puts it back; `library show` tells you which). To trust a member
  everywhere instead, give them the flag `trusted_uploader`:
  `thea-admin user flag Pat +trusted_uploader` (`-trusted_uploader`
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
  library's forum, then the whole board; an unset `view` or
  `upload` also follows a `read` set for the library's forum, so a
  library in a staff-only forum is staff-only too. A member who may not
  `view` a library never sees it, in the Files window or in Search.
  `view_new` and `download_new` let members see and download uploads
  still waiting for approval (closed until you set them: only the
  uploader and moderators see those); `replace` lets them replace or
  delete files (closed until set). `library show` lists them under "who
  may", apart from the library's own settings.
- **Another forum.** `--forum <name>` puts a new library in another
  forum, and `library set <name> --forum <name>` moves one that is
  already there (or **Forum** on its page in `thea-conf`): its files,
  titles, download counts, ratings and its own permissions go with it,
  and the permissions it leaves unset follow its new forum from then
  on. Screens open one forum's libraries at a time, and the
  starter files screen opens `main`'s: add a button with
  `OpenLibraries(forum: "<name>", ...)` for another (members' **New
  files** and Search cover every forum they may see anyway).
- How much members may download, stream and view is set per template
  (section 6).
- **Search** finds files, forum messages, documents and members, each
  only for members who may see it. Documents have no permissions of their
  own, so every document in the documents folder can be found, except
  the admin notes (`admin`), which Search never shows, and those listed
  in `[search] hide_documents`. List there any other document meant for
  only some members (a name, or a folder such as `"staff/"`); screens
  can still open them.
- The starter board's main menu shows "N new" on the Files tile
  (`{user.new.files}`). A library counts as seen when the member opens it.

**Statistics.**

```
thea-admin stats [--days <n>] [--top <n>]
thea-admin stats user <username> [--days <n>] [--top <n>]
thea-admin stats file <library> <name> [--days <n>] [--top <n>]
```

- `stats` shows pictures viewed, videos streamed, songs played
  (**Songs**, and their bytes under **Music**) and files downloaded
  today, this week, this month and ever (in the board's time zone), with
  the bytes and how many members, then the **most used files** and the
  **most active members**. `stats user` shows one member's totals and
  their files; `stats file` shows one file's and who used it.
- Each counts **once per member, file and day**: a member seeking about in
  a video all evening is one stream, a song played three times today is
  one song (its bytes all count), and a download finished on a second
  call is one download. Downloads count when their last byte arrives;
  ones never finished show as **Unfinished**. Bytes are counted exactly.
- `--days 7` limits the lists to the last seven days; `--top 25` makes
  them longer (10 at first).
- Members can see in the starter house rules that you can see what they
  download and watch. Keep that line if you change the rules.

## 9. Chat rooms, chat requests and broadcasts

```
thea-admin room [list]
thea-admin room create <name> <title> [--topic <text>]
thea-admin room topic <name> <text>
thea-admin room access <name> <expression | everyone>
thea-admin room log <name> on|off
thea-admin room remove <name> [--yes]
thea-admin chat-hours [always | never | <from>-<to>]
thea-admin admin-messages [delete <number>]
thea-admin broadcast "<text>" [--to <username>]
```

- Rooms open from screens with `Chat("lobby")`. Unlike a forum, a
  new room can't be reached until a screen has a button for it (copy the
  Lobby button on `chat.screen` and change the name). A room with a **log**
  keeps its lines and shows latecomers the last 30. Turning the log off
  deletes what was kept. Without a log, nothing said in a room is stored.
  `room remove` puts out anyone in the room and deletes its log; it asks
  first (type the name, or give `--yes` in a script).
- Guests, and members waiting for approval, can't chat or send chat requests. The
  flood limit is in `[chat]`.
- **Chat hours**, such as `18:00-23:00` in the board's time zone,
  decide when **Asks the admin to chat** rings. Outside them, or when no one
  holding `admin.chat` is on, members may leave a message instead. You
  read those messages with `admin-messages`, and they also arrive as
  system mail to everyone with the `admin` flag.
- **Broadcast** shows a notice to everyone who's online, or to one member
  with `--to`. Members who come later don't see it.
- **Private chats** between members pass through the board sealed. The
  board can't read them and keeps nothing of them.

## 10. Mail, and what you can't see

Mail is **end to end encrypted**. Each member's terminal makes their
keys, and letters are sealed on the sender's computer for each recipient.

- The board stores each letter sealed. You can see who wrote to whom,
  when, and the size, but **not the subject or the words**. No command
  offers to read them, because none can.
- Each member's key backup is locked with a passphrase only they know.
  **You can't reset it.** A member who forgets both their key passphrase
  and their recovery code can make new keys, but loses their old letters.
- Mail the board writes itself (for example, a message left for you)
  arrives as **system mail**. System mail to a member who has no keys yet
  waits, and is sealed when they get keys at their next visit. A
  **member's** letter to someone without keys is refused instead: the
  writer is told to try after the other's next visit.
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
documents folder as `.rtext` files: `rules`, `announcements` and `admin` on the
starter board.

```
thea-admin doc import <file.md> <name> [--replace]
thea-admin doc check
```

- Write a document in Markdown and `doc import` it. Headings, bold,
  italic, lists, quotes, links, tables and pictures all carry over.
- Placeholders such as `{bbs.name}`, `{user.username}` and
  `{user.visits:thousands}` are filled in for each member.
- A **folder** of documents, such as `documents/announcements/`, takes the
  place of the single document of that name (`announcements.rtext` is then
  not used). It shows one of its documents at random each time it is
  opened. Put an empty file called `in-turn` in the folder to show them
  in name order instead, one more each visit.
- **Pictures** for documents and for the editor's Picture button go in
  `documents/pictures/`.
- `doc check` checks every document, and that its pictures are in
  `documents/pictures/`. Fix what it reports before members see it.

## 12. Screens

Screens are what members see between windows: the sign-in, the menus and
the welcome. Each is in the screens folder, as one file (`main.screen`)
or a folder of the same name holding a `screen.ron` file and its
pictures. The format is in `docs/screen-format.md`. The screens a new
board starts with (in its screens folder: `main`, `welcome`, `sign_in`,
`games`, the footer in `parts/footer` and the rest) are a good place to
copy from.

- **The screen builder** (`thea-build`, or **Screen builder** in
  thea-conf) makes and changes screens in a window, as members will see
  them, and publishes them: section 19.
- **One file or a folder.** To edit a screen by hand, turn it into a
  folder with `thea-admin screen unpack main`, edit `screen.ron` in it,
  and turn it back into one file with `thea-admin screen pack main`.
  Both work while the board runs, and members see the change at once.
- **Check them all** with `thea-admin screen check` (or one:
  `thea-admin screen check main`): each problem, with the screen's
  name, against what the board has: the screens, templates, chat
  rooms, documents, libraries, forums, profile fields, add-ons and
  flags it names. A button that sets a flag screens may not set, or
  applies a template screens may not apply, is reported too, with the
  command that allows it.
- **Pictures for many screens** (a logo, say) can live once in the
  screens folder's `shared` folder: a screen names
  `screens/shared/img/logo.png` as `shared:img/logo.png`.

- **Edit them while the board runs.** The board notices a change within
  a second, and members see the new version at once.
- **Check them first** with `thea-view ~/myboard/screens` (or
  `thea-view ~/myboard/screens welcome` to start on one screen). It draws
  screens as members see them, lists each screen's problems, and lets you
  tick conditions on and off to see every version.
- A screen that can't be read (a typing mistake in `screen.ron`, a wrong
  kind of value) is never shown. The board finds that out when a member
  opens it: they get the `error` screen, and the log names the file, line
  and column. A screen that doesn't exist gives the `missing` screen.
- Smaller problems that `thea-view` lists, such as a `Goto` to a screen
  that isn't there, don't stop the screen: only that button fails.
- When it starts, and each time the screens change, the board checks
  them all against itself too: a template, chat room, document,
  library, forum or profile field a screen names must exist, and a
  `{placeholder}` must be a name TheaBBS knows. Each problem is a
  "screen problem" warning in the log; thea-conf's **Documents and
  screens** page lists the same. (`thea-view` sees only the screens
  folder, so it can't tell.)
- Screen actions open the windows. Some take nothing: `Mail`,
  `WhosOnline`, `ChatWithMember`, `ChatWithAdmin`, `Search`,
  `Transfers`, `Profile`. Some take one name in brackets:
  `Chat("lobby")`, `WriteMail("{bbs.admin}")`, `Upload("uploads")`.
  And some name their parts, the window's title among them:
  `OpenForums(forum: "main", title: "Forums")`,
  `OpenLibraries(forum: "main", title: "Files")`,
  `Document(name: "rules", title: "House rules")`. The builder's
  **Add a step…** (section 19) asks for each part, so you needn't
  remember them; `docs/screen-format.md` section 11 lists every action.
- **Tooltips.** Give a button a `tip` and it shows when the mouse rests
  on it; leave it out (or empty) and nothing pops up. This works for every
  button style, the invisible `Hotspot` over part of a picture included:
  `Button(rect: (150, 180, 160, 120), style: Hotspot, tip: "The tavern",
  actions: [Chat("lobby")])`. Tips can hold placeholders, such as
  `tip: "Ask {bbs.admin} to chat"`. Menu bar entries take a `tip` too.
  A tip is for the mouse; a screen reader needs `label: "The tavern"` as
  well on a hotspot or a button without a caption (the builder won't
  publish one without it, section 19).
- **Add-ons on screens** (section 18). A button with
  `Plugin(name: "trivia")` opens the add-on's window. An add-on's values
  go in text and conditions like the board's own: `{trivia.points}`,
  `If(when: "poll.voted", ...)`, and its functions in conditions, as
  `hello.shout(user.username) == "HI"` (text can't call a function, and the
  check says so); `thea-admin addon show <name>` lists them.
  `Generated(plugin: "poll", args: "...")` puts items the add-on makes
  for each member on the screen, and `Submit(to: "poll")` sends a form
  to it. `AddOn(rect: (...), name: "daily_code")` runs the add-on's
  window live in a box on the screen, so a game is played right there:
  it opens when the member comes to the screen and closes when they
  leave, and a button on it takes it out into a window of its own. An
  add-on that isn't running leaves the box an empty panel, quietly. The board's check (above) reports an add-on that isn't
  installed, and a value it doesn't have. An add-on that is off leaves
  its values blank and its generated items out; its buttons say it isn't
  running. A screen shows the values as they were when it was drawn: a
  member sees new ones when the screen is shown again. Buttons an add-on
  generates come after the screen's own, so where they overlap the
  screen's buttons (the footer's too) take the click. The starter's `games` screen is an example.
- **Icons.** A button can carry a small picture beside or above its
  caption: `icon: Some(Icon(src: "img/icons/files.png", size: 32))`, with
  `place: Above` or `place: Right` to move it (left is the default).
  Put the picture in the screen's `img/` folder; PNG, JPEG, GIF, WebP
  and BMP work, Windows `.ico` files don't (save them as PNG). The size
  is in screen pixels (16, 32, 48, 64…) and scales with the screen. A
  button with an empty caption shows just the icon; give it a `tip` so
  members know what it does, and a `label` for screen readers. `thea-view` reports an `.ico` or an odd
  size.

## 13. Time zone

```
thea-admin time-zone [<zone> | server]
```

Screens show times in the board's time zone, which is the server's own
until you set it (an IANA name such as `America/Chicago`). So do
`thea-admin`, `thea-conf`, and backups' names and times. The terminal's
own windows (chat rooms, **Admin → Activity log**) show times in the
member's computer's zone. The board's log (what `thea-server` prints)
always uses UTC, ending in `Z`.

## 14. Backups

```
thea-admin backup [--folder <folder>] [--library-files]
thea-admin backup list [--folder <folder>]
thea-admin restore <backup file>
thea-admin backup schedule
thea-admin backup keep <number>
thea-admin backup library-files on|off
thea-admin backup folder <folder>|default
```

- **backup** makes one zip file holding the whole board: the settings, a
  snapshot of the database (taken safely while the board runs), the
  screens with the screen builder's drafts, kept versions and layouts,
  documents, certificates, mail attachments and installed add-ons. With
  `--library-files` it also takes the files of libraries inside the board
  folder (they can be big; a library folder kept elsewhere is never
  taken). Backups go to `backups/` in the board folder unless `--folder`
  names another, and only you can read them. Two started at the same
  moment each get a file of their own.
- **`keys/secret.key` is never in a backup.** It unlocks the members'
  two-step secrets, so a stolen backup mustn't carry both. Keep a copy of
  it somewhere apart, once.
- **restore** needs the board stopped (`thea-server` holds a lock on its
  folder while it runs, and a restore is refused). It deletes nothing:
  what it replaces goes to a `before-restore-<time>` folder in the board
  folder. A backup made with library files replaces the board's
  `files` folder as a whole, so a library folder made after the backup
  moves to `before-restore-<time>` with the rest. A backup made without
  them leaves every library folder where it is, one made after the
  backup too (the restored board just doesn't know that library). Library
  folders outside the board folder, and the two-step key, stay as they are.
- **The board backs itself up every night** at 04:00 (the job
  `backup`, section 17). `backup schedule` says when it runs next, what
  it keeps and how the last run went.
  - It keeps the newest 7 of its own backups, deleting older ones after
    each run; `backup keep` changes the number. Its files are called
    `theabbs-auto-…zip`. Backups you make by hand are called
    `theabbs-backup-…zip` and are never deleted.
  - `backup library-files on` makes it take library files too (off at
    first).
  - `backup folder` sends them elsewhere: a folder on another disk is
    best. `backup list` shows that folder too. Scheduled backups already
    in the old folder stay there, and are no longer counted or deleted:
    move or delete them yourself.
  - `job at backup weekly on Sunday at 04:00` makes it weekly; `job off
    backup` stops it.
- `thea-conf`'s **Backups** page does the same with buttons.
- Copy backups to another disk or computer now and then: a backup on the
  same disk as the board goes with it.

Three things matter most:

- `tls/key.pem` is the board's identity, and **it is in every
  backup** (with `tls/cert.pem`): whoever has a backup can pass for the
  board to every terminal that remembered its key. Keep backups as
  private as the board itself. If both files are lost, the board makes
  a new pair when it starts, saying only "board key:" with the new key in
  its log, and every member sees the red "key has changed" warning once.
  If only one of the two is lost, the board doesn't start: its log names
  the missing file. Put it back from a backup, or, for the board's own
  certificate, delete the other one too so the board makes a new pair.
  (A certificate from an authority, section 3, is never replaced by the
  board: put its key back.) The key is printed at each start, so you
  can always find it there.
- `keys/secret.key` protects members' two-step secrets. If it's lost,
  the board quietly makes a new one, and members with two-step get "The
  board could not check that code… ask the admin". Turn two-step off for each of
  them (`user two-step <username> off`).
- The database holds the accounts, forums, rooms and sealed mail. Mail
  in a backup stays sealed: a stolen backup reveals who wrote to whom,
  not what they wrote.

## 15. Credits

Credits are points, not money. A member's balance changes only by
entries in a ledger, which you can read.

```
thea-admin credits <username>
thea-admin credits give|take <username> <credits> [--reason <text>]
thea-admin template balance <name> <credits>
thea-admin library price <name> <credits>
thea-admin file price <library> <name> <credits>
thea-admin file uploader <library> <name> <username | nobody>
```

- **credits** shows a member's balance and their latest entries; **give**
  and **take** change it, with a reason they can be told.
- A template's **balance** is what a new account on it starts with.
- **Prices**: a library's price applies to each of its files, and a file
  can have its own (`0` takes the library's). A member pays once per
  file; later downloads of it are free. Members see the price in the
  file list before they download, and viewing a picture or playing a
  video is free; `file list`, `file show` and `library show` show prices
  too. They are asked first, and nothing
  is spent if they say no or can't afford it. The uploader never pays.
  With `[files] credit_share_percent` above 0, that percent of what others
  pay goes to the file's uploader (`file uploader` sets who that is; files
  you put in the folder have nobody).
- **Buying things on screens**: a `Purchase` button asks the member to
  confirm, spends the credits, tells them what they bought and what is
  left, then does what it says. What gives only flags the member holds
  and the template they are on already is not sold again ("You have …
  already"). For example, VIP
  membership:
  `Button(…, actions: [Purchase(item: "VIP", price: 50, then:
  [ApplyTemplate(id: "VIP", mode: Absolute), Message("You are VIP now.")]),
  …])`. The template needs `template screens VIP on`, and a flag that a
  purchase sets needs `flag define <flag> --screen-settable`; until they have it,
  the member is told the purchase isn't ready and nothing is spent (the
  board's log says what to set). A purchase has no end of its own: a
  template has no last day, so to sell a month, give each buyer one with
  `user expires <username> <date>` and say in `expired` (section 5) what
  happens after it. Screens read the balance as `{user.balance}`, which
  follows at once when you give or take credits.

## 16. The Admin menu in the terminal

When you call your board, the terminal's menu bar has an **Admin** menu.
Each item is a window of its own, and shown only to members holding its
power (section 7), so you can give a helper just one:

- **Who's online (admin)** (`admin.monitor`): every visit, with connection, member,
  address, the screen they are on, what their windows are doing, minutes
  on and left. Type in the box at the top, then **Message** sends it to
  them as a notice from the admin, or **Disconnect** ends their visit
  with it as the reason they see. Your own line has neither, and only
  an admin can disconnect an admin: a helper who tries is told so.
- **Activity log** (`admin.monitor`): what happened on the board, newest
  first, chosen by kind, member and how many days; new entries appear
  within a second (section 17).
- **Waiting for approval**: new members, with the real name they gave,
  when they joined and where they called from, to **Approve** or **Turn
  away** (`admin.users`; turning away removes the account); uploads in
  the libraries you moderate, with their titles, to **Open** in a Files
  window (to look at or download first), **Approve**, or **Turn down**
  with the reason typed at the top (`admin.files`; the reason goes in
  the activity log too); and **Reported** profiles, each with
  its picture, what the member wrote and every report, with **Looks
  fine**, **Hide it**, **Remove the picture** and **Clear what they
  wrote** (`admin.users`).
- **Broadcast** (`admin.chat`): type the notice, then **Send to
  everyone**. Members who come later don't see it.

A window closes by itself if its power is taken away while it is open.
Moderating forum topics and chat rooms stays where it is, in the Forums
and Chat windows.

## 17. The activity log and scheduled jobs

The board keeps an **activity log**: sign-ins and sign-outs, lost lines, bad
sign-ins, new members and approvals, uploads and what became of them,
downloads, posts and replies, letters sent (never their words), chat requests,
disconnects, running out of time, credits, settings you changed, ended
accounts, scheduled jobs, reports and pictures.

```
thea-admin activity [user <username>] [--days <n>] [--kind <kind>] [--top <n>]
thea-admin activity kinds
thea-admin activity keep all|<kind>,<kind>,...
thea-admin activity days <n>
```

- `activity` shows the last day, oldest first (`--days` for more, `--top`
  for more than 50, `--top 0` for all). `--kind` takes a kind as
  `activity kinds` lists it, or as the windows show it (`"chat
  request"`). Changes made with `thea-admin` or `thea-conf` end
  "(by the admin, with thea-admin)"; what you did to one member is filed
  under them, so `activity user <username>` finds it.
- `activity keep` chooses which kinds are written; `activity days` how
  long entries are kept (90 days at first). Sign-in records, which hold
  addresses, go after the same number of days.

**Scheduled jobs** keep the board tidy, and back it up, on their own,
at night in the board's time zone:

| Job | Runs | Does |
|---|---|---|
| `activity-log` | daily at 03:10 | deletes log entries older than the days kept |
| `time-records` | daily at 03:20 | folds old minute-by-minute time records into days |
| `end-dates` | daily at 00:05 | applies `expired` to accounts past their last day |
| `attachments` | daily at 03:30 | deletes unsent attachments and half-done uploads |
| `records` | daily at 03:40 | deletes expired remembered sign-ins, invitations and held usernames |
| `backup` | daily at 04:00 | backs the board up and keeps the newest 7 (section 14) |

```
thea-admin job list
thea-admin job on|off <job>
thea-admin job at <job> daily at 03:15
thea-admin job run <job>
```

- `job list` shows when each runs next and how its last run went.
- `job at` takes `hourly at :05`, `daily at 03:15`, `weekly on Sunday at
  04:00` or `monthly on day 1 at 02:30` (days 1 to 28).
- Jobs run only inside the running board, never while it is stopped. A
  job that was due while the board was stopped runs once when it
  starts. Every run is in the activity log.
- `job run` asks the running board to run the job now, which it does
  within a minute. While the board is stopped, it's refused.
- `thea-conf` has a **Scheduled jobs** page with the same.
- **Add-ons' jobs** are listed after these, named `<add-on>.<job>`
  (`hello.report`), once the add-on has run. You can turn them off and
  change their times like the board's own. Removing the add-on removes
  its jobs.

## 18. Add-ons

Add-ons bring what the board doesn't have built in: games, forms,
things to show on screens. An add-on runs on the board's computer, in a
sandbox: it can't read your files, reach the network or run programs,
and it can do on the board only what you grant it. It never runs on a
member's computer.

```
thea-admin addon list
thea-admin addon install [--replace] <folder or .theaaddon file>
thea-admin addon show <name>
thea-admin addon grant <name>
thea-admin addon on|off <name>
thea-admin addon set <name> <setting> <value>
thea-admin addon remove <name>
```

- **install** checks the add-on and puts it in the board's `addons`
  folder. It says what the add-on asks to do, in words, such as "read
  members' credits, and give or take them (users.credits)". A new
  add-on is off, and nothing of it runs until you grant it.
- **grant** gives it everything it asks for: there is no granting half.
  Read the list first. Every add-on may keep its own notes, read the
  time and write to the logs without asking.
- **on** starts it on a running board within a second; **off** stops
  it. `addon list` says why one that is on isn't running, for example
  "It asks for users.credits, which the admin has not granted".
- **A new version** (a higher version number, by the same author)
  replaces the old one when you install it. Anything else with the same
  name, an older or the same version, or another author's add-on, is
  refused unless you add `--replace`. Another author's then starts
  afresh: switched off, with nothing granted and none of the old one's
  settings or notes (the board's or members'), and the old one stops at
  once. The board
  starts it when nobody has the add-on's window open. If it asks for
  more than the old version did, it waits for `addon grant` again, and
  the old version keeps running meanwhile.
- **Settings** are the add-on's own, listed by `addon show` (with a
  choice's choices). A changed setting, like a new version, starts the
  add-on again once nobody has its window open; until then `addon list`
  says it is waiting. A text setting is at most 2,000 characters.
- **Switching it off** (or removing it) closes members' open windows of
  it, and they are told. Pages showing its values or items are drawn
  again at once, without them.
- **Guests** can use any add-on a screen offers them, like members (an
  add-on gives them no credits: they have no account). To keep guests
  out of one, put its button inside a condition, as the starter main
  menu does for Settings:
  `If(when: "not session.guest", then: [Button(…)])`.
- An add-on that runs too long in one go, or uses more than 64 MB, is
  stopped and started again 30 seconds later; the activity log says
  so.
- **remove** deletes its files, its settings and everything it noted,
  for the board and for members.
- Everything an add-on does that you would want to know about (credits
  given, flags set, letters sent, starting and stopping) is in the
  activity log, under `addon` or `credit`. An add-on gives or takes at
  most 1,000,000 credits at a time, and never takes a balance below
  nothing.
- An add-on allowed to send members to screens (`screens.navigate`)
  can't send them to the sign-in screens, to `out_of_time` or to a shared
  part in `parts/`, moves only members who are signed in, and can move
  a member at most three times before the member does something.
- An add-on allowed to set flags (`users.flags`) sets only the flags it
  names, which `install` and `grant` list, and never `admin`.
- **Events**: an add-on that asks for `events` (listed with what it asks
  to do, like the others) hears what members do: sign in and out, join,
  upload, download, post (the forum and topic), get mail, talk in
  a chat room, have a flag changed or credits given. It never hears what
  a letter or a chat line says, or who sent a letter. It doesn't hear
  what add-ons or you do (a flag you set with `thea-admin` is not an
  event), only members' own actions.
- **A package** is at most 64 MB, and the board keeps only its
  `addon.toml`, its component, and its own pictures (`img/`) and sounds
  (`sound/`). Removing or installing an add-on
  checks the screens again, so a screen naming one that is gone shows
  its problem at once.
- **Jobs**: an add-on can bring scheduled jobs of its own (section 17).
- **The samples**: a new board comes with five add-ons installed but
  off. **trivia** is a game for everyone on at once (it asks for
  `ui`, `users.credits` and `notify`; settings `questions`, `seconds`
  and `prize`). **poll** is a poll you set with the settings `question`
  and `answers` (two to eight, with `|` between them); it asks for
  nothing. A new question starts a new poll. Grant and turn them on, and
  members who have the games corner on find both on the main menu's
  **Games corner** (the `games` screen). **tricks** (Five Tricks) is a
  card game for two to four with a pot of credits (it asks for `ui`,
  `users.credits` and `notify`; settings `stake`, 0 to play for fun and
  let guests play, and `seconds` a trick). **daily_code** (Daily Code)
  is a four-digit lock with a new code every day, with streaks and
  scores (it asks for `ui`; its job `daily_code.new_day` runs at
  midnight). Neither has a button on the starter screens: add one with
  `Plugin(name: "tricks")` or `Plugin(name: "daily_code")`, on the
  `games` screen for instance. **greeter** has no window: it welcomes
  each new member with a letter, credits (setting `bonus`) and the flag
  `greeted`, tells everyone on, and says welcome back to a member away
  longer than `welcome_back_days` (it asks for `events`, `mail.send`,
  `users.credits`, `users.flags` and `notify`).
- Writing your own: `guides/addons.md`.
- `thea-conf` has an **Add-ons** page with the same.

## 19. The screen builder

The screen builder (`thea-build`, **TheaBBS Screen Builder** in the
menu, or **Screen builder** and **Edit** in thea-conf) makes and changes
the board's screens in a window, on the picture itself, as members will
see them. It opens the board thea-conf had last, or the one you name:
`thea-build ~/myboard`, or `thea-build ~/myboard main` to start on one
screen. On the left are the board's screens (a draft says so) and the
toolbox; in the middle the screen; on the right its **Items** and
**Files**, and **Selected** below them. The board can be running or
stopped while you work.

One builder is open per board: starting it again (or pressing **Edit**
in thea-conf) brings the open one forward, on the screen asked for.
The builder keeps an eye on the board folder while it is open. A
screen changed by hand, made or deleted shows at once, and so does a
draft the board published at its set time.

Its buttons are small squares with an icon and no words; rest the
pointer on one for its name (the **bold** names below), what it does and
its keyboard shortcut. **As** and the zoom button also show their
current value beside the icon. Boxes that ask first keep their words.

### Selecting, moving and sizing

- Click an item to select it; Ctrl+click or Shift+click adds or
  takes away; drag on the background for a rubber band; Ctrl+A
  selects all; Tab and Shift+Tab step through them (faded items
  too; sounds and includes have no place to step to); Esc clears.
  The same goes in the **Items** list. Several selected keep the
  order you picked them in: **Same size as the first** takes the
  first one's size. A line is drawn the way you drag it.
- Drag to move, and the eight grab handles to resize (Shift keeps
  the shape, Alt resizes round the middle). Things snap to the grid
  and line up with other items, the middle of the canvas and your
  guides, with a magenta line to show it; hold Ctrl to place freely.
- The arrow keys nudge by one, Shift+arrow by the grid. Delete
  removes.
- Drag a guide out of a ruler; drag it back onto the ruler to
  remove it. The **Grid** menu shows or hides the grid, sets its
  size and what snaps.
- Ctrl+wheel, Ctrl+0 (fit) and Ctrl+1 (100 %) zoom, and the zoom
  button shows how far; the middle button pans, or hold space and
  drag. The rulers stay in view as you scroll.
- A line, polygon, curve or arc selected alone has round handles on
  its points: drag one to move it. Double-click a point to take it
  out, or the edge of a line or polygon to add one.
- While you move or resize, pink lines show how far it is from the
  nearest thing on each side.

### Making things

- **The toolbox** (under the screens) makes new things: text,
  pictures, videos, cards, buttons (raised, flat, picture, hotspot), fields
  members fill in, and shapes. Choose a tool and drag out a box on
  the canvas, click for its usual size, or drag the tool onto the
  canvas. New text opens for typing at once; double-click any text
  or button caption to change it (Enter keeps it, Esc doesn't).
  **Sound**, **Include** (another screen's items, such as a footer)
  and **Condition** (the selected items shown only when something is
  true, such as `user.approved`) work at once.
- The toolbox buttons are pictures; rest the pointer on one for its
  name and what it does.
- **Pictures and sounds**: drop them on the canvas from the file
  manager, drag a picture straight from a web page (Firefox, Brave,
  Chrome and the like; the builder fetches it, which takes a moment, and
  names it after its address), or use the **Files** tab beside **Items**, which lists the
  screen's pictures and sounds, how often each is used, and can add,
  put on screen, replace, and remove those nothing uses. They travel
  inside the screen, and land on the grid. A picture goes in as it is,
  with any **camera notes** in it (where and when a photo was taken):
  members get them with the screen. For a photo, save a copy without
  them first (most photo editors have "export" or "remove location";
  `exiftool -all= photo.jpg` does it too). Each is looked at first: a
  file that isn't really a picture or a sound is refused, and so is a
  web page dragged in place of a picture (open the picture on its own
  and drag it from there). A picture from the web belongs to whoever
  made it: use ones you may. (A screen's
  own fonts aren't drawn yet, so fonts are refused too; choose one of
  the faces under **Typeface**.) A sound put on the screen plays
  while the screen is shown; tick **Over and over** for music that
  loops. A button step **Play a sound** plays one once. Members who
  turned sounds off hear neither.
- **Animated pictures** (GIF, PNG and WebP) play on members' screens.
  A picture's **Animation** setting, under **Selected**, says when:
  **Plays all the time**, or **Plays with the pointer on it** (its
  first frame until then), so a screen full of them needn't all move
  at once. The builder's canvas shows their first frame while you
  work; **Play** shows them moving.
- **Add-on boxes**: choose **Add-on box** in the toolbox, drag out its
  box, and type the add-on's name under **Add-on** (`daily_code`); its
  window runs there, live, for members on the screen. **Add-on's
  words** are handed to it as a `Plugin` button's would be.
- **Videos** don't travel inside the screen: they stay in one of the
  board's file libraries and stream from there when a member plays
  them, so a long one costs the screen nothing. Choose **Video** in
  the toolbox and drag out its box; then, in the item's fields, type
  the video under **Video** as the library's short name, a slash and
  the file's name (`skies/drifting-clouds.mp4`), and choose a
  **Poster**: the picture shown until it plays (without one, a dark
  box with a play sign). **Plays by itself**, **Over and over**,
  **Sound off at first** and **Play bar** (play, pause, seek and
  sound along its bottom) are ticks. Only members who may see that
  library can play it, and it counts against their streaming
  allowance, as in Files; everyone else sees the poster.

### Arranging and changing

- **Arrange** (in the header, or right-click on the canvas) cuts,
  copies, pastes and duplicates (Ctrl+X, Ctrl+C, Ctrl+V, Ctrl+D),
  lines items up by an edge or the middle (one item lines up with
  the canvas), spreads three or more evenly, makes them the same
  size as the first one selected, centers them on the canvas, moves
  them over or under others (Ctrl+] and Ctrl+[, with Shift for all
  the way), and puts them in a condition (Ctrl+G). Copy on one
  screen and paste on another: pictures and sounds come along.
- **Selected** (under Items) shows the settings of what you
  selected, ready to change: place and size, words, colors (type a
  name such as `gold` or `#ffcc00`, or pick from the swatch), fonts,
  pictures and icons from the screen's files (or **Add…** a new
  one), what a button does, and conditions, checked as you type, with a short
  note in red when something isn't right. Rest the pointer on a
  name for what it means. Select several items to change what they
  share at once; settings that differ say "(they differ)". **As
  screen format** shows the item as written in the screen file, for
  the few things the fields don't cover, such as a text's shadow
  (`shadow: Some(Shadow(depth: 3, color: "black"))`) or its words in
  other languages (Ctrl+Enter or **Apply** keeps it).
  Each change is one step for undo, however many times you clicked
  the same arrows. Click the canvas, or the gray around it, to give
  the keys back to the screen.
- **What it does** (for a button or hotspot) is easiest with
  **Choose…** beside it. It lists the steps the button takes, in
  plain words ("Opens the screen games"); **Add a step…** shows
  every kind of step under headings (going places, telling and
  asking, flags, the board's windows, files, credits, add-ons and
  forms), and once you choose one it asks only for what that step
  needs, with the board's own screens, flags, forums, chat rooms,
  libraries, documents, add-ons, sounds and templates in a list
  beside each box. **It will:** says what the step does before you
  press OK. **Ask yes or no first** and **Only if…** take steps of
  their own for each answer. The box itself still takes the steps
  typed as screen format, one a line, such as `Goto("games")` or
  `Back`; a step with more than one part names them:
  `Document(name: "rules", title: "House rules")`. (**Look when pointed at** and **Look when pressed** are
  how the button looks, not what it does.)
- Other fields that take screen format have a **Choose…** of their
  own. The two looks offer lighter, darker, a line round it or a
  wash of color (with a color picker). **Kind of field** offers a line
  of text, several lines, a password, a number (smallest and
  largest), a check box or a choice from a list (one choice a line).
  **Shown when**, for a condition group, builds the condition from
  tests: one of the member's flags, a fact (such as "the member is
  approved" or "there is new mail") or a value compared (such as
  "the member's visits is over 10"), all of which must hold or any
  one. **Reads:** says the condition in words, under the screen
  format it makes. A condition joined both ways, or with brackets, is
  more than the helper shows: type it in the box instead.
- With nothing selected, the screen's **Menu bar** and **Timers**
  have a **Choose…** too. The menu bar shows as an indented list:
  each menu, its items (with what they do in words), lines and
  submenus, and **only when** groups with their **Otherwise:**.
  A click chooses a row; a double-click (or **Change…**) changes it.
  Choose a menu and **Add an item…** to put one at its end, or
  choose an item to add after it; **Add a menu…** with a menu (or
  nothing) chosen adds one to the bar. An item has its words, a tip
  and its steps, chosen as for a button. Each timer is a number of
  seconds and the steps it takes then, such as "After 5 seconds:
  opens the screen welcome".
- **Items** lists everything in drawing order (lower in the list is
  drawn on top). Drag a row to a new place, or onto a condition
  group's **then** or **else** (an empty one says "empty: drag items
  here"), to put it inside; select several and
  drag one of them to move them all. The arrow on a group folds it
  away. The eye hides an item on the builder's canvas so you can get
  at what's under it, and the lock keeps clicks, dragging, the
  arrow keys, Ctrl+A and Delete (and Cut) off it; you can still pick
  it in **Items** to change its settings. Members see both as usual,
  and the builder remembers them. **List what's on top first** (in **Arrange**)
  turns the list round.
- With nothing selected, **Selected** shows the screen's own
  settings: its title, canvas size, background color or picture,
  the margin color round a canvas of another shape (left unset, a
  picture background carries its own edge colors out into the
  margins), how members'
  terminals keep it, the wipe it arrives with and how long that
  takes, and its menu bar and timers as screen format.
- The **history** button (the clock beside undo and redo) lists
  every change since you opened the screen; click one to go back
  to it, or forward again.
- The docks resize: drag the bar between Screens and the toolbox up
  or down, and the bars beside the canvas left or right for a bigger
  canvas or wider docks (the same for Items over Selected). The
  builder remembers them, and the window's size, for next time.

### Snap boxes and layouts

- **Snap boxes** (the dashed-square tool beside the pointer) are
  orange boxes you draw on the canvas for things to drop into. A
  button, picture or text dragged or drawn over one snaps into it,
  filling the cell under it. Split a box with **Across** and **Down**:
  it fills row by row, so a box one across makes four buttons dropped
  one after another a tidy column, and two across makes two rows of
  two.
  Double-click a box's tab for its settings: its name, what it holds
  (anything, buttons, pictures or text), Across, Down, gap,
  padding, and whether pictures keep their shape (and where they
  sit) or fill the cell. Click the tab to choose the box: drag the
  tab to move it with everything in it, drag its handles to resize
  (each item in a cell stays in its cell, a hotspot over it too;
  split differently, the cells in use fill up again in order), Delete
  removes the box but not what's in it. Hold Ctrl while dragging to
  keep an item out of a box: it stays where you put it when the box
  is resized. A box whose cells are all full takes nothing more:
  something dropped on it stays where you dropped it, and the builder
  says so. A
  hotspot is the one thing that may share a cell: dropped on a
  picture (or anything) already in a cell, it covers it exactly; drawn
  or dropped all inside it, say over one part of a map, it stays as it
  is. Members never see snap boxes.
- **Layouts**: **Save as layout…** keeps the screen (background,
  boxes and everything on it) in `screen-layouts/` in the board
  folder. **New screen…** can start from one of yours or from those
  that come with TheaBBS (Menu, Gallery, Form, Welcome); then drop
  your buttons and pictures into the boxes. Layouts are single
  files, so you can copy them to another board.

### Drafts and publishing

Your changes go to a **draft** members don't see (in
`screen-drafts/` in the board folder), saved by themselves as you
work and when you close it. Ctrl+S saves it at once. Ctrl+Z and
Ctrl+Shift+Z undo and redo every change, those in the **Files** tab
too (adding, replacing and removing a file), but not hiding, locking
or folding items.

If the published screen is changed by hand while you have a draft of
it, the builder says so, and **Publish** asks before replacing it. A
screen published over is always kept in **Versions published…**, hand
changes included. A screen whose file is damaged can't be opened, but
the builder offers its last version published, as a draft.

- **Publish** (top right, or Ctrl+Shift+P) checks the draft against
  the board first. If it finds problems, such as a button going to a
  screen that doesn't exist, it lists them: fix them, or choose
  **Publish anyway**. A screen with buttons, fields or pictures a
  screen reader can't speak isn't published at all until they have
  words (below). Publishing puts the screen in place in one step, and
  members see it at once.
- **Versions published…** (in the menu beside Publish) lists the
  last 20 versions of the screen, each with when it was published and
  what changed, and shows a picture of each. **Put it back as a
  draft** opens an old one as your draft, to look over and publish
  again. The versions are kept in `screen-history/` in the board
  folder.
- **Publish at a set time…** publishes the draft at a time you pick
  (in this computer's time), as the draft is then: you can go on
  working on it till then. The board does it within about 15 seconds
  of that minute, and only while it's open; if it's closed then, it
  publishes the screen when it next opens. It checks the draft then as
  **Publish** does, but nobody is there to say **Publish anyway**: a
  draft with something a screen reader can't speak, or with any problem
  the board finds, isn't published; it stays a draft, the set time goes,
  and the activity log and the builder say why. Setting the time lists
  the problems the board finds now, and saving a draft with a time set
  warns while any are left. The
  title under the window's name shows the time set; **Cancel the set
  time** keeps it a draft.
- **Throw the draft away…** goes back to the published screen (a
  screen never published is deleted).
- **Delete the screen…** takes the open screen off the board. It asks
  first, and names the screens whose buttons, menus or timers lead to
  it: they would lead nowhere until you change them. The screens the
  board can't do without can't be deleted: the home screen, the ones
  shown before signing in (`sign_in`, `new_member`, `totp`,
  `totp_setup`, `change_password`), `welcome`, `out_of_time`,
  `missing` and `error`. Change those instead. The published versions
  stay in `screen-history/`: to put a deleted screen back, make a new
  screen with the same name, then **Versions published…** → **Put it
  back as a draft**, and publish it.
- The activity log (kind **screen**) records each publish, put back,
  set time and deletion.

### Seeing it as members will

- **See it as** (the **As** button, showing who) draws the screen as someone
  sees it: nobody in particular, a visitor, a member of each of your
  templates, a member you name, or the admin. Their flags and the
  board's settings decide the screen's conditions. What they don't
  see is drawn faded, and you can still click it to change it (the
  menu's **Show what they don't see, faded** leaves it out instead).
- **Try it** shows the screen as that person sees it, with none of
  the builder's own marks (grid, snap boxes, guides, rulers, the
  faded items and the ones you hid), with its placeholders filled in:
  the person's username and details, the board's name, and believable
  samples for the rest (the date, the minutes on, the number of
  members). While you build, placeholders show as written, such as
  `{user.username}`. Try it makes the buttons work as
  they would for them:
  they go to other screens (the builder opens them, your drafts
  included), go back, and set flags, which change what shows.
  What only the board can do, such as opening mail or going forward
  again, is described at
  the bottom of the window. Esc, or Try it again, goes back to
  building.
- **Where buttons overlap**, the one **earlier** in the Items list
  (drawn under the other) takes the click, on the board and in Try it,
  even where the later one covers it. So a hotspot laid over a button
  or picture button takes the click only once it is under it in the
  list: select it and **Send to back** (Ctrl+Shift+[), or drag its
  row up in **Items**. A hotspot dropped into a snap box cell that
  already holds a button needs the same.

### For screen readers and the keyboard

- **For screen readers.** Every button and field needs words a
  screen reader can say: a button's caption does, and a picture
  button, hotspot or icon-only button needs **Said by screen
  readers** filled in (a tip isn't enough); so does a field. Every
  picture needs **Said by screen readers** saying what it shows, or
  the tick **Only decoration** if it shows nothing a member needs.
  The builder won't publish a screen until it has them, and the board
  won't at a set time either: **Screen
  reader check…** (in the menu beside Publish) lists what's missing,
  **Select** picks each one so you can fill it in, a picture has
  **Only decoration**, and a button with a tip has **Use its tip**.
  The window checks again as you change the screen, and follows the
  screen you open. It also lists text that is hard to read against
  what's under it, as a warning. Hotspots, which members can't see,
  have a faint dashed outline in the builder.
- **Tab order.** Arrange → **Set the Tab order** shows the order Tab
  goes through the buttons and fields, as numbers. Click them in the
  order you want; those you don't click come after, in list order.
  Esc when done. **Clear the Tab order** goes back to list order.
