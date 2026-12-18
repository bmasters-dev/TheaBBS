# Calling a TheaBBS board: the terminal guide

This guide is for members: the people who use a board. It covers
`thea-term`, the program you connect with, as of milestone M11.
Board screens differ from board to board. This guide describes the
**starter board** every new board begins with, so your board's menus may
look different.

**Buttons show icons.** The terminal's own windows (Files, Mail, Forums, the editor and the rest) have buttons are small squares with an icon and no
words. Rest the pointer on one to see its name and what it does: the
names in **bold** in this guide are those names. Screen readers say them
too. Boxes that ask before something hard to undo keep their words, with
an icon beside each.

## 1. Getting the terminal

On Debian 13 (a 64-bit PC), download `theabbs-terminal_X_amd64.deb`
from the [latest release](https://github.com/bmasters-dev/TheaBBS/releases/latest)
(under **Assets**), and install it from a terminal in your Downloads
folder:

```
sudo apt install ./theabbs-terminal_0.11.0_amd64.deb
```

You get `thea-term`, the screen viewer `thea-view`, and **TheaBBS
Terminal** in your menu. For a newer version, choose **Help → Check for
updates…**: it asks GitHub (only then) whether one is out and shows
what's new; **Update** downloads it, checks it, and installs it, asking
for your computer's password; then **Reopen now** starts the new
version (ending a visit, if you're on a board). Or download its `.deb`
and install it the same way as the first. Videos play once the GStreamer plugins are
installed, which a Debian desktop normally has.

On other systems, ask your admin for the `thea-term` program, or build it
from the TheaBBS source with `cargo build --release` (it ends up in
`target/release/thea-term`). Videos play through GStreamer: on Debian,
install `gstreamer1.0-plugins-base`, `gstreamer1.0-plugins-good` and
`gstreamer1.0-libav` (building also needs `libgstreamer1.0-dev` and
`libgstreamer-plugins-base1.0-dev`). Without the plugins everything else
works, and a video offers Download instead.

Start it with:

```
thea-term                  # opens your list of boards
thea-term board.example    # calls a board at once (port 28800)
thea-term board.example:4000
```

Calling an address this way also adds it to your board list, named after
the address; you can rename it there.

## 2. Your list of boards

The terminal opens on your **board list**.

- **Add a board**: give it a **Name** (anything you like), an
  **Address** (`host` or `host:port`, as your admin gave it) and any
  **Notes**. Then **Save**.
- **Connect** calls the board. **Edit** changes its entry.
  **Remove** asks again before it removes the board.
- **Export…** saves your list in a `.theaboards` file to give a friend:
  the names and addresses only, never your sign-ins or the boards' keys.
  **Import…** adds the boards from such a file that aren't on your list
  yet.
- **Someone else** shows once this computer remembers your sign-in
  (section 3). It calls without it, so another member at the same
  computer can sign in; your remembered sign-in stays for next time.
- The **Key** column shows the start of the board's key (point at it to
  see the whole key). The terminal learns the key
  the first time it connects and checks it on every visit after that. If
  you want to be sure you reached the real board, compare the key with
  the one your admin published.
- A board with a certificate for its name (as websites have) shows
  **checked by name** there instead: the terminal checks it the usual
  way on every visit, so the board can renew it without a warning. If
  such a board ever can't show a valid one, the terminal doesn't
  connect, and says why. The terminal trusts the authorities your
  computer trusts. This works only when you dial the name the board's
  certificate is for: dial it by IP address, or by another name, and
  the terminal remembers its key instead, so a renewal with a new key
  then brings the red warning below.
- If a board ever shows a different key, you get a red warning,
  **"this board's key has changed"**, even when the new key comes with a
  certificate for the board's name. Someone may be pretending to be
  the board, and nothing is sent until you choose. Choose **Don't
  connect**, unless the admin told you the key changed and the new key
  matches the one they gave you. In that case, choose **Trust the new
  key**; a board that moved to a certificate for its name is checked by
  name from then on.

If the line drops during a visit, the terminal offers **Connect again**, or
**Back to the board list**. A visit that comes back within about a minute
carries on where it was, windows and all. Later, or after the board has
restarted, you are back at the sign-in screen: the windows of the old visit
close, and you sign in again.

## 3. Signing in and joining

- **Sign in** with your **username** (your name on the board) and your
  password. **Tab** moves from field to field, and **Enter** in a field
  logs you in. The board's fields are simple: you type at the end and
  **Backspace** takes back the last letter; **Ctrl+A** selects the whole
  field, so what you type next replaces it. Tick **Remember this computer** if this computer is yours
  alone: next time it logs you in without asking. You can be signed in
  on two computers at once.
- After **five wrong passwords** in a row, the board asks you to wait
  15 minutes before trying that username again from this computer
  ("Too many tries"). It doesn't stop you from your other computers, and
  the admin can lift it at once.
- **New member** opens the joining form: a username, a password twice, and
  optionally your real name and an invitation code (some boards need one).
  The house rules are on the right; tick **I agree to the house rules**
  to join.
  - A **username** has 2 to 24 characters: it starts with a letter, and
    may have the letters A to Z (without accents), digits, spaces, `_`,
    `-` and `.`. Names that would pass for the board itself (`Board`,
    `The admin`, `Guest 2`, the board's name…) are kept for it. Case doesn't
    matter when you sign in (`ann` is `Ann`), and nobody else can take a
    username that differs from yours only in case.
  - A **password** has at least 10 characters. A few words make a good
    one.
  - Your real name, and later **Where you are** and **A line about you**,
    are kept as plain text: marks that turn text around and characters
    that can't be seen are taken out.
  - If the board turns the form down for something else (a username
    already taken, say), your passwords stay filled in; if the passwords
    were the problem, type them again.
- On most boards, a new account is **waiting for the admin's approval**.
  You can look around, read and post in the forums. Files, Mail and Chat
  show as closed ("after approval") until the admin approves you, and they
  open at once, without signing in again, with a notice that you were
  approved. Meanwhile **F5 Chat with admin**
  lets you leave the admin a message.
- Some boards let you **visit as a guest**, without an account: choose
  **Visit as a guest** (a username or password typed in is not used).
  Guests can read but not write: **Mail** and **Chat** are gray for them
  ("for members"), and so is the bottom bar's **F3 Mail**. Their **F5 Chat with admin** leaves the admin a message.
- If the admin has reset your password, the board asks you to choose a
  new one when you sign in.

**Two-step sign-in.** With two-step sign-in, the board asks for a six-digit
code from an app on your phone after your password. Any authenticator
app that reads a QR code works (Aegis, FreeOTP, Google Authenticator,
1Password and others). Turn it on in **Settings → Turn two-step on**: scan
the QR code, then type a code to prove it works. Some boards require it,
and take you to set it up when you sign in. If you lose your phone, ask
the admin to turn it off for you: you can't turn it off yourself.
**Remember this computer** also skips the code on that computer. Choosing
**Sign out** on the set-up screen makes the board forget that computer.

## 4. Finding your way around

- The **main menu** has eight tiles. Click one, or press its key (the
  tile's tip shows it): **F** Forums, **I** Files, **M** Mail, **C** Chat,
  **W** Who's online, **R** House rules, **N** News (the admin's
  announcements) and **S** Sign out.
  Forums and Files say how many messages and files are new for you.
- On other screens a button's underlined letter is its key. Where a
  screen has boxes to type in (sign-in, Settings), it is **Alt** and the
  letter, so typing that misses a box presses nothing.
- Animated pictures on a board's screens play; some play only while the
  pointer is over them (the admin says which). If your desktop has
  animations turned off (in GNOME, Accessibility → Reduce Animation),
  they stay still.
- The bar along the bottom: **Back** (Backspace), **F2 Main menu**,
  **F3 Mail**, **F4 Who's online**, **F5 Chat with admin** and **F10 Sign out**.
- The menu bar at the top:
  - **Terminal → Disconnect** hangs up. **Terminal → Play sounds**
    turns the boards' sounds on or off (on at first); the terminal
    remembers it, and you can set it before you connect.
  - **Go → Back, Forward, Home** (Alt+Left, Alt+Right, Alt+Home) move
    between screens like a web browser. **Go → Bookmark this screen**
    (Ctrl+D) and **Go → Bookmarks** (Ctrl+B) are below them.
  - **Terminal → Bookmarks sidebar** chooses where the bookmarks sit (see
    Bookmarks, below).
  - **Window → Full screen** (F11) gives the whole display to the board's
    screen, with no menu bar and no status bar; F11 again brings them back.
    On a wide (16:9) display the screen then fills it edge to edge.
  - **Window** also lists the windows you have open ("No windows open" when
    there are none), and has **Bring all to
    the front**, **Keys and safety numbers** (section 11) and **Try the
    editor** (section 14).
  - **Board** is the board's own menu: Main menu, Back, Forums, Files,
    Mail, Chat, Who's online, Settings and Sign out. House rules and
    News are on the main menu only, and so is its **Admin** button
    (the admin's notes), for those who may use it.
- The **status bar** at the very bottom shows the board, your username, the
  screen you're on, the last notice, **Do not disturb**, whether your keys
  for private messages are ready, and **N new letters**.
- Forums, files, mail, chats, search and documents open in **windows of their own**. You
  can move them, resize them and keep several open at once. The terminal
  remembers their sizes.
- **Notices** (a chat request, new mail, a forum message to you, a word from the
  admin, the time left) pop up in the top corner of every window, so you
  see them while you write in one, and stay in the status bar. Click
  one to put it away.
- Members the admin has given admin powers also have an **Admin** menu
  at the top; the admin guide describes it.
- **Add-ons** are extras a board adds: games, polls, forms, and things
  shown on its screens. They run on the board, never on your computer.
  A button for one may open it in a **window of its own**, titled with
  its name; on the starter board that is the **Games corner** (section
  15). Several members can have the same add-on open at once and see
  each other's moves. Close its window like any other. Pressing a button
  for one that is switched off says "That is not running on this board
  just now." If the admin switches it off while its window is open, the
  window closes with a notice saying so; if it stops working, the window
  closes with "… stopped working. Please try again in a minute." Notices
  from an add-on start with its name ("Trivia: Bob won …"), and when one
  gives or takes credits you get a notice with the reason. Add-on windows need this
  version of the terminal or later; an older one is told to update.
  Some screens run an add-on right on the screen, in a box. It closes
  when you leave that screen; to keep playing while you go elsewhere,
  press the small window button in its top right corner, and it moves
  into a window of its own. It goes back into its box the next time
  you come to that screen. Add-on windows are separate windows on your
  desktop, so you can move a game aside, or onto another monitor, and
  keep using the terminal; **Window** lists the open ones.

**Bookmarks.** Members (not guests) keep bookmarks on each board, in a
sidebar on the left of the main window. They are kept by the board, under
your account: they go when you sign out and come back when you sign in,
on any computer, and every board has its own.

- **What you can bookmark:** a screen (**Go → Bookmark this screen**,
  Ctrl+D, or the bookmark button at the top of the sidebar), and in their
  windows a forum, a topic, one forum message, a file library, a file, a
  document or a chat room: each has a **Bookmark** button (a page with a
  plus). The board names the bookmark after what it is; you can rename
  it. Letters in Mail are private and can't be bookmarked.
- **Using them:** click a bookmark to go there: a screen in the main
  window, the rest in their own windows, where you left them (a message's
  topic opens at the message). Something taken away, or no longer open
  to you, says so.
- **Categories:** **New category** (the folder button) makes one. Click a
  category's name to open or close it; several can be open at once.
  Bookmarks made outside a category go in **Unsorted**, which shows when
  it holds any. Drag a bookmark onto a category's name to put it there,
  or onto another bookmark to put it above or below it; drag a category
  onto another to change their order.
- **Right-click** a bookmark (or press the Menu key on it) for **Open**,
  **Rename…**, **Move to** and **Remove**; a category for **Rename…**,
  **Move up**, **Move down** and **Remove the category** (its bookmarks go
  to Unsorted).
- **Showing it:** **Go → Bookmarks** (Ctrl+B) shows or hides the sidebar,
  and so does the sidebar's own close button; the terminal remembers it.
  Full screen hides it. **Terminal → Bookmarks sidebar** chooses how it
  sits: **Beside the screen** (the screen shrinks to make room; the
  border between them can be dragged), **Over the screen** (the screen
  keeps its size and the sidebar covers its left part), or **Hidden until
  the pointer is at the left edge** (push the pointer against the
  window's left edge and the sidebar slides out; it slides away when the
  pointer leaves it, and Ctrl+B brings it out too).
- A board's new members may start with a few bookmarks its admin chose.
- Bookmarks need a board and terminal from TheaBBS 0.12 or later.

**Time on the board.** A board can limit how long you are on: per visit,
day, week, month or ever. The bar at the bottom of the starter screens
says how long you have been on and how long you have left. Notices tell
you when **5 minutes** and **1 minute** are left, and as you sign in if
you start with that little. When the time is up, you get a few minutes to finish
(two on the starter board: "Your time is up. You have 2 minutes to
finish."), then the **Out of time** screen, with **Sign out** and **Ask the
admin to chat**. Your other windows close, and nothing else opens. Two
minutes later the board hangs up, unless the admin took your chat request: a
chat with them goes on, and the visit ends a minute after it. Your time comes back
at the start of the next day, week or month, whichever ran out. On the
starter board the clock stops while you upload.

An account can also have a **last day**, for example a paid-up month on
a club board. What happens after it is up to the board: you may be put
back on what new members get, or be told at sign-in that the account has
ended.

## 5. News and house rules

**News** (the admin's announcements, in a window titled
**Announcements**) and **House rules** open as formatted documents in a
window: headings, bold, lists, pictures and links. Links to the web ask
before they open your browser. Pressing the button again brings the
open window to the front rather than opening another.

## 6. Forums

Open **Forums**, then a forum (on the starter board, **General
discussion**). The window shows the topics on the left and the open
topic on the right.

- The forum menu at the top left shows **(N new)** for messages you
  haven't read. **Next unread** jumps to the next one. **Mark all read**
  clears them. **Refresh** fetches the latest.
- A topic shows each message with **new** beside the ones you haven't
  seen. Tick **Replies under what they answer** to see replies as a
  tree, not in date order.
- **New topic**: a title, optionally **To** a member (it lands in their
  notices), and the message, written in the editor (section 14). Then
  **Send**.
- **Reply** answers the topic; **Quote** starts a reply with the message
  quoted. While you write a reply or change a message, the topic stays
  above the editor to read (drag the line between them to make either
  bigger); its buttons come back when you send or cancel.
- Your own messages have **Change** (for a while after posting,
  15 minutes on the starter board) and **Delete**.
- The Forums screen says how many messages are unread ("N unread
  messages waiting for you"), and counts down as you read them.

## 7. Files

Open **Files** (key **I**). The starter board's Files screen says how many
files there are, how many are new since your last visit, and how many you
can still download today. Its buttons: **Browse the libraries**, **Upload a
file**, **Search for a file** (section 8), **Transfers** and **Main menu**.

**The Files window.** Libraries are on the left, each with its number of
files and **N new**; opening a library counts its files as seen.
**New files** at the top lists what was added since you last looked, in
every library.

- **Details** lists the files: name, size, date, downloads, who sent it
  and what it is about (and, in **New files**, the library). Click a column heading to sort by it, and again to
  turn the order around. **Find** narrows the list to names and titles
  with what you type.
- **Thumbnails** shows the library as a gallery of small pictures; the
  slider makes them bigger or smaller. The terminal remembers your choice
  for each library. Files that aren't pictures show as a tile with their
  kind and name; a video shows a frame from it when the board could make
  one.
- Click a file to see its details: the description, who sent it, when,
  the size, how often it was downloaded, and for an archive (zip, tar)
  **What it holds**. **Download** adds it to your transfers.

**Viewing pictures and videos.** In the gallery, click a picture to see
it as large as the window allows. **←** and **→** go to the previous and
next picture, **F11** makes it full screen (and back), and **Esc** goes back
to the gallery. The board sends a large copy for viewing; **Download**
keeps the original.

**Videos on screens.** A board's screen can have a video in a box:
its poster shows until you click it, then it plays there. The bar
along its bottom plays and pauses, seeks (click the line) and turns
the sound off and on (the speaker). It streams from the board's files,
so it counts against your streaming allowance like a video in Files,
and one plays at a time. If the board says you can't watch it, the
status bar says why.

A video plays in the same viewer: **Space** (or **Play**/**Pause**)
starts and stops it, the bar below seeks, and **Sound** sets the
volume. It plays while the rest
arrives. It needs GStreamer (section 1); without it, the viewer says the
video can't be played here and offers **Download**.

**Music.** In the **Thumbnails** view, click a song to play it: the
queue then holds every song on show, starting from that one. In the
**Details** list a click opens the song's details; press **Play** there.
**Play all** plays every song on show, and **Add to queue** puts one
after those already queued. **Play** and **Play all** start a new queue
in place of the one there was. The music bar
along the bottom of the Files window shows the cover, the song's name and
who it is by, with previous, pause and next, a bar to seek and **Sound**
for the volume; **Queue** lists what will play (click one to play it,
**✕** to take it out). Music keeps playing while you use other windows,
until you close the Files window. It pauses while a video plays, and
plays on when you close the video.

**Ratings.** Pictures, videos and songs can be given 1 to 5 stars: click
the stars in the file's details, in the viewer's top row or in the music
bar. Click the same stars again to take your rating back. Each file shows
its rating and how many members rated it (in the **Rating** column, which
sorts, and under gallery tiles). Ratings are weighted by their stars, so a
1-star counts a fifth of a 5-star: a few low ratings can't drag down a
file most people like. You can't rate your own uploads, and guests see
ratings without giving them.

**Transfers.** Downloads and uploads go through the **Transfers** window,
in order, one download and one upload at a time (the two can run
together); you can keep using the board meanwhile, and keep adding files. Downloads go to your Downloads folder, in a folder named for
the board (the window says where). A file that is already there gets a
new name, such as `notes (2).txt`, and characters some systems refuse
in names (such as `"`) become `_`. **Cancel** stops one and takes it off
the list: what had arrived is thrown away (and still counts against your
allowance), so sending it again starts from the beginning. A transfer the
board refused shows why, with **Retry** to try again (say, once the admin
has given you more) and **Remove**; it waits for you, even at your next
visit. **Clear finished** tidies up. If the line drops, the queue is kept:
the next visit carries on from where it stopped. Unfinished downloads wait
in the same folder as hidden `.part` files. Sizes are counted in 1024s:
the terminal's MB is the settings' MiB.

**Uploads.** **Upload…** in a library (or **Upload a file** on the Files
screen) opens **Send a file**: choose the file, give it a title and a
description if you like (both are optional), then **Send**. A photo often carries notes from the camera or phone, such as
when and where it was taken. When the one you chose has some, **Leave out
the camera's notes** appears, ticked: the terminal sends a copy without
them (the picture itself is not changed) and your own file stays as it
is. Untick it to send them. Some boards keep the notes in every upload:
there the dialog warns you instead, and says so when the notes give a
place, so you can choose another photo. Pictures you download are the
files as sent, notes and all, when the uploader kept them. On the starter board, the
admin or a moderator looks at new files first: until then, only you and
they see yours. (Some libraries, or some members, the admin lets in
without a check: the Send a file dialog says so.) You get a letter from the board when it is approved, or
turned down (with the reason; a file turned down is deleted). A file the
board already has is refused, with where to find it. On some boards you
earn download allowance each time another member downloads your file.

**Moderators** (members the admin has made moderators) also see **Waiting
for approval** in the Files window. Click an upload to check it:
**Download**, **View** and **Play** cost nothing while it waits, and
**Looks like** names files on the board it resembles. Then choose
**Approve**, **Approve with bonus** (some MB of download allowance for
the uploader), or type a **Reason** and choose **Reject…**, then
**Reject** to confirm.

**Allowances.** A board can limit how much you download, stream and view
(per visit, day, week, month or ever). A download that would go past what
you have left is refused before it starts, and an interrupted download
costs only what arrived. Watching a video counts against streaming,
playing music against its own music allowance, and looking at pictures
against viewing, never against downloads; each is refused politely when
used up. A song is held to its allowance as a download is: one that would
go past what you have left doesn't start (the music bar says so), and
every time you play a song counts again, even the same song on the same
day.

Some boards also ask for uploads in return (a **ratio**, such as three
downloads for each of your approved uploads, after a free start), and
some let part of a day's, week's or month's unused downloads carry over
into the next.

**Credits.** A board can give you **credits**: points, not money. Some
files cost credits to download: the list shows the price beside the
file, and its details under **Price**. Viewing a picture or playing a
video costs nothing. The terminal asks first, for example
"sunset.png costs 5 credits to download (once: later downloads of it are
free). You have 20. Download it?", and nothing is spent if you say no or
don't have enough. Whoever uploaded a file never pays for it, and on some
boards they get a share of what others pay. A board's screens may also
offer things to buy with credits, such as a month of extra time; they ask
before spending anything.

**Guests** see the file lists only: no thumbnails, viewing, downloading or
uploading.

## 8. Search

**Search for a file** on the Files screen, or **Search the forums** on
the Forums screen, opens the **Search** window. Type
some words and press **Enter**. It finds files, forum messages, documents
and members: only what you may see. Every word must be there, and the last
may be the start of a word (`sun` finds "sunset"). Click a result to open
it: a file opens in its library, a forum message in its topic, scrolled to
the message and framed in yellow, and a document in its window. At most
50 of each kind come back: add a word to narrow the search.

**Members** are found by their username and by what they wrote about
themselves (section 15): where they are, their line and the board's
own profile fields. Each shows their picture, when they joined and
last visited, and those answers. Fields only the admin may see are not
shown to you, and not searched. Guests don't get members.

- **Write to …** starts a letter to them.
- **Report…** tells the admin something is wrong with that profile (a
  rude picture, say). Say what in the box (one line) and choose
  **Report**. The member isn't told who reported them. You can report a
  profile once. When enough members have, the board hides it until the
  admin has looked: you then see the username with "Hidden from members
  after reports", when they became a member and **Write to …**, and
  nothing else.

## 9. Chat rooms

Open **Chat**, then a room (the starter board has **the Lobby** and
**the Games room**). Everyone in the room is listed on the right.

- Type a line and press **Enter** (or **Send**).
- **/me** at the start makes an action: `/me waves` shows as
  "* Ann waves".
- **@username** mentions someone: they get a notice wherever they are on
  the board.
- Some rooms keep a log, and show the last lines when you come in. The
  room says so at the top right.
- Sending lines too quickly is refused: past the limit (on the starter
  board, 5 lines in 10 seconds) a line is not sent, and you are told
  "Slow down". Wait a moment and send it again.
- **/me** is the only command. Anything else starting with a slash, and
  "/me" with nothing after it, is not sent.

## 10. Who's online, chat requests and do not disturb

**Who's online** (F4, then **Show the list**) lists everyone on the board:
their connection number, username, what they're doing ("in the forums,
chatting") and how long they've been on. It updates by itself.

- **Invite** asks someone to chat privately. A private chat is sealed like
  mail, so both of you need your keys (section 11); the terminal tells you
  if either side has none yet. You can add a short **note**
  with the request first. The other member sees "Ann would like to chat with
  you" and can **Accept**, choose **Not now** or choose **Do not disturb**.
  You hear the answer as a notice. A chat request rings for a minute.
- **Accept** opens a private chat (section 13) on both sides.
- **F5 Chat with admin** rings the admin, if the board's chat hours allow.
  Otherwise it offers to take a message for the admin.
- **Do not disturb**, in the status bar, refuses chat requests until you turn it
  off or sign out. Others see "(do not disturb)" beside you.

## 11. Your keys for private messages

Mail and private chats are **sealed on your own computer**. Only the
people you write to can open them: not the board, not even the admin.
For this, the terminal makes **keys** for you on each board.

**The first time** you sign in, the terminal makes your keys and asks you
to choose a **key passphrase** (a few words, at least 12 characters). The passphrase locks a
backup copy of your keys that the board keeps, so you can read your mail
on another computer. The board never sees the passphrase, and nobody can
reset it. Leave **Also make a recovery code** ticked: the terminal then
shows a **recovery code** once, which also opens the backup. Write it
down or print it, and keep it somewhere safe.

**On later visits:**

- On a computer with a system keyring (most Linux desktops, Windows), the
  keys open by themselves.
- Without a keyring, the terminal asks for your key passphrase once per
  visit (**Unlock**). **Later** skips it. You can still use the board, but
  you can't read or send private messages until you unlock: **Window →
  Keys and safety numbers → Unlock my keys** brings the question back
  (or **Set up my keys**, if you chose **Not now** the first time).
- **I forgot it** lets you use the recovery code instead, and then choose
  a new passphrase.

**On another computer**, the terminal says **"Bring your keys to this
computer"**. Type your key passphrase (or recovery code) and choose
**Restore**. With the recovery code, you then choose a new key passphrase
(and get a new code), as with **I forgot it**. Back on your first
computer, the new passphrase unlocks too: the terminal finds it works for
the board's backup and locks that computer's copy with it. **Make new keys** starts over instead, at once and without
asking again. Old letters can then no longer be opened, and the people
you write to are warned that your keys changed.

**"The board has other keys for you"** means you made new keys on
another computer. **Restore from the backup** brings those here (type the
passphrase you chose there). **Keep this computer's keys** makes this
computer's keys the ones others write to, and the other computer's stop
working for new mail. **Later** decides nothing for now.

**"Keys from before on this computer"** means this computer has keys
for your username on this board, but the board has none for your account:
usually a new account with a username used before. **Make new keys** puts
the old file aside (renamed, beside the new one) and starts fresh; **Use
the old keys** sends them to the board if they really are yours.

**Window → Keys and safety numbers** shows the state of your keys, and
offers **Change the key passphrase** (or **Back up my keys**, if the board
has no backup yet). Changing it asks for the passphrase you have now
first, so nobody at your computer while you're away can change it. A
new passphrase replaces the old one both on this computer and in the
board's backup. It also replaces the recovery code:
the old code stops working, and with **Also make a recovery code**
unticked you are left with no code at all.
It also shows **safety numbers**: type someone's username and choose
**Show**. If you and they see the same number (compare by phone or in
person), nobody is in the middle of your private messages.

If someone's keys change, the terminal warns you (**"A contact's keys
changed"**). Usually they've simply moved to a new computer. Ask them,
compare safety numbers, and then choose **Accept their new keys**. Until
then, the terminal won't send them anything private.

## 12. Mail

**F3 Mail** (or the Mail tile), then **Open my mail**. On the starter
board, **Write to the admin** starts a letter to the admin.

- **Inbox**, **Sent** and **Archive** are your folders. Search finds
  letters in the open folder by their words, which the terminal checks on
  your computer.
- Click a letter to read it. Under the subject, the terminal says who
  signed it: **"Signed by Bob."** A red warning means the signature isn't
  from the keys the terminal knows for that person. Read
  section 11 before you trust it.
- **Reply**, **Reply to all** and **Forward** start a new letter with the
  original quoted (Forward leaves attachments behind: save them and
  attach them again). **Archive** moves a letter out of the inbox.
  **Delete** asks first. Deleting changes only your copy.
- **Write**: **To** takes usernames separated by commas. Then a
  **Subject**, and the letter in the editor (section 14). **Send** seals it
  for each person and sends it.
- You can only write to members who have keys. A new member gets keys at
  their first visit.
- Letters from the board itself are marked as system mail.
- New mail shows as a notice and as **N new letters** in the status bar.
  The welcome screen has **You have mail!**.
- **Attach…** adds files to a letter (or type a file's path and choose
  **Add**); **Remove** takes one off. On **Send**, each file is sealed on
  your computer, sent up, and then the letter goes: the window says how far
  it has got. The board keeps only the sealed files.
- A letter's attachments are listed under it, with **Save**: the file goes
  through your transfers, is unsealed on arrival and lands in your
  Downloads folder. Saving attachments doesn't use your download
  allowance.
- The starter board allows up to 20 people per letter, 50 letters a day,
  and 10 attachments of 25 MiB together.

## 13. Private chat

When a chat request is accepted, both members get a **"Private chat with …"**
window. It says **Connecting…** and then **Connected. Only you and Ann
can read this chat**. Lines are sealed on your computer; the board only
passes them along and keeps nothing.

- Type and press **Enter**. **/me** works here too.
- When the other member closes the window or hangs up, you see
  "Ann left the chat."
- **History** stays only on your computer, sealed with your keys. It
  comes back the next time you chat with the same person.
- If the window says the secure connection couldn't be made, someone
  may be in the middle. Compare safety numbers (section 11) before trying
  again. A chat also won't start while the other person's keys show as
  changed.

## 14. The editor and spelling

Forum messages and letters are written in the same editor. Try it
without posting anything from **Window → Try the editor**.

- **Text**: B (Ctrl+B), *I* (Ctrl+I), U (Ctrl+U), S (strike through),
  **Color**, **Highlight**, **Font** and **Size**.
- **Paragraphs**: **• List**, **1. List**, **Outdent** (Shift+Tab) and
  **Indent** (Tab), **Quote**, and the paragraph menu at the end of the
  row (Paragraph, Title, Heading, Subheading or Code: it shows what the
  paragraph is now).
- **Line up**: **Left / Center / Right / Justify**.
- **Link** (Ctrl+K), **Picture** (from the board's own pictures),
  **Table** and **Line** (a line across the page).
- **Undo** (Ctrl+Z) and **Redo** (Ctrl+Y).
- **As readers see it** shows the message as it will look.
- **Spelling**: misspelled words are underlined in red. Right-click one
  for suggestions, **Add "word" to my dictionary** or **Ignore in this
  message**. **Which spelling** chooses **American** (the default),
  **British** or **Either**. The chat line is checked too.

## 15. Settings

**Settings** (bottom left of the main menu, key **E**) has four panels
on the starter board:

- **Games**: the games corner on or off. On, the main menu has a
  **Games corner** button (key **G**): **Play trivia** opens the game in
  a window of its own, where everyone with it open plays together
  (anyone presses **Start a game**; answer with **A** to **D**), and the
  board's poll is beside it: pick an answer and press **Vote**, and the
  results show as bars. If the admin hasn't switched them on, the
  trivia box says it isn't running (with no **Play trivia** button) and
  the poll shows nothing.
- **Two-step sign-in** (section 3).
- **About you**: **Where you are** (a town, a state or a country, at
  most 40 characters) and **A line about you** (at most 160). **Save**
  keeps them. Other members see them when they find you in Search.
  **More about you…** opens the **About you** window:
  - **Your picture**: **Choose a picture…** takes any photo or drawing
    (PNG, JPEG, GIF, WebP or BMP). The board makes a square of its middle
    and keeps nothing else of the file, camera notes and all. It shows at
    once. **Remove the picture** takes it away.
  - Where you are and your line again, then the fields your admin added
    (a birthday, your first computer, a paragraph about you…). All are
    optional; a list or yes-or-no left at "(not said)" says nothing.
    Fields marked **admin only** are seen by you and the admin alone.
  - **Save** keeps everything at once. If one answer isn't right (a date
    that doesn't exist, say), nothing is saved and the window says which.
  - If members reported your profile and the board hid it, a red line at
    the top says so. Other members don't see it until the admin has
    looked.
- **Your sign-in**: **Change your password** asks for the one you use now,
  then the new one twice. Other computers that remember you must sign in
  again; this one carries on. Below, the **computers that remember you**,
  newest first, with what each terminal calls itself and the day it last
  signed in; the one you are at says "(this computer)". **Forget the
  others** (or **Forget them all**, when this computer isn't remembered)
  asks first, then makes them ask for the password again;
  **Forget this one too** also forgets this computer.

## 16. Signing out

**F10 Sign out**, then **Sign out now** (or **Stay a while**). The
terminal goes back to your board list. Closing the window hangs up too.

If a letter or forum message you have typed into is still unsent, the
terminal asks first ("Not sent yet"), whether you sign out, use
**Terminal → Disconnect**, close the main window or close the window
the letter is in. **Go back to it** (or Escape) keeps it; **Throw it
away** goes on. A half-typed line in Chat is not asked about.

## 17. What the terminal keeps on your computer

In `~/.config/theabbs` (or the folder named by `THEA_TERM_HOME`;
downloads go to your Downloads folder, or the one `THEA_TERM_DOWNLOADS`
names):

- your board list (`boards.ron`) and window sizes;
- your spelling choice (`spelling.ron`) and own words (`my-words.txt`);
- whether sounds play (`sounds.ron`);
- your download queue for each board (`transfers/`) and gallery choices
  (`galleries/`); mail attachments are never kept in the queue, since they
  carry their keys;
- under `keys/`: your keys for each board, locked (with the master key in
  your system keyring, or with your key passphrase), your contacts' public
  keys, and your sealed private chat histories.

Your keys, contacts, chat histories and window sizes are filed under the
**board's key**, not its address. The same board reached as `localhost`
and as `127.0.0.1`, or after it moves to a new host name, finds the same
keys. A new entry or a changed address learns the board key again on its
first visit (section 2), so check it then as for any new board.

Pictures, sounds and screens the boards send are cached in `~/.cache/theabbs`
(or `cache/` inside the `THEA_TERM_HOME` folder). That cache can be
deleted at any time.
