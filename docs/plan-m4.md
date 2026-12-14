# RetroBBS M4 work plan: talk

Status: accepted 2026-12-13 ("onto the next"); **done** 2026-12-13 (all ten steps). Next: the guides and the test session (below). Follows `roadmap.md` (M4) and builds on M3
(`plan-m3.md`). Specs: `content.md` §1 to §4 and §6, `e2e.md`,
`protocol.md` §6 and §9, `terminal.md` §1, `data-model.md` §3.8, §3.9 and
§3.13.

**M4 is done when**, on this machine with two `retroterm`s against
`retrobbsd`: Ann opens a bulletin and reads it formatted; she posts a
topic in a forum and Bob, on the other terminal, sees it unread, replies
with a quote, and Ann sees the reply; who-is-on shows both of them and
what they are doing; they talk in a chat room; Ann pages Bob, he accepts,
and they chat privately; Bob sends Ann a formatted mail, and the database
holds no readable trace of its subject or body; Ann, on a third terminal
home (a fresh `RETROTERM_HOME`), unlocks her key backup with her key
passphrase and reads the mail there; the sysop's broadcast reaches both
as a notification. Screenshots go to the sysop.

Not in M4: mail attachments and everything else that moves files (M5,
question Q3); the sysop windows (M6); add-on chat bots (M7); internet
e-mail (D-20).

## 4.1 Slot windows (done)

Built with the `WhoIsOn` window as the first real slot (from 4.5), so the
windows were proven with live data rather than a stand-in. The 64-slot cap
is in place; its call test waits for `Document` windows (4.2), the first
kind that can be opened more than once.

- The protocol's slots for real (`protocol.md` §6): `OpenSlot` /
  `CloseSlot` from either side, each slot on its own channel, at most 64
  a session; single-instance kinds (`Mail`, `WhoIsOn`, `Search`,
  `Transfers`) are brought to the front instead of opened twice. Typed
  messages per kind, as CBOR like the rest (D-10), with the same size caps.
- `retroterm`: each slot is a separate desktop window (D-28) through
  egui viewports, titled "Forums: General · Castle BBS"; a **Window** menu
  lists them; sizes (and positions where the desktop allows) remembered
  per board and kind; closing the main window or disconnecting closes
  them all.
- Resume (D-12) sends the open slots' state again.
- Screen actions that open slots (`Document`, `OpenForums`, `Mail`,
  `WhoIsOn`, `Chat`, `Page`, `PageUser`) stop saying "not on this board
  yet" as each step lands.
- **Done when**: a call test opens, refuses a 65th, reuses a
  single-instance, and closes slots from both ends; under Xvfb a slot
  window opens beside the main one and closes with it.

## 4.2 Rich text and documents (done)

Built as planned, with these details settled on the way:

- The format is `retrobbs_rtext::Doc { version: 1, blocks }`; list items
  are flat blocks with a depth (simple for the editor), and the reader
  counts the numbers. Caps: 900 KiB encoded (under the protocol's 1 MiB
  message), 20,000 blocks, 512 KiB of text, nesting 8 deep, tables of
  1000 × 32. Links only `http:`, `https:` and `mailto:`; images only a
  board asset name or an attachment number; no control characters but
  line breaks (and tabs in code).
- The server sends the filled document as `DocumentText { cbor }`; the
  terminal checks it again before showing it.
- A folder shows its files at random, or in turn if it holds a file
  called `in-turn`: "in turn" goes by the caller's number of calls, so
  each call shows the next one with nothing extra stored.
- Pictures in documents showed as a caption at first; since 4.3 the
  reader fetches them from the board like screen assets.
- `retrobbs-admin doc check` checks every document; `init` copies the
  starter documents beside the screens.
- Checked under Xvfb: the House rules tile opens a reader window beside
  the main one with the board's name filled in; an imported Markdown
  bulletin shows its list, quote, link and table; the wheel scrolls; a
  link asks first and shows the address; closing the window closes the
  slot on the board. The call test also opens 63 documents and has the
  65th window refused (the test 4.1 was waiting for).

- A new crate, `retrobbs-rtext`, no I/O: the document model of
  `content.md` §1.1 (blocks, runs, styles, alignment), a version number,
  RON for `.rtext` files and CBOR for the database and envelopes, checks
  (size and nesting caps, only board assets and attachments as images,
  links shown before they open), the plain-text copy, and placeholders
  filled inside runs only (`expressions.md` §4).
