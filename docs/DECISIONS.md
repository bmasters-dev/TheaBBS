# TheaBBS decisions

Updated 2026-12-14. Every open question from the specifications, with options and a recommendation. The drafts already assume each recommendation, so answering "agree" changes nothing; answering otherwise tells me what to rewrite.

Answer in any form, for example "agree all except D-09: QUIC, D-17: invite".

## Already decided

| # | Decision | Date |
|---|---|---|
| — | Project name **TheaBBS** (renamed 2026-12-14, D-70) | 2026-12-13 |
| D-66 | The code lives in its own repository, **`~/TheaBBS`**, with a fresh history; GitHub **bmasters-dev/TheaBBS** (issues, wiki), private at first and public since D-76; replaces D-07 | 2026-12-14 |
| D-76 | The repository **is public** (switched by the sysop 2026-12-14); alpha notice, SECURITY.md, CONTRIBUTING.md (issues welcome, no pull requests yet) | 2026-12-14 |
| D-77 | Versions **0.MILESTONE.FIX** (0.6.0 ends M6), one for all programs; tags, CHANGELOG.md, GitHub releases with a Linux build; first release v0.6.0 when M6 closes | 2026-12-14 |
| D-78 | **GitHub Discussions** on, with GitHub's categories: questions (Q&A), ideas and boards (Show and tell) go there, bugs in issues; the new-issue page points the way | 2026-12-14 |
| D-79 | **Nightly backups** as a scheduled job, on from the start: daily at 04:00, keeping the newest 7 of its own; hand-made backups never deleted (brought forward from M8) | 2026-12-14 |
| D-80 | **M7, add-ons**: sample game trivia for everyone on; sample form handler a poll; the core hooks and capabilities; installed from a folder or `.theaaddon` and granted by the sysop, no signatures yet | 2026-12-14 |
| D-81 | **Two ways in**: the dedicated terminal stays the main one (end-to-end encryption you can trust, boards at home without a domain); a **web terminal** comes later as one of the last milestones (M10, now M11 by D-88), for convenience | 2026-12-14 |
| D-82 | **Packages: `.deb` only** on Linux, for the board and the terminal, from a signed package source, and the one channel updates come through; Debian is the system TheaBBS is written and tested for. No Flatpak or AppImage. Windows, unscheduled, gets its own installer when its support comes | 2026-12-14 |
| D-83 | **Modern words**: sysop → admin, handle → username, caller → member (visitor where guests count), call → visit, log in/off → sign in/out, page → chat request, who is on → who's online, bulletins → announcements, conference → forum, node → connection, new user → new member ("broadcast" stays). Everything people see or type, the wiki, and the code; history left as written; the old names stay as aliases | 2026-12-14 |
| D-84 | **Walled garden**: one board switch, off by default. While on, only the admin makes accounts (joining closed, no guests, no invitations) and the board never connects out to anything, updates included; every feature that would reach out checks it. Built after D-83, before 0.7.0 | 2026-12-14 |
| D-85 | *(Narrowed by D-102: we write none of the add-ons, and build five general capabilities.)* **Legal and money tools are add-ons only**: payments and verified age (one add-on per provider), and one **Legal Tools** add-on with the minimum age at join, DMCA, members' data download and the child-abuse material procedure; the admin installs each on purpose; the board builds in only the plumbing they connect to (capabilities, hooks and the records it keeps). The duties stay with the admin either way | 2026-12-14 |
| D-86 | **M8, ready to live with**: the package source on GitHub Pages; a release key whose main key stays offline, with a signing subkey on the build machine; three packages (`theabbs`, `theabbs-terminal`, `theabbs-common`) for amd64 and arm64; install, then `sudo theabbs-setup`; a `theabbs` group for `thea-conf`; `--from` moves an existing board; no firewall rule; tried on a VirtualBox VM (the three packages became two, D-87) | 2026-12-14 |
| D-87 | **M9 question 1, the install command**: both a one-line `install.sh` for admins (adds the signed source, installs `theabbs`, runs setup) and `.deb`s that add the package source themselves, so a double-clicked terminal keeps itself up to date. To make that work, `theabbs-common` folds into `theabbs-terminal` (fonts, icons, key and source) and `theabbs` depends on it: two packages, not three | 2026-12-15 |
| D-88 | **The screen builder is M10**, right after M9; the web terminal moves to M11 | 2026-12-15 |
| D-89 | **Hobby boards: nothing runs unless the admin has it open.** TheaBBS is for small hobby boards on the admin's own computer, not for companies with network administrators. The board runs only while its window is open, and closing it stops the board and everything of it (scheduled jobs included); nothing starts with the computer. The package's board runs in that window inside systemd's sandbox (`theabbs-board`), not as a system service; the launcher's board has a window of its own too. Changes D-86 question 5 | 2026-12-15 |
| D-90 | **M9 question 2, updating the board**: only through the system's software updates; TheaBBS never looks for updates itself. It adds notices (the open board says a newer version is installed, `thea-conf` shows what changed) and a way back (`sudo theabbs-setup --undo-update` when a new version can't open the board) | 2026-12-15 |
| D-91 | **M10 question 1, where the builder lives**: a window of its own on the board's computer, grown from `thea-view`, opened from `thea-conf`, editing the board's screen folder directly; not a mode of the terminal (changes D-22's first idea); remote editing perhaps later | 2026-12-15 |
| D-92 | **M10 question 2, how screens are edited**: on the picture itself, like a form designer, with a properties panel and the item list beside it; **feature-packed** (the admin's word): resize handles, snap to grid and to other items, alignment tools, multi-select, rulers and zoom, a toolbox, undo and redo, and more (the list in the details); **snap boxes** and **layouts** (the admin's idea) | 2026-12-15 |
| D-93 | **M10 question 3, drafts and publishing**: the builder saves to a draft members never see; **Publish** puts it live in one step; the last 20 published versions of each screen are kept and any can be put back; publishing at a set time is a job (runs only while the board is open) | 2026-12-15 |
| D-94 | **M10 question 4, previewing**: a **See it as** menu: a visitor, a member of each of the board's templates, a real member picked by username, or the admin, from the board's own templates and flags, with `thea-view`'s sample values for the rest | 2026-12-15 |
| D-95 | **M10 question 5, accessibility**: every button and field needs a label a screen reader can speak, and the builder won't publish without them (it lists what's missing and jumps to each); the Tab order is shown as numbers on the canvas and changed by clicking in turn | 2026-12-15 |
| D-96 | **M10 question 6, packed on the board**: the builder saves each screen as one packed `.screen` file (as the format spec says); hand-editing goes through `thea-admin screen unpack` and `screen pack`, which M10 builds; live reload follows packed files too | 2026-12-15 |
| D-97 | **M10 question 7, a first draft from a description**: not in M10; it comes with the AI sysbot, which links the board to the admin's own local model. *Dropped with the sysbot (D-101).* | 2026-12-15 |
| D-98 | **Web question 1, private mail and chat**: off on the web; keys never enter a browser; the web says letters are waiting and points to the terminal | 2026-12-15 |
| D-99 | **The web terminal goes on the back burner** (the admin, 2026-12-15): no longer a milestone; it may come back later. D-81's design, D-98 and the open questions are kept for then | 2026-12-15 |
| D-100 | **M11 is loose ends** (the admin's choice, 2026-12-15): the old GitHub milestones' issues fixed, written into the specs or closed with a reason; sounds on screens (#121); the builder's small things (#117); `plan-m11.md` | 2026-12-15 |
| D-101 | **No AI sysbot** (the admin, 2026-12-15): rejected, not postponed. With it goes the builder's first draft from a description (D-97), which was to use its model | 2026-12-15 |
| D-102 | **#110 narrowed** (the admin, 2026-12-15): TheaBBS writes no payment, age or legal add-ons; it builds five general capabilities (outgoing http, opening a link, secret settings, a joining hook, a template until a date) and a real SDK (typed crate, a pretend board for tests, `addon new` and `addon check`, teaching samples); milestone **M12**, after M11. Changes D-85 | 2026-12-15 |
| D-105 | **Star ratings** for pictures, videos and music in every library, over every member's rating, **weighted by stars** so 1-star bandits can't drag a file down; priority high (the admin, 2026-12-15, #124) | 2026-12-15 |
| D-104 | **The Android terminal is for admin work only**, low priority (the admin, 2026-12-15): running the board from a phone, not visiting it (#108) | 2026-12-15 |
| D-103 | **Music in the libraries** (the admin, 2026-12-15, in M11): a built-in music player with a queue, cover art as thumbnails, and its own stream allowance (`music_bytes`), apart from video's | 2026-12-15 |
| — | Screen files in **RON** | 2026-12-13 |
| — | Canvas **1920 × 1080** by default, per-screen canvas allowed, background fills the margins | 2026-12-13 |
| — | A dedicated **graphical terminal**, not a browser | 2026-12-13 |
| — | No text (ANSI) view of screens; plain telnet callers get a one-line greeting | 2026-12-13 |
| D-03 | Database: **SQLite** ("can't see TheaBBS having enough users to justify PostgreSQL") | 2026-12-13 |
| D-09 | Transport: **TCP + TLS 1.3** over the internet (no dial-up or phone lines) | 2026-12-13 |
| D-10 | Message encoding: **CBOR** | 2026-12-13 |
| D-36 | Private mail and private chat are **end-to-end encrypted** ("even sysop can't read it if not addressed to him"), from their first version in M4 (`e2e.md`); start confirmed by the user | 2026-12-13 |
| D-37 | Key backup **on the server, locked with a separate passphrase**; optional printed recovery code | 2026-12-13 |
| D-38 | Private chat history kept **only in each user's terminal**, encrypted there | 2026-12-13 |
| D-24 | Terminal toolkit: **egui (eframe)** | 2026-12-13 |
| D-25 | Screen renderer: **tiny-skia + cosmic-text**; images (JPEG, PNG and others) placed on screens, proven in the prototype | 2026-12-13 |
| D-04 | Rust toolchain: **rustup stable** (1.99), pinned in `rust-toolchain.toml` | 2026-12-13 |
| D-07 | Version control: replaced by D-66 | 2026-12-13 |
| D-01 | Program names: **thea-server, thea-term, thea-admin**; our own names only (renamed 2026-12-14, D-70) | 2026-12-13 |
| D-02 | Server: **one async process** for every caller | 2026-12-13 |
| D-05 | Packaging: **.deb** via cargo-deb, with a systemd service | 2026-12-13 |
| D-06 | Default port **28800** (a 28.8k modem; unassigned at IANA, below Linux's temporary ports) | 2026-12-13 |
| D-08 | Board trust: **trust on first use** without a domain, name-checked certificates with one | 2026-12-13 |
| D-11 | Terminal updates: **board announces, caller downloads**; no self-updater | 2026-12-13 |
| D-12 | Dropped connection: session **held 60 seconds** for reconnecting | 2026-12-13 |
| D-13 | Profile: **handle + optional real name**; board-defined extra fields; collect as little personal data as possible | 2026-12-13 |
| D-14 | Credits: **points only** in TheaBBS; real payments (PayPal and similar) belong to the later modern edition | 2026-12-13 |
| D-15 | Limits: **a full system of time and download limits**, unlimited by default | 2026-12-13 |
| D-16 | Unset permissions: **open**, except replace files and delete anyone's messages (closed) | 2026-12-13 |
| D-17 | Joining: all four modes available, chosen at setup (`init`), changeable later; **default sysop approval** | 2026-12-13 |
| D-18 | Two-step login: **optional per user**; the sysop has the **option** to require it for sysops or for everyone (`require_two_step`, off by default) | 2026-12-13 |
| D-19 | Sysop powers: **seven separate admin powers**, each defaulting to the `sysop` flag | 2026-12-13 |
| D-20 | Internet e-mail and message networks: **not in the first version**; room left for later | 2026-12-13 |
| D-29 | Text format: **our own rich text** with a WYSIWYG editor of our own design; Markdown only as typing shortcuts and import | 2026-12-13 |
| D-30 | Forums: **flat by default**, tree view as a per-user option | 2026-12-13 |
| D-26 | Fonts: **Liberation Serif/Sans/Mono** plus Cinzel, a script face and symbol fonts | 2026-12-13 |
| D-27 | Platforms: **Linux and Windows** (Windows tested in VirtualBox); macOS untested until a Mac is available | 2026-12-13 |
| D-28 | Slot windows: **separate desktop windows** ("MDI is basically out these days") | 2026-12-13 |
| D-21 | Door games: **yes, after M8**, through an emulator bridge | 2026-12-13 |
| D-22 | Screen editor: **after M8**; hand-written RON screens with live reload until then | 2026-12-13 |
| D-23 | Add-ons: **WebAssembly** (the old-plugin part was dropped, D-67) | 2026-12-13 |
| D-31 | Screen format 1 includes **gradients, rounded/transparent images and animated GIF/WebP** | 2026-12-13 |
| D-32 | Form validation: **rules in the screen file**, checked in the terminal and again on the server | 2026-12-13 |
| D-33 | Handles: **ASCII only** (letters, digits, space, _ - .) | 2026-12-13 |
| D-34 | Remember me after two-step login: **trusted device for up to 90 days**, revocable from the profile | 2026-12-13 |
| D-35 | Add-on items: **RON text in the screen format**, with a Rust helper library | 2026-12-13 |
| D-39 | Screens are **one-file packages** (zip: screen.ron + images, sounds, fonts), with an unpacked folder form for editing | 2026-12-13 |
| D-67 | The old-plugin track is **dropped**; new add-ons stay WebAssembly (D-23) | 2026-12-14 |
| D-68 | License: **Apache 2.0**; the repository was private at first and is public since 2026-12-14 (D-76) | 2026-12-14 |
| D-69 | Documentation on the **GitHub wiki**, published from the repository's files (`scripts/wiki.py`) | 2026-12-14 |
| D-70 | The project is renamed **TheaBBS**; programs **thea-server, thea-term, thea-view, thea-admin, thea-conf** | 2026-12-14 |
| D-71 | The logo and mascot: **Thea, a pixel-art goddess** with a crown of rays | 2026-12-14 |
| D-72 | Download ratios with a **free start**; carry-over of unused download bytes | 2026-12-14 |
| D-73 | Uploaders earn a **share** of what members pay for their files, off at first | 2026-12-14 |

## Decide first (they shape M0 to M2)

These affect the first code. The rest can wait until their milestone.

### D-03 Database: SQLite or PostgreSQL? (`data-model.md`)
- **A. SQLite** in one file: nothing to install or run, trivial backups, plenty for a personal board.
- B. PostgreSQL: a separate server; worth it only for very many simultaneous callers or several server machines.
- **Recommendation: A.** The data layer is kept behind one module, so a later switch stays possible.
- **Decided 2026-12-13: A (SQLite).**

### D-09 Transport: TCP + TLS or QUIC? (`protocol.md`)
- **A. TCP + TLS 1.3**: works through every firewall and router; our own framing gives each slot its own channel.
- B. QUIC (UDP): built-in streams, so a stalled download cannot hold up a screen even on a lossy line; but UDP is blocked on some networks, and it needs more code.
- **Recommendation: A.** The framing keeps the door open to QUIC later.
- **Decided 2026-12-13: A (TCP + TLS 1.3).**

### D-10 Message encoding: CBOR, postcard or Protocol Buffers? (`protocol.md`)
- **A. CBOR**: newer versions can add fields that older ones ignore; works directly with Rust types.
- B. postcard: smallest and fastest, but any change to a message breaks older terminals.
- C. Protocol Buffers: the best tooling for versioning, but a separate schema language and generated code.
- **Recommendation: A.**
- **Decided 2026-12-13: A (CBOR).** The user asked about end-to-end encryption at the same time: see D-36.

### D-24 Terminal toolkit (`terminal.md`)
- **A. egui (eframe)**: quickest to build, cross-platform, floating windows built in, can be themed retro.
- B. iced: tidier structure, more work for free-form drawing and floating windows.
- C. Slint: polished declarative UI, less suited to many floating windows.
- D. All custom on winit + wgpu: full control of every pixel, by far the most work.
- **Recommendation: A**, with the screen renderer in its own crate so the toolkit can be swapped later.
- **Decided 2026-12-13: A (egui).** Replaced by **D-65** (GTK4, done in M6 step 6.0).

### D-25 Screen renderer (`terminal.md`)
- **A. tiny-skia (CPU) + cosmic-text**: simple, identical output everywhere, fast enough for screens that change only on navigation.
- B. vello (GPU): faster for animation-heavy screens, but newer and more moving parts.
- **Recommendation: A.** Transitions still run on the GPU. Checked 2026-12-13: `prototypes/render/` draws a gradient background, a rounded button, a hatch fill clipped to an ellipse, a Bézier, and rotated, wrapped, gradient-filled text with a shadow (Liberation fonts only). It compiled first time against tiny-skia 0.12.0 and cosmic-text 0.19.0; see `prototypes/render/expected.png`.
- **Decided 2026-12-13: A. The user added: screens must be able to place images (JPEG, PNG and so on); the prototype now draws a JPEG (Cover, rounded) and a PNG with transparency (Contain, 80 % opacity).**

### D-04 Rust toolchain (`architecture.md`)
- **A. rustup stable** (1.99 here), pinned per project in `rust-toolchain.toml`.
- B. Debian 13's packaged Rust (1.85): steadier, but older, and many current libraries need a newer compiler.
- **Recommendation: A.**
- **Decided 2026-12-13: A.**

### D-07 Version control (`architecture.md`)
- **Replaced by D-66** (2026-12-14).

## Architecture

### D-01 Component names (`architecture.md`)
- **A. Plain names**: `thea-server` (server), `thea-term` (terminal), `thea-admin` (admin tool).
- **Recommendation: A** for program and package names. Boards are free to use their own themes on their screens.
- **Decided 2026-12-13: our own names only.** The names themselves changed on 2026-12-14 (D-70).

### D-02 One server process (`architecture.md`)
- **A. One async process** for everything.
- B. A split: a database server plus one program per line.
- **Recommendation: A.** Changes then reach every live session at once.
- **Decided 2026-12-13: A.**

### D-05 Packaging (`architecture.md`)
- **A. `.deb` packages** built with cargo-deb, with a systemd service.
- B. A plain tarball and a manual install.
- **Recommendation: A.**
- **Decided 2026-12-13: A.**

### D-06 Network port (`architecture.md`)
- **28800**: a 28.8k modem, a nod to BBSing in general. It sits below Linux's temporary ports.
- **Decided 2026-12-13: 28800, chosen by me at the user's request. Checked: IANA lists 28590-28999 as unassigned.**

## Protocol

### D-08 How the terminal trusts a board (`protocol.md`)
- **A. Trust on first use** for boards without a domain (remember the board's key, warn if it changes, as SSH does), and normal name-checked certificates (not pinned, since they are renewed) for boards with a domain.
- B. Normal certificates only: every board needs a domain name and Let's Encrypt.
- **Recommendation: A.**
- **Decided 2026-12-13: A.**

### D-11 Terminal updates (`protocol.md`, `terminal.md`)
- **A. No automatic updates.** The board says a newer terminal exists; the caller downloads it from the board's library or a release page.
- B. Self-updating terminal with signed packages.
- **Recommendation: A** for now. A self-updating program is a security feature to do well or not at all.
- **Decided 2026-12-13: A.**

### D-12 Surviving a dropped connection (`protocol.md`)
- **A. Keep the session for 60 seconds** so a reconnecting terminal gets its windows back.
- B. A dropped connection ends the session, as with a modem.
- **Recommendation: A.**
- **Decided 2026-12-13: A.**

## Accounts and data

### D-13 Real names (`data-model.md`)
- **A. Handle required; one optional free-text "real name"**; boards can add their own profile fields.
- B. Fixed first/middle/last name and address fields.
- **Recommendation: A.**
- **Decided 2026-12-13: A. The user's reason: privacy matters far more now, and laws (such as the GDPR) limit what may be collected. Treat this as a principle: collect the minimum.**

### D-14 Credits (`accounts.md`)
- **A. Points only, no real money.** Boards use them for file prices, game prizes and "buying" templates.
- B. Real payments through a payment provider.
- C. No credits at all.
- **Recommendation: A.**
- **Decided 2026-12-13: A for TheaBBS. The later ultra-modern edition should support real payments such as PayPal (the user may run it for a model railroading board).**

### D-15 Time and download limits (`accounts.md`)
- **A. A full system of time and download limits, with unlimited defaults.** Retro limits are available for a board that wants them.
- B. Drop limits entirely.
- **Recommendation: A.**
- **Decided 2026-12-13: A.**

### D-16 Permissions nobody set (`accounts.md`)
- **A. Open, except "replace files" and "delete anyone's messages"**, which stay closed until set.
- B. Everything open.
- C. Everything closed until set.
- **Recommendation: A.**
- **Decided 2026-12-13: A.**

### D-17 How new users join (`accounts.md`)
- Options: open / **sysop approval** / invitation code / closed. A board can change it at any time.
- **Recommendation: sysop approval as the default**, since this is a private board.
- **Decided 2026-12-13: all four modes offered at setup and changeable later; default sysop approval.**

### D-18 Two-step login (`accounts.md`)
- **A. Optional TOTP (authenticator app) for any user**, not required.
- B. Required for sysops.
- C. None.
- **Recommendation: A**, with B one setting away.
- **Decided 2026-12-13: A, plus a board setting require_two_step = none | sysops | everyone (user's addition). Users who must have it are taken to set-up at their next login.**

### D-19 Sysop powers (`accounts.md`)
- **A. Seven separate admin powers** (users, files, forums, screens, settings, chat, monitor), each defaulting to the `sysop` flag.
- B. One `sysop` flag that allows everything.
- **Recommendation: A.** With the defaults it behaves like B until you hand out a single power.
- **Decided 2026-12-13: A.**

## Content

### D-20 Internet e-mail and message networks (`content.md`)
- **A. Not in the first version.** The design leaves room for them.
- B. Internet e-mail in the first version.
- C. A classic message network (FidoNet, QWK) in the first version.
- **Recommendation: A.**
- **Decided 2026-12-13: A.**

### D-29 Text format for documents, messages and mail (`content.md`)
- **A. Markdown** with a few retro extensions (color, font, centering).
- B. A rich-text editor format of our own.
- **Recommendation: A.**
- **Decided 2026-12-13: B. Own rich-text format (blocks and styled runs; RON files, CBOR in the database) with a WYSIWYG editor built on cosmic-text; Markdown kept as typing shortcuts and for import. See content.md §1.**

### D-30 Forum display (`content.md`)
- **A. Flat by default, with a tree view** as an option per user.
- B. Tree only.
- C. Flat only.
- **Recommendation: A.**
- **Decided 2026-12-13: A.**

## Terminal

### D-26 Font set (`terminal.md`)
- **A. Liberation Serif, Sans and Mono** (the same letter widths as Times New Roman, Arial and Courier New, so text laid out for those fonts wraps the same), plus Cinzel, a script face and symbol/dingbat fonts.
- B. Another set you prefer.
- **Recommendation: A.**
- **Decided 2026-12-13: A.**

### D-27 Terminal platforms (`terminal.md`)
- **A. Linux and Windows from the start, macOS best effort.**
- B. Linux only at first.
- **Recommendation: A**, if any of your callers use Windows. Otherwise B saves a little work early on.
- **Decided 2026-12-13: A, with testing: Windows in a VirtualBox guest, cross-built on Debian; macOS cannot be tested here (Snow Leopard is too old for Rust programs, which need 10.12+, and macOS VMs are licensed only on Apple hardware).**

### D-28 Slot windows (`terminal.md`)
- **A. Windows inside the main window**, as in Windows 3.1 programs.
- B. Separate desktop windows.
- **Recommendation: A.**
- **Decided 2026-12-13: B. Separate desktop windows via egui viewports; the main window keeps the screen, menus and status bar.**

## Later

### D-21 Door games (`addons.md`)
- **A. Later**: an add-on bridge that runs classic doors in an emulator and shows them in a window.
- B. Never.
- **Recommendation: A, after M8.**
- **Decided 2026-12-13: A, after M8.**

### D-22 Screen editor (`admin.md`)
- **A. After M8**, as a mode of the terminal. Until then: hand-written screens with live reload, error overlays and coordinate helpers.
- B. Build the editor early, before the board itself.
- **Recommendation: A.**
- **Decided 2026-12-13: A.** Scheduled by D-88 as milestone M10.

### D-23 Add-on technology (`addons.md`)
- **A. WebAssembly components** (sandboxed, stable versioned interface, hot reload, CPU and memory limits).
- B. Native Rust libraries: fastest, but unsafe and tied to the compiler version.
- C. Separate processes over a local socket: any language, crash-proof, more machinery.
- D. A scripting language (Rhai or Lua): easiest for small things, weak for games.
- **Recommendation: A.** C is planned anyway as the local automation interface for scripts on the host.
- **Decided 2026-12-13: A. WebAssembly components for new add-ons.** (The old-plugin part was dropped, D-67.)

## Screens

### D-31 Modern visual extras (`screen-format.md` §6.1)
- **A. In format 1: linear and radial gradient fills, rounded corners and opacity on images, and animated GIF/WebP.** The renderer handles them at little cost.
- B. Only the classic feature set in format 1; extras in a later format version.
- C. Also video and animated vector items now.
- **Recommendation: A.** It's the "cheat a little" for a modern look. Video and animation can come with a later format version.
- **Decided 2026-12-13: A.**

### D-32 Form validation (`screen-format.md` §7.3)
- **A. Basic rules in the screen file**: required, maximum length, number ranges, and a pattern. The terminal shows problems before sending, and the server checks again.
- B. Validation only in the handler that receives the form.
- **Recommendation: A.**
- **Decided 2026-12-13: A.**

## Added after the review of the drafts

### D-33 Characters allowed in handles (`accounts.md` §1)
- **A. ASCII only**: letters, digits, space, `_`, `-`, `.`. No look-alike tricks ("Ѕysop" with a Cyrillic S), simple and retro.
- B. Any language's letters, with normalization and a check against mixing alphabets. Friendlier for non-English names, and a fair amount of care to get right.
- **Recommendation: A.** Real names (free text) can use any characters.
- **Decided 2026-12-13: A.**

### D-34 Does "remember me" skip the two-step code? (`accounts.md` §2)
- **A. Yes, for a token issued after a two-step login, for at most 90 days** (a "trusted device").
- B. No: the code is asked at every login, even with a token.
- **Recommendation: A**, which is how most services behave.
- **Decided 2026-12-13: A.**

### D-35 How add-ons hand screen items to the server (`addons.md` §4.1)
- **A. As RON text in the screen format**, parsed and checked by the same code as screen files. The add-on interface does not change when the screen format gains an item kind.
- B. As typed records in the WIT interface: errors show up when the add-on is compiled, not when it runs, but every new item kind means a new interface version.
- **Recommendation: A**, with an SDK crate that builds the RON from Rust types, so Rust add-ons still get compile-time checks.
- **Decided 2026-12-13: A.**

## Added for end-to-end encryption (D-36)

### D-36 End-to-end encryption of private messages (`e2e.md`)
- **Decided 2026-12-13: yes**, for private mail and one-to-one chat. Built into M4 from the first version of mail, so no plain-text private mail ever needs converting.

### D-37 How a user's keys reach their other computers (`e2e.md` §3)
- **A. A backup on the server locked with a separate passphrase** (not the login password, which the server sees when checking it). A new computer downloads it and asks for the passphrase. A printed recovery code can be offered as well.
- B. A recovery code only, shown once when the keys are made; the user keeps it on paper.
- C. Keys stay on one computer; a lost computer means lost old mail.
- **Recommendation: A**, with the recovery code as an option.
- **Decided 2026-12-13: A.**

### D-38 Private chat history (`e2e.md` §5)
- **A. Kept only in each user's terminal, encrypted there**; the server forgets each line once delivered.
- B. Not kept at all: a private chat disappears when the window closes.
- C. Kept on the server, encrypted, so it follows the user to other computers. Older lines then depend on the key backup, which weakens forward secrecy.
- **Recommendation: A.**
- **Decided 2026-12-13: A.**

## Added while deciding (2026-12-13)

### D-39 Screens carry their own images (`screen-format.md` §3)
- A. **Screen package**: a `.screen` is a zip with `screen.ron` and its images, sounds and fonts; an unpacked folder form for hand-editing and live reload.
- B. Images inside the RON text as base64.
- C. Keep separate files and links, with link checking.
- **Recommendation: A.**
- **Decided 2026-12-13: A (the user asked for one file per screen so that moved images cannot break it).**

### D-40 Local-network-only mode (asked for 2026-12-13)
- The user asked for a switch so the server takes calls only from the local network; off, it takes calls from the internet.
- As built: the setting `server.local_only` in the board's database, off by default, read again every second so it changes without a restart. Local means this machine and private addresses (10/8, 172.16/12, 192.168/16, link-local, IPv6 fc00::/7 and fe80::/10); 100.64/10 (shared by internet providers) is not local. Callers from elsewhere are dropped at once, without a greeting, so the board does not announce itself.
- Switched with `thea-admin access local | internet` until the sysop windows (M6) get it.
- **Decided 2026-12-13 by the user's request; details as above.**

### D-41 Which flags and templates screens may use (plan-m3.md Q2)
- A. **Only marked ones**: screens may set, clear and toggle only flags defined as screen-settable, and apply only templates marked screen-applicable.
- B. Any flag and any template.
- **Recommendation: A**, so a mistake in a screen cannot grant `sysop` or other powers. The template half was added while building: without it, `ApplyTemplate` could hand out any flag a template carries.
- **Decided 2026-12-13: A, taken on the user's standing instruction to go with recommendations while they are away (`FOR-YOU.md`).**

### D-42 Spell check (asked for 2026-12-13)
- The user asked for built-in spell checking in mail, forum posts and chat, "with its own non external library".
- **Our own code**, a `thea-spell` crate: no system spell checker (Hunspell, Aspell, the desktop's), no online service and no spell-checking crate. It runs **in the terminal only**, so drafts never leave the caller's machine; that matters most for end-to-end encrypted mail and private chat (D-36).
- **The dictionary is bundled** in the terminal: English from SCOWL (Kevin Atkinson's word lists, under a permissive license that is kept with the list).
- **American spelling by default** ("color", "center"); a caller can switch to British or to both in the terminal (D-43).
- Wrong words are underlined as you type. Suggestions come from edit distance with a keyboard-aware ranking. Each caller has their own "add to my dictionary" list kept in the terminal, and "ignore" lasts for one message. URLs, numbers, handles, placeholders and code are not checked.
- **Decided 2026-12-13 by the user.** The spelling was first "Both", then changed to American by default (D-43).

### D-43 American English (asked for 2026-12-13)
- The user: "This is an American program", with American English the default.
- The program's own text is in **American English**: code, messages, screens, the starter board, file formats and docs. The early drafts had been written with British spelling by mistake; nobody had decided it.
- **Formats keep reading old files**: `colour` and `Centre` in screens and documents load as `color` and `Center`, so boards made before the change keep working. CSS color names accept "grey" and "gray", as CSS does, and `thea-admin locked grey` still works.
- The spell checker is **American by default**, with British or both as a choice per caller (D-42).

### D-44 Unset forum permissions follow the one below them (found while building 4.4)
- The forum "implies" rules say `write` and `add_topic` give `read`. With TheaBBS's open defaults (D-16), that meant setting only `read` to `sysop` left the conference open to everyone, because the unset `write` and `add_topic` are open and imply `read`. A sysop would expect closing `read` to close the conference.
- **Rule**: an unset `write` is as open as `read`; an unset `add_topic` is as open as `write`; an unset `delete_own` is as open as `write`. Only a permission the sysop **set** gives the ones it implies, so `write: "helpers"` still lets helpers read a conference whose `read` is closed.
- Moderators (`admin.forums`) may do everything in every conference. Guests may read where `read` allows but never write.
- **Decided 2026-12-13, taken on the standing instruction to go with the recommendation (`FOR-YOU.md`).**

### D-45 Paging details (found while building 4.5)
- **Paging hours default to "always"** when the sysop has not set them: a new board's sysop can be paged at once, and `thea-admin paging-hours 18:00-23:00` (or `never`) narrows it.
- **"Do not disturb" lasts for the call**, so nobody stays unreachable by forgetting it.
- **Guests may page the sysop** (the usual way a visitor asks for access) **but not other callers**, so an anonymous visitor cannot pester members.
  - *Changed 2026-12-13 after the end-of-M4 test session (#45):* a page now opens an end-to-end private chat (4.9, D-52), and guests have no keys, so a guest's **Page sysop** offers to leave the sysop a message instead. The same goes for members waiting for approval (#38). The way a visitor asks for access is kept; only the live chat is gone.
- **A page rings for one minute**; a caller may have one page ringing at a time.
- **"Page the sysop" rings every caller holding `admin.chat`** who is not busy; the first to accept takes it. When nobody can be paged, the caller may leave a message, kept in `sysop_messages` until mail (4.8) turns such messages into system mail.
- **Decided 2026-12-13, taken on the standing instruction to go with the recommendation (`FOR-YOU.md`).**

### D-46 Guides and a test session at the end of each milestone (asked for 2026-12-13)
- The user asked for a documentation session followed by a testing session with the most capable model at max effort, starting at the next whole-numbered milestone (the end of M4).
- **Two separate guides**: one for the terminal (callers) and one for sysops, each written for its reader.
- **Then a test session by Fable 5.2 at max effort** (the user wrote "Febel 5.5 Max"; there is no Fable 5.5, so this is taken to mean the current Fable at max effort). It works only from the guides and the programs, so it tests both.
- **Every milestone from then on** (M5, M6, M7 and so on) ends the same way: both guides brought up to date, then a test session working from them.
- **Decided 2026-12-13 by the user; first at the end of M4 (`plan-m4.md`), then at the end of each later milestone.**

### D-47 Chat room details (found while building 4.6)
- **Guests can't chat**: like forums, where guests read but never write. A visitor joins to talk.
- **Mentions are `@handle`**, any case, with the whole handle (handles with spaces work: `@Night Owl`); the mentioned caller gets a notice wherever they are on the board.
- **Flood limit**: 5 lines in 10 seconds by default, changed in `[chat]` in `thea-server.toml`; a line past it is not passed on, and only its sender is told.
- **Logs**: a room keeps lines only while its log is on; latecomers see the last 30. Turning the log off deletes what was kept. Lines are at most 500 characters.
- **Decided 2026-12-13, taken on the standing instruction to go with the recommendation (`FOR-YOU.md`).**

### D-48 Where the terminal keeps private keys (plan-m4.md Q2)
- The user asked what storing many keys in the operating system's keyring would mean, since the keyring belongs to the OS account. Points raised: the keyring protects the account rather than the person (any program running as the user can usually read it once the desktop is unlocked); it is missing on headless machines, SSH sessions and some desktops; every entry shows in the user's password manager, where it can be deleted by mistake; it does not travel with a copied home folder; and the `keyring` crate brings D-Bus code and differs between systems. Only the terminal would use it, and only for the people who log in from that computer; the server never holds private keys.
- **Decision**: **one entry** in the system keyring, a random thea-term master key. Every private key, for every board and handle, lives in **one file** in the terminal's folder, encrypted with that master key. Contacts' public keys are not secret and sit in an ordinary file.
- **Without a keyring** (or when it fails), the same file is locked with the key passphrase instead, asked once per call.
- **If the keyring entry is lost**, the keys come back from the server's key backup with the key passphrase (D-37).
- **Decided 2026-12-13 by the user.**
- Built (4.7) as one key file per board and handle, all locked with the same master key: the same single keyring entry, and a damaged file loses one board's keys, not all of them.

### D-49 Hybrid post-quantum encryption keys (found while building 4.7)
- `e2e.md` planned X25519 keys for age. age 0.13 now keeps plain X25519 only behind its "legacy" feature and offers **hybrid post-quantum** keys (`age1pq…`: ML-KEM-768 together with X25519) as the current kind.
- **Decision**: use the hybrid keys. Mail kept on a server for years is exactly what someone could record now and open later with a quantum computer; the hybrid is still at least as strong as X25519 alone. The cost is bigger public keys (about 2 KB instead of 62 characters), which only matters on the wire, once per contact.
- Signing stays Ed25519 (`ed25519-dalek` 3).
- On Linux the keyring is reached with `secret-service` 6 directly; the `keyring` crate's Linux store pulled in old D-Bus crates flagged as unmaintained by `cargo audit`.
- **Decided 2026-12-13, taken on the standing instruction to go with the recommendation (`FOR-YOU.md`).**

### D-50 Mail attachments come in M5 (plan-m4.md Q3)
- Mail in M4 (step 4.8) is sent without attachments. Attachments come in **M5**, with file transfers, since they are files and use the same transfer, resume and allowance code (`e2e.md` §4: each encrypted with its own key, carried in the message).
- The user's condition: **we must remember to go back and put them in.** So they are written into the M5 line of `roadmap.md` and kept open as `ISSUES.md` #33 until built, and M5's plan must list them as a step.
- **Decided 2026-12-13 by the user.**

### D-51 Mail details (found while building 4.8)
- **Each person's copy is separate**: deleting or archiving a letter changes only your copy. A letter to yourself lands in both Sent and Inbox.
- **Limits** in `[mail]` in `thea-server.toml`: 20 recipients a letter, 256 KiB sealed, 50 letters a day; 0 turns the daily limit off.
- **A recipient without keys can't be written to yet** ("Pat has not set up private mail yet"); **system mail to them waits**, and is sealed and delivered when they make keys. It waits unsealed, so only the board's own words ever wait: never anything a member wrote.
- **Messages for the sysop** left when paging is closed are kept as before and **also sent as system mail to everyone holding the `sysop` flag**, so the sysop sees them at the next call.
- **Signature warnings**, not refusals, when the signing key isn't the one remembered for the sender or the letter names someone other than who sent it: the reader sees the letter with a red warning above it. A signature that doesn't verify at all hides the letter.
- **Decided 2026-12-13, taken on the standing instruction to go with the recommendation (`FOR-YOU.md`).**

### D-52 Private chat keys made per chat (found while building 4.9)
- `plan-m4.md` 4.9 planned Olm one-time keys published on the server beside the public keys. Both callers are online whenever a private chat happens (it starts from an accepted page), so the keys can be made fresh for each chat and swapped through the relay instead.
- **Decision**: each chat makes **new Olm keys** on both sides; the offer and the opening are **signed with the long-term signing key**, checked against the keys the terminal remembers (and the "keys changed" warning). Nothing new is stored on the server, there is no pool of one-time keys to run out or be drained, and the keys are gone when the window closes.
- **Olm v1**, because `vodozemac` keeps v2 behind an experimental feature.
- History stays on each terminal (D-38): the last 1000 lines per contact, sealed to the caller's own keys.
- **Decided 2026-12-13, taken on the standing instruction to go with the recommendation (`FOR-YOU.md`).**

### D-53 Files waiting for approval are closed by default (found while building 5.1)
- D-16 left every area permission open except `replace` and `delete_any`, so `view_new` and `download_new` were open: every caller would have seen and fetched uploads the sysop hadn't looked at yet. `plan-m5.md` 5.2 says the opposite: pending files are seen only by their uploader and the sysop.
- **Decision**: `view_new` and `download_new` are **closed until set**, like `replace`. The uploader always sees their own pending files, and `admin.files` sees them all. A sysop who wants them open sets them: `thea-admin permission set view_new true`.
- **Decided 2026-12-13, taken on the standing instruction to go with the recommendation (`FOR-YOU.md`).**

### D-54 Picture galleries (plan-m5.md 5.5)
- A library can show as **thumbnails**, like any photo gallery, or as a **detailed list** (file name, title or description, size, uploader, date uploaded).
- **The sysop sets each library's default view**; a caller can switch, and their choice is remembered.
- **Scrolling, not pages**, with more thumbnails loaded as the caller scrolls ("Facebook style").
- **A slider sets the thumbnail size.**
- Details left to Claude: slider from 64 to 320 points, starting at 160; thumbnails made once on the board at 320 pixels; a "pictures 301–340 of 1,600" line for where you are.
- **Decided 2026-12-13 by the user.**

### D-55 The picture viewer (plan-m5.md 5.5)
- **Clicking a thumbnail opens a viewer** in the Files window: the picture as large as the window allows.
- **F11** makes the viewer full screen, and **F11** again leaves full screen.
- **← and →** step to the previous and next picture in the library (in the order the gallery shows); **Esc** goes back to the gallery.
- The board makes a large copy on request (at most about 1600 pixels on the long side) and keeps it; the original comes only with **Download**.
- **Videos get the same**: thumbnails in the gallery, and a place in the viewer. How they play is still open (see the next decision).
- **Decided 2026-12-13 by the user.**

### D-56 Videos stream in the viewer; pictures are viewed (plan-m5.md 5.5b)
- **Videos are streamed** in the viewer: playback starts while the rest arrives, with pause and seeking. **Download** is there as well, to keep the file.
- **Pictures are viewed** in the viewer (the board's large copy, D-55), with **Download** to keep the original.
- Built on **GStreamer** in the terminal (Debian and KDE ship it; it plays what the caller's computer has codecs for). The board sends the bytes asked for, by range, on the Transfers channel's way of doing things; it does not convert videos. A video the caller's computer cannot play says so, and offers Download.
- Chosen over playing in the desktop's own player (simpler, but outside TheaBBS) and over playing after a whole download.
- **Decided 2026-12-13 by the user.**

### D-57 Separate allowances for streaming, viewing and downloading
- **Streaming** a video counts against a new **streaming allowance**.
- **Viewing** a picture (the board's large copy) counts against a new **viewing allowance**.
- **Downloading** either one counts against the **download allowance**, as before; streaming and viewing never touch it.
- Like the others (D-15), the new ones are set per template for call, day, week, month and ever, and are unlimited unless the sysop sets them.
- **Units**: streaming counts **bytes** sent (`stream_bytes`), like downloads; seeking back over what already arrived in the same call is not charged again. Viewing counts **pictures** (`view_files`); the same picture again in the same call counts once.
- **Guests only see file lists**: no viewing, no streaming, no downloading (the guest template gets 0 for all of them), and the gallery shows them the list (Details) rather than thumbnails.
- Starter **new user** and **restricted** templates: unlimited, as every allowance is until the sysop sets it.
- **Decided 2026-12-13 by the user.**

### D-58 What Search covers (found while building 5.6)
- Documents have no permissions of their own: the screens that link them decide who sees them, so a search of "all documents" could show one meant only for, say, sysops.
- **Decision**: Search covers **every document** in the documents folder **except those the sysop lists** in `[search] hide_documents` (a name, or a folder for everything in it). Screens can still open hidden ones. Chosen over a list of searchable documents (safer, but a board would find no documents until the sysop wrote one) and over working out which screens a caller can reach (too easily wrong).
- **Members** are found by handle, location and the first line of what they wrote about themselves, never by real name or e-mail. **Guests** get no members (they see file lists only, D-57); they can find files, messages in conferences open to them, and documents.
- Every word must be there; the last may be the start of a word. At most 50 results of each kind.
- **Decided 2026-12-13, taken on the standing instruction to go with the recommendation (`FOR-YOU.md`).**

### D-59 How many attachments a letter may carry (plan-m5.md Q6, 5.7)
- A letter carries **at most 10 files**, **25 MiB together** (the sizes after encryption), set in `[mail]` as `attachments` and `attachment_mib`. The terminal checks as files are added; the board checks again when the letter is sent.
- Files go up encrypted before the letter is sent. Uploads not yet sent with a letter may take up to twice those limits, and go a day after they were uploaded (the board checks whenever someone uploads an attachment).
- Saving an attachment is free: it doesn't count against the download allowance (D-57).
- **Decided 2026-12-13, taken on the standing instruction to go with the recommendation (`FOR-YOU.md`).**

### D-60 Statistics for the sysop: views, streams and downloads (asked 2026-12-13)
- **Where**: `thea-admin stats` now (the whole board, `stats user <handle>`, `stats file <library> <name>`); a Statistics window among the sysop windows in M6, on the same numbers (`thea_server::stats`).
- **What**: pictures viewed, videos streamed, files downloaded (finished, with unfinished ones apart), bytes streamed and downloaded, and different members; for today, this week, this month and ever, then the most used files and most active members (a member's files; a file's members), with `--days` and `--top`.
- **Counting**: each counts **once per member, file and day** in the board's time zone, so seeking through a video, or downloading over two calls, is one use; bytes are summed exactly. Chosen over once per member and file ever (repeat use never shows) and over every start (one person scrubbing a film counts many times).
- **Per member**: totals **and which files**, seen only by the sysop (in M6: whoever holds `admin.users`). The starter house rules say so: "What the sysop can see: which files you download, which pictures you view and which videos you watch, and when."
- Built from what the allowances already record (`file_downloads`, `media_charges`), so the history starts with M5; migration 0016 only adds indexes.
- **Decided 2026-12-13 by the user.**

### D-61 Upload credit is earned, and moderators check uploads first (asked 2026-12-13)
- **The worry**: someone uploads junk (a generated test-pattern video, say) just to earn download time. A test pattern is a perfectly valid file, so no automatic check can tell; exact copies were already refused by hash, and approval already came first, but approving gave credit at once, the same share for every file, so the biggest junk earned the most.
- **Credit is earned by use**: after a moderator approves an upload, its uploader earns `[files] upload_credit` percent of its size each time a *different*, approved member finishes downloading it, for at most `credit_cap` members (10). The uploader's own downloads, members waiting for approval, and files the sysop put in the folder earn nothing. Junk nobody wants earns nothing, however big. Chosen over credit set by the moderator at approval (rests on judging every file) and over no credit at all.
- **Moderators** (holders of `admin.files` on the library) check uploads **in the Files window**: a **Waiting for approval** list; a pending file's details show what it looks like; **Download**, **View** and **Play** are free for them (and for the uploader) while it waits. Then **Approve**, **Approve with bonus** (a one-off amount of download allowance, in MiB) or **Reject** with a reason, which deletes it. The uploader is told by system mail, at once if on, else at their next call. The command line has the same (`file approve --bonus`, `file reject --reason`).
- **Near-copies are flagged, never refused**: the board compares a "looks like" fingerprint of each thumbnail (pictures, and a video's frame) and tells the moderator "Looks like: main/sunset.png". Look-alikes can be honest (a series of photos), so a person decides.
- **Decided 2026-12-13 by the user** (four questions, each the recommendation).

### D-62 The sysop can switch moderation off, per library, and trust members (asked 2026-12-13)
- **Per library**: `library set <name> --moderated no` lets callers' uploads into that library in at once, with no moderator; `--moderated yes` puts the check back. Every library starts moderated, the starter's Uploads too, so nothing changes until the sysop says so.
- **Trusted members**: whoever holds the flag `trusted_uploader` has uploads approved at once in every library (`user flag <handle> +trusted_uploader`, or a template that grants it). Every board defines the flag (migration 0018).
- Moderators' own uploads skipped the wait already (D-61). The terminal's Send a file dialog says which applies: "Others can see it as soon as it arrives" or "A moderator looks at new files…".
- **Credit is unchanged**: still earned only when other members download the file (D-61), so an unmoderated library is no faster way to earn allowance than a moderated one.
- **Decided 2026-12-13 by the user**: a per-library switch, plus trusted members (asked as one question with a follow-up).

### D-63 Buttons can carry icons (asked 2026-12-14)
- **Asked**: "Buttons should also be capable of having icons. 16x16, 32x32 and so on. Icons are images. Not ico files."
- **Decision**: every `Button` takes an optional `icon: Some(Icon(src, size, place))`. `src` is an ordinary picture asset in `img/` (PNG, JPEG, GIF, WebP, BMP); `.ico` is refused by the screen check with a plain message. `size` is square, in screen pixels (default 32, 8 to 512), so it scales with the screen. `place` is `Left` (default), `Above` or `Right` of the caption; with no caption it is centered. Too big for the button, it shrinks to fit. `ImageButton` draws no icon.
- **Chosen for you** (the user asked for the feature, not the layout): left of the caption by default, as on 1990s toolbars; size in screen pixels rather than real pixels, as everything else on a screen is. Terminals from before this ignore the icon.
- Also confirmed then: `tip` on buttons and hotspots already worked, and shows nothing when left out (the sysop guide now says so).

### D-64 Moderation in the terminal, configuration in its own app, everything in a GUI (asked 2026-12-14)
- **The worry**: sysop tools only inside the terminal need a running board and a login, so they can't set the board up or fix it when it won't start; and the sysop wants to be a caller and a sysop at once.
- **Decision**: two places, split by the job.
  - **The terminal** keeps the work done **while on the board**: moderation and watching callers (who is on, disconnecting, the activity log, approving uploads and members, forum and chat moderation, broadcasts, paging). These open as their own desktop windows beside the caller's own, and one member may be on from two terminals at once, so being a caller and a sysop at the same time is never in the way.
  - **A separate configuration app** does the setting up: board settings, libraries, conferences, rooms, templates, flags, permissions, members' accounts, screens' checks, statistics, backups. It works on the board's own files, so it works whether the board is running or not.
- **Where the app runs**: on the board's own computer, working on the board folder whether the board is running or not; nothing new faces the internet. Changes reach a running board at once, as the admin tool's do. Remote use, for a board on a server with no desktop, can come in M8 over the board's own TLS connection. (Asked 2026-12-14, the recommendation.)
- **Its name**: `thea-conf`, window title "TheaBBS Configuration". (Asked 2026-12-14, the recommendation.)
- **Its look**: a modern desktop app, built with **GTK4** (the `gtk4` crate), the toolkit of the sysop's other programs (Leah), so all of them look and behave alike; on KDE it takes the Breeze GTK theme. (Asked 2026-12-14: "I want to keep that going across all my apps.")
- **Everything has a GUI.** `thea-admin` stays for scripts and for those who like it, but nothing may need it: every command gets a way in one of the two programs.
- **Decided 2026-12-14 by the user**: "Perhaps the terminal tools should be restricted to moderation tasks and we use a separate app for configuration. What I don't want is to have to use command line for anything. We can have that but I want to be able to do everything with a gui too."

### D-65 The terminal and the viewer move to GTK4 in M6 (asked 2026-12-14)
- **Asked**: after `thea-conf` was set on GTK4 (D-64) to match the sysop's other programs, whether `thea-term` (egui since M1) should follow. Answer: "Lets do it and get it over with": now, in M6.
- **Decision**: `thea-term` and `thea-view` are rebuilt on **GTK4** (the `gtk4` crate) in M6, before the new sysop windows, so those are written once. All TheaBBS desktop programs then share one toolkit and look like the sysop's other programs.
- **What stays**: the screen renderer (`thea-render`, tiny-skia) draws screens exactly as now, into a GTK drawing area; the protocol, the network, keys, transfers, the rich-text format, the cache, and every behavior and test of M1 to M5. What changes is the windows and widgets around them: the board list, login dialogs, Files, gallery and viewer, Mail and its editor, Forums, Chat, Search, Transfers, Keys, Settings.
- **Gained**: GTK's own text editing and spelling hooks, native file dialogs and drag and drop, real separate windows on Wayland, and GStreamer's GTK video sink for the player.
- **Cost**: M6 is much bigger; Windows builds must bundle GTK (planned for M8 then; unscheduled since 2026-12-14, done whenever the user gets to it).

### D-66 The code moves to its own repository and a private GitHub (decided 2026-12-14)
- **Decision**: the code lives in its own repository, `~/TheaBBS`, with a **fresh git history** that starts from one clean first commit.
- **Where it goes**: a **private GitHub repository**, `bmasters-dev/TheaBBS`. Issues go to its issue tracker, and the documentation to its wiki.
- **Who commits**: commits are made as `bmasters-dev`, with GitHub's no-reply address.
- **A commit check** refuses names that must stay out of the project. The list lives outside the repository, in `~/TheaBBS_Secrets/forbidden_names.txt`.
- **Replaces D-07** (local git only, no GitHub).
- **Decided 2026-12-14 by the user.**

### D-67 The old-plugin track is dropped (decided 2026-12-14)
- **Decision**: the old-plugin track is **dropped from TheaBBS**, by the owner's decision.
- **New add-ons stay WebAssembly** (D-23).
- Running old plugins may become a separate future project, with no connection to TheaBBS.
- **Decided 2026-12-14 by the user.**

### D-68 License: Apache 2.0 (decided 2026-12-14)
- **Decision**: TheaBBS is licensed under the **Apache License 2.0** (`LICENSE`; `license = "Apache-2.0"` in `Cargo.toml`). The user: "I want to make it public, apache 2.0 but the repository is set to private for now."
- **Checked**: every dependency allows it (all are MIT, Apache, BSD or similar; two offer a GPL or LGPL choice beside MIT or Apache). GTK and GStreamer are LGPL system libraries, loaded at run time. The bundled fonts (OFL) and word lists (SCOWL) keep their own licenses.
- **Before going public**: the repository's visibility is the user's switch on GitHub.
- **Decided 2026-12-14 by the user.**

### D-69 Documentation on the wiki, published from the files (decided 2026-12-14)
- **Asked**: the user wants all the documentation on the wiki. Where should the master copy live?
- **Options**: A. The files in the repository stay the master copy, and a script publishes them to the wiki. B. The wiki only. C. The guides, decisions and plans in the wiki only, the specs in both.
- **Decision: A** (the user's choice, as recommended). `README.md`, `docs/` and `guides/` are published by `python3 -I scripts/wiki.py publish`: a page per file, Home, a sidebar, links between pages that work on the wiki, a note on each page naming its file. Docs and code still change in one commit, and the tests that read `expressions.md` and `screen-format.md` keep checking the docs against the code.
- **Rules**: only committed text is published. Publishing refuses when the wiki was edited on the website since the last publish (`wiki.py diff` shows the edit; it is copied into the file first), and when a page holds a forbidden name (D-66). The same is done for Leah.
- **When**: after each change to the docs is committed and pushed.

### D-70 The project is renamed TheaBBS (decided 2026-12-14)
- **Why**: the first working name, RetroBBS, and the terminal's name, retroterm, were already used by an older, active open-source project in the same field (a multimedia BBS for 8-bit home computers, on GitHub since 2021, with its own terminal, screen editor and plugins under those names). Two BBS projects with one name would be confused, and theirs came first. Renamed while the repository was private and a day old, when it cost least.
- **Asked**: the user names their projects after women, like Leah; they chose **TheaBBS** (Thea: Greek for "goddess"; Theia, the Titan of sight and shining light). No BBS or terminal on GitHub used the name. A trademark search before going public is still to do.
- **Names**: every program starts with `thea-`, because `thead` reads "the ad" and `theaterm` "theater-m":

| Before | Now |
|---|---|
| RetroBBS | TheaBBS |
| `retrobbsd` | `thea-server` |
| `retroterm` | `thea-term` |
| `retroview` | `thea-view` |
| `retrobbs-admin` | `thea-admin` |
| `retroconf` (planned, D-64) | `thea-conf` |
| `retrobbs-screen`, `-proto` and the other libraries | `thea-screen`, `thea-proto` and so on |
| `/etc/retrobbs/retrobbsd.toml` | `/etc/theabbs/thea-server.toml` |
| `RETROTERM_*`, `RETROBBS_*` | `THEA_TERM_*`, `THEABBS_*` |
| app ids `org.retrobbs.…` | `org.theabbs.Term`, `org.theabbs.View` |

- **Kept**: a board made before the rename keeps working. `TheaBBS.sh` renames its `retrobbsd.toml` and `retrobbsd.log` once. `thea-term` moves its old folders (`~/.config/retrobbs`, `~/.cache/retrobbs`) to the new names once, and copies a master key from the keyring's old entry (`retroterm`), leaving that entry as it is.
- **Not kept**: the signing labels of end-to-end mail and private chat now say TheaBBS, so letters sealed on a test board before the rename no longer verify, and safety numbers change. Nothing was live.
- **Decided 2026-12-14 by the user.**

### D-71 The logo and mascot: Thea in pixels (decided 2026-12-14)
- **Asked**: ten logo ideas for the goddess Thea (a radiant profile, an eye of light, the letter theta, a signal halo, a pixel-art goddess, a temple with a screen for a doorway, a torch, a laurel T, a constellation, an art deco face).
- **Decision**: number 5, **the pixel goddess**: Thea drawn in 16 × 16 pixels, with a crown of rays, gold hair and robe, on midnight indigo. The user: "#5 it is. That's our project mascot going forward."
- **Colors**: gold `#E9B44C`, hair `#B9822B`, ivory `#F7EFDC`, midnight indigo `#1C1F3F`.
- **Files**: `scripts/make-icons.py` holds her pixel map and draws `assets/logo/theabbs.svg` and the PNG icons in `assets/icons/hicolor/` (16 to 256 pixels, whole pixels per cell so she stays crisp). Change her there, never in the drawn files.
- **Where she shows**: the window icon of `thea-term` and `thea-view` (on Wayland, from the `.desktop` file that packaging adds, ISSUES.md #4), the README and the wiki's Home page.

### D-72 Download ratios and carry-over (decided 2026-12-14)

- **Asked** (plan-m6 Q3 settled that both come, off until set; this is how a ratio starts): a new member with no uploads yet. Options: a free start, strict (no uploads, no downloads), or the ratio only past the normal allowances.
- **Decision**: **a free start**. A ratio of N means N bytes (or files) downloaded for each one of the member's **approved** uploads still on the board, after a free start set on the template. Pending and rejected uploads earn nothing.
- **Where**: four allowances for the period `ever` only, so templates, members' own overrides and `ApplyTemplate` Minimum handle them like the rest: `ratio_bytes`, `ratio_files`, `ratio_free_bytes`, `ratio_free_files`. Unset is no ratio. For example: `thea-admin template allow Member ratio_bytes ever 3`.
- **What it bounds**: everything downloaded ever (upload credit, D-61, counts in the member's favor) against the free start plus N × approved uploads. What is left is `user.left.ratio_bytes` and `_files`, and it also bounds `user.left.download_bytes` and `_files`. A download refused by the ratio says so and says that uploading helps. Guests have no ratio.
- **Carry-over**: `[files] carry_over_percent` of what a member left unused of their day's, week's or month's download bytes is added to the next one, at most `carry_over_cap_mib` (0: no cap). Off (0) at first. Only the period just before carries, measured against today's allowance.

### D-73 Uploaders' share of file prices (decided 2026-12-14)

- **Asked** (step 6.3): when a member pays credits for a file another member uploaded, does the uploader earn some? Options: a share set by the board, off at first; no, prices only take credits out; or always the full price.
- **Decision**: **a share, off at first**. `[files] credit_share_percent` (0 by default) of each price paid goes to the file's uploader, as a `share` row in the ledger. A member pays for a file once ever, so an uploader earns once per member, as with upload credit for bytes (D-61).
- **With it**: prices are per library (`thea-admin library price`) or per file (`file price`, 0 takes the library's). The member is asked before paying; a resumed or repeated download is never charged again; the uploader and moderators checking pending uploads never pay. A balance that does not cover a price or a `Purchase` is refused before anything is written, and a spend never takes a balance below 0, even from two calls at once.

### D-74 Removing a member (decided 2026-12-14)

- **Asked** (#62, step 6.5): when the sysop removes a member, what happens to their posts, mail and uploads? Options: keep what they wrote for others, shown as by a former member, and delete the rest; delete everything they wrote; or only lock the account.
- **Decision**: **keep what they wrote for others, with an erase option for data-protection requests**, "taking into consideration any legal requirements". **Remove** deletes the account row: posts, uploads and chat lines stay, unlinked, shown as by "a former member"; their own copies of mail, keys, flags, allowances, credits and sessions go; letters others hold stay with them. **Remove and erase**, for a member who asks for their data to be erased (the GDPR's right to erasure, and laws like it), also deletes their posts (each keeps its place in the thread, empty, as a moderator's delete does), uploads with their files, chat lines, the messages they left for the sysop, their activity-log entries and login records, and takes their name off letters others hold.
- **With it**: either way the handle is held for 90 days (`retired_handles`, migration 0023), so nobody can join as them at once and pass for them; a join is told only that the handle is taken. `thea-admin handles allow` lets go of it sooner. The board's only sysop cannot be removed. A member who is on is logged off within a second. The log keeps "removed the member Ann", but an erasure is logged without the name. Backups made before a removal still hold the member (admin.md §2a).

### D-75 Profile pictures and reports (decided 2026-12-14)

- **Asked** (step 6.7, the sysop's request for profile pictures): are a member's pictures seen at once, or only after the sysop approves them?
- **Decision**: **seen at once**, with a **Report** button on every profile that goes to the sysop. "If they get a few reports it's taken offline": when enough different members have reported a profile (3 at first, a board setting; 0 turns hiding off), its picture and what its member wrote are hidden from members until the sysop looks at it. The sysop then says it **looks fine** (the reports go and it is shown again), removes the picture, or clears what was written.
- **With it**: the sysop wants **community moderation like this to spread** to other things members put on the board, "if something gets reported so many times it gets hidden". So reports are stored by kind and target (`reports`, `hidden`, migration 0026), and profiles are only the first kind. Every picture is decoded under strict limits and drawn again by the board (a square JPEG of 256 pixels and one of 96), so nothing of the original file is kept: no camera data and no GPS position.

### D-76 The repository goes public (decided 2026-12-14)

- **Asked** (the sysop): should the GitHub repository be made public?
- **Decision**: **yes**, and the sysop made it public the same day. TheaBBS has grown into its own program, and being public lets search engines find it and friends follow it. The sysop changes the visibility on GitHub by hand; no script or tool here does it.
- **With it**: the README says plainly that TheaBBS is alpha and shows the main menu. `SECURITY.md` asks for security problems to be reported privately through GitHub, and `CONTRIBUTING.md` welcomes ideas and bug reports as issues but takes no pull requests yet. The private list of names (D-66) stays with the maintainer; `scripts/check.sh` skips that check, saying so, where the list is missing, so a fresh clone passes.
- **Stays out**: no converter for other programs' screen files goes into this repository.
- **Decided 2026-12-14 by the user.**

### D-77 Versions and releases (decided 2026-12-14)

- **Asked** (the sysop: "we need to set up versioning"): which numbering, what a release is, and when the first one comes.
- **Decision**: **semantic versions below 1.0 that follow the milestones**, `0.MILESTONE.FIX`: 0.6.0 ends M6, 0.6.1 fixes it. One version for all the programs, set in the top `Cargo.toml`; `-dev` between releases; 1.0.0 when the sysop calls TheaBBS stable.
- **A release** is a tag `vX.Y.Z`, a section in `CHANGELOG.md`, and a GitHub release (a pre-release while below 1.0) with a **ready-to-run build for x86-64 Linux**, so friends can try it without Rust. `scripts/release.sh` builds, tries and publishes it; `docs/releasing.md` has the routine.
- **The first release** is **v0.6.0, when M6 closes**, after the guide test's findings are fixed. Until then the programs say 0.6.0-dev.
- **With it**: every program answers `--version`. The programs find their fonts, icons and starter board beside their own folder (`share/theabbs/`), so a release runs from wherever it is unpacked; this settles that part of packaging, and the `.deb` stays in M8. The internal crates no longer pin each other's version numbers.
- **Decided 2026-12-14 by the user.**

### D-79 Nightly backups (decided 2026-12-14)

- **Asked** (the sysop: "how can we make backups a scheduled job?"): planned for M8, it was brought forward. Should the job be on from the start, for new boards and for boards made before it?
- **Decision**: **on**, daily at 04:00 (after the tidying jobs), keeping the newest 7 scheduled backups, without library files, in the board's `backups/` folder. A board never backed up is how boards are lost, and seven backups without library files are small.
- **With it**: scheduled backups have their own name (`theabbs-auto-<time>.zip`), and only those are ever deleted, so a backup made by hand is safe. How many are kept, library files and the folder are board settings, on the Backups page and in `thea-admin backup keep|library-files|folder`; the time and the on/off switch are the job's, like every job. Neither kind of backup takes the other's folder.
- **Decided 2026-12-14 by the user.**

### D-80 The shape of M7, add-ons (decided 2026-12-14)

- **Asked** (`plan-m7.md`, Q1 to Q4, one at a time): the sample game, the sample form handler, which hooks and capabilities come in M7, and how add-ons are installed and trusted.
- **Decision**: the sample game is **trivia for everyone on at once** (one question to every player, a timer, scores, credits for the winner), with questions written for TheaBBS. The sample form handler is **a poll** (the question and answers in its settings, votes through a form, results as bars, `poll.voted` in conditions). M7 brings **the core hooks**: windows with shared state, values and functions, generated items, form handlers, events and scheduled jobs; and the capabilities `storage`, `log`, `clock`, `ui`, `users.read`, `users.flags`, `users.credits`, `mail.send`, `notify` and `screens.navigate`. Upload checks, mail filters, viewers, `http`, `forums.*`, `files.*` and `users.allowances` wait until a real add-on needs them.
- **Installing**: an add-on is a folder or a `.theaaddon` file (a zip of the folder), installed from `thea-conf`'s **Add-ons** page or `thea-admin addon install`. The sysop reads what it asks to do, in words, and nothing runs until it is granted. No signatures in M7: the sandbox and the grant protect the board.
- **Decided 2026-12-14 by the user.**

### D-81 A web terminal beside the dedicated one (decided 2026-12-14)

- **Asked** (the sysop: the pros and cons of a dedicated terminal against a web browser): could callers use a browser instead, as large web applications show is possible?
- **Weighed**: a browser needs nothing installed, runs on every device, is always the board's own version, and takes links. Against it: the board would serve the code that does the encrypting, so a hostile or hacked board could read keys and letters, the reason D-11 keeps boards from sending programs; a browser needs a recognized certificate and a domain, where a terminal remembers a home board's own key; function keys, separate windows, sound and resumable downloads all fight the browser; and the GTK windows would be rebuilt for the web. Whether a community is closed is the board's choice (join modes), not the client's, and the protocol is documented and open, so neither way is a walled garden.
- **Decision**: **both**. The dedicated terminal stays the main way in, for security and everything it does; a **web terminal** comes as one of the last milestones (**M10**, after M9), for convenience. The renderer and the protocol carry over (WebAssembly in a canvas, over a WebSocket); the windows are rebuilt for the web. A board turns it on if it wants it, and it tells callers plainly that private mail and private chat are safest in the terminal.
- **Decided 2026-12-14 by the user.**

### D-82 One package format: `.deb` (decided 2026-12-14)

- **Asked** (the sysop): a `.deb`, but also a Flatpak, and AppImages if possible; which would be the official channel for automatic updates.
- **Weighed**: a `.deb` from a signed APT repository suits the board side (a systemd service under its own user, updated through apt); a Flatpak suits only the desktop programs (it can't be a service that starts at boot) and would have made the terminal update with the desktop; an AppImage runs anywhere without installing but bundles GTK4 and GStreamer awkwardly and has no update channel of its own. Each format is more to build, sign and test.
- **Decision**: **`.deb` for everything** on Linux: the board's programs and the terminal, from one signed package source, which is also the official channel for updates (M9's updater drives it with the sysop's approval). TheaBBS is written and tested for Debian (and so for Ubuntu, which shares its packages); other distributions, Flatpak and AppImage are not planned. Windows, which has no `.deb`, gets its own terminal installer when Windows support comes. On 2026-12-14 the user took Windows support out of the milestones: it is done whenever they get to it (roadmap, "Whenever").
- **Decided 2026-12-14 by the user.**

### D-83 Modern words in place of the old BBS ones (decided 2026-12-14)

- **Asked** (the sysop): a sweep through the whole system, "sysop" to the more modern "admin", "handle" to "screen name", and anything else dated. On reflection the user chose **username** over "screen name" (which now reads as late-90s), since it is both what members sign in with and what everyone sees.
- **The words**:

  | Old | New |
  |---|---|
  | sysop | admin (the flag `sysop` becomes `admin`; the Sysop menu, the Admin menu) |
  | handle | username (`user.handle` → `user.username`) |
  | caller | member; visitor where guests count too |
  | call (a stay on the board) | visit ("30 minutes a visit") |
  | log in, log off | sign in, sign out |
  | page, paging | chat request ("Ask the admin to chat", "Invite to chat") |
  | who is on | who's online |
  | bulletins | announcements |
  | conference (a forum group) | forum |
  | node | connection |
    | new user | new member |

- **Kept as it is**: "broadcast" (a message to everyone online). The user asked whether it was really dated; it isn't: current apps use it the same way, and it says what it does.
- **Where**: everything a person sees or types: the terminal, `thea-conf`, `thea-admin` (commands and options), the starter board, the screen and expression language (placeholders, conditions, actions, handler and screen names), the built-in flag and permission names, the add-on interface (not yet released, so it changes outright), the guides, the docs and the wiki.
- **Kept working**: the old names stay accepted as aliases (`{user.handle}`, `bbs.sysop`, `Page`, `--sysop`, `login.screen`), so existing boards and screens go on working unchanged, as the British spellings did (American English). Stored data that people name (the `sysop` flag) is renamed by a migration.
- **Code too** (the user, later the same day: "all through the repository as well"): internal names, comments and database columns change as well, so the public code reads the same as the docs; columns and stored names are renamed by migrations (released migrations are never edited).
- **Left as written**: historical records only (these decisions, past release notes, test reports), since they record what was true when written.
- **When**: after the end-of-M7 test session, so its report matches what it tested; before 0.7.0.
- **Decided 2026-12-14 by the user.**

### D-84 A walled-garden mode (decided 2026-12-14)

The user asked for a mode where "memberships have to be set up by admin only, no user side registrations allowed, the system can't call out for anything, not even updates."

- **One switch**, `board.walled_garden`, off by default, in `thea-conf` and `thea-admin`, and written to the activity log when it changes.
- **Accounts**: while it is on, the board behaves as join mode `closed` whatever the join setting says (no joining, no invitation codes, no join screen), and guests are off. Accounts come only from the admin (`thea-admin user create`, `thea-conf`). Turning it off brings back the join settings as they were, untouched.
- **Nothing goes out**: the board makes no outgoing connection of any kind. Today it makes none anyway (add-ons have no `http`, there is no updater yet), so the rule is mostly for what comes later, and each such feature checks the switch and refuses, saying why: the M9 updater (updates are then installed by hand, from a `.deb` copied in), add-ons asking for `http` (refused at install, or not granted), payments and age checks, the AI sysbot unless its model is on the same machine or local network (decided when it comes), shared forums, relays for reaching home boards, certificates from Let's Encrypt, malware-list downloads.
- **Belt and braces** (M8): ~~the package ships an optional firewall rule~~. Changed by D-86 (question 8): no firewall rule is shipped; the admin guide shows an admin who wants the system to enforce it how to write one (nftables, dropping new outgoing connections from the board's system user).
- **Payments and age checks are off entirely** (the user: "in a walled garden, things like paypal payments shouldn't work either"): not just their check-back to the provider, but the whole feature. Their add-ons don't run, no checkout link or button is offered, and nothing sends a member to an outside page to pay or prove their age. The admin can still give credits and memberships by hand.
- **Not affected**: the terminal on members' computers. It is not part of the board, and whether it looks for its own updates is each member's choice.
- **Decided 2026-12-14 by the user.**

### D-85 Legal and money tools as add-ons only (decided 2026-12-14)

The user: "I want all of that to be installable only as an add-on with the plumbing to connect them hard coded." Asked whether the law requires these in the software: as far as we know it binds the operator (COPPA, 18 U.S.C. § 2258A, GDPR and CCPA, the DMCA safe harbor), and each can be met by hand; TheaBBS gives tools, not legal advice.

And from the user: "many boards may not even have file transfers or payments so there's no reason to include them built in." A board without file libraries needs no DMCA process, and one that sells nothing needs no payments, so neither carries code it never uses.

- **Add-ons, never on a board by default**: payments (one per provider), verified age (one per provider), a date of birth and minimum age at join (under 13 refused), the DMCA process, members downloading what the board holds about them, and the procedure for child sexual abuse material (hide, preserve, report). Replaces the "built into the board" part of the roadmap's payments and legal section.
- **Built into the board: only the plumbing**, each piece a capability the admin grants: outgoing `http` to the hosts the manifest lists (refused in the walled garden, D-84); opening a link in the member's browser, after the terminal asks; secret settings (API keys) that can't be read back; memberships (a template until a date); a hook at joining that adds fields and may refuse; recording a verified age and a date of birth that conditions can use; report categories add-ons register; hiding, preserving and restoring a file or message and telling its author; assembling the export of everything about one member.
- **The board keeps the records**, not the add-on: payments and refunds (apart from the credits ledger), age results, takedown notices and counter-notices, preserved items. Uninstalling an add-on never loses them.
- **The guides say plainly** that the duties stay with the admin whether or not an add-on is installed, and point to doing each by hand.
- **One add-on, "Legal Tools"** (the user, the same day): the minimum age at join, the DMCA process, members' data download and the child-abuse material procedure come together in one add-on, which needs no outgoing connection and so works in a walled garden too. Payments and outside age verification stay separate add-ons, one per provider, each with its own outgoing access.
- **Decided 2026-12-14 by the user.**

### D-86 M8, ready to live with (decided 2026-12-14)

The nine questions of `plan-m8.md`, asked one at a time. The user took each recommendation except question 8.

1. The package source is **GitHub Pages** on the public repository (`https://bmasters-dev.github.io/TheaBBS/apt`).
2. A **release key** made for TheaBBS only: its main key offline on a USB stick, a signing subkey on this machine in `~/TheaBBS_Secrets`. Also answers the roadmap's M9 question 5.
3. **Three packages**: `theabbs` (the board), `theabbs-terminal` (for members), `theabbs-common` (fonts and icons). *Changed by D-87: two packages, `theabbs-common` folded into `theabbs-terminal`.*
4. Built for **amd64 and arm64** (a Raspberry Pi 4 or 5).
5. Installing starts nothing; **`sudo theabbs-setup`** asks the questions, makes the board in `/var/lib/theabbs` and starts the service. *Changed by D-89: setup starts nothing; the board runs only in its window.*
6. The board's files belong to the **`theabbs` group**, and setup adds the admin's account to it, so `thea-conf` needs no `sudo`.
7. **`sudo theabbs-setup --from <folder>`** moves an existing board in, after a backup, leaving the old folder untouched.
8. **No firewall rule** for the walled garden: the board's own checks keep the promise, and the admin guide shows how to add a rule by hand. Changes D-84's "belt and braces".
9. Tried on a **Debian 13 virtual machine in VirtualBox** with a snapshot, driven over SSH.

### D-87 M9 question 1: the install command (decided 2026-12-15)

The first of the roadmap's M9 questions, asked one at a time.

- **Asked**: how TheaBBS first gets onto a Debian 13 computer, before it knows the package source.
- **Decision**: **both**:
  - a short `install.sh`, served beside the package source and run as
    `curl -fsSL https://bmasters-dev.github.io/TheaBBS/install.sh | sudo bash`. It adds the key
    and the source, installs `theabbs` and runs `theabbs-setup`; with `--terminal` it installs
    only the terminal;
  - `.deb`s that add the package source themselves (as some well-known desktop programs do), so a
    member who downloads and double-clicks the terminal gets its updates from then on, with no
    command line.
- **What that changed**: a double-clicked `.deb` must install alone, and the terminal needed
  `theabbs-common`, which a computer that doesn't know the source can't fetch. Asked separately,
  the user chose **two packages**: `theabbs-terminal` now carries the fonts, icons, the key and
  the source, and `theabbs` depends on it (an admin is a member too, and `thea-conf` already
  needs GTK). Changes D-86 question 3.
- **How the source behaves**: the terminal's postinst adds `/etc/apt/sources.list.d/theabbs.sources`
  only when no TheaBBS source is there, so one switched off with `Enabled: no` stays off;
  removing the terminal deletes the file it added, since its key goes too.

### D-88 When the screen builder comes (decided 2026-12-15)

- **Asked by the user**: when the screen builder (D-22, "after M8") comes; it had no milestone.
- **Decision**: **M10**, right after M9. Admins can't make their own boards without editing RON
  by hand, the showcase needs it, and the web terminal can reuse what it settles about the
  renderer. The web terminal (D-81) moves to **M11**.

### D-89 Hobby boards: nothing runs unless the admin has it open (decided 2026-12-15)

- **Said by the user**: closing a window is a clear way to stop a board; a service can be
  overlooked and still be running when the admin thinks it isn't. The board mustn't take over
  the admin's computer: an admin playing a game with a friend this evening doesn't need a
  server running all the time. TheaBBS is for small hobby users, not big companies run by
  network administrators, and should stay in that range.
- **Decision**:
  - The board runs **only while its window is open**. Closing the window (or Ctrl+C) stops it
    cleanly, with **everything** of it: its scheduled jobs run only inside it, and Run now
    (`thea-conf`, `thea-admin job run`) asks the running board and is refused while it's
    stopped.
  - **Nothing starts with the computer.** The Debian package has no system service: **TheaBBS
    Board** in the menu (`theabbs-board`) runs `thea-server` inside the same systemd sandbox as
    before (`systemd-run --user --pty`), tied to its window. Closing it hangs up the server,
    which stops cleanly. Asked separately, the user chose the window with the sandbox kept.
  - The launcher (`TheaBBS.sh`) gives the board a window of its own that shows its log;
    closing it also closes the TheaBBS programs the launcher opened.
  - `thea-conf` and `thea-admin` still change settings with the board closed: that's
    configuration, not the board running.
- **Changes** D-86 question 5 ("starts the service").

### D-90 M9 question 2: updating the board (decided 2026-12-15)

- **Asked**: how the board gets updated, now that the package source brings new versions
  with the system's software updates (D-87), the package backs the board up first (M8), and
  the board is often closed (D-89).
- **Decision**: **through the system's updates only.** TheaBBS has no updater and never looks
  for updates itself, so the walled garden (D-84) needs nothing more: M9's question 6 is
  answered too. TheaBBS adds:
  - the open board noticing a newer version installed, and saying to close and reopen it,
    in its window, to signed-in admins, in the Admin menu and in `thea-conf`;
  - `thea-conf` showing what changed after an update;
  - a way back when a new version can't open the board: the board's window names
    `sudo theabbs-setup --undo-update`, which puts back the previous version and the backup
    taken before the update.
- **Why**: the system already updates TheaBBS with everything else, and a hobby board
  shouldn't run its own updater (D-89). Replaces the roadmap's first recommendation
  (`thea-conf` installing updates and restarting the server).

### D-91 M10 question 1: where the screen builder lives (decided 2026-12-15)

- **Asked**: whether the builder is a window on the board's computer or a mode of the terminal
  (D-22's first idea), editing over the connection.
- **Decision**: **a window of its own** on the board's computer, grown from `thea-view` (which
  already draws screens and decides conditions with sample values), opened from
  `thea-conf`'s Documents and screens page. It edits the board's screen folder directly, and
  live reload shows a published change to members at once. Remote editing could come later.
- **Why**: the admin runs the board at its own computer (D-89); no new part of the protocol
  or remote admin rights to secure; it reuses the viewer's drawing and preview.

### D-92 M10 question 2: how a screen is edited (decided 2026-12-15)

- **Asked**: on the picture itself, in panels only, or on the picture with the RON text beside it.
- **Decision**: **on the picture, with a properties panel and the item list beside it**, and
  the admin asked for it to be **feature-packed**, "lots of bells and whistles", with snap to
  grid and resize handles "like a Visual Basic window designer". The list to plan from:
  - **Selecting and moving**: click to select, Ctrl+click and a rubber band for several,
    drag to move, arrow keys to nudge (Shift for bigger steps), Tab through items.
  - **Resizing**: eight grab handles on the selected item (corners and sides), Shift keeps a
    picture's proportions, Alt resizes from the center; the size shown as you drag.
  - **Grid and guides**: a grid shown or hidden, its size chosen, snap to grid on or off;
    snap to other items' edges and centers and to the canvas middle, with guide lines that
    appear as things line up; rulers along the edges; the pointer's position and the
    selection's position and size in the status bar.
  - **Arranging**: align left, right, top, bottom, centers; spread evenly; make the same
    width, height or size; center on the canvas; bring forward and send back (the item
    list's order is the drawing order); lock an item so it can't be moved by accident;
    hide one in the builder only.
  - **Making items**: a toolbox of every item kind (picture, text, button, menu, field,
    shape…), drawn onto the canvas by dragging out a box; pictures dropped in from the file
    manager are added to the screen's package.
  - **Editing**: cut, copy, paste, duplicate, delete; double-click text to edit it in place;
    undo and redo for everything, with a history you can step back through.
  - **Properties**: every field of the selected item, edited in the panel; several selected
    items edited together where they share a field.
  - **Seeing it**: zoom (fit, 100 %, and steps) and pan; the canvas's edge and the window's
    margins shown; conditions previewed as in `thea-view`.
  - **Screens carry their own files**: the builder keeps the package's images, sounds and
    fonts, and lists what is unused.
- The RON stays readable, so hand-editing and the builder can be mixed.
- **Snap boxes and layouts** (the admin's idea, added 2026-12-15): a **snap box** is a box the
  admin draws on the screen; whatever is dropped in it (a button, a picture, text) snaps to
  it. Screens with snap boxes are saved as **layouts**, and a new screen starts from a layout:
  the admin then only drops buttons and pictures into the boxes. Snap boxes belong to the
  builder: members never see them.

### D-93 M10 question 3: drafts, history and publishing (decided 2026-12-15)

- **Asked**: whether changes go live as they're saved, through drafts and a Publish step, and
  whether older versions are kept.
- **Decision**: **drafts and Publish, with history.** The builder saves to a draft members
  never see; **Publish** puts it live in one step (live reload shows it at once); each
  published version is kept (the last 20 of each screen) and any can be put back. Publishing
  at a set time is a scheduled job, so it happens only while the board is open (D-89).

### D-94 M10 question 4: previewing as someone (decided 2026-12-15)

- **Asked**: how the builder shows a screen as a given person would see it.
- **Decision**: a **See it as** menu: a visitor, a member of each of the board's real
  templates, a real member picked by username, or the admin. It uses the board's own
  templates and flags, and `thea-view`'s sample values (tick boxes, typed values) for
  anything else. (Side-by-side viewpoints were offered and not chosen.)

### D-95 M10 question 5: accessibility (decided 2026-12-15)

- **Asked**: whether missing screen-reader labels block publishing, warn, or are only
  required, and whether the keyboard order can be seen and changed.
- **Decision**: **required to publish.** Every button and field needs a label a screen reader
  can speak; the builder lists what's missing and jumps to each, and won't publish until
  none is. The Tab order is shown as numbers on the canvas and changed by clicking the
  items in turn.

### D-96 M10 question 6: packed or unpacked (decided 2026-12-15)

- **Asked**: whether the board's screens stay unpacked folders (with export and import of
  packed files) or are saved packed, as the format spec says.
- **Decision**: **packed on the board.** The builder saves each screen as one `.screen` zip.
  Folders still load, so existing boards and hand-made screens keep working.
- **What it brings into M10**: `thea-admin screen unpack` and `screen pack` (named in the spec,
  not built yet) for hand-editing, and live reload that notices a packed file replaced.
  Sharing a screen with another board is copying its one file.

### D-97 M10 question 7: a first draft from a description (decided 2026-12-15)

- **Asked**: whether the builder makes a first draft of a screen from a description, with a
  local model, in M10, later, or never.
- **Decision**: **later, with the AI sysbot**, which sets up the link to the admin's own local
  model (llama.cpp's server). M10 stays on the designer itself. *Dropped on 2026-12-15 with the
  sysbot itself (D-101).*

### D-102 #110 narrowed: plumbing and an SDK, add-ons by others (decided 2026-12-15)

The admin: "for issue #110 i want to significantly reduce that. we're just going to wire the
plumbing to include such support but only 3rd party addon programmers will write the addons to do
the functionality. we won't write the addons. so we need a good SDK." Then three questions, one
at a time, each answered with the recommendation:

1. **The plumbing**: five general capabilities: outgoing `http` to the hosts the manifest lists
   (never in the walled garden); opening a link in the member's browser after the terminal asks;
   secret settings that can't be read back; a joining hook that adds fields and may refuse; a
   template until a date. Add-ons keep their own records (storage, activity log). Dropped from
   D-85: recording a verified age and a date of birth, report categories, hiding, preserving and
   restoring with telling the author, assembling a member's export, and the board's own ledgers
   of payments, age results, notices and preserved items.
2. **The SDK**: all four parts: the typed Rust crate covering every capability; a pretend board
   for `cargo test`; `thea-admin addon new` and `addon check`; teaching samples against a
   pretend provider, plainly not real payment or legal add-ons.
3. **When**: **M12**, after M11; the admin's hands-on testing follows M12.

D-85's "Legal Tools" add-on, and the payment and age add-ons, are no longer ours to write. The
guides still say plainly that the legal duties stay with the admin.

### D-105 Star ratings for media (decided 2026-12-15)

The admin: "new feature, star ratings for all media types in all libraries. rating compiles all
users rating combined. high priority". Built in M11 as step 11.6c (#124), with these defaults,
logged in FOR-YOU for the admin to check:

- **1 to 5 whole stars**, on pictures, videos and music, in every library; a file shows its
  rating (to one decimal) and how many members rated it.
- **Weighted** (the admin, the same evening: "make those ratings weighted, to prevent 1 star
  bandits. a 1 star has much less weight than a 5 star rating, so a 1 star rating can't
  significantly pull down the average rating"): each rating counts in proportion to its stars,
  so the rating is Σ stars² ÷ Σ stars. A 1-star weighs a fifth of a 5-star: ten 5-stars and one
  1-star make 4.9 (a plain average says 4.6); ten 5-stars and ten 1-stars make 4.3. A file most
  members dislike still shows it: ten 1-stars and one 5-star make 2.3.
- **Members only**: guests see ratings and can't rate. One rating per member per file, which they
  can change or take back. Nobody rates their own upload.
- Rated from the file's details, the viewer and the music bar; a **Rating** column in the list
  sorts by it; gallery tiles show the stars.
- The admin sees and clears a file's ratings with `thea-admin`.
- Protocol 1.2; older terminals are sent nothing new.

### D-104 The Android terminal: admin work only (decided 2026-12-15)

The admin: "the android terminal will be for admin features only and low priority."

- The Android wish (#108) is narrowed from a terminal for members visiting from mobile to an
  **admin's tool**: looking after the board from a phone (who's online, approvals, members,
  templates and allowances, the activity log, and the like), not showing screens to members.
- That drops the hardest questions the wish had (fitting 1920×1080 screens on a phone, touch in
  place of keys and hover tips for members).
- **Priority low**, a wish and not a milestone.

### D-103 Music in the file libraries (decided 2026-12-15)

The admin: "we need a music file player built in. we have video, but we need support for music.
that got overlooked." Asked how much the player does, they chose the recommendation, a player and a
queue, "but with a separate stream allowance", and then: "support thumbnail images for music
files".

- **Music files** (MP3, Ogg Vorbis, Opus, FLAC, WAV, M4A/AAC) are a media kind of their own.
- **A music bar** along the bottom of the Files window (not a window of its own: songs stream
  over the Files window's channel, as videos do): title, artist and album from the file's tags,
  the cover, play and pause, a seek bar, volume; a **queue**: Play on a file, or **Play all** in
  a library, plays them in a row, with next and previous, and keeps playing while the member uses
  other windows, until the Files window closes. A video playing pauses the music.
- **Cover art as thumbnails**: the picture embedded in the file is the file's thumbnail in lists
  and galleries; without one, a plain music tile.
- **Its own allowance**, `music_bytes` (shown as "Music streamed"), counted like `stream_bytes`
  but apart from it: listening never uses up video, and video never uses up music.
- Music reaches only terminals that know it (protocol 1.2); older ones see a plain file.

### D-98 M11 question 1: private mail and private chat on the web (decided 2026-12-15)

- **Asked**: whether the web terminal offers private mail and private chat (off, read-only,
  or on with a warning).
- **Weighed**: a browser could open the member's keys as a second computer does, from the
  key backup and the key passphrase (D-37). But the board serves the web page's code, so a
  hacked or hostile board could take the passphrase once and read all of that member's
  private mail, past and future. Read-only needs the passphrase too, so it takes the same
  risk for less use.
- **Decision**: **off.** Keys never enter a browser. The web says how many private letters
  are waiting and that private mail and private chat are in the terminal, with a way to
  download it. Public chat, forums, files and the rest work on the web.

### D-99 The web terminal goes on the back burner (decided 2026-12-15)

- **Asked** (the second M11 question, on certificates): how the web way in gets a
  certificate a browser recognizes.
- **Decision** (the admin, after thinking it over): **not now.** The web terminal is no
  longer a milestone and may come back later. D-81's design, D-98 and the questions still
  open (certificates, what the web windows are built with, which browsers) wait in the
  roadmap until then. Nothing built so far depends on it; the dedicated terminal stays the
  one way in.

### D-100 M11: loose ends (decided 2026-12-15)

- **Asked**: with the web terminal shelved (D-99), what comes next: a milestone of loose ends,
  the admin's own testing, light and dark mode (#106), or the Windows terminal.
- **Decision**: **a milestone of loose ends**, as recommended. The issues still open in the
  old GitHub milestones (M1, M2, M4, M5, M6) are fixed, written into the specs or closed with
  the reason; the terminal plays screens' sounds (#121); the builder's small things (#117)
  are fixed. The plan is `plan-m11.md`. The admin's own testing follows it.

### D-101 No AI sysbot (decided 2026-12-15)

- **Asked**: nothing; the admin said, during M11: "we're not going to do that one".
- **Decision**: **the AI sysbot is rejected**: TheaBBS will have no AI helper linked to a local
  model, in chat, forums or anywhere else. The roadmap's "Later: an AI sysbot" section is gone.
  The builder's first draft of a screen from a description (D-97) was to use the sysbot's model,
  so it goes with it. D-89's "nothing goes out" no longer needs an exception for it.

### D-106 Icon buttons in the terminal and the admin windows (decided 2026-12-15)

The admin: "On all terminal screens I want to take the time to go through and make icons for
all the buttons, leave square buttons with icons only and have tooltips that tell what the
buttons are instead of labels. This will consolodate those interfaces so that they don't take
up so much space. we also need the buttons on as few rows as possible. We do this for all
interfaces in the terminal and in the admin app. we need to make the icons so that they honor
light and dark modes too." Built in M11 as step 11.6d, asked one question at a time:

- **Which windows**: the terminal's own windows (Files, Mail, Forums, the editor, Chat, the
  viewer, settings and the rest), and both admin windows, `thea-conf` and `thea-build`. The
  board's drawn screens (main menu tiles, the F-key bar) stay as each board designs them.
- **Square, icon-only buttons**, the button's name (and what it does) in its tooltip and in its
  accessible name, so screen readers still say it. Bars put their buttons on as few rows as
  fit.
- **Question boxes keep their words** (the admin: "Keep their words, but add icons on the left
  of the word"): the buttons of a box asking before something hard to undo show an icon and
  the word, so nobody erases a member by misreading an icon.
- **Light and dark**: symbolic icons only, which the toolkit draws in the text color of the
  theme in use. Where the desktop's icon theme has a fitting standard icon it is used; the
  rest are drawn for TheaBBS, also symbolic, and ship inside the programs.

### D-107 Choices made while fixing the end-of-M11 findings (2026-12-15, to be checked)

Taken by the fix agents as the conservative option (#126–#145), logged for the admin to check
in FOR-YOU:

- **Sign-in**: a remembered board key is never replaced without the red warning, even by a
  valid certificate (#126); wrong tries lock a username only from the address that tried it,
  and an address after 20 tries over any names (#128, the admin's choice).
- **Joining**: names that pass for the board's voice ("Board", "a former member", "The admin",
  "moderator", "staff", "support", the board's own name, "Guest 2"…) are always refused at
  joining; `user create` can still make one. Direction marks and invisible characters are
  taken out of member text silently.
- **Music**: a song that doesn't fit what is left of the allowance is not started (Download
  keeps it instead); every play counts.
- **Add-ons**: one replaced by another author's starts afresh, switched off, with nothing of
  the old one's settings or notes; an add-on value on a screen whose add-on isn't running
  shows blank; add-on titles may not pass for the board or repeat another's.
- **Running a board**: every removal on the command line asks first, so scripts need `--yes`;
  the only admin is let in after their last day under `refuse` (and the log says so); a
  missing `tls/key.pem` or `cert.pem` stops the board with the file named, rather than making
  a new key; a missing home screen or screens folder is a warning, not a refusal; admin
  entries about a member are filed under the member; backups use the board's time zone.
- **Builder**: at the set time the board publishes only what **Publish** would accept (the
  set time is dropped otherwise); the earlier of two overlapping items takes the click, as the
  format says; Select all and Delete skip locked items; a full snap box refuses drops; an empty
  condition means `true`.
- **Terminal**: on screens with typing fields, a letter key presses no button (Alt+letter
  does); the News greeting names nobody; the Files window opens at 1200×760; F3 Mail is gray
  unless approved and not a guest.


### D-108 Easy to install: 0.11.0, amd64 first, and the demo on the release (decided 2026-12-16)

After the Cloud Nine demo, the work turns to making TheaBBS easy to install, before M12.
- **0.11.0** is the first release with Debian packages and the package source. It closes M11
  and follows the `0.MILESTONE.FIX` rule, so 0.8–0.10 are skipped; its changelog says it
  covers M8–M11. The README's "From 0.8 on" becomes "From 0.11 on".
- **amd64 only** at first. arm64 (Raspberry Pi) follows once its build libraries are
  installed here; the README says so, and an issue keeps it.
- **The Cloud Nine demo** is a ready, filled board folder attached to each release
  (`cloud-nine-demo-X.Y.Z.tar.gz`), not a package (GitHub Pages refuses files over 100 MB):
  install TheaBBS, download it, unpack it, open it. `demo/cloud-nine/build.sh` makes it from a
  checkout.
- The README's Install section is rewritten for three readers: visiting boards (the
  terminal package), running a board (the package source and `install.sh`), and trying the
  demo. Every path is tried on the clean Debian 13 test VM before it's called done.

### D-109 Margins carry the screen's edges, and the terminal has full screen (decided 2026-12-16)

A screen is drawn for its canvas (16:9 by default); the terminal's window, short of its menu
bar and status bar, is usually wider, so margins show beside the screen. They showed the
background picture a second time at another size, which looked doubled.
- With no `margin` setting, a picture background (any fit but tiles) now **carries its own
  edges** into the margins: each row (or column) takes the color along the canvas edge beside
  it, softened, darkening a little toward the window's side. The admin chose this from four
  samples (the doubled picture, black, edge colors, full screen). Solid colors and tiles fill
  the margins as before; `margin: Some(...)` still overrides.
- The terminal gets **Window → Full screen (F11)**: the screen alone, with no menu bar or
  status bar, so on a 16:9 display it fills edge to edge. F11 now belongs to the terminal and
  can't be a button key.

### D-110 0.11.0 installs from the release page, without the package source (decided 2026-12-16)

The signed package source needs the release key, which doesn't exist yet. The admin wants
TheaBBS installable from GitHub now, without anything official: any Debian computer installs
a downloaded `.deb`.
- **Until the key exists**, releases are made with `THEABBS_NO_SOURCE=1`: the packages carry
  no key and no `theabbs.sources`, nothing is signed, and GitHub Pages isn't touched. They
  install with `sudo apt install ./theabbs-terminal_X_amd64.deb` (and `./theabbs_X_amd64.deb`
  for a board), from the release page; a newer version installs the same way.
- The README, the admin guide and the terminal guide say so; `install.sh` and the package
  source come back in the docs once the key exists (docs/FOR-YOU.md).

### D-111 0.11.1: the packaged board opens for its admin, and the admin app says what's missing (decided 2026-12-17)

The admin installed 0.11.0 on another computer by the README and TheaBBS Configuration couldn't
find the board. Following the README on the clean test VM found why:
- **A bug:** `thea-admin` finds the packaged board through the link
  `/etc/theabbs/thea-server.toml`, and took the link's folder for the board's, so it looked
  for `/etc/theabbs/board.db` and failed with "Permission denied". The settings file's folder is
  now where the link points.
- **No board yet, or not in the group yet:** with no board open, the admin app said to run
  `TheaBBS.sh` or `thea-admin init`, which is right only in the source folder. It now says
  which step is missing: `sudo theabbs-setup`, signing out and in after it, or joining the
  `theabbs` group; and that the demo opens with Open board…. `thea-admin` says the same when
  the board's group keeps it out.
- The README says there are two packages, stresses signing out and in after the setup, and
  says how to open the demo in the admin app.
Released at once as 0.11.1, a fix to 0.11.0 (D-77).

### D-112 Each program has its own icon (decided 2026-12-17)

The admin found every TheaBBS program showing the same icon in the menu, on the desktop and in
the panel, so it was hard to pick the right window.
- Thea stays on every icon, but each program gets its **own background color** and a small
  **badge** in the bottom-right corner: the terminal keeps the plain midnight Thea
  (`theabbs`); the admin app is teal with a gear (`theabbs-conf`), the screen builder purple
  with a pencil (`theabbs-build`), the board red with a power sign (`theabbs-board`), the
  screen viewer olive with an eye (`theabbs-view`). The color tells them apart at panel size;
  the badge says which is which up close.
- `scripts/make-icons.py` draws them all; the menu entries and each program's window name
  their own. The board runs in the system's terminal, so its panel button is the terminal's.

### D-113 Videos on screens stream from a library; the screen keeps only a poster (decided 2026-12-17)

The user asked for an embedded video player before M12, chose a video box on screens, asked for
an admin-set thumbnail, and then, on hearing that embedding meant a 25 MB cap and the whole
video sent before it plays, asked that the screen hold only the thumbnail and the video stream.

- A `Video` item names a file in one of the board's libraries (`"library/file name"`, the
  library's short name) and an optional `poster` picture in the screen's `img/`. Nothing of
  the video is in the screen, so length costs the screen nothing.
- Playing it finds the file by name and streams it on the screen's channel, as Files does: the
  same rights (the member must see the library; guests can't), the same `stream_bytes`
  allowance, one stream at a time per visit. Starting another video stops the one before.
- The terminal draws and handles the box itself: the poster (or a dark box with a play sign),
  then the frames, and a bar to play, pause, seek and mute unless `no_controls`. `autoplay`,
  `repeat` and `muted` change how it starts.
- Videos play on the main screen only; add-on windows show the poster.
- Protocol 1.3. A 1.2 terminal gets the poster as an `Image` (or a dark `Rect`), keeping item
  order, so its controls still line up.

### D-114 Check for updates, and update, from the apps (decided 2026-12-17)

The user expected updating to work like this: **Help → Check for updates**, the update runs,
close and reopen the app, and it's the new version; the terminal updated the same way, apart
from the admin apps. TheaBBS had nothing of the kind: D-90 left updates to the system's own
updater, which needs the package source, which waits for the signing key (D-110), so every
update meant downloading `.deb`s by hand. Asked how hard it would be, then to go ahead.

- **Check for updates…** is in the terminal's new **Help** menu and in a main menu (☰) at
  the right of the admin app's and the screen builder's header bars (with What's new in the
  admin app's). It asks GitHub's release list, only when chosen: nothing in the background,
  so D-89 holds.
- The newest release with `.deb`s for every TheaBBS package on this computer (as `dpkg` says)
  is offered with its notes. Pre-releases count until 1.0, since every release is one.
- **Update** downloads those `.deb`s to `~/.cache/theabbs/updates/`, checks each against the
  SHA-256 GitHub lists for it, and installs them with PackageKit, the system's installer that
  Discover and GNOME Software use, which asks for the computer's password. Without
  PackageKit, `pkexec apt-get install`; without that, the window gives the `sudo apt install`
  command. The package backs the board up first, as for any update.
- Then "close and open it again", with **Reopen now**, which starts the program again and
  ends this one. An open board still says the newer version is installed (D-90).
- From the admin app and the builder it updates every TheaBBS package here (they come from
  one release); from the terminal on a member's computer, just the terminal package there.
- A copy not installed from the packages (the source folder, the tarball) is told a newer
  version is out and where to get it, and changes nothing.
- A walled-garden board (D-84) checks nothing from its admin app or builder: they say
  updates are off for it. The terminal on members' computers isn't the board's (D-84).
- **Trust**: until the signing key, an update is as trustworthy as GitHub's HTTPS and the
  checksum it lists: the same as downloading by hand. Once the package source exists, the
  same button is meant to update through it.
- This replaces D-90's "TheaBBS never looks for updates itself", and D-11's "no
  self-updater" for the terminal: it still never updates unasked.

### D-115 No package source: install from GitHub, update from the Help menu (decided 2026-12-17)

After D-114 worked, the user said they don't want to spend time on official channels and
installation machinery for such a niche project ("I really want to scale it down to just
install from Github and install from help menu"); TheaBBS will be promoted on YouTube. (The plan
never needed Debian's own archive or its approval: it was TheaBBS's own signed apt source on
GitHub Pages, D-86/D-87, waiting for a signing key, D-110.)

- **Dropped**: the signed package source (`scripts/apt-repo.sh`, the `gh-pages` branch, GitHub
  Pages), the release key and its subkey, `packaging/install.sh` (the `curl … | sudo bash`
  installer), and the terminal package's scripts that added the source. `THEABBS_NO_SOURCE`
  is gone: every release is made the one way. The two to-dos for the key and Pages left
  FOR-YOU.
- **Installing**: the two `.deb`s from the release page, `sudo apt install ./…` (README).
  **Updating**: **Check for updates** (D-114), or the newer `.deb`s by hand.
- **Undoing an update** (D-90's `sudo theabbs-setup --undo-update`) used the package source
  for the version before. Now **Check for updates** keeps the packages of the version it
  updated from in `~/.cache/theabbs/updates` (only those, besides the new ones), and the undo
  looks there, in the home of the admin who runs it with `sudo`, as well as apt's cache. It
  still pins the failed version in `/etc/apt/preferences.d/theabbs-undo`, and **Check for
  updates** now reads that and doesn't offer that version again.
- **Trust** stays as D-114 says: GitHub's HTTPS and the SHA-256 it lists for each package. A
  signature could be added later without a package source if it's ever wanted.
- Replaces D-82's and D-87's package source, D-90's "only through the system's software
  updates", and D-110's waiting for the key.

### D-116 M12 is only an add-on SDK; the plumbing waits as M13 (decided 2026-12-17)

The admin: "Lets push anything 'plumbing' related to M13, and we may continue to push it
back. I haven't decided if I even want to go to that level of support since this is a small
time niche program. But I do want an SDK for what we already have."

- **M12, An add-on SDK** (#149): a real SDK for the capabilities and hooks add-ons have now
  (M7, the WIT package `theabbs:addon@1.0.0`): a typed crate over the interface, a pretend
  board to test add-ons without one, `addon new` and `addon check`, teaching samples and an
  author's guide. No new capabilities. #146 and #147 stay in M12.
- **M13, Add-on plumbing (later)** (#110): D-102's five capabilities (outgoing http, opening a
  link, secret settings, a joining hook, a template until a date). Postponed, and it may keep
  sliding or never happen.
- The user's hands-on testing follows M12 (D-102 said after M12; M12 is now the SDK).

### D-117 A perpetual alpha, as is; the add-on plumbing is dropped (decided 2026-12-17)

The admin: "I am going to keep the software in perpetual alpha. Never will go officially
released. We are going to purge all M13 plans. We are not going to develop those tools. The
board will be available to those who want it, we will never officially support it. As is.
Anybody who wishes to take it further may fork it."

- **Versions stay `0.x`.** There is no 1.0; releases go on as GitHub pre-releases, and
  **Check for updates** keeps offering them (D-114).
- **As is, no support.** The README, CONTRIBUTING.md and SECURITY.md say so: bug reports and
  security reports are welcome, with no promise of an answer or a fix; pull requests aren't
  taken; forking is welcome (the Apache License 2.0 allows it, and its sections 7 and 8
  already disclaim warranty and liability).
- **M13 is gone.** D-102's five capabilities (outgoing http, opening a link, secret settings,
  a joining hook, a template until a date) won't be built: #110 is closed as not planned and
  its milestone deleted. M12 (the add-on SDK, with pictures and sounds, #149) goes on.
- Replaces D-77's "1.0.0 when the admin calls TheaBBS stable", and D-102 and D-116 as to the
  plumbing.

### D-118 A bookmarks sidebar in the terminal (decided 2026-12-18)

The admin asked for a bookmarks sidebar in the terminal, after the add-on SDK, and wrote down
how it should work. Bookmarks were designed early (`data-model.md`, `protocol.md`: kept on the
server, `Navigate { Bookmark | Bookmarks }`) but never built. Their answers:

1. **What:** almost everything: a board screen, a forum, a topic, a single forum message, a
   file library, a file, a document and a chat room, each opening where it was. Not mail:
   letters are private, and a bookmark's name would tell the board what the letter is about.
2. **Where:** a sidebar on the left of the main window, shown or hidden with Ctrl+B or
   **Go → Bookmarks**, remembered; hidden in full screen. The member chooses how it sits
   (**Terminal → Bookmarks sidebar**, asked for while it was built): beside the screen, which
   shrinks; over the screen, which keeps its size; or hidden until the pointer reaches the
   window's left edge, going again when the pointer leaves it.
3. **Arranged:** in categories the member makes, renames and orders, shown accordion style: a
   click on a category opens it to show its bookmarks, and several may be open at once.
   Bookmarks are dragged between categories and renamed; each shows an icon for its kind. A
   bookmark made before a category is chosen goes in **Unsorted**.
4. **Each board its own:** kept on the board's server, under the member's account: they go at
   sign-out and come back at sign-in, on any computer, and another board shows its own.
   Guests have none.
5. **The admin's part:** a starter set, kept in `thea-conf`, which each new member begins with
   a copy of; existing members are untouched.

### D-119 Add-on boxes: an add-on's window on a screen (decided 2026-12-18)

The admin asked whether an add-on could show inside a screen rather than only in a window of
its own, and said yes to building it. Values and `Generated` items could already put an
add-on's words and buttons on a screen, but drawn only when the screen is shown, so a game's
clock or a trivia countdown couldn't run there. Decided, as recommended while the admin was
away:

1. **A screen item, `AddOn(rect, name, args)`**, runs the add-on's window live in that box:
   the same screen the add-on draws in a window, scaled into the box, with its clicks, keys,
   sounds and once-a-second ticks. Add-ons need no change.
2. **The box is the member's window for that add-on.** The board knows one window per add-on
   per member, so a game is never open twice: arriving at a screen with a box moves an open
   window into it, and leaving for a screen without one closes it, as closing the window
   does.
3. **Taken out:** a small button on the box moves the running game into a window of its own,
   which stays open whatever screen comes; it goes back into the box when the member next
   comes to that screen (not when the same screen is only drawn again).
4. **Quiet when off:** an add-on that isn't running leaves its box an empty panel and says
   nothing; the screen can show something else with `If`, as for its values.
5. Add-ons can't put boxes in what they draw. Protocol 1.5: `OpenSlot` carries the box,
   `PlaceSlot` moves a window in or out, `PopOut` is the button; a 1.4 terminal gets the
   empty panel and nothing opens.

Also asked: whether a member can move a game aside and go on using the terminal. They could
already: add-on windows are desktop windows of their own (D-28) and stay open while the main
window goes from screen to screen, so tabs weren't needed.

### D-120 TheaBBS's own add-ons, known by date (decided 2026-12-18)

The admin asked for a list of add-ons to make, with names of our own, and to make all of them
over time, one at a time, "because they're adding, even if I'm not interested in them someone
might be".

1. **The list** is `addons/LIST.md`: games, add-ons for the board and its members, the ones that
   wait on the SDK, and ideas that fit TheaBBS itself better. Each made add-on goes in its own
   folder under `addons/` and its line gets its release date.
2. **No version numbers, just release dates.** An add-on's `addon.toml` says
   `version = "YYYY.M.D"`, which the manifest's version check already takes and orders by date,
   so boards replace an older release with a newer one. One release per add-on per day. The
   samples (Trivia, Poll, Five Tricks, Daily Code, Greeter) keep their numbers.
3. **Names and looks are our own.** Ideas from old BBS add-ons are rewritten from scratch;
   games are never copies of a known game's name, board or art.
4. **The routine** (asked for the same day): the admin says "pick a random add-on"; one is
   picked from the list at random, made, published, and taken off the list; its page is its
   folder's `README.md`, and `addons/README.md` lists every made one with its date.
5. **Published on one GitHub release**, tag `addons` ("TheaBBS add-ons"), by
   `scripts/publish-addon.py <name>`: the packed `<name>-<date>.theaaddon` and its checksum,
   replacing that add-on's older file. One release for all, not one each, because Check for
   updates reads GitHub's newest releases and a release per add-on would push TheaBBS's own
   versions off that list.
