# RetroBBS architecture (draft)

Status: draft, 2026-12-13. Decisions waiting for the owner are marked **D-nn** and collected in `DECISIONS.md`. Each one shows the recommendation the draft assumes.

## 1. What RetroBBS is

A graphical bulletin board system in the spirit of the graphical BBSes of the mid-1990s: a sysop-designed world of screens, buttons, forums, file libraries, mail, chat and add-ons, reached with a dedicated graphical terminal. Private, personal project. The server runs on Debian 13; everything is written in Rust.

The core ideas:

- **Screens** designed by the sysop, with conditions and actions (`screen-format.md`).
- **Slots**: one session runs several things at once (a screen, a forum window, a download, a game, chat), each in its own window.
- **Flags**: names stored against a user, tested by screens and permissions.
- **Accounting**: time and download allowances per call/day/week/month/forever, ratios, templates for membership levels.
- **Add-ons** that extend the board. They run on the server and never run code on the caller's machine.

## 2. The parts

```
                 Internet (TLS)                          Debian 13 host
 ┌────────────────────────┐   1 connection    ┌─────────────────────────────────────────┐
 │ retroterm               │◄────────────────►│ retrobbsd (one process, async)           │
 │  graphical terminal     │  multiplexed     │  ├─ listener (TLS; plain-text greeter)   │
 │  ├─ screen renderer     │  channels =      │  ├─ session per caller                   │
 │  ├─ windows: mail,      │  "slots"         │  │    └─ slots: screen, forum, files,   │
 │  │  forums, files, chat │                  │  │       mail, chat, transfer, add-on    │
 │  ├─ transfer manager    │                  │  ├─ screen engine (load, resolve, cache) │
 │  └─ local cache         │                  │  ├─ expression engine (conditions)       │
 └────────────────────────┘                  │  ├─ accounts, flags, limits, templates   │
                                              │  ├─ add-on host (sandboxed)              │
 ┌────────────────────────┐   local socket    │  ├─ event bus / scheduler               │
 │ retrobbs-admin (CLI)    │◄────────────────►│  └─ storage (SQLite + file libraries)    │
 └────────────────────────┘                  └─────────────────────────────────────────┘
```

| Part | Role |
|---|---|
| `retrobbsd` | The server: one long-running process with one async task per caller |
| `retroterm` | The caller's graphical terminal |
| `retrobbs-admin` | Command-line administration on the host: users, areas, backups, diagnostics |
| Sysop screens in `retroterm` | Day-to-day sysop work from any terminal, shown only to callers with the right permission |
| Screen editor | Later. Until then: write `.screen` files by hand, with live reload in the terminal |

Names are placeholders (**D-01**).

### 2.1 Why one server process

A single async Rust process runs the whole board, with no separate database server and no program per line: thousands of sessions are cheap, there is one source of truth, and a change made behind a caller's back (a sysop editing a user, an add-on setting a flag) reaches their live session at once, because live sessions and the database share one process (**D-02**).

"Nodes" survive as a concept only where users see them: a node number per session in who-is-on and the sysop view, and an optional maximum number of simultaneous callers.

## 3. Server internals

- **Async runtime**: Tokio.
- **Sessions**: one task per caller. A session owns its slots. Each slot is a task or a state machine that talks to the terminal over its own channel (`protocol.md`).
- **Event bus**: an in-process bus (Tokio broadcast channels) that carries events such as "user logged on", "new mail for X", "file uploaded", "chat message", "flag changed". Add-ons listen to the events they want.
- **Scheduler**: built-in jobs (daily counter resets, expiry checks, log pruning, backups) and add-on jobs on a cron-like timetable.
- **Storage**: SQLite in WAL mode for all records, with plain directories for file libraries, assets and screens (`data-model.md`, **D-03**).
- **Logging**: `tracing` to the systemd journal, plus the activity log table that the sysop sees.
- **Configuration**: one TOML file `/etc/retrobbs/retrobbsd.toml` for host-level settings (ports, paths, TLS). Board settings (name, policies) live in the database and are edited from sysop screens.

## 4. Terminal internals

See `terminal.md`. In short: a desktop program with a main window for screens and child windows for slots. Screens are drawn by a vector renderer on a 1920 × 1080 virtual canvas. A local cache holds images, sounds, fonts and persistent screens, keyed by content hash.

## 5. Deployment on Debian 13

- `retrobbsd` runs as a systemd service under its own user `retrobbs`, with the hardening options systemd offers (private /tmp, read-only system, no new privileges).
- Paths: `/etc/retrobbs/` (configuration, TLS keys), `/var/lib/retrobbs/` (database, screens, assets, file libraries, add-ons), `/var/log` through the journal.
- Packaging: `.deb` files built with `cargo-deb` (**D-05**).
- Port: one TCP port for terminals, default **28800**, as in a 28.8k modem; unassigned at IANA and below Linux's temporary port range (**D-06**).
- Backups: `retrobbs-admin backup` makes a consistent snapshot (SQLite online backup plus the directories) into a tarball. A scheduled job can run it nightly.

## 6. Development

- One Cargo **workspace** in `RetroBBS/`:
  - `crates/retrobbs-screen`: the screen format types, loader, validator. Shared by server and terminal.
  - `crates/retrobbs-expr`: the expression language (`expressions.md`).
  - `crates/retrobbs-proto`: protocol messages and framing.
  - `crates/retrobbs-render`: the screen renderer (used by the terminal, and by tools that make preview images).
  - `crates/retrobbsd`, `crates/retroterm`, `crates/retrobbs-admin`: the programs.
  - `crates/retrobbs-addon-api`: the add-on interface (`addons.md`).
- **Toolchain**: stable Rust through rustup, pinned in `rust-toolchain.toml` (**D-04**). Debian 13's packaged compiler (1.85) is older than the one installed here (1.99).
- **Quality**: `cargo fmt`, `clippy` with warnings as errors, unit tests per crate, integration tests that start a server and drive it with a headless terminal client, `cargo audit` (already installed).
- **Version control**: git in `RetroBBS/`, private (**D-07**).

## 7. Out of scope for the first version

- Message networks (FidoNet, QWK, NNTP) and Internet e-mail (**D-20**).
- Door games (**D-21**).
- A graphical screen editor (**D-22**).
- The "ultra-modern" project, which would start from RetroBBS later.