- Markdown import with `pulldown-cmark`: `retrobbs-admin doc import
  <file.md> <name>`.
- A reader in `retroterm`, laid out with cosmic-text like screens (D-25),
  scrolling, links confirmed before a browser opens.
- Documents: `.rtext` files in the board's `documents/` folder, opened by
  `Document(name, title)` in a `Document` slot; a name that is a folder
  shows one file at random or in turn (`content.md` §2). The starter
  board's `rules`, `bulletins` and `sysop` documents become real files.
- **Done when**: every block and style round-trips through RON and CBOR;
  a Markdown file imports; the starter "House rules" tile opens the rules
  in a reader window with placeholders filled.

## 4.3 The editor

**Done.** What was built:

- The editor's model is our own (`retrobbs-rtext::edit`), not
  cosmic-text's editor: a flat list of blocks with quote depths, a caret
  and selection, undo grouped by word, and every edit the toolbar,
  keyboard and Markdown shortcuts make, tested without a window.
- The page is laid out by the reader's own layout, which now also says
  where each character, line and block is: so the caret, clicks, drags,
  Up and Down (they stay in a table's column), selection and spelling
  waves all come from the same layout readers get.
- Pictures: `ListPictures`/`PictureList` for the picker, and documents
  carry their pictures' names and hashes; links out of
  `documents/pictures/` are refused.
- `retroterm`: Window → Try the editor (nothing is sent; forums and mail
  will use the same widget). Spelling settings live in `spelling.ron` and
  the caller's own words in `my-words.txt`, both in the terminal's config
  folder.
- Checked under Xvfb: typed a heading, bold, a list and a misspelling
  with Markdown shortcuts; fixed the word from the right-click menu;
  italicized by dragging; inserted a board picture and a table filled
  with Tab; "As readers see it" shows it as the reader does.

What was planned:

- A WYSIWYG editor in `retroterm` on cosmic-text's editor with styled
  spans: the toolbar and shortcuts of `content.md` §1.2, Markdown typing
  shortcuts (`**bold**`, `# `, `- `) and pasted Markdown, quoting a
  passage into a quote block.
- Scope (**Q1, decided: everything now**): text styles, colors, fonts,
  sizes, alignment, headings, lists, quotes, code, rules, links, tables
  and pictures. Until uploads arrive (M5), pictures come from the board's
  own `documents/pictures/` folder: the terminal asks for the list,
  fetches them like screen assets, and the reader shows them too.
- Used by forums (4.4) and mail (4.8); the sysop edits documents with it
  from the terminal in M6.
- **Spell check (D-42)**, our own code in a new crate `retrobbs-spell`
  with a bundled English dictionary (SCOWL; American by default,
  British or both by choice, D-43). It runs in the terminal only: wrong words are underlined as
  you type, and a right click offers suggestions, "Add to my dictionary"
  and "Ignore". URLs, numbers, handles, placeholders and code are
  skipped. The caller's own words are kept in the terminal's config
  folder. A Spelling switch sits in the editor's toolbar, and the
  terminal's settings choose American (the default), British or both.
- **Done when**: unit tests drive the editor's model (type, select, style,
  undo, Markdown shortcuts) to the expected document; under Xvfb a
  message is typed with bold and a list and comes out the same in the
  reader; spell-check tests (American by default, British or both by choice, capitals,
  suggestions for common slips, skipped URLs and handles, personal
  words), and under Xvfb a misspelled word is underlined and corrected
  from the menu.

## 4.4 Forums

**Done.** What was built:

