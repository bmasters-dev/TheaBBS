# Versions and releases

How TheaBBS is numbered and released (decision D-77).

## 1. The numbers

- **The programs** share one version, set once in the top `Cargo.toml` (`[workspace.package]`).
  While TheaBBS is alpha it is `0.MILESTONE.FIX`: **0.6.0** is the end of milestone M6,
  **0.6.1** a fix to it, **0.7.0** the end of M7. There is no **1.0.0**: TheaBBS
  stays a perpetual alpha, offered as is (D-117). Between releases the version ends in `-dev` (`0.6.0-dev` is on its way to
  0.6.0). Every program answers `--version`, and the terminal tells the server its version
  when it calls.
- **The protocol** has its own `(major, minor)` (`docs/protocol.md` §4), checked when a
  terminal calls. It changes only when the messages do, so a terminal and a server of
  different releases keep talking within a major version.
- **The database** is versioned by its migrations (`crates/thea-store/migrations`): a newer
  server brings an older board's database up to date when it starts, and released migrations
  never change.
- **The rich-text format** carries its own number (`thea_rtext::VERSION`).

## 2. What a release is

- A git tag, `vX.Y.Z`, on `main`.
- A section `## [X.Y.Z]` in `CHANGELOG.md`.
- A GitHub release with that section as its notes, marked as a pre-release while the version
  is below 1.0, and with `theabbs-X.Y.Z-linux-x86_64.tar.gz` and its `.sha256` attached.

The tarball runs without Rust: the five programs in `bin/`, the fonts, icons and starter board
in `share/theabbs/`, the guides, `TheaBBS.sh` (which uses `bin/` and builds nothing), the
license, the changelog and a `README.txt` naming the libraries to install. The programs look
for their shared files in `$THEABBS_SHARE`, then in `share/theabbs/` beside their own folder,
then in the source tree, so the same layout also works copied under `/usr/local`. It is built
on Debian 13, so it needs a Linux at least as new (glibc 2.41).

From 0.8 on (D-86, D-87) a release also has **Debian packages**: `theabbs` (the board) and
`theabbs-terminal` (which also carries the fonts and icons), for
amd64 (arm64 later, D-108), made by `scripts/build-debs.sh` and attached to the
GitHub release. Each release also carries the **Cloud Nine demo** (D-108),
`cloud-nine-demo-X.Y.Z.tar.gz`: the filled board folder `demo/cloud-nine/build.sh` makes, without
its keys and TLS files (the server makes new ones when it first starts). Making it needs
`demo/cloud-nine/raw/`, the ComfyUI art, which isn't in git; `scripts/release.sh demo` makes it
alone.

The packages install from the release page, and the programs' **Check for updates** (D-114)
finds newer ones there: it reads GitHub's list of releases and checks each package against the
SHA-256 GitHub lists for it. So the asset names matter: `theabbs_X.Y.Z_amd64.deb` and
`theabbs-terminal_X.Y.Z_amd64.deb`, both in every release that has packages. There is no apt
package source and no signing key (D-115).

## 3. Making one

1. While working, add what changes under `## [Unreleased]` in `CHANGELOG.md`.
   `scripts/check.sh` checks that a `-dev` version has that section, and a release version its
   own.
2. To release, set the version in `Cargo.toml` and `addons/Cargo.toml` (for example `0.6.0`), run
   `cargo build --workspace` to update `Cargo.lock`, and rename `## [Unreleased]` to
   `## [0.6.0]` with the date (`## [0.6.0] - 2026-12-20`). Commit and push.
3. `scripts/release.sh publish`. It refuses unless the tree is clean, on `main`, the same as on
   GitHub and not tagged yet; then it runs `scripts/check.sh`, builds and tries the tarball,
   builds the packages for each of `DEB_ARCHES` (default `amd64`; arm64 needs the
   cross compiler and the arm64 libraries) and checks them with `lintian`, makes the demo, tags, pushes the
   tag, and makes the GitHub release with everything attached.
4. Set the next version in both files (`0.7.0-dev`, or `0.6.1` straight away for a fix), add a new empty
   `## [Unreleased]`, commit and push.

`scripts/release.sh build` makes the tarball alone, in `target/dist/`, for any version, to try
before releasing. `scripts/build-debs.sh [amd64|arm64]` makes the packages alone, in
`target/dist/debs/`, without publishing.
