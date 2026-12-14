# Work plan: M2 (first call)

Status: draft, 2026-12-13. Follows `plan-m0-m1.md`. The goal, from
`roadmap.md`: **create a sysop account, start the server, connect with the
terminal, log in, click through screens, go back and forward.**

Out of scope for M2 (later milestones): joining as a new user, flags,
conditions and templates (M3); forums, mail, chat (M4); files (M5); sysop
windows (M6); add-ons (M7); packaging (M8). Where an M2 screen needs one of
these, the server answers with a dialog ("not on this board yet").

## 2.1 `retrobbs-proto`: frames and messages

**Status: done 2026-12-13.** Sans-IO: `Outbox` (messages to frames, channels 0 and 1 first, the rest in turn, zstd over 512 bytes off channel 0) and `Inbox` (bytes to messages, with every cap). Messages `ToServer` and `ToTerminal` in CBOR; asset and screen hashes travel as byte strings. 12 tests, including zip bombs, oversize frames and 5,000 damaged or random streams.

- Framing (`protocol.md` §3): varint length, channel, flags, 64 KiB frames,
  messages split and joined, per-channel queues with interactive channels
  first. zstd compression for large messages off channel 0.
- Size caps: 1 MiB per message after decompression; a peer that exceeds a cap
  is dropped.
- Messages as Rust enums in CBOR (`ciborium`), starting from
  `prototypes/protocol-messages/`: `Hello`, `Welcome`, `LoggedIn`, `Bye`,
  `Ping`/`Pong`, `OpenSlot`/`CloseSlot`, `ShowScreen`, `ShowCached`,
  `Pressed`, `Key`, `Menu`, `Submit`, `Navigate`, `Resize`, `GetAsset`,
  `Asset`, `PatchScreen`, `Dialog`.
- Version check: major must match; each side sends only what the lower minor
  version knows (§4).
- **Done when**: round-trip tests for every message; split, joined and
  interleaved frames; oversize and malformed input refused without panics
  (a small fuzz run).

## 2.2 Storage and accounts (minimal) — done

- SQLite through `sqlx` (as `data-model.md` says; bundled SQLite, WAL mode),
  with numbered migrations in `crates/retrobbs-store/migrations/`. Tables for
  M2 only: `users` (handle, handle key for case-insensitive uniqueness,
  password hash, created, last call, calls), `user_flags` (`sysop`),
  `auth_tokens` (remember-me tokens, stored as BLAKE3 hashes, single-use),
  `login_attempts`, `templates`, `settings`. Queries are checked at run time
  by the tests, not at build time (`ISSUES.md` #19).
- Passwords: Argon2id (`argon2` crate) with parameters stored with the hash.
- Login rate limit per address and per account (`accounts.md` §2), in memory.
- **Done when**: tests for handle rules (D-33), uniqueness ignoring case and
  repeated spaces, wrong-password and rate-limit paths, token issue and
  revoke.

## 2.3 `retrobbsd`: the server skeleton — done

- Configuration from `/etc/retrobbs/retrobbsd.toml`, or a path given on the
  command line (development boards live in a folder).
- Listener on port 28800: TLS 1.3 (rustls), a self-signed certificate made at
  first start (`rcgen`) unless one is configured; the plain-text greeter for
  non-TLS callers (§2).
- One task per session: `Hello`/`Welcome`, login (`login` screen, the built-in
  `login` handler, `change_password` when needed), `LoggedIn` with a
  remember-me token when asked for, keepalive (§10), resume within 60 seconds
  (D-12).
- Screen engine: loads the board's screen folder (live reload on change, as
  in `retroview`), resolves each screen for the caller, keeps the control
  table, answers `Pressed`, `Key`, `Menu`, `Submit` and `Navigate` against the
  screen on display only. Runs `Goto`, `Back`, `Forward`, `Home`, `Message`,
  `Confirm`, `Logoff` and timers. Everything else gets a "not on this board
  yet" dialog.
- Facts for M2: `session.*` names the server already knows (`newuser`,
  `local`, `new_mail` = false, ...) and placeholders for `user.*`, `bbs.*`,
  `time.*` and `date.*`. Conditions other than a known name are false until
  `retrobbs-expr` (M3).
- Form handler errors: the screen is sent again with `form.error` set and the
  non-password fields kept (`ISSUES.md` #15).
- Assets by hash (`GetAsset`), from the screen packages.
- Logging with `tracing`; passwords and tokens never logged.
- **Done when**: an integration test starts a server in-process, connects a
  headless client, logs in, presses buttons, goes back and forward, and sees
  a wrong password refused.
- As built: `crates/retrobbsd` (sessions, screen engine, login steps),
  `crates/retrobbs-net` (async connection, TLS with aws-lc-rs and
  post-quantum key exchange, key pinning; `retroterm` uses it too) and
  `Folder` moved into `retrobbs-screen`. Tests in
  `crates/retrobbsd/tests/calls.rs`. Gaps: `ISSUES.md` #20 to #23.

## 2.4 `retroterm`: the terminal — done

- The board list (`terminal.md` §2): add, edit, remove, connect. Stored in
  the user's config folder.
- Connection on a background Tokio thread; trust on first use for boards
  without a real certificate (D-08), with a loud warning if the key changes.
- The main window: the screen (sharing the canvas, input and transition code
  with `retroview`, moved into a shared crate), the Terminal, Window and Go
  menus plus the screen's menus, the status bar. Dialogs from the server.
- Local cache of assets and persistent screens by hash, size-capped.
- Remember-me token per board.
- **Done when**: `retroterm` logs in to a local `retrobbsd`, clicks through
  the starter board, and goes back and forward, tested here under Xvfb.
- As built: `crates/retroterm` (board list in `boards.ron`, owner-only;
  network thread; disk cache checked by hash), and `crates/retrobbs-canvas`,
  the screen view `retroview` now uses too. Resolved buttons carry a
  `submit` flag so the terminal knows to send the form. Gaps: `ISSUES.md`
  #24 to #26.

## 2.5 `retrobbs-admin`: the first commands — done

- `retrobbs-admin init <dir>`: makes a development board in a folder
  (configuration, database, certificate, the starter screens); `init` with
  no folder makes the system board under `/etc` and `/var/lib` (used from
  M8).
- `retrobbs-admin user create <handle> [--sysop]`: asks for the password
  twice, never takes it on the command line.
- `retrobbs-admin user password <handle>` sets a temporary password, which
  sends the user through `change_password` at the next login.
- Talks to the database directly in M2; the local admin socket
  (`architecture.md` §2) comes with M6.
- As built: `init` takes `--name` and `--screens` (the starter board comes
  from the source tree until packaging, as the fonts do, `ISSUES.md` #4);
  passwords come from standard input when it is not a terminal, for
  scripts. `init` with no folder says it comes with M8.

## Done when (M2) — done 2026-12-13

On this machine: `retrobbs-admin init`, `user create --sysop`, start
`retrobbsd`, connect with `retroterm`, log in, click through the starter
board, go back and forward, log off. Screenshots go to the sysop, whose own
first call waits until they are at the machine.

Done on 2026-12-13 under Xvfb, in the order above: wrong password refused
with the handle kept, login remembered, token login on the next call,
Forums / Back / Forward / F2, "not on this board yet" dialog, log off,
and the key-change warning after the board's key was replaced.
