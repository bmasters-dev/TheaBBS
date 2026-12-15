# TheaBBS M9 work plan: easy to install, easy to keep up to date

Status: **agreed** 2026-12-15, the roadmap's M9 questions answered by the admin (D-87, D-90;
D-82 and D-86 settled the rest). Follows `roadmap.md` (M9) and builds on M8 (`plan-m8.md`).
Within D-89: hobby boards, nothing runs unless the admin has it open.

**M9 is done when**, on the Debian 13 virtual machine: one command installs a board; a
member double-clicks the terminal's `.deb` and has it, with its updates, from then on; a
newer version arrives with the system's own updates, the open board says to close and reopen
it, and `thea-conf` shows what changed; and a version that can't open the board is undone
with one command, the board put back as it was before the update.

Not in M9: TheaBBS checking for updates by itself (D-90: it never reaches out on its own);
Windows ("Whenever"); reaching a board without port forwarding (an idea in the roadmap).

## Answers

1. **The install command** (D-87): a one-line `install.sh`, and `.deb`s that add the package
   source themselves; two packages, `theabbs-terminal` carrying the fonts, icons, key and
   source.
2. **Updating the board** (D-90): only through the system's software updates. TheaBBS adds
   notices and a way back, not an updater.
3. **The terminal's updates**: with the system's other packages (D-82, D-87). D-11 stands:
   boards never send programs, and the terminal has no updater of its own either.
4. **Installing the terminal**: the `.deb`, double-clicked (D-82, D-87).
5. **Signing** (D-86): the release key, main key offline.
6. **The walled garden**: nothing to do; TheaBBS never looks for updates itself (D-90).

## 9.1 The install command

- `packaging/install.sh`, served beside the package source; the terminal package adds the
  source on first install and removes it with itself; `Enabled: no` keeps it off.
- **Done** (D-87): built, lintian-clean, tried with a throwaway key.

## 9.2 Noticing an update

- The open board checks once a minute whether its program file has been replaced (an update
  installed, or a new build from the source). If it has, it asks the new file its version and
  says, once: in its window's log, to admins signed in (a message), in the Admin menu, and to
  `thea-conf` (a board setting it reads), "TheaBBS 0.9.0 is installed: close the board and
  open it again to use it."
- `thea-conf` shows that as a bar at the top of its window while the board is open.
- **Done** (`crates/thea-server/src/update.rs`): tried with a running server whose file was
  replaced the way dpkg does it; it noticed within the minute, said so in its log, and set
  `board.update_waiting`. A test covers admins told once, members not, and an admin signing
  in later. Still to see on the VM: a real `apt upgrade` under an open board, and the bar.

## 9.3 What's new

- Each program carries the changelog of its own version. `thea-conf` remembers the last
  version it showed, and when it opens on a newer one shows what changed since, once.
- **Done** (`crates/thea-conf/src/whats_new.rs`): the changelog is built into `thea-conf`;
  the last version shown is kept per user in `~/.config/theabbs/thea-conf-last-version`.
  The first run ever shows nothing (there's no earlier version to compare with). A
  **What's new** button shows this version's notes again. Tried on Xvfb: shown on the first
  open after going from 0.7.0, not on the next.

## 9.4 Undoing a bad update

- Before an update, the package's backup (M8) is noted with the version it was taken from.
- If the new version can't open the board (the server stops as it starts, a database update
  failing say), the board's window says so and names the one command that undoes it:
  `sudo theabbs-setup --undo-update`. That installs the previous version from the package
  source (which keeps the last three) and restores the noted backup, then says what it did.
- From the source folder there is no package to go back to: the window names the backup and
  `thea-admin restore` instead.
- **Done**: `preinst` writes `backups/update-undo` (version, backup, time), a file backups
  leave out and restores leave be; `theabbs-board` and `TheaBBS.sh` name the way back when
  the board stops with an error within a minute of starting. `--undo-update` downgrades
  `theabbs` and `theabbs-terminal` together (`theabbs` needs its own version of the
  terminal), from the source or apt's cache; a mark file stops the earlier version's
  `preinst` from backing up the failed board; then it restores, removes the note and pins
  the failed version away (`/etc/apt/preferences.d/theabbs-undo`, removed on purge).
  `packaging/tests/undo-update.sh` (in `check.sh`) runs it all without root, in a user
  namespace with stand-ins for apt, dpkg and runuser. Still to see on the VM: a real
  downgrade with apt. Versions before 0.9.0 have no such `preinst`, so undoing back to
  them would back up the failed board as well (harmless; nothing is published yet).

## 9.5 The guides and the test session

- The admin guide's install and update chapter; the terminal guide's install chapter (done
  in M8 and 9.1). A test session from the guides (D-46), on the VM, with M8's.
- **Guides done** (2026-12-15): the admin guide has an **Updates** section (notices,
  what's new, undoing, turning updates off); the setup's questions described as they are.
  **The VM test session waits for the VM** (FOR-YOU.md); the work goes on to M10 meanwhile,
  and M9 closes when that session has passed.
