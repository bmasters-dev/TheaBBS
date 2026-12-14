<p align="center"><img src="assets/logo/theabbs.svg" width="128" alt="Thea, the TheaBBS mascot: a pixel-art goddess with a crown of light"></p>

# TheaBBS

A graphical bulletin board system for Linux, written in Rust, in the spirit of
the graphical BBSes of the mid-1990s. The sysop designs the board as a world of
screens with buttons and hotspots, and callers reach it with a terminal of its
own. Inside are forums, mail, file libraries with a picture gallery, live chat,
bulletins, search and add-ons. Private mail and private chat are sealed end to
end, so not even the sysop can read them.

Licensed under the [Apache License 2.0](LICENSE). The repository is private for now; it is
meant to go public later.

## Layout

| Path | What |
|---|---|
| `crates/thea-server` | The server |
| `crates/thea-term` | The terminal callers use (GTK4) |
| `crates/thea-admin` | Admin tool for the host |
| `crates/thea-conf` | Configuration app for the host: the admin tool's work as pages (GTK4) |
| `crates/thea-view` | Screen viewer for screen authors (GTK4) |
| `crates/thea-screen` | Screen packages: types, loading, checking, resolving |
| `crates/thea-render` | Screen renderer (tiny-skia + cosmic-text) |
| `crates/thea-canvas` | A screen on a canvas: drawing, wipes, the mouse, hot keys, fields |
| `crates/thea-expr` | Condition and placeholder language |
| `crates/thea-proto` | Wire protocol |
| `crates/thea-net` | The protocol over TLS, for the server and the terminal |
| `crates/thea-store` | The board's database (SQLite) |
| `crates/thea-rtext` | TheaBBS rich text |
| `crates/thea-spell` | Spell checker with bundled English word lists |
| `crates/thea-e2e` | Keys for end-to-end encrypted private mail and chat |
| `starter/` | The starter board a new board begins with |
| `guides/` | The callers' and the sysop's guides |
| `docs/` | Specifications. Start with `docs/README.md`; every decision is in `docs/DECISIONS.md` |
| `scripts/check.sh` | Everything a change must pass |

## Build

Needs rustup; the toolchain version is pinned in `rust-toolchain.toml` and installed automatically.
The terminal is a GTK4 program and plays videos through GStreamer, so building it needs their
development files (Debian: `sudo apt install libgtk-4-dev libgstreamer1.0-dev
libgstreamer-plugins-base1.0-dev`), and playing needs the plugins (`gstreamer1.0-plugins-base`,
`-good`, and `-libav` for the most formats).

    cargo build --workspace
    ./scripts/check.sh

`TheaBBS.sh` builds everything, sets up a board in `~/myboard` and calls it: the quickest way
to try it.

## Commits

After a fresh clone, run `scripts/check-names.sh --install` once. It installs the git hooks
that refuse names which must stay out of the project (decision D-66).

## License

TheaBBS is licensed under the Apache License, Version 2.0 (`LICENSE`). The bundled fonts in
`assets/fonts/` and the word lists in `crates/thea-spell/data/` keep their own free licenses,
which sit beside them.
