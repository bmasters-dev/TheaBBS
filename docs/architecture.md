# TheaBBS architecture (draft)

Status: draft, 2026-12-13. Decisions waiting for the owner are marked **D-nn** and collected in `DECISIONS.md`. Each one shows the recommendation the draft assumes.

## 1. What TheaBBS is

A graphical announcement board system in the spirit of the graphical BBSes of the mid-1990s: an admin-designed world of screens, buttons, forums, file libraries, mail, chat and add-ons, reached with a dedicated graphical terminal. Private, personal project. The server runs on Debian 13; everything is written in Rust.

The core ideas:

- **Screens** designed by the admin, with conditions and actions (`screen-format.md`).
- **Slots**: one session runs several things at once (a screen, a forum window, a download, a game, chat), each in its own window.
- **Flags**: names stored against a user, tested by screens and permissions.
- **Accounting**: time and download allowances per visit/day/week/month/forever, ratios, templates for membership levels.
- **Add-ons** that extend the board. They run on the server and never run code on the member's machine.

## 2. The parts

```
                 Internet (TLS)                          Debian 13 host
 ┌────────────────────────┐   1 connection    ┌─────────────────────────────────────────┐
 │ thea-term               │◄────────────────►│ thea-server (one process, async)           │
 │  graphical terminal     │  multiplexed     │  ├─ listener (TLS; plain-text greeter)   │
 │  ├─ screen renderer     │  channels =      │  ├─ session per member                   │
 │  ├─ windows: mail,      │  "slots"         │  │    └─ slots: screen, forum, files,   │
 │  │  forums, files, chat │                  │  │       mail, chat, transfer, add-on    │
 │  ├─ transfer manager    │                  │  ├─ screen engine (load, resolve, cache) │
 │  └─ local cache         │                  │  ├─ expression engine (conditions)       │
 └────────────────────────┘                  │  ├─ accounts, flags, limits, templates   │
                                              │  ├─ add-on host (sandboxed)              │
 ┌────────────────────────┐   local socket    │  ├─ event bus / scheduler               │
 │ thea-admin (CLI)    │◄────────────────►│  └─ storage (SQLite + file libraries)    │
 └────────────────────────┘                  └─────────────────────────────────────────┘
```

| Part | Role |
|---|---|
| `thea-server` | The server: one long-running process with one async task per member |
| `thea-term` | The member's graphical terminal |
| `thea-admin` | Command-line administration on the host: users, areas, backups, diagnostics |
| Admin screens in `thea-term` | Day-to-day admin work from any terminal, shown only to members with the right permission |
| Screen editor | Later. Until then: write `.screen` files by hand, with live reload in the terminal |

Names are placeholders (**D-01**).

### 2.1 Why one server process

A single async Rust process runs the whole board, with no separate database server and no program per line: thousands of sessions are cheap, there is one source of truth, and a change made behind a member's back (an admin editing a user, an add-on setting a flag) reaches their live session at once, because live sessions and the database share one process (**D-02**).

"Connections" survive as a concept only where users see them: a connection number per session in who's-online and the admin view, and an optional maximum number of simultaneous members.

## 3. Server internals

- **Async runtime**: Tokio.
- **Sessions**: one task per member. A session owns its slots. Each slot is a task or a state machine that talks to the terminal over its own channel (`protocol.md`).
- **Event bus**: an in-process bus (Tokio broadcast channels) that carries events such as "user signed in", "new mail for X", "file uploaded", "chat message", "flag changed". Add-ons listen to the events they want.
- **Scheduler** (`thea_server::scheduler`, M6 6.6): built-in jobs (pruning the activity log, folding old time records, end dates, unsent attachments, expired records, the nightly backup) on plain timetables (hourly, daily, weekly, monthly) in the board's time zone, checked every 30 seconds; add-on jobs from M7.
- **Storage**: SQLite in WAL mode for all records, with plain directories for file libraries, assets and screens (`data-model.md`, **D-03**).
- **Logging**: `tracing` to the systemd journal, plus the activity log table that the admin sees.
- **Configuration**: one TOML file `/etc/theabbs/thea-server.toml` for host-level settings (ports, paths, TLS). Board settings (name, policies) live in the database and are edited from admin screens.

## 4. Terminal internals

See `terminal.md`. In short: a desktop program with a main window for screens and child windows for slots. Screens are drawn by a vector renderer on a 1920 × 1080 virtual canvas. A local cache holds images, sounds, fonts and persistent screens, keyed by content hash.

## 5. Deployment on Debian 13

- `thea-server` runs as a systemd service under its own user `theabbs`, with the hardening options systemd offers (private /tmp, read-only system, no new privileges).
- Paths: `/etc/theabbs/` (configuration, TLS keys), `/var/lib/theabbs/` (database, screens, assets, file libraries, add-ons), `/var/log` through the journal.
- Packaging: `.deb` files built with `cargo-deb` (**D-05**).
- Port: one TCP port for terminals, default **28800**, as in a 28.8k modem; unassigned at IANA and below Linux's temporary port range (**D-06**).
- Backups: `thea-admin backup` (or `thea-conf`'s Backups page) makes a consistent snapshot (SQLite's `VACUUM INTO` plus the board folder, without the two-step key) into one zip file, while the board runs; a restore needs it stopped (admin.md §2a). The scheduled job `backup` runs it nightly (D-79).

## 6. Development

- One Cargo **workspace** in `TheaBBS/`:
  - `crates/thea-screen`: the screen format types, loader, validator. Shared by server and terminal.
  - `crates/thea-expr`: the expression language (`expressions.md`).
  - `crates/thea-proto`: protocol messages and framing.
  - `crates/thea-render`: the screen renderer (used by the terminal, and by tools that make preview images).
  - `crates/thea-server`, `crates/thea-term`, `crates/thea-admin`: the programs.
  - `crates/thea-addon`: the add-on host: Wasmtime, the interface `theabbs:addon` in `wit/`, manifests and capabilities (`addons.md`).
- A second workspace in `addons/`, built for `wasm32-wasip2`: the add-on interface (`theabbs-addon/wit/addon.wit`, which the board's `thea-addon` reads too), the Rust crate for add-on authors (`theabbs-addon`: the interface as plain Rust, built for the board, and a pretend board, built for the computer, for add-ons' tests; M12), and the add-ons that come with TheaBBS. `sdk` (`thea-addon-sdk`, the bare bindings) stays until the samples move to `theabbs-addon`.
- **Toolchain**: stable Rust through rustup, pinned in `rust-toolchain.toml` (**D-04**). Debian 13's packaged compiler (1.85) is older than the one installed here (1.99).
- **Quality**: `cargo fmt`, `clippy` with warnings as errors, unit tests per crate, integration tests that start a server and drive it with a headless terminal client, `cargo audit` (already installed).
- **Version control**: git in `TheaBBS/`, public on GitHub since D-76.

## 7. Out of scope for the first version

- Message networks (FidoNet, QWK, NNTP) and Internet e-mail (**D-20**).
- Door games (**D-21**).
- A graphical screen editor (**D-22**).
- The "ultra-modern" project, which would start from TheaBBS later.