- Store: `conferences` (a short `name` that screens use and a `title`
  callers see), `topics`, `messages` (bodies are rich-text CBOR; deleting
  keeps a message's place in the reply tree; a topic with none left goes)
  and `topic_reads`. Your own messages never count as unread.
- Protocol: `ToServer::Forum(ForumAsk)` and `ToTerminal::Forum(ForumNews)`
  on the window's channel (`retrobbs-proto::forum`).
- Server (`retrobbsd::forums`): conference permissions with **D-44**
  (unset `write`/`add_topic` follow `read`, so closing `read` hides a
  conference); `admin.forums` moderates everywhere; guests read only;
  edits within `[forums] edit_minutes` (default 15). Pictures in
  messages come from `documents/pictures/` like documents.
- `user.new.messages` and `bbs.messages` are real.
- `retrobbs-admin conference list|create|rename|order`, and
  `permission ... --conference <name>`. `init` makes `main` ("General").
- `retroterm`: the Forums window, with a conference picker, topics (new,
  pinned, locked), messages flat or as a reply tree, Next unread, Mark
  all read, New topic, Reply, Quote, Change, Delete, and for moderators
  Lock, Pin, Rename and Move. Posting uses the 4.3 editor with spelling.
- Left for 4.5: a public message "To:" someone notifies them (the
  address is stored and shown now). Done in 4.5.
- Checked under Xvfb: opened General from the starter screen, posted a
  topic with bold and a list, replied with a quote, saw the reply tree,
  locked the topic.

What was planned:

- Tables from `data-model.md` §3.8: `conferences`, `topics`, `messages`
  (reply tree with `parent_id`, `to_user_id`), `topic_reads`.
- Permissions from M3 at conference scope: `read`, `write`, `add_topic`,
  `delete_own`, `delete_any` (and their "implies"); conferences the caller
  cannot `read` are not listed. Moderators are callers with `admin.forums`:
  edit, move, lock, sticky, delete.
- The `Forums` slot: conference and topic lists (unread counts, last post,
  sticky and locked marks), a reader flat by default or as a tree
  (D-30, a per-user option), "next unread" across a conference, "mark all
  read", new topic, reply with quote, edit your own within a board-set
  window (setting, default 15 minutes).
- A public message addressed to someone ("To: Sysop") notifies them
  (4.5).
- `user.new.messages` and `bbs.messages` get real values.
- `retrobbs-admin conference create | list | rename | order`; the
  starter board gets a "General" conference.
- **Done when**: call tests for posting, replying, unread counts across
  two callers, a conference hidden by permission, and a moderator lock;
  the forums tile opens the window.

## 4.5 Who is on, paging and notifications

**Done.** What was built:

- Each caller on the board has a mailbox in the server's who-is-on
  registry; other sessions post to it and the session's loop wakes on it.
  The protocol's live events are in `protocol.md` §9.
- **Notices**: a toast in the terminal's upper right corner (eight
  seconds, click to dismiss) and the latest one in the status bar. Used
  for broadcasts, pages, and forum messages addressed to the caller
  (the "To:" left over from 4.4).
- **Paging**: Page buttons in the who-is-on window, with an optional
  note; the paged caller gets a question with Accept, Not now and Do not
  disturb. Pages ring for a minute. A caller who leaves ends their pages.
  "Do not disturb" is a toggle in the status bar and shows in who-is-on;
  it lasts for the call. Accepting opens a private chat (since 4.9).
- **Page the sysop** (`Page`, F5 on the starter footer): rings every
  caller holding `admin.chat` who is not busy, inside paging hours
  (`retrobbs-admin paging-hours always | never | 18:00-23:00`, board
  time zone, default always); otherwise the caller may leave a message
  (`retrobbs-admin sysop-messages`; system mail with 4.8).
  `bbs.sysop_available` is real. `PageUser` opens who-is-on.
- **Broadcast**: `retrobbs-admin broadcast "<text>" [--to <handle>]`
  writes a row that the running server delivers within a second.
- Choices made along the way are **D-45**.
- Call tests: who-is-on updates (from M2), a page accepted, refused and
  turned away by do-not-disturb, paging hours with a message left, a
  broadcast to everyone and to one member, and an addressed forum post.
  Checked under Xvfb with two terminals side by side.

What was planned:

- `WhoIsOn` slot with live updates: node, handle, what each caller is
  doing (slot kinds only, never details), time on.
- **Notifications** (`protocol.md` §9): a small typed message the
  terminal shows without disturbing the screen (a toast and the status
  bar), used for new mail, addressed forum posts, pages and broadcasts.
- **Paging** a user who is on: accept, refuse, or "do not disturb";
  accepting opens a private chat (4.9). Until 4.9 lands, accepting opens
  nothing and says so.
