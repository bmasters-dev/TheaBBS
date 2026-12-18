# TheaBBS terminal protocol (draft)

Status: draft, 2026-12-13, revised after review. Decisions marked **D-nn** are listed in `DECISIONS.md`.

## 1. Goals

- One connection per member carries everything at once, in slots: the screen, open windows, chat, transfers in both directions.
- A big download must never make the screen or chat feel slow.
- Encrypted from the first byte.
- Old terminals and new servers (and the reverse) keep working across minor version steps (section 4).
- The server trusts nothing the terminal says. Every request is checked against the member's permissions, as if it came from a hostile program.

## 2. Transport

- **TLS 1.3 over TCP** (rustls), one connection per session, default port 28800 (**D-06**, **D-09**).
- **Server identity** (**D-08**):
  - A board **without** a domain uses a self-signed certificate the server makes at first start. The terminal pins its public key the first time ("trust on first use", as SSH does) and warns loudly if it ever changes.
  - A board **with** a domain can use a normal certificate (for example Let's Encrypt). The terminal checks it by name in the usual way and does **not** pin it, because such certificates are renewed every few months, often with a new key.
  - The terminal decides by what it is shown: a certificate valid for the name it dialed (against the authorities the computer trusts) is checked by name; anything else falls back to pinning. A board once checked by name must stay so: if it later shows a certificate that isn't valid for its name, the terminal refuses before sending anything, rather than learning a new key.
- **Plain-text members**: after accepting a connection the server reads the first bytes. A TLS handshake begins with byte `0x16`. Anything else, or silence for 3 seconds, gets a short text greeting ("This board needs the TheaBBS terminal. Get it at …"), and the server closes the connection.

## 3. Framing

Inside TLS, the stream is a sequence of frames:

```
frame   = length:varint  body
body    = channel:varint  flags:u8  payload        (length counts all of body)
flags   bit 0 = the message is zstd-compressed (set on every frame of that message)
        bit 1 = last frame of the message
```

- At most 64 KiB of payload per frame; a message longer than that is compressed first (if it is compressed at all) and then split across frames.
- **Channels** are the slots. Channel 0 is session control. Each side keeps per-channel queues and interleaves them, interactive channels first, so a file transfer gets the leftover bandwidth.
- **Compression**: messages over 512 bytes on channels other than 0 may be compressed with zstd. Channel 0 (sign-ins, tokens, session control) and any message carrying a secret are never compressed, so compression cannot leak secrets through message lengths.
- **Size caps**: a message may be at most 1 MiB after decompression (file chunks: 64 KiB). A peer that exceeds a cap is disconnected. That also stops "zip bombs".

## 4. Encoding and versions

- Messages are Rust enums serialized with **CBOR** (`ciborium`) (**D-10**). New optional fields are ignored by older peers.
- Names travel on the wire, so a renamed message or field keeps its old wire name (`#[serde(rename = "…")]`). The D-83 renames in 0.7 (`SignedIn`, `ChatRequest`, `username`, `connection`, `forum` and the rest) still travel as `LoggedIn`, `Page`, `handle`, `node`, `conference` and so on, so 0.6 terminals and servers understand 0.7 ones.
- `Hello` and `Welcome` carry the protocol version `(major, minor)`. A difference in **major** version ends the session with an explanation. Within a major version, each side sends only messages and variants that exist in the **lower** of the two minor versions. New message kinds are added only in a new minor version.
- **Minor versions so far**: 1.0; **1.1** (M7) adds `AddOn` windows (section 6). A board never opens one for a 1.0 terminal: the member is told to update it. **1.2** (M11) adds `TransferNews::UploadDecided { name, library, approved }` on channel 0, telling the Transfers window when the admin approves or takes away an upload of this visit that waited for them; a board sends it only to 1.2 terminals. 1.2 also carries `Persistent` screens across visits (#22): the board remembers, while it is open, the last 512 such screens each member's terminal was sent, and on a later visit names them with `ShowCached`; a terminal that no longer has one answers `GetScreen { hash }` on channel 1, and the board sends the screen shown whole. Guests and 1.1 terminals get screens sent as before. 1.2 also adds `PlaySound { hash }` on channel 1 (#121): a `PlaySound` step ran, naming one of the shown screen's sounds, which the terminal fetches with `GetAsset` if it lacks it; a 1.1 terminal is sent nothing and the steps after it run. 1.2 also adds `MediaKind::Music` (D-103): a song in a file list, streamed with `Stream` like a video (and charged to `music_bytes`); a 1.1 terminal is sent such files with no `media`, as plain files. 1.2 also adds star ratings (D-105): `FileAsk::Rate { file, stars }` (0 takes the member's rating back), answered with `FileNews::Rated { file, rating, ratings, mine }`; `FileInfo` carries `rating` (tenths of a star, weighted by stars, 0 for none), `ratings`, `mine` and `rateable`, which older terminals ignore. **1.3** (D-113) adds video boxes on screens: `RItem::Video { control, rect, library, name, poster, fit, autoplay, repeat, muted, controls, alt }` in `ShowScreen`. To play one, the terminal sends `FileAsk::Find { library, name }` on channel 1 (the screen's channel) and is answered there with `FileNews::Found { library, name, file, size }` or `FileNews::NotFound { library, name, why }`; it then streams the file with `Stream`/`StreamAck`/`StreamStop` on channel 1, answered with `StreamStart`/`StreamChunk`/`StreamRefused` there too, charged to `stream_bytes` like any video. A session streams one file at a time. The terminal handles the box's clicks itself (its control numbers are `0xFFFF0000` and up; they never reach the board). A board sends a 1.2 terminal each video as an `Image` of its poster, or a dark `Rect` where there is none; guests are answered `NotFound` with the reason. Files messages on channel 1 from a 1.2 terminal, or before signing in, end the session. **1.4** (D-118) adds bookmarks, for members only: `ToServer::Bookmarks(BookmarkAsk)` on channel 0, answered with the member's whole list, `ToTerminal::Bookmarks(Vec<Category>)`, which the board also sends after sign-in and after a resume. Each `Category { id, name, bookmarks }` holds `Bookmark { id, place, label }` in order; Unsorted (`id: None`) comes first. A `Place` is `Screen(name) | Forum(id) | Topic(id) | Message(id) | Library(id) | File(id) | Document(name) | Chat(room)`. The asks: `Add { place, category }` (named by the board, if the member may see it; the same place twice is refused), `Here` (sent on a window's own channel: the screen on display on channel 1, a document's or a chat room's window on its own; the board knows which), `Open(id)` (opened as Search opens a result, a screen in the main window), `Rename`, `Remove`, `Move { id, category, index }`, `NewCategory`, `RenameCategory`, `RemoveCategory` (its bookmarks go to Unsorted) and `MoveCategory`. A refusal comes as a `Dialog` with the reason, and the list is sent again. A screen's `Bookmarks` action, and `Navigate(Bookmarks)`, send `ToTerminal::ShowBookmarks`. Guests and 1.3 terminals get no list; their bookmark requests are answered with a message. **1.5** (D-119) adds add-on boxes: `RItem::AddOn { rect, name }` in `ShowScreen`, and `OpenSlot` gains `place: Option<String>`: an `AddOn` slot opened with `place: Some(name)` shows in the box for that add-on on the screen shown rather than in a window. `ToTerminal::PlaceSlot { channel, place }` on channel 0 moves an open add-on slot into its box (`Some`) or out into a window (`None`). The box's button sends `ToServer::PopOut { channel }` on channel 0, answered with `PlaceSlot { place: None }`. The board closes a boxed slot (`CloseSlot`) when a screen without its box is shown. A 1.4 terminal gets each box as a shaded `Rect`, and nothing opens in it.
- An unknown message on channel 0 ends the session (a broken or hostile peer). An unknown message on another channel is logged and ignored.
- Checked with a prototype (`prototypes/protocol-messages/`): with CBOR, a newer peer's extra fields are ignored by an older one and missing fields take their defaults; an unknown message kind fails to decode with a clear error, which the receiver treats as "unknown".

## 5. Session start and sign-in

```
terminal → Hello     { protocol: (1, 3), terminal: "thea-term 0.3.1", os, languages, window: (w, h), scale,
                       token: Option<token> }                 (the stored "remember me" token for this board)
server   → Welcome   { protocol: (1, 3), board: "Castle BBS", min_terminal: "0.3.0", update_hint }
```

Then one of:

1. **Token sign-in.** If `token` is valid, the session is signed in. If the account has two-step sign-in on and the token was not issued after a two-step sign-in, the server shows the `totp` screen first.
2. **Sign-in screen.** Otherwise the server opens the main window (`OpenSlot { channel: 1, kind: Screen }`) and shows the `sign_in` screen. Its form goes to the built-in `sign_in` handler: username and password, checked against an Argon2id hash. Then, as needed:
   - the `totp` screen (a six-digit code, handler `totp`), if two-step sign-in is on;
   - the `change_password` screen (handler `change_password`), if the admin set a temporary password.
   - the `totp_setup` screen (handler `totp_setup`), if the board requires two-step sign-in for this user (`require_two_step`) and it is not set up yet.
3. **New member.** The sign-in screen links to `new_member` (handler `new_member`, `accounts.md` §1).

**When a handler says no** (wrong password, username taken, wrong code), the server shows the same screen again with `form.error` set to a short message and the form's non-password fields filled in as they were sent (a `PatchScreen` with one `Value { control, value }` per field, right after the screen, so the screen's hash does not depend on what was typed). Screens show the message with `If(when: "form.error != blank", then: [ Text(text: "{form.error}", ...) ])`. The message never says which of username or password was wrong.

When sign-in completes, the server sends on channel 0:

```
server → SignedIn { user: username, token: Option<new remember-me token>, resume: resume token }
```

- A new **remember-me token** is issued only if the member ticked "remember me". A token issued after a full sign-in including two-step counts as a trusted device for its lifetime (at most 90 days), so token sign-ins from it skip the code.
- The **resume token** (D-12) is single-use, bound to this session and user, replaced by a fresh one on every resume, and valid only while the session waits for a reconnect (60 seconds).
- If the terminal is older than `min_terminal`, the session goes on and `client.current` is false, so the board can show an "update your terminal" screen. TheaBBS does not send programs to the terminal (**D-11**).

**Keys for private messages** (`e2e.md` §3, types in `thea-proto/src/keys.rs`), all on channel 0, members only:

- Right after `LoggedIn` the terminal sends `GetMyKeys` and gets `MyKeys { allowed, keys, backup }`: whether the member may have keys (guests may not), the public keys the board holds for them, and their locked backup. `PutKeys(PublicKeys { enc, sign })` and `PutKeyBackup(bytes)` are answered with a fresh `MyKeys`. New keys revoke the old ones; a backup is at most 64 KiB.
- `GetKeys { usernames }` (up to 50) → `Keys { keys: [(username, Option<PublicKeys>)] }`, `None` for a username with no member or no keys.
- Anything refused (a guest, keys that don't parse, a backup too big) gets `KeysRefused(text)`.

## 6. Slots

A slot is one activity in the session. It has a channel number and a window on the terminal.

| Kind | Window on the terminal | Content comes as |
|---|---|---|
| `Screen` | The main window (always channel 1) | Resolved screens (section 7) |
| `Document` | Viewer window | Formatted text (`content.md`) |
| `Forums` | Topic list and message reader | Structured data: topics, messages |
| `Libraries` | Library list, file list, file details | Structured data |
| `Mail` | Mailbox and composer | Structured data; private mail as end-to-end encrypted envelopes (`e2e.md` §7) |
| `WhosOnline` | List | Structured data, live updates |
| `Chat` | Chat window (one per room) | Lines, joins and leaves, live |
| `Private` | Private chat with one other member | Sealed bytes, relayed (`e2e.md` §5) |
| `Search` | Search window | Queries and results |
| `Profile` | The About you window (one per session) | The member's profile fields |
| `Transfers` | The transfer queue (one per session) | Progress, chunks (section 8) |
| `Upload` | Upload dialog for one library | File details, then a transfer |
| `AddOn` | A window an add-on draws into | Resolved items, plus input events (`addons.md`) |
| `Dialog` | A modal box (message, confirm, form, page request) | A small resolved screen |
| `Admin` | The admin windows: monitor, activity log, approval queues, user editor, screen errors, preview-as-user, broadcast | Structured data per window; only for members with the matching admin power |

- At most **64 slots** per session by default, configurable.
- Single-instance slots (`Transfers`, `Mail`, `WhosOnline`, `Search`) are reused: a second "open" brings the existing window to the front (`FocusSlot { channel }`).
- The server opens a slot with `OpenSlot { channel, kind, title }` on channel 0, then sends the slot's data on its own channel; either side closes it with `CloseSlot { channel }` on channel 0. Channels are never reused within a session. On resume the server sends `OpenSlot` again for every open slot, with its data.
- `Document` gets `DocumentText { cbor }`: the rich-text document (`content.md` §1) in its CBOR form with placeholders already filled, sent once (and again on resume), with `pictures`: the name and asset hash of each board picture it shows (from the board's `documents/pictures/` folder). The terminal fetches those with `GetAsset` like screen assets. The terminal checks the document with the same rules as the server before showing it; one that fails shows the reason instead.
- `Forums` windows talk on their channel with `Forum(ForumAsk)` (forums, topics, a topic, next unread, mark all read, new topic, reply, edit, delete, moderate) and get `Forum(ForumNews)` back (the lists, a topic's messages with what the member may do, or a plain-words refusal). A topic's board pictures come with it, fetched with `GetAsset`. A forum request on any other channel is ignored and counted against the member.
- The `Search` window (single) talks on its channel with `Search(SearchAsk)`: `Find { words }` → `Search(Results)`, with up to 50 each of files, forum messages, documents and members (`more` says a group had more), each only what the member may see; guests get no members. Every word must be there, the last may be the start of one; only letters and digits count. `Open(Found::File | Message | Document)` opens the result in its own window: a Files window on the file's library with its details (one already open on that forum is reused), a Forums window on the message's topic with `at` set to the message, or the document. What cannot be opened gets `Search(Refused(text))`. Types in `thea-proto/src/search.rs`.
- Moderating uploads in a Files window (D-61): `Files(Waiting)` → `Files(Waiting(files))`, the pending uploads in libraries where the member holds `admin.files`; `Details` of a pending file carries `looks_like` for them. `Approve { file, bonus_mib }` and `Reject { file, reason }` → `Files(Moderated { file, text })` or `Files(Refused(text))`. A pending file fetched, viewed or streamed by its uploader or a moderator is not charged. `LibraryInfo.straight_in` (D-62) says the member's uploads there are approved at once (they moderate it, it is unmoderated, or they hold `trusted_uploader`).
- `Mail` windows (members only; types in `thea-proto/src/mail.rs`) talk on their channel with `Mail(MailAsk)` and get `Mail(MailNews)` back. `Folder(Inbox | Sent | Archive)` → `Folder { folder, items, more }`: each item is one copy with its sender, recipients, time, size, read mark and sealed `envelope`, newest first, at most 200. `Recipients { usernames }` → `Recipients([(asked, board's spelling or None, Keys(k) | NoKeys | Unknown)])`, used both to seal a letter and to check a sender's signing key. `Send { to, envelope }` → `Sent`, or `Refused(text)` (no such member, someone without keys, too many people, too big, or the day's limit, all set in `[mail]`). `Read`, `Move` and `Delete` act on one copy. `Arrived` tells an open window a letter came. Attachments (M5 5.7): the board sends `Limits { files, bytes }` when the window opens; the terminal uploads each sealed file with `TransferAsk::Upload { attachment: true }` (answered `TransferNews::Attached { hash }` once done), then names them in `Send { attachments: [{ size, hash }] }`; folder items list `attachments: [{ id, size, hash }]`, and `TransferAsk::Download` of file `-id` fetches one, free of the download allowance. The unread count travels on channel 0 as `UnreadMail(n)`, at sign-in, on resume and whenever it changes.
- `Chat` windows send `Chat(ChatAsk::Say(line))` on their channel (`/me` makes an action) and get `Chat(ChatNews)` back: `Room` once on opening and on resuming (title, topic, who is in, the last lines when the room keeps a log), then each `Line` (said, action, came in, left, or a line from the board such as the flood warning) and `People` when someone comes or goes. Types in `thea-proto/src/chat.rs`.
- `Private` windows open on both sides when a chat request is accepted. The board sends `Private(Start { peer, requester, peer_keys })` (the other member's public keys, if any), then relays: `Private(PrivateAsk::Relay(bytes))` from one side arrives as `Private(PrivateNews::Relay(bytes))` on the other, at most 16 KiB and under the chat flood limit. The bytes are `thea-e2e::private::Wire` (an offer, an opening, or a sealed line); the board never reads them and keeps nothing. `Left` says the other side closed the window or hung up. Types in `thea-proto/src/chat.rs`.
- `ListPictures` (terminal to server, channel 0) asks for the board's pictures, for the editor's picture picker. The answer is `PictureList { pictures }` on channel 0: name and hash, fetched with `GetAsset`. Until uploads arrive (M5) these are the pictures the admin put in `documents/pictures/`.
- `Admin` windows (M6 6.4; types in `thea-proto/src/admin.rs`): after sign-in, on resume and whenever the member's powers change, the board sends `Powers(pages)` on channel 0, the admin windows this member may open (`Who` and `Log` need `admin.monitor`, `Waiting` needs `admin.users` or `admin.files`, `Broadcast` needs `admin.chat`); an open window whose power was taken away is closed. `OpenAdmin(page)` opens one (single per page) and the board answers on its channel with `Admin(Opened(page))`, then the data. `Who(lines)` comes whole on every change: connection, username, guest, address, screen, what each window is doing, minutes on and left, busy, and which line is the member's own. `Admin(Disconnect { connection, reason })` ends that visit (never the member's own) and the member sees "The admin disconnected you: reason"; `Message { connection, text }` sends an admin notice. `Log { kind, username, days }` asks for up to 300 rows newest first; `Log { rows, fresh, more }` answers, and new rows matching the filter follow with `fresh: true`. `Waiting { members, files, reports, may }` lists members waiting for approval, pending uploads the member moderates and, for `admin.users`, what members reported (`ReportedLine`: what, hidden, the reports, the small picture, the words); `Approve { username }`, `TurnAway { username }` (removes an account that was never approved) and `File { file, approve, reason }` act on them, and `LooksFine(what)`, `Hide(what)`, `RemovePicture { username }` and `ClearWords { username }` on reports. `Broadcast { text }` reaches everyone on. Each request is answered `Done(text)` or `Refused(text)`; reasons are at most 200 characters, messages and broadcasts 500.
- The `Profile` window (single) opens from the screen action `Profile`. The server sends `Profile(ProfileNews::Form { location, about, fields })`, each `FieldForm { key, label, kind, help, admin_only, value }` with `kind` one of `Text`, `Paragraph`, `Number`, `Date`, `YesNo`, `Choice(list)`. The terminal answers `Profile(ProfileAsk::Save { location, about, values })` with every field; the server checks them all and answers `Saved(text)` and a fresh `Form`, or `Refused(text)` with nothing saved. `Form` also carries `picture` (the member's 256-pixel JPEG, if any) and `hidden` (reports hid the profile). `ProfileAsk::Picture(bytes)` (at most 900 KB, any common format) and `RemovePicture` are answered the same way. Search's `MemberHit` has `fields`, the `(name, value)` pairs the member may see, `picture` (the 96-pixel JPEG) and `hidden`; a hidden member's hit has no picture, place, line or fields, except for a member with `admin.users`. Types in `thea-proto/src/profile.rs`.
- `Report { what, reason }`, on any channel, reports something to the admin (`what`: `Reportable::Profile(username)`; a reason of at most 200 characters, one line); the board answers with a message dialog. Types in `thea-proto/src/moderation.rs` (**D-75**).
- `Search` results' members open a new letter: `Open(Found::Member(username))` → the Mail window with `Mail(Write { to })` (#77).
- **`ForgetSignIn`** (channel 0): the member asked the board to forget this computer too; the terminal drops its stored remember-me token for this board.
- `AddOn` windows (protocol 1.1, M7 step 7.2) open from the screen action `Plugin(name, args)`, one per add-on per member (opening it again sends `FocusSlot`); the title is the add-on's. What the add-on draws comes as `ShowScreen { hash, screen }` on the window's channel: a resolved screen, never cached, sent again only when it changed and on resume. The terminal answers on the same channel with `Pressed { hash, control }` and `Key { hash, key }` (a key no button has, when the screen has an `AnyKey` button). Its buttons carry only what the add-on item rule allows (`addons.md` §4): `Callback` goes to the add-on; `Goto`, `Back` and `Home` move the main window. A press on another channel's screen, or one not on the window's screen, is ignored and counted against the member. Since board 0.12 (add-on interface 1.1, no new protocol version) the screen may name pictures, which the terminal fetches with `GetAsset` on channel 1 like any screen's, and the add-on may play a sound, sent as `PlaySound { hash }` on channel 1 to 1.2 terminals and up; an older terminal draws the window without its pictures. The add-on may close the window (`CloseSlot`); when it stops working, its windows close and the member gets a notice.
- `WhosOnline` gets `OnlineList { visitors }` whole, on opening and on every change: each member's connection, username, the kinds of window they have open (never what is in them) and minutes on. Connection numbers are the lowest free, from 1. A member whose line dropped stays in the list for the minute their session waits (D-12).
- The terminal draws the structured windows itself from typed data.
- Either side may close a slot. Closing channel 1 ends the session.

## 7. Screens on the wire

### 7.1 Resolving

1. The server loads the `.screen` file, checks every `If` for this member, fills in placeholders, picks the member's language for each text, expands `Include` and `Generated`, and drops what the member may not see.
2. The result is a **resolved screen** (type `ResolvedScreen` in the `thea-screen` crate):
   - canvas, background, margin, transition and duration;
   - drawing items with all text final and every `src` replaced by an asset **hash**;
   - each `Button`, menu item and `Field` replaced by a **control number** (0, 1, 2… in screen order), its rectangle, look, caption and hot key;
   - no conditions, actions, timers, screen names or add-on names.
3. The server keeps, per session, the table that maps control numbers of the screen on display to their actions.

### 7.2 Showing and caching

```
server → ShowScreen  { channel: 1, screen: ResolvedScreen, hash }                (first time)
server → ShowCached  { channel: 1, hash }                                       (terminal has it)
terminal → Pressed   { hash, control }   |  Key { hash, key }  |  Menu { hash, control }  |  Submit { hash, fields }
```

- Because a resolved screen contains control **numbers**, not secrets, it can be cached by the terminal (`Session` and `Persistent` screens) and shown again with `ShowCached`. The hash covers the whole resolved form, so a screen that resolves differently for a member has a different hash.
- On every input the server looks up `(hash, control)` in its table for the screen **currently on display** in that session. Input for any other screen is ignored. That is what stops a modified terminal from pressing buttons it was never shown.
- Hot keys travel with each button. The terminal turns a key press into `Pressed` for the matching button, or sends `Key` if none matches and the screen has an `AnyKey` button.
- Images, sounds and fonts are fetched by hash: `GetAsset { hash }` → `Asset { hash, data… }` in chunks. The terminal caches them.
- Timers run on the **server**, so a member cannot skip a timed screen.
- `Select`, `SetText` and `Repaint` send a small `PatchScreen` message.

### 7.3 Navigation and window size

- The terminal's Go menu sends `Navigate { Back | Forward | Home | Bookmark | Bookmarks | Jump(keyword) }` on channel 1. History and bookmarks are kept on the server. `Bookmark` bookmarks the screen on display and `Bookmarks` shows the sidebar (protocol 1.4, below); `Jump` is not built.
- `Resize { width, height, scale }` tells the server the window size, which updates `client.window_width` and `client.window_height`. A screen whose conditions use those values is resolved again.

## 8. File transfer

- Downloads and uploads run in the `Transfers` slot. The member can keep queuing files while one transfers, and both directions can run at once.
- A file is sent in chunks of up to 60 KiB. Each chunk carries its offset. After the last chunk both sides compare a BLAKE3 hash of the whole file.
- **Resume**: an interrupted transfer restarts from the last confirmed offset, in the same session or a later one, because the terminal keeps partial files with the file's ID and hash.
- **Allowances** (`accounts.md` §5):
  - Before a download starts, the server checks the remaining size against what the member has left and refuses if it would not fit.
  - Bytes are charged as they are confirmed, so an interrupted download costs only what arrived.
  - Bytes of a resumed file are never charged twice: the server records the highest confirmed offset per user and file.
  - A file counts as one download when its last byte is confirmed.
- **Previews**: an image preview is a scaled-down picture the server makes on request, sent like an asset.

## 9. Live events

The server pushes changes to open windows: new chat lines, who's-online changes, "you have new mail", chat requests from other members, and admin broadcasts. The terminal shows notifications without disturbing the current screen.

All of these travel on channel 0 (types in `thea-proto/src/live.rs`):

- **`Notify(Notice { kind, text })`**: a toast, then a line in the status bar. `kind` is `Broadcast`, `ChatRequest`, `Forum` (a message addressed to the member), `Mail` or `Board`.
- **Inviting another member to chat**: the terminal sends `ChatRequest { connection, note }` (the connection from the who's-online list; a note of up to 200 characters). The invited member's terminal gets `ChatRequested { page, from, note, admin: false }` and answers `ChatAnswer { page, answer }` with `Accept`, `Refuse` or `DoNotDisturb`. The member who asked hears how it went as a `ChatRequest` notice. A chat request rings for a minute; `ChatRequestOver { page }` closes the question when the request ended some other way (answered by another admin, the pager left, or the minute ran out).
- **Asks the admin to chat** (the screen action `ChatWithAdmin`): inside chat hours, `ChatRequested { admin: true }` goes to every member holding `admin.chat` who is not busy; the first to accept takes it, and the others get `ChatRequestOver`. When nobody can take it, the board asks with the dialog `Ask { text, max }`; the terminal answers `Reply { dialog, text }`, or `Answer { yes: false }` to cancel.
- **Do not disturb**: `DoNotDisturb(bool)` from the terminal turns it on or off for the visit; the board confirms with `DoNotDisturb(bool)`, also when the member picked "Do not disturb" in answer to a chat request. While it is on, chat requests are refused at once and who's-online shows it (`OnlineVisitor.busy`).
- Accepting a chat request opens a `Private` slot on both sides (section 6); the member who asked also gets a `ChatRequest` notice ("Pat accepted your chat request.").

## 10. Keepalive, disconnects, resume

- Either side sends a ping after 30 seconds of silence. A session with no traffic for 2 minutes is dropped.
- The inactivity timeout (a member doing nothing) is a board setting, separate from the network one. A warning comes one minute before.
- **Resume** (**D-12**): if the connection drops, the session stays alive for 60 seconds. A terminal that reconnects sends `Hello` with `resume: <resume token>` instead of `token`. If it is valid, the server answers `Resumed { resume: <new token> }` and re-sends the windows' state.

## 11. Protection

- Frame, message and decompressed sizes are capped (section 3).
- Failed sign-ins are rate-limited per address and per account (`accounts.md` §2).
- A board can take calls from its local network only (**D-40**): other members are dropped before TLS, without a greeting.
- All file names from members are checked and never used as paths directly.
- Channel numbers, screen hashes and control numbers are checked on every message.
- Passwords and tokens are never logged.
