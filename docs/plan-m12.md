# TheaBBS M12 work plan: an add-on SDK

Status: **being planned** (questions asked one at a time, from 2026-12-17). Follows D-116
(`roadmap.md`, M12; issue #149): a real SDK for the add-on features TheaBBS has, not the
plumbing for payment, age and legal add-ons, which is not planned (#110, D-117). Builds on M7's add-on
host (`crates/thea-addon`, the WIT package `theabbs:addon@1.0.0`, `docs/addons.md`) and its
samples (`addons/hello`, `poll`, `trivia`).

**M12 is done when** someone who knows some Rust, but not TheaBBS's insides, starts an add-on
with `addon new`, writes a small game with pictures and sounds against plain Rust types, tests
it with `cargo test` without a board, checks it with `addon check`, installs it, and plays it
with other members: all from the author's guide.

Not in M12: new capabilities for reaching out of the board (outgoing http, links, secrets,
joining hooks, templates until a date: not planned, D-117); SDKs for languages other than
Rust.

## Answers

1. **Languages** (2026-12-17): **Rust only.** One SDK done well; other languages stay
   possible later from the same interface file, with no promises.
2. **Games** (2026-12-17): M12 also lets add-on windows **show pictures and play sounds**:
   an add-on carries its own images and sounds in its package, and the terminal fetches and
   caches them the way it does a screen's. The tick stays once a second. The admin wants to
   test the SDK by writing add-ons of their own in the spirit of old BBS plugins (new
   code and names, D-01, D-76).
3. **Getting the SDK** (2026-12-17): **from GitHub.** `addon new` writes a dependency on
   the TheaBBS repository at the release tag that matches the board (`git = "…/TheaBBS",
   tag = "v0.12.0"`). Nothing extra to publish and no account to keep. The crate, named
   **`theabbs-addon`**, carries the WIT file inside it, so it builds on its own; its
   documentation is in the author's guide and `cargo doc`. (crates.io was considered, and
   dropped for the upkeep.)
4. **The tools** (2026-12-17): `thea-admin addon new` and `thea-admin addon check`, beside
   `addon install`; no separate cargo tool. Authors have TheaBBS installed anyway, to play
   their add-on on a board.
5. **Samples** (2026-12-17): hello, poll and trivia rewritten on the SDK, and three new ones:
   - **a card game**: an original game for two to four players, with card pictures and
     sounds, turns, several players in one game, and credits as stakes;
   - **a daily puzzle**: one small puzzle a day with a picture, made by a scheduled job, with a
     high-score list (storage per member and per board, screen values);
   - **a greeter**: welcomes new members by mail and gives a starting bonus, with no window
     (events, mail, flags, credits).

Settled without asking, as technical choices (the admin may change any):

6. **Interface 1.1.** Pictures and sounds come as `theabbs:addon@1.1.0`: an add-on's package
   carries `img/` and `sound/` folders; `ui.show` accepts `Image` items naming them, and a new
   `ui.play-sound` plays one in a visitor's window. The board keeps loading 1.0 add-ons
   unchanged. The terminal fetches the files by hash and caches them, as for screens.
7. **The pretend board** runs an add-on natively inside `cargo test`: built for the computer
   rather than WebAssembly, the SDK's calls go to an in-memory board that a test drives (open
   a window as a member, click, type, let time pass, send events) and inspects (the screen
   shown, sounds played, mail sent, credits, flags, notices, storage).
8. **The typed crate** hides the generated bindings: one `Addon` trait with a default for every
   hook, an `export!` line, plain Rust types for members, visitors, events and input, storage
   that keeps any `serde` value, and a small screen builder instead of hand-written RON.
9. **`addon check`** reads the package and says, in plain words, what's wrong: the manifest,
   the capabilities the code imports against those `addon.toml` declares, pictures and sounds
   it names but lacks, and screens `ui.show` would refuse where it can see them.
10. **Samples' art** is drawn by scripts in the repository (no generated or borrowed art), and
    the new samples install with the board's package switched off, as the old ones do.

## Steps

- **12.1 Clear the way.** #147 (the "database is locked" test flake); from #146, the add-on
  item S26 (memory after a runaway add-on is stopped) and what else is quick. T21 needs the
  starter regenerated, which waits for the admin's word.
- **12.2 Interface 1.1**: pictures and sounds in add-on windows (host, protocol, terminal).
- **12.3 The `theabbs-addon` crate**, taking over from `addons/sdk`.
- **12.4 The pretend board.**
- **12.5 `addon new` and `addon check`** in `thea-admin`.
- **12.6 The samples**: hello, poll, trivia rewritten; the card game, the daily puzzle, the
  greeter.
- **12.7 The author's guide** (`guides/addons.md`) and `docs/addons.md` brought up to date.
- **12.8 The end**: the guides' test session (D-46), fixes, the release, then the admin's
  hands-on testing.
