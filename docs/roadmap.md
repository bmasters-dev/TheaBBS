# TheaBBS roadmap (draft)

Status: draft, 2026-12-13. A proposed order of work. Each milestone ends with something you can run and see. Nothing is scheduled by date.

| # | Milestone | You can… | Main pieces |
|---|---|---|---|
| M0 | **Foundations** | build and test an empty workspace | Cargo workspace, toolchain pin, git, lint and test setup, docs folder |
| M1 | **Screens on screen** | open a `.screen` file in a viewer window and see it drawn, with buttons that highlight; click through linked screens locally | `thea-screen` (types, loader, checks, `ResolvedScreen`), `thea-render`, a small `thea-view` program. Before the expression engine exists, `thea-view` lists each screen's conditions with a tick box for each (true or false), and shows placeholders as their names |
| M2 | **First call** | create a sysop account, start the server, connect with the terminal, log in, click through screens, go back and forward | `thea-server` skeleton, TLS, framing, CBOR messages, sessions and slots, screen resolving, asset cache, board list; minimal accounts (users table, Argon2id, login handler, remember-me token) and `thea-admin user create` |
| M3 | **Who you are** | join as a new user, set flags, see screens change with conditions and placeholders, apply templates | joining, two-step login, `thea-expr`, `If`, placeholders, templates, permissions |
| M4 | **Talk** | post in forums, send mail, see who is on, chat, page | forums, mail and private chat end-to-end encrypted (`e2e.md`), who-is-on, chat rooms, paging, notifications, rich-text viewer and WYSIWYG editor (`content.md` §1) |
| M5 | **Files** | browse libraries, download with a queue and resume, upload, approve uploads, search, **mail attachments** (left over from M4, D-50) | libraries, transfers, previews, thumbnails, archive listings, FTS search |
| M6 | **The sysop's chair** | use the terminal and viewer rebuilt in GTK4 (D-65); moderate from the terminal (who is on, the activity log, approvals); set the board up in its own configuration app, with no command line needed (D-64); set time and download limits | allowances and usage, credits, activity log, moderation windows in the terminal, the configuration app (with a Statistics window, D-60), scheduler |
| M7 | **Add-ons** | install an add-on and play a multi-user game in its window | Wasmtime host, WIT interface, Rust add-on SDK, one sample game, one form handler |
| M8 | **Ready to live with** | install from a `.deb`, back up and restore, run the starter board | packaging, systemd hardening, `thea-admin`, starter board, terminal builds for Windows |

From the end of M4, each milestone ends with its two guides (terminal and sysop) brought up to date and a test session by the most capable model working from them (**D-46**).

Side projects, separate from TheaBBS:

- **Screen editor**: after M8 (D-22).
- **Door-game bridge** (after M8, D-21) and the **ultra-modern** project: later.

Notes for the ultra-modern edition, collected as decisions are made:

- **Social features** (#82): profiles with pictures, friends and followers, and a wall each member posts on, as a BBS might have grown into had they lasted.
- **Real payments** (PayPal and similar) for memberships or downloads (**D-14**); the user may run it for a model railroading board. TheaBBS keeps points only, and its points ledger (`data-model.md`) is kept separate so that a money ledger can sit beside it later rather than replace it.
