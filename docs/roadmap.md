# TheaBBS roadmap (draft)

Status: draft, 2026-12-13. A proposed order of work. Each milestone ends with something you can run and see. Nothing is scheduled by date.

TheaBBS is for **small hobby boards** run on the admin's own computer, not for companies with network administrators (D-89): the board runs only while the admin has it open, and nothing of it starts or runs on its own. Every milestone stays in that range.

| # | Milestone | You can… | Main pieces |
|---|---|---|---|
| M0 | **Foundations** | build and test an empty workspace | Cargo workspace, toolchain pin, git, lint and test setup, docs folder |
| M1 | **Screens on screen** | open a `.screen` file in a viewer window and see it drawn, with buttons that highlight; click through linked screens locally | `thea-screen` (types, loader, checks, `ResolvedScreen`), `thea-render`, a small `thea-view` program. Before the expression engine exists, `thea-view` lists each screen's conditions with a tick box for each (true or false), and shows placeholders as their names |
| M2 | **First call** | create an admin account, start the server, connect with the terminal, sign in, click through screens, go back and forward | `thea-server` skeleton, TLS, framing, CBOR messages, sessions and slots, screen resolving, asset cache, board list; minimal accounts (users table, Argon2id, sign-in handler, remember-me token) and `thea-admin user create` |
| M3 | **Who you are** | join as a new member, set flags, see screens change with conditions and placeholders, apply templates | joining, two-step sign-in, `thea-expr`, `If`, placeholders, templates, permissions |
| M4 | **Talk** | post in forums, send mail, see who's online, chat, page | forums, mail and private chat end-to-end encrypted (`e2e.md`), who's-online, chat rooms, paging, notifications, rich-text viewer and WYSIWYG editor (`content.md` §1) |
| M5 | **Files** | browse libraries, download with a queue and resume, upload, approve uploads, search, **mail attachments** (left over from M4, D-50) | libraries, transfers, previews, thumbnails, archive listings, FTS search |
| M6 | **The admin's chair** | use the terminal and viewer rebuilt in GTK4 (D-65); moderate from the terminal (who's online, the activity log, approvals); set the board up in its own configuration app, with no command line needed (D-64); set time and download limits | allowances and usage, credits, activity log, moderation windows in the terminal, the configuration app (with a Statistics window, D-60), scheduler |
| M7 | **Add-ons** | install an add-on and play a multi-user game in its window | Wasmtime host, WIT interface, Rust add-on SDK, one sample game, one form handler |
| M8 | **Ready to live with** | install from a `.deb`, back up and restore, run the starter board | packaging as `.deb` only (D-82), from a signed package source, systemd hardening, `thea-admin`, starter board; Debian only (Windows: whenever, below) |
| M9 | **Easy to install, easy to keep up to date** | install a board with one command; install the terminal with a double click; get new versions with the system's own updates, be told by the open board when one is waiting, see what changed, and undo one that can't open the board | `install.sh`, `.deb`s that add the package source, update notices, what's new, undoing an update, for Debian (`plan-m9.md`, D-87, D-90) |
| M10 | **The screen builder** (D-22, D-88) | make and change the board's screens in a window, see them as members will, and publish them, without writing RON by hand | the designer, with labels for screen readers, drafts and history, previews as a member, a visitor or the admin; the questions are below, settled one at a time |
| M11 | **Loose ends** (D-100) | use a board whose old known faults are fixed, hear a screen's sounds, and read specs that say what the program does | the old milestones' issues fixed, written down or closed with a reason; sounds on screens (#121); the builder's small things (#117); `plan-m11.md` |
| M12 | **An add-on SDK** (D-116) | write add-ons for what TheaBBS already offers with a real SDK, test them without a board, and check them before installing | a typed crate over the add-on interface, a pretend board for tests, `addon new` and `addon check`, teaching samples, an author's guide; no new capabilities; #149 |
| M13 | **Add-on plumbing** (D-102, postponed by D-116; may slide or never happen) | install add-ons others write for payments, age checks and legal duties | five general capabilities (outgoing http, opening a link, secret settings, a joining hook, a template until a date); #110 |

From the end of M4, each milestone ends with its two guides (terminal and admin) brought up to date and a test session by the most capable model working from them (**D-46**).

### M9: questions to settle before it starts

*Since 2026-12-17 (D-114, D-115) TheaBBS installs from the GitHub release page and updates from its programs' **Check for updates**; the signed package source, `install.sh` and updates through the system's updater below were dropped.*

*All answered by 2026-12-15 (D-87, D-90); the plan is `plan-m9.md`.* Asked for on 2026-12-14; to discuss, one at a time, when M9 begins:

1. **The install command.** *Decided 2026-12-15 (D-87): both the `install.sh` and `.deb`s that add the source themselves; two packages, not three.* Was recommended: a short `install.sh` from the GitHub release that adds a signed package source and installs the `.deb` from M8, so later updates are ordinary package updates. (Piping a script into a shell is the usual way; the script stays short and readable.)
2. **Updating the board.** Recommended: `thea-conf` checks the GitHub releases now and then, shows what changed, and on the admin's yes installs the new version, backs the board up first and restarts the server. Nothing updates without the yes.
Settled since: packages are `.deb` only (**D-82**), from one signed package source, which is the official channel for updates on Linux, for the board and the terminal alike; no Flatpak or AppImage. That answers most of 1 and 4, and 3 (the terminal updates with the system's other packages). Windows is not part of M9: see "Whenever" below.

3. **Where the terminal's updates come from.** D-11 decided that boards never send programs to members, and that still looks right: a member visits many boards, anyone can run one, and a board that could push a program would let one hacked board put software on every member's computer. Recommended instead: the terminal fetches its own updates, signed, from the project's releases, and asks before installing. A board that needs a newer terminal already says so (`min_terminal`, protocol versions), and the terminal then offers its update right there. Protocol versions keep old and new terminals and boards talking (`protocol.md` §4). This would change D-11 from "no self-updater" to "a signed self-updater from the project, never from a board".
4. **Installing the terminal.** On Linux the `.deb` (D-82), which the desktop's software center can open with a double click; on Windows an installer. Members are not expected to use a command line.
5. **Signing.** Settled by D-86: a release key whose main key stays offline, with a signing subkey on the build machine.
6. **The walled garden (D-84).** A board with it on never checks for updates; `thea-conf` says why and how to update by hand.

### M10: questions to settle before it starts

*All answered on 2026-12-15 (D-91 to D-97); the plan is `plan-m10.md`.* Listed as M10 began, settled one at a time.

1. **Where the builder lives, and what it edits.** *Decided 2026-12-15 (D-91): a window of its own, as recommended.* Recommended: a window of its own on the
   board's computer, grown from `thea-view` (it already draws screens and decides conditions
   with sample values), opened from `thea-conf`'s Documents and screens page, editing the
   board's screen folder directly; members see a published change at once (live reload).
   D-22 first imagined it as a mode of the terminal, editing over the connection from
   anywhere: more work (a new part of the protocol, and admin rights to change screens
   remotely), and against the grain of D-89 (the admin is at the board's computer).
   Remote editing could come later.
2. **How a screen is edited.** *Decided 2026-12-15 (D-92): on the picture, with panels, feature-packed: resize handles, snap to grid, and the rest of a form designer's tools.* Recommended: on the picture itself (select, drag, resize,
   draw), with a properties panel for the selected item and the item list beside it (a
   screen is a sequence: the list is its real structure), and undo. The RON stays readable,
   so hand-editing and the builder can be mixed.
3. **Drafts, history and publishing.** *Decided 2026-12-15 (D-93), as recommended.* Recommended: changes go to a draft members don't see;
   **Publish** puts it live in one step; each published version is kept (the last 20, say)
   and any can be put back. Publishing at a set time is a job, so it happens only while the
   board is open (D-89).
4. **Previewing as someone.** *Decided 2026-12-15 (D-94): See it as…, with real members too.* Recommended: "see it as" a visitor, a member of each of the
   board's templates, or the admin, using the board's real templates and flags, with
   `thea-view`'s sample values for the rest.
5. **Accessibility.** *Decided 2026-12-15 (D-95), as recommended, with the Tab order changed by clicking in turn.* Recommended: every button and field needs a label a screen reader can
   speak, and the builder won't publish without them; a keyboard order you can see and
   change.
6. **Packed or unpacked.** *Decided 2026-12-15 (D-96): packed on the board, not as recommended; M10 builds `screen pack` and `unpack` for hand-editing.* Recommended: screens stay unpacked folders on the board (live
   reload, hand-editing); the builder exports and imports packed `.screen` files to share
   screens between boards.
7. **A first draft from a description** *(D-97: later, with the sysbot; dropped with it, D-101)*.

### Back burner: the web terminal (was M11)

Put on the back burner by the admin on 2026-12-15 (**D-99**): no longer a milestone, and it may come back later. What it was to be: visit a board from a web browser, with nothing to install, from a link; the screen renderer in WebAssembly on a canvas, a WebSocket way in on the server, the windows (forums, mail, files, chat) rebuilt for the web, a board setting to turn it on (D-81).

Its questions, kept for when it returns:

1. **Private mail and private chat on the web**: *Decided 2026-12-15 (D-98): off, as recommended; keys never enter a browser.* Off, read-only, or on with a warning (the board serves the code that would hold the keys, D-81).
2. **Certificates** *(asked 2026-12-15; set aside with the web terminal, D-99)*: the web way in needs a recognized certificate; whether the server gets one itself (Let's Encrypt) or the admin puts it behind a web server they already run.
3. **What the web windows are built with**: plain HTML, or the same Rust code drawn on a canvas.
4. **Which browsers**: probably the current Firefox, Chrome-family and Safari, and phones if the screens can fit them.

Decided 2026-12-14 (asked for by the user): **the admin can switch the web way in off.** Off, a browser sees only the board's welcome and how to download the terminal. On, it sees everything the web terminal can do, and a way to download the terminal too. Where that link goes is up to the admin: on the welcome screen, or, for anyone not in the terminal, in the sign-in menu. A `client.web` fact (true in a browser) lets a screen show it only there.

### Near the end: the showcase

Asked for on 2026-12-14. Before TheaBBS goes out widely, design eye-catching demo screens together: a set that shows what the screen format can do, with pictures made with Flux.3, then screenshots of them in the README and on the GitHub page. To settle when it starts: which Flux.3 model and whether its licence lets its pictures ship in an Apache 2.0 repository and on boards; whether the demo screens become the starter board's (`starter/gen_starter.py` is out of date with the hand-edited screens, so that needs sorting first); and what the screenshots show.

### Whenever (high priority): Windows support for the terminal

Decided 2026-12-14: a high-priority item on the to-do list (`FOR-YOU.md`), not a milestone. No milestone waits for it, and it is done whenever the user gets to it. When it comes: the terminal cross-compiled on Debian for Windows (`x86_64-pc-windows-gnu` with `mingw-w64`, bundling GTK, `terminal.md`), so development stays on Debian and a Windows guest in VirtualBox is needed only to try the result; an installer; and where its updates come from (it has no `.deb`, D-82). Until then nothing is built that would keep the terminal from Windows (D-27).

### M12: add-on plumbing and an SDK (payments, age checks and legal tools by others)

Asked for on 2026-12-14 (D-85), narrowed on 2026-12-15 (**D-102**). **TheaBBS writes none of these add-ons**: no payment providers, no age checks, no "Legal Tools". Others write them, against general plumbing the board builds in and a good SDK.

- **The plumbing, five general pieces**, each a capability the admin grants: outgoing `http` to the hosts the manifest lists (never in the walled garden, D-84); opening a link in the member's browser, after the terminal shows the address and asks; secret settings (API keys) that can't be read back; a joining hook that adds fields and may refuse; putting a member on a template until a date. An add-on keeps its own records in its storage and the activity log; the board keeps no payment, age or takedown ledgers of its own.
- **The SDK**: the `addons/sdk` crate grown to cover every capability, documented function by function; a pretend board for `cargo test` (fake members, clock and http answers, and checks on what the add-on drew, logged or changed); `thea-admin addon new <name>` for a ready-to-build folder and `thea-admin addon check <file>` to explain what is wrong with one; and teaching samples against a pretend provider (a sandbox checkout that never takes money, an age question at joining), plainly not real payment or legal add-ons.
- **The law stays with the admin.** The guides say plainly that duties such as COPPA's minimum age, the DMCA process, members' data requests and reporting child sexual abuse material bind the admin, whether or not anyone's add-on is installed, and how to meet each by hand. TheaBBS gives tools, not legal advice.
- Questions for its plan, one at a time, when it starts (#110).

### Later: the control panel from another computer

Asked for on 2026-12-14; a to-do, not a milestone (issue #109). **The security questions below are talked through with the user before anything is built.** Today `thea-conf` opens the board's folder and database directly, so only someone signed in on the board's computer can use it. Reaching it over the network opens a new way in to every admin power.

- **Two ways to do it.** (a) Through SSH, which the admin may already use: `thea-conf` reaches the board over an SSH connection, and no new door is opened on the board; its safety is SSH's. (b) Through the board's own encrypted port: the admin signs in to an admin connection, and the server carries out what the control panel asks.
- **What (b) brings with it:** anyone on the internet can try to sign in as the admin, so two-step sign-in must be required, failed tries slowed down and logged, and the admin connection off by default. A control panel could be paired once, on the board's computer, and only paired computers let in, with a way to remove one whose laptop was lost. The admin connection could listen only on the home network or a VPN. A flaw in it gives away the whole board, so it gets its own review.
- **Some things could stay on the board's computer only:** the paths, keys and certificate, restoring a backup, and maybe erasing members.
- **Every remote change goes in the activity log**, with where it came from.
- **A walled-garden board (D-84)** takes the admin connection only from its own network.
- **Getting locked out:** at the board's computer, `thea-admin` always still works.

### Wish: an Android terminal for admin work

Asked for on 2026-12-14; a wish, not a milestone, priority low (issue #108). Narrowed on 2026-12-15 (D-104) to **admin features only**: an admin looks after the board from a phone (who's online, approvals, members, templates and allowances, the activity log), and members keep visiting from the desktop terminal. To settle when it comes: which admin tasks it offers first, how it signs in as an admin safely (two-step, D-18), and how it's published (an APK from the releases, F-Droid, or the Play Store).

### Later: other languages, the way Leah does it

Asked for on 2026-12-14; a to-do, not a milestone (issue #105). Modeled on the Leah app (its `src/userlang.rs` and its spec's "The user's language"):

- **The language comes from the desktop** for the programs people run there (`thea-term`, `thea-conf`): `LC_ALL`, `LC_MESSAGES`, then `LANG`, with `C` or nothing counting as `en-US`, and a setting to choose another.
- **Translations as gettext files** (`.po`, one per language), so translators use the usual tools; English stays the text in the code, and a missing translation falls back to it.
- **Numbers, dates, plurals, lists and sort order through ICU4X** (CLDR's data for every language), not written by hand.
- **On the board:** each member picks a language in their profile, and the server sends its own messages in it; a screen can have a version per language (`welcome.de/`), falling back to the board's own; the starter screens come in English first.
- Placeholders, flags, action names and screen names stay the same in every language: they are the language people program screens in, not text people read.

### Rejected: an AI sysbot

Asked for on 2026-12-14 (an AI helper that knew the house rules and talked with members, using the admin's own local model); rejected by the admin on 2026-12-15 (D-101). The builder's first draft from a description, which was to use it, went with it.

### Ideas added on 2026-12-14, from the user's own spec

The user's spec was read for anything worth adding; these were chosen. To settle one at a time when each comes up:

- **No port forwarding (M9, or a small milestone of its own).** A board at home is hard to reach today: the admin must open a port on the router, and many home connections can't. A board could instead be reachable by its key, with a connection made straight through the router where possible and through a relay where not (a library such as Iroh does this). Members keep the board's address and certificate pinning as now; only the way the bytes travel changes. To settle: whose relays (the project's, the admin's own, or both), and whether it is on by default.
- **Accessibility and the screen designer (with the designer, M10, D-22).** Every button has a label a screen reader can speak (the designer won't save one without it), a sensible keyboard order, the terminal works with Orca, and a text-only view of any screen. For the designer itself: drafts and a history of each screen's versions, publishing a screen at a set time, previewing it as a member, a visitor or the admin would see it, and themes shared between boards. (A first draft of a screen from a description was dropped with the AI sysbot, D-101.)
- **Moderation and upload checks (with the legal tools above).** Warnings, restrictions that end on their own (no posting for a week), a way for a member to appeal, and a public log of moderation actions without private details. For uploads: a malware scan with ClamAV (off by default; the admin installs it), spotting a file that is already in the libraries by its hash, and later checking against lists of known abuse material where the law and the providers allow it.
- **Updates that roll back (M9, question 2).** After an update the board checks itself; if it doesn't come up healthy, the backup taken just before is put back and the admin is told. *Taken into M9 as 9.4 (D-90): the admin is told and given one command to undo it.*
- **Phone-sized screens (with the web terminal, on the back burner).** A screen can have a portrait version, and buttons on a phone are large enough for a finger.
- **Boards sharing forums (a future milestone).** Forums carried between boards, first in the old style of passing messages from board to board, later perhaps with ActivityPub so the wider web can follow along.
- **Voice rooms (a future milestone).** Talking, not only typing, in a room on the board.
- **Post-quantum encryption: already done.** The terminal and board agree their keys with X25519 and ML-KEM-768 together (rustls with aws-lc-rs), which protects today's traffic from a future quantum computer. A test (`thea-net` `tls.rs`, `the_key_exchange_is_post_quantum`) keeps it that way.

Side projects, separate from TheaBBS:

- **Door-game bridge** (after M8, D-21) and the **ultra-modern** project: later.

Notes for the ultra-modern edition, collected as decisions are made:

- **Social features** (#82): profiles with pictures, friends and followers, and a wall each member posts on, as a BBS might have grown into had they lasted.
- **Real payments** (PayPal and similar) for memberships or downloads (**D-14**); the user may run it for a model railroading board. TheaBBS keeps points only, and its points ledger (`data-model.md`) is kept separate so that a money ledger can sit beside it later rather than replace it.
