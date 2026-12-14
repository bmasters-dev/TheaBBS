# RetroBBS specifications

Drafts from 2026-12-13. Start with `DECISIONS.md`.

These are specifications, for building RetroBBS. The guides for the people who use it are in `../guides/`: `terminal.md` for callers and `sysop.md` for sysops (D-46), kept up to date at the end of each milestone.

| File | What it covers |
|---|---|
| `DECISIONS.md` | Every open decision, with options and a recommendation |
| `ISSUES.md` | Bugs, spec gaps and loose ends: the issue tracker until there is another |
| `architecture.md` | The parts (server, terminal, admin tool), deployment on Debian 13, the Cargo workspace |
| `screen-format.md` | The `.screen` file format: items, buttons, conditions, actions, transitions |
| `expressions.md` | The condition and placeholder language |
| `protocol.md` | How the terminal and server talk: TLS, channels (slots), screens, transfers |
| `data-model.md` | Database tables (SQLite) |
| `accounts.md` | Joining, login, flags, permissions, sysop powers, time and download limits, credits |
| `content.md` | Documents, forums, mail, file libraries, chat, search |
| `e2e.md` | End-to-end encryption of private mail and private chat |
| `addons.md` | Server-side add-ons in WebAssembly |
| `terminal.md` | The graphical terminal `retroterm` |
| `sysop.md` | Installing, running the board, building screens |
| `roadmap.md` | Milestones M0 to M8 |
| `plan-m0-m1.md` | Step-by-step work plan for the first two milestones |
| `plan-m2.md` | Step-by-step work plan for M2, the first call |
| `plan-m3.md` | Step-by-step work plan for M3, who you are (done) |
| `plan-m4.md` | Step-by-step work plan for M4, talk: forums, mail, chat, paging |
| `FOR-YOU.md` | What the sysop needs to do at the machine, and choices made on their behalf |

`../prototypes/` holds four small throwaway checks: the screen types (every RON example in the spec parses), protocol message evolution with CBOR, the renderer (tiny-skia + cosmic-text, rotated text through glyph outlines), and the add-on interface in WIT (`addon-wit/`).