- **Page the sysop**: inside paging hours (a board setting, in the
  board's time zone) it pages every online caller holding `admin.chat`;
  outside them it offers to leave a message, which becomes system mail
  once 4.8 lands. `bbs.sysop_available` becomes real.
- **Broadcast**: `retrobbs-admin broadcast "<text>" [--to <handle>]`,
  passed to the running server like the other live settings.
- **Done when**: call tests for who-is-on updates, a page accepted,
  refused and blocked by "do not disturb", paging hours, and a broadcast
  reaching every caller.

## 4.6 Chat rooms

**Done.** What was built:

- Store: `chat_rooms` (short name, title, topic, access expression, log
  on or off) and `chat_lines` for rooms that keep a log.
- Server: who is in each room in the board's memory; lines travel
  through the 4.5 mailboxes. Join and leave lines, `/me` actions,
  `@handle` mentions (a `Chat` notice to that caller), a backlog of 30
  lines for rooms with a log, and the flood limit (`[chat] flood_lines`
  and `flood_seconds`, default 5 in 10). Rooms are left when the window
  closes or the call ends, and come back on resume.
- `retrobbs-admin room list|create [--topic]|topic|access|log on|off`;
  `init` makes `lobby` ("Lobby") and `games` ("Games room"), the rooms
  the starter chat screen opens.
- `retroterm`: the Chat window (topic, lines with times, who is here)
  and `SpellLine`, a one-line field with misspelled words underlined
  and fixes on a right click, ready for private chat (4.9).
- Choices are **D-47**. Call tests: two callers talking (with a mention
  and an action), a room closed by an access expression, a log's
  backlog, leaving, and the flood limit. Checked under Xvfb with two
  terminals.

What was planned:

- `chat_rooms` (`data-model.md` §3.13): name, topic, access expression,
  optional log. Lines, `/me` actions, mentions (a notification), join and
  leave notices, a short backlog for latecomers when the room keeps a log.
- `Chat(room)` opens the room's window; who is in it is listed.
- Rate limit per caller (a setting) so one caller cannot flood a room.
- The line you type is spell-checked like the editor (D-42), with the
  same suggestions menu and personal words. Private chat (4.9) uses it
  too.
- `retrobbs-admin room create | list | topic | access | log on|off`; the
  starter board gets a "Lobby".
- **Done when**: call tests with two callers talking, an access
  expression keeping a third out, and the flood limit.

## 4.7 Keys for private messages

**Done.** What was built:

- The `retrobbs-e2e` crate: key pairs (age hybrid post-quantum encryption
  keys, D-49, and Ed25519 signing keys), the backup (scrypt with the key
  passphrase and, if wanted, a recovery code), the locked file on the
  caller's computer, contacts and safety numbers.
- Migration 0009 (`user_keys`, `key_backups`), the key messages
  (`protocol.md` §5) and the server side, which checks only that public
  keys are well formed.
- In the terminal: one master key in the system keyring (D-48), asked on
  its own thread; one locked key file per board and handle; the dialogs
  "Protect your keys", "Your recovery code", "Unlock your keys", "Bring
  your keys to this computer", and the "Keys" window (Window menu) with
  the safety-number compare and the changed-key warning. Restoring with
  the recovery code asks for a new passphrase at once.
- Found while checking it in a real window: typing in any of the
  terminal's own windows (key dialogs, chat, page notes) also pressed the
  screen's hot keys. Fixed for all of them.
- Tests: the e2e unit tests and the call test
  `keys_are_kept_backed_up_restored_and_checked`; checked by hand in two
  terminals, one with a throwaway keyring and one without.

The plan as written:

- In the terminal, per board and user: an encryption key pair (X25519,
  used as **age** recipients) and a signing key pair (Ed25519), made at
  the first login after this step (`e2e.md` §3). Public keys go to the
  server (`user_keys`); new protocol messages `GetKeys`, `Keys`,
  `PutKeys`, `GetKeyBackup`, `PutKeyBackup` (`e2e.md` §7).
- **Key backup** on the server, locked with a **key passphrase** the
  server never sees (D-37): age's scrypt passphrase recipient, with a
  strength check. An optional **recovery code** opens the same backup;
  the terminal shows it once to write down or print.
- **On a new computer**: the terminal finds a backup and asks for the key
  passphrase (or the recovery code) instead of making new keys.
- **Keeping the private keys on the caller's own computer**: question
  **Q2**. Recommendation: in the system keyring (Secret Service on Linux,
  Credential Manager on Windows, through the `keyring` crate), falling
  back to a file locked with the key passphrase, asked once per call,
  where there is no keyring.
- **Checking keys**: the terminal remembers each contact's keys the first
  time and warns loudly when they change; a **safety number** for each
  pair of users, shown in both terminals for comparing by voice.
- Lost keys with no backup: new keys, old private mail unreadable,
  contacts warned (`e2e.md` §6).
- **Done when**: tests for making keys, backing up, restoring with the
  passphrase and with the recovery code, a wrong passphrase refused, a
  changed key warned about, and safety numbers matching on both sides.

## 4.8 Mail

**Done.** What was built:

- `retrobbs-e2e::letter`: sealing (signed, then encrypted to every
  recipient and the sender), system mail (sealed, unsigned), and opening
  with the signature checked.
- Migration 0010 (`mail`, `mail_recipients`, `mail_boxes`,
  `mail_waiting`), the Mail window's messages (`protocol.md` §6) and the
  server side, with limits in `[mail]` (20 recipients, 256 KiB sealed,
  50 letters a day by default).
- System mail: messages left for the sysop outside paging hours also go
  to every sysop as mail; mail to someone without keys waits for them.
- `user.new.mail` and `session.new_mail` are real; the status bar counts
  unread letters; a notice on arrival.
- The terminal's Mail window: Inbox, Sent, Archive, search over opened
  letters, reading with the signature checked against remembered keys,
  writing with the rich-text editor, reply, reply to all and forward with
  quoting, archive and delete.
- Not in M4: attachments (D-50, M5).
- Tests: the e2e letter tests and the call test
  `private_mail_is_sealed_delivered_and_unreadable_on_the_board`; checked
  by hand in two terminals.

The plan as written:

- Tables from `data-model.md` §3.9: `mail` (sender, time, size,
  `envelope`, `from_system`), `mail_recipients`, `user_keys`,
  `key_backups`.
- The terminal writes the message (subject, rich-text body, time), signs
  it with the sender's key and encrypts it with age to every recipient
  and to the sender (`e2e.md` §4). The server checks only what it can
  see: recipients exist, size and sending limits.
- A recipient who has no keys yet cannot be written to: "Pat has not set
  up private mail yet" (they get keys at their next call). System mail to
  such a user waits until they have keys.
- The `Mail` slot: inbox, sent, archive; read and unread; reply and
  forward with quoting (done in the terminal, which decrypts and
  re-encrypts); delete. Search runs in the terminal over what it has
  decrypted. No read receipts.
- System mail (the server or, from M7, an add-on) is encrypted to the
  recipient and labeled "from the system". "Page the sysop" outside hours
  leaves one.
- `session.new_mail` and `user.new.mail` become real; the status bar's
  envelope counts unread mail; a notification on arrival.
- **Done when**: call tests sending to two recipients, reading on a second
  terminal home with the restored keys, a forged signature rejected, a
  recipient with no keys refused, and a scan of the database file finding
  neither subject nor body.

## 4.9 Private chat

**Done.** What was built:

- Accepting a page opens a `Private` window ("Private chat with Pat") on
  both sides. The board passes sealed bytes between the two windows
  (`Private(Relay)`, at most 16 KiB each, under the chat flood limit)
  and keeps nothing: no table, no log line.
- `retrobbs-e2e::private`: Olm (`vodozemac` 0.12, Olm v1) with **fresh
  keys per chat**, exchanged inside the relay and signed with each
  caller's long-term signing key, instead of one-time keys published on
  the server (**D-52**). The answerer offers; the pager opens with a
  first sealed line; a man in the middle or a replayed opening fails on
  both sides and the window says so.
- The board sends each side the other's public keys with `Start`; the
  terminal uses the ones it remembers, remembers them the first time,
  and refuses to chat when they changed until the caller compares safety
  numbers. A caller whose keys are still locked sees "Waiting for your
  keys" until they unlock them.
- History: each terminal keeps the last 1000 lines per contact in a file
  beside its keys, sealed to its own keys (`seal_to_self`); it comes back
  on the next chat with that person.
- Call test: a page accepted, the handshake and lines both ways through
  the relay, the database and log holding neither word, and closing the
  window telling the other side. Checked under Xvfb with two terminals.

What was planned:

- A page accepted (4.5) opens a private chat window on both sides, using
  **Olm** (`vodozemac` 0.12) over the session: one-time keys published to
  the server with the public keys, a double ratchet per pair (`e2e.md`
  §5). The server relays and forgets each line (D-38).
- History kept only in each terminal, encrypted with the private keys'
  protection (Q2).
- **Done when**: a test of two Olm sessions through the server's relay,
  with the server's log and database holding no line of the talk; under
  Xvfb, two terminals talk.

## 4.10 Starter board and the end of M4

**Done.** What was built:

- The starter screens already opened every new window; "Write to the
  sysop" now starts a letter to the sysops (new action `WriteMail`, #34),
  and the welcome screen says "Welcome" rather than "Welcome back" on a
  first call.
- Sample content: General and the Lobby and Games room were seeded since
  4.4 and 4.6; `retrobbs-admin user create --sysop` now also posts a
  **welcome topic** in General, signed by the board's first sysop. The
  bulletins say what is open and explain private mail's keys.
- The M4 check, run under Xvfb on a fresh board ("Harbor Light BBS"), all
  passed: Ann read the bulletins; she posted a formatted topic and Bob saw
  it unread and replied with a quote, which Ann saw; who-is-on showed both
  and what they were doing; they talked in the Lobby; Ann paged Bob and
  they chatted privately; Bob mailed Ann a formatted letter, and the
  database held neither its words nor the private chat's (while the
  forum post was found, so the scan worked); Ann, on a fresh terminal
  home, restored her keys with her key passphrase and read the letter,
  "Signed by Bob."; the sysop's broadcast reached both. Two bugs found
  on the way were fixed (#35, #36).

What was planned:

- The starter screens open the new windows: forums, mail, chat, who is
  on, page the sysop, bulletins and rules; the footer's F3 Mail and F5 Page
  do what they say; unapproved members keep the restricted rules.
- Sample content: a General conference with a welcome topic, a Lobby,
  and rules and bulletins documents.
- The M4 "done when" check above, under Xvfb with two (then three)
  terminals, with screenshots.

## After 4.10: guides, then a test session (asked for 2026-12-13, D-46)

Before M5 starts, two sessions:

1. **Two user guides**, written for their readers rather than for
   developers:
   - **The terminal guide**, for callers: installing and starting
     `retroterm`, adding a board and its key, logging in and two-step,
     the menus and windows, forums, mail, chat, paging, do not disturb,
     the editor and spelling, settings.
   - **The sysop guide**, for whoever runs a board: setting up a board,
     `retrobbsd.toml`, every `retrobbs-admin` command, joining and
     approval, templates and flags, permissions and conferences, paging
     hours and broadcasts, documents and pictures, screens, backups.
2. **A test session by Fable 5.2 at max effort**: a fresh model, given
   only the two guides and the built programs, works through them under
   Xvfb as a caller and as a sysop. It reports where the program
   breaks, where the guides and the program disagree, and what is
   confusing. Fixes come before M5.

## Questions, asked one at a time when their step comes

- **Q1** (4.3): how much of the editor in M4. Recommendation: everything
  but tables and images, which come with attachments in M5. **Decided
  2026-12-13 by the user: everything now**, tables and pictures included
  (pictures from the board's own folder until uploads in M5).
- **Q2** (4.7): where the terminal keeps private keys on the caller's
  computer. Recommendation: the system keyring, falling back to a file
  locked with the key passphrase. **Decided 2026-12-13 by the user, after
  talking it over (D-48): one master key in the system keyring, and every
  private key in one file encrypted with it; without a keyring, the same
  file locked with the key passphrase, asked once per call.**
- **Q3** (4.8): mail attachments in M4 or with file transfers in M5.
  Recommendation: M5, since attachments are files and use the same
  transfer, resume and allowance code. **Decided 2026-12-13 by the user
  (D-50): M5, as long as we go back and put them in.** Tracked in
  `roadmap.md` (M5) and `ISSUES.md` #33, so M5's plan starts from them.

## Order

4.1 first (every window needs it), then 4.2 and 4.3, then 4.4, 4.5 and
4.6 (forums, notifications and rooms, all without encryption), then 4.7,
4.8 and 4.9 (keys before mail and private chat), and 4.10 last. Each step
is committed on its own with `scripts/check.sh` passing.
