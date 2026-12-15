# TheaBBS specifications

These are the specifications, for building TheaBBS. The guides for the people who use it are `guides/terminal.md` for members, `guides/admin.md` for admins and `guides/conf.md` for the configuration app (D-46), kept up to date at the end of each milestone. Every decision is in `DECISIONS.md`.

The files in the repository are the master copy. The wiki is published from them (`scripts/wiki.py`, D-69): change a file, commit, then publish.

| File | What it covers |
|---|---|
| `DECISIONS.md` | Every decision, with the options, the recommendation and the answer |
| `ISSUES.md` | Where the issues went: GitHub's issue tracker, with the same numbers |
| `FOR-YOU.md` | What the admin needs to do at the machine, and choices made on their behalf |
| `architecture.md` | The parts (server, terminal, admin tool), deployment on Debian 13, the Cargo workspace |
| `screen-format.md` | The `.screen` file format: items, buttons, conditions, actions, transitions |
| `expressions.md` | The condition and placeholder language |
| `protocol.md` | How the terminal and server talk: TLS, channels (slots), screens, transfers |
| `data-model.md` | Database tables (SQLite) |
| `accounts.md` | Joining, sign-in, flags, permissions, admin powers, time and download limits, credits |
| `content.md` | Documents, forums, mail, file libraries, chat, search |
| `e2e.md` | End-to-end encryption of private mail and private chat |
| `addons.md` | Server-side add-ons in WebAssembly |
| `terminal.md` | The design of the graphical terminal, `thea-term` |
| `admin.md` | The design of installing and running a board and building screens |
| `roadmap.md` | Milestones M0 to M8 |
| `releasing.md` | Versions and how a release is made; what changed is in the top `CHANGELOG.md` |
| `plan-m0-m1.md` | Work plan for M0 and M1: foundations, screens on screen (done) |
| `plan-m2.md` | Work plan for M2: the first call (done) |
| `plan-m3.md` | Work plan for M3: who you are (done) |
| `plan-m4.md` | Work plan for M4: talk, with forums, mail, chat and paging (done) |
| `plan-m5.md` | Work plan for M5: files (done) |
| `plan-m6.md` | Work plan for M6: the admin's chair (done) |
| `plan-m7.md` | Work plan for M7: add-ons (done, 0.7.0) |
| `plan-m8.md` | Work plan for M8: ready to live with (agreed, D-86; D-89 replaced the service) |
| `plan-m9.md` | Work plan for M9: easy to install, easy to keep up to date (agreed, D-87, D-90) |
| `plan-m10.md` | Work plan for M10: the screen builder (agreed, D-91 to D-97) |
| `tests/m4-guide-test.md` to `tests/m7-guide-test.md` | Walks through the guides, step by step, at the end of M4 to M7 |
