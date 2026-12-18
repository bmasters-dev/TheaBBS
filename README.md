<p align="center"><img src="assets/logo/theabbs.svg" width="128" alt="Thea, the TheaBBS mascot: a pixel-art goddess with a crown of light"></p>

# TheaBBS

A graphical announcement board system for Linux, written in Rust, in the spirit of
the graphical BBSes of the mid-1990s. The admin designs the board as a world of
screens with buttons and hotspots, and members reach it with a terminal of its
own. Inside are forums, mail, file libraries with a picture gallery, live chat,
announcements, search and add-ons. Private mail and private chat are sealed end to
end, so not even the admin can read them.

> **Alpha, for good, and as is.** TheaBBS works end to end and runs a real board, but it stays
> an alpha: formats and the database can still change between versions, and there will be no
> "official" 1.0. It's offered as is, for anyone who wants it, without support: bug reports are
> welcome, but nobody promises an answer or a fix. Anyone who wants to take it further is
> welcome to fork it; the [Apache License 2.0](LICENSE) allows that.

<p align="center"><img src="docs/images/main-menu.png" width="800" alt="The main menu of a TheaBBS board in the terminal: eight big buttons for forums, files, mail, chat, who's online, house rules, announcements and sign out"></p>

<p align="center"><img src="screenshots/08-files-library.jpg" width="800" alt="The Cloud Nine demo board in the terminal: glossy icons on torn paper over a turquoise lake, with a picture library window open showing thumbnails of skies, flowers and water"></p>

<p align="center"><i>The same program, two boards: the plain starter board every new board begins with, and
the <a href="demo/cloud-nine/">Cloud Nine demo</a>, restyled by its admin. More in the
<a href="screenshots/">screenshot gallery</a>.</i></p>

The guides and specifications are also on the [wiki](https://github.com/bmasters-dev/TheaBBS/wiki).
Licensed under the [Apache License 2.0](LICENSE). Questions and ideas can go in
[Discussions](https://github.com/bmasters-dev/TheaBBS/discussions), bugs in issues; see
[CONTRIBUTING.md](CONTRIBUTING.md), and [SECURITY.md](SECURITY.md) for security problems.

## Layout

| Path | What |
|---|---|
| `crates/thea-server` | The server |
| `crates/thea-term` | The terminal members use (GTK4) |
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
| `guides/` | The members' and the admin's guides |
| `docs/` | Specifications. Start with `docs/README.md`; every decision is in `docs/DECISIONS.md` |
| `scripts/check.sh` | Everything a change must pass |

## Install

TheaBBS 0.11 runs on **Debian 13** (64-bit PCs, amd64; Raspberry Pi comes later). Everything
is on the [latest release](https://github.com/bmasters-dev/TheaBBS/releases/latest) page,
under **Assets**. Download the files there, then open a terminal in your Downloads folder.

There are two packages: **`theabbs-terminal`** is for visiting boards, and **`theabbs`** is for
running one (the board, its admin tools and the setup). A board needs both.

**To visit boards**, install the terminal:

    sudo apt install ./theabbs-terminal_0.11.0_amd64.deb

Then open **TheaBBS Terminal** from your menu, or type `thea-term`.

**To run a board of your own**, install both packages, then make the board:

    sudo apt install ./theabbs-terminal_0.11.0_amd64.deb ./theabbs_0.11.0_amd64.deb
    sudo theabbs-setup

The setup asks for the board's name, your username and password. **Sign out and in again
after it**: until you do, your account can't open the board. Then open **TheaBBS Board** from
your menu (the board runs while its window is open) and **TheaBBS Configuration** to look
after it.
The [admin guide](guides/admin.md), section 1, has the details.

**To try the Cloud Nine demo** (the board in the screenshots), install both packages as
above, download `cloud-nine-demo-0.11.0.tar.gz` too, and:

    tar -xzf cloud-nine-demo-0.11.0.tar.gz -C ~
    thea-server ~/cloud-nine

Leave that running, and in another terminal call it:

    thea-term localhost:28930

Sign in as `Skywatcher` (the admin) or `Visitor` (a member), both with the password
`cloud nine demo`. Ctrl+C in the first terminal stops the board. To look at the demo's admin
side, open **TheaBBS Configuration**, choose **Open board…** (Ctrl+O) and pick the
`cloud-nine` folder in your home folder; it remembers it from then on. (The demo doesn't need
`theabbs-setup`: that makes a board of your own, in `/var/lib/theabbs`.)

**To update**, choose **Check for updates…**: in the terminal's **Help** menu, or the main
menu (☰) of TheaBBS Configuration or the screen builder. It shows what's new, and **Update**
downloads, checks and installs the new version (your computer asks for your password); then
close the program and open it again. Or download the newer `.deb` files from the releases page
and install them the same way as before. (0.11.0 has no such menu: update it by hand once.)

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

## Versions and releases

Versions are `0.MILESTONE.FIX`, and stay so: TheaBBS is a perpetual alpha (D-117). 0.6.0
ends milestone M6, 0.6.1 fixes it. Every program answers `--version`. [Releases](https://github.com/bmasters-dev/TheaBBS/releases)
come with a ready-to-run build for x86-64 Linux; what changed is in [CHANGELOG.md](CHANGELOG.md),
and how a release is made in `docs/releasing.md`.

## Commits

`scripts/check.sh` must pass before a commit. The maintainer also keeps a private list of
names that must stay out of the project (decision D-66); with it,
`scripts/check-names.sh --install` installs git hooks that refuse them. Without the list,
the check says so and passes.

## License

TheaBBS is licensed under the Apache License, Version 2.0 (`LICENSE`). The bundled fonts in
`assets/fonts/` and the word lists in `crates/thea-spell/data/` keep their own free licenses,
which sit beside them.
