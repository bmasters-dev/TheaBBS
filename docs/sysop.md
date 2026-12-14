# RetroBBS for the sysop: running the board and building screens (draft)

Status: draft, 2026-12-13. Decisions marked **D-nn** are listed in `DECISIONS.md`.

## 1. Installing and running

```
sudo apt install ./retrobbsd_0.1.0_amd64.deb     # creates the retrobbs user, directories and service
sudo -u retrobbs retrobbs-admin init              # board name, sysop account, join mode, first screens
sudo systemctl enable --now retrobbsd
```

`init` asks for the **join mode** (open, sysop approval, invitation code or closed; Enter picks approval, **D-17**), which can be changed later in the settings. It then installs a **starter board**: a working set of screens (login, new user, welcome, main menu, files, forums, mail, chat, who is on, log off), templates (new user, member, guest, sysop), one conference with a library and a forum, and the documents they point to. It is the board you edit into your own. When `retrobbs-admin user create <handle> --sysop` makes the board's first sysop, it also posts a welcome topic in General, signed by that sysop, for the first callers to answer.

## 2. Two places to work

- **`retrobbs-admin`** on the host, for things that need the machine: `init`, `backup`, `restore`, `check` (validate every screen, expression and add-on), `user` (create, reset password, set flags), `addon install|remove|list`, `import` (later: data from other boards), `logs`, `status`.
- **The Sysop menu in the terminal**, for day-to-day work from anywhere: approving users and uploads, editing users, conferences, libraries and settings, monitoring callers, reading the activity log, broadcasting. Access follows the admin powers in `accounts.md` §4.2. It does not need to run on the host.

## 3. Building screens without an editor

Until there is a graphical editor (**D-22**), screens are RON files written by hand, with fast feedback:

- **Unpacked screens**: a screen being worked on is an unpacked package folder (`main.screen/` with `screen.ron` and its `img/` and `snd/` folders, `screen-format.md` §3). `retrobbs-admin screen unpack main` makes one from a packed screen; `screen pack main` turns it back into one file.
- **Live reload**: the server watches the screen directory. Saving a file re-checks it, and every caller on that screen sees the new version at once. A sysop with the file open in a text editor and the terminal beside it gets a near-live preview.
- **Errors in place**: a screen that fails its check is not shown to callers (they keep the last good version). The sysop sees the error with file, line and column in an overlay in the terminal, and in `retrobbs-admin check`.
- **Coordinates**: in sysop mode the terminal shows the canvas coordinates under the mouse pointer, and can copy a rectangle by dragging, which makes writing `rect: (…)` easy.
- **Preview as someone else**: render any screen as a chosen user or with chosen flags and facts set, to check conditions.
- **Flag list**: for each screen, the flags and facts it tests, and the screens it links to. `retrobbs-admin check` also lists screens nothing links to, and links to screens that do not exist.
- **Snippets**: `Include("parts/…")` for shared button rows and headers.

## 4. A screen editor later

A graphical editor is a project of its own (**D-22**). The draft assumes:

- It is a mode of `retroterm`, so it uses the same renderer and shows exactly what callers see.
- It edits the item list directly, with drawing tools, a properties panel, and a condition editor that shows the screen with and without each flag.
- It saves the same RON files, so hand-editing and the editor can be mixed.
