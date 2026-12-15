# TheaBBS M8 work plan: ready to live with

Status: **agreed** 2026-12-14, every question answered by the admin (D-86). Follows `roadmap.md` (M8) and builds on
M7 (`plan-m7.md`). Specs: `architecture.md` §5 (system user, paths, systemd), D-05 (`.deb`
with a systemd service), D-82 (`.deb` only, from a signed package source, Debian only), D-84
(the walled garden's firewall rule), D-79 (nightly backups), `releasing.md`.

**M8 is done when**, on a fresh Debian 13 that has never seen TheaBBS: the admin adds the
TheaBBS package source, installs the board with `apt install`, answers a few questions (the
board's name, their own username and password, how people join), and the board is running
as a hardened systemd service that starts with the computer. The admin opens `thea-conf`
from the desktop menu without `sudo`. A member installs the terminal the same way (or by
double-clicking the `.deb`), finds it in the desktop menu and signs in. A newer package
installed over it backs the board up, updates the database and restarts the server, with
the board just as it was. Removing the package keeps the board; purging says plainly what
it deletes. Screenshots go to the admin.

Not in M8: the install command, updates offered from `thea-conf` and the terminal's own
updates (M9); Windows ("Whenever"); other Linux systems (D-82).

## Questions for the admin

Asked one at a time on 2026-12-14. The admin took each recommendation except question 8: no
firewall rule (D-86).

1. **Where the package source lives.** Recommended: **GitHub Pages** on the public
   repository, so `apt` reads `https://bmasters-dev.github.io/TheaBBS/apt`. Free, served over
   HTTPS, and nothing to run. Each release adds its packages there. (Alternatives: packages
   attached to GitHub releases only, without `apt update`; or a server of your own.)
2. **The signing key.** Recommended: a new OpenPGP key made for TheaBBS releases only. Its
   main key is kept offline (a USB stick in a drawer) and only a signing subkey is on this
   machine, in `~/TheaBBS_Secrets`, so a stolen laptop can be fixed by revoking the subkey.
   You make the key; the guide walks you through it. (This also answers M9's question 5.)
3. **Which packages.** Recommended: three. `theabbs` is the board (`thea-server`,
   `thea-admin`, `thea-conf`, the starter board, the sample add-ons). `theabbs-terminal` is
   for members (`thea-term`, `thea-view`). `theabbs-common` holds the fonts and icons both
   need, since two packages can't ship the same file. *Changed by D-87 (M9 question 1): two
   packages; `theabbs-terminal` carries the fonts and icons and `theabbs` depends on it, so a
   downloaded terminal `.deb` installs on its own.*
4. **Which computers.** Recommended: **amd64 and arm64**, so a board can run on a Raspberry
   Pi 4 or 5 at home. arm64 is cross-built here and tried on a Pi or in an emulator.
   (Alternative: amd64 only for now.)
5. **Making the board.** Recommended: installing sets everything up but starts nothing; the
   admin then runs `sudo theabbs-setup`, which asks for the board's name, their username and
   password and the join mode (as `TheaBBS.sh` does today), makes the board in
   `/var/lib/theabbs`, and starts the service. Nothing listens on the network until then.
6. **How `thea-conf` reaches the board.** Recommended: the board's files belong to the
   `theabbs` system group, and setup adds the admin's own account to it, so `thea-conf` works
   from the desktop menu without `sudo` (after signing out and in once). The service writes
   group-readable and -writable files (`UMask=0007`). Anyone in that group is an admin of the
   board, and the guide says so.
7. **Your board today.** Recommended: `sudo theabbs-setup --from ~/myboard` moves an existing
   board into `/var/lib/theabbs` (settings, database, screens, documents, files, add-ons),
   after a backup, and leaves the old folder untouched for you to delete.
8. **The walled garden's firewall rule (D-84).** Recommended: ship an nftables rule, off,
   loaded by `sudo theabbs-setup --firewall on|off`. **Decided: no firewall rule.** The board's
   own checks keep the promise; the admin guide shows an admin who wants the system to enforce
   it too how to write the rule themselves (nftables, dropping new outgoing connections from
   the `theabbs` user).
9. **Where it is tried.** Recommended: a Debian 13 virtual machine in VirtualBox that you
   create once from the official image (the guide gives the steps), with a snapshot taken
   before each try, so every run starts from a computer that has never seen TheaBBS. Claude
   drives it over SSH. (Alternative: a container on this machine, which can't fully test
   systemd and the desktop menu.)

## 8.0 Shared files from the system (#4)

- Programs find fonts, icons, the starter board and sample add-ons in `$THEABBS_SHARE`, then
  `/usr/share/theabbs`, then `share/theabbs` beside their own folder, then the source tree.
  `thea-admin`, `thea-conf` and the server stop assuming a source tree. Fixes #4.
  **Done**: already so since 0.6.0's release work (`thea_screen::shared`, which finds
  `/usr/share/theabbs` from `/usr/bin`); `thea-conf` opens `/var/lib/theabbs` when no other
  board is named or remembered.
- **A shared board** (D-86 question 6, done): every program sets umask `007`
  (`thea_server::shared_files`), and the files only the board may read (the database, the
  keys, backups) are its owner's alone as before, or its group's too when the board's folder
  is set-group-ID (`thea_store::private_mode`), as setup makes `/var/lib/theabbs`.
- `thea-server` and `thea-admin` read `/etc/theabbs/thea-server.toml` when no board is named,
  so the packaged commands need no `--config`.

## 8.1 Building the packages

- **Done for amd64**: `scripts/build-debs.sh` builds the three packages with `dpkg-deb` (no
  `cargo-deb`: one workspace, three packages), the Debian libraries each needs worked out
  by `dpkg-shlibdeps`, man pages from `--help`; `lintian` is clean (two overrides, each with
  its reason in `packaging/lintian/`). Unpacked into a scratch folder, `thea-admin init` takes
  the packaged starter board and the packaged terminal draws with the packaged fonts.
  arm64 needs the arm64 libraries to link against (see FOR-YOU).
- The `theabbs` package: `theabbs` system user and group (`sysusers.d`), the folders with their
  owners and modes (`tmpfiles.d`), `/etc/theabbs/` kept as configuration across updates,
  desktop entries for `thea-conf`, man pages from each program's `--help`.
- The `theabbs-terminal` package: desktop entry, icons, the `theabbs:` link handler if the
  terminal registers one.
- `scripts/release.sh` builds the packages (for each computer from Q4) next to the tarball and
  attaches them to the GitHub release.

## 8.2 The service

*Replaced by D-89: no system service. The board runs only in its window (`theabbs-board`),
inside the same sandbox, given to `systemd-run --user --pty` from
`packaging/board/sandbox.conf`. Tried here: the server runs sandboxed, its log shows in the
window, and closing the window stops it cleanly. What follows is the first plan, kept as
written.*

- `theabbs.service`: runs `thea-server` as `theabbs`, restarts on failure, logs to the
  journal, waits for the network.
- **Done** (`packaging/systemd/theabbs.service`), tried as a user service on this machine with
  every option but `PrivateTmp` and the paths: the packaged server starts, a member signs in
  and the trivia add-on runs under the system-call filter. `systemd-analyze security`: 1.3,
  "OK". Still to try on the VM: media previews (`ffmpeg` inherits the filter, without
  `@resources`).
- Hardening: `ProtectSystem=strict` with only `/var/lib/theabbs` writable, `ProtectHome`,
  `PrivateTmp`, `PrivateDevices`, `NoNewPrivileges`, no capabilities (port 28800 needs none),
  `RestrictAddressFamilies` to IPv4, IPv6 and Unix, `SystemCallFilter=@system-service`,
  `LockPersonality`, `RestrictNamespaces`. Not `MemoryDenyWriteExecute`: Wasmtime compiles
  add-ons to machine code. `systemd-analyze security` is run in the tests and its score noted.
- `thea-admin` and `thea-conf` keep working alongside the running service (they do today).

## 8.3 Setting up and moving a board

- `theabbs-setup` (Q5): the questions, `thea-admin init` into `/var/lib/theabbs`, the admin
  account, group membership (Q6), enabling and starting the service, and where to go next.
- `--from <folder>` (Q7): backup, copy, fix owners and paths, check, start.

## 8.4 Updating and removing

- Before an update restarts the service, the package takes a backup (`thea-admin backup`,
  kept like the nightly ones), so a database update that goes wrong can be undone with
  `restore`. If the backup fails, the update stops and says why.
- `apt remove` stops the service and keeps the board; `apt purge` deletes
  `/var/lib/theabbs` and `/etc/theabbs` only after saying so (debconf would be needed to ask;
  the package description and the guide say it instead).

## 8.5 The package source

- The `apt` folder on GitHub Pages (Q1): `Release` and `InRelease` signed with the release key
  (Q2), the public key at a stable address, and `scripts/release.sh` updating it.
- The admin guide's install chapter: add the key and the source, `apt install theabbs`,
  `sudo theabbs-setup`. The terminal guide: the same for `theabbs-terminal`, or the `.deb`
  from the release page with a double click.
- *Progress:* `scripts/apt-repo.sh` builds and signs the source, and `release.sh publish`
  builds, checks and uploads the packages and publishes it. Tried with a throwaway key: apt
  checked the signature and fetched `theabbs` from a local copy. The guides' install chapters
  are written. Waiting for the real signing key and for Pages to be switched on.

## 8.6 Trying it

- On the virtual machine (Q9): a fresh install, setup, a member signing in from the host's
  terminal, an update from the previous package, `remove` and `purge`, and
  `systemd-analyze security`. A script repeats it from the snapshot.
- *Already checked here:* `ffmpeg` makes a clip and a thumbnail under the unit's system-call
  filter (`@system-service`, without `@privileged` and `@resources`), and the server never
  changes its priority, so video previews need nothing more.

## 8.7 The guides and the test session

- Both guides gain their install chapters; the README's "Trying it" says `apt` first and the
  tarball second. A test session from the guides (D-46), as for M7, on a fresh virtual
  machine.
