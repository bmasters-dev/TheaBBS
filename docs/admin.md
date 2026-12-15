# TheaBBS for the admin: running the board and building screens (draft)

Status: draft, 2026-12-13. Decisions marked **D-nn** are listed in `DECISIONS.md`.

## 1. Installing and running

```
sudo apt install ./thea-server_0.1.0_amd64.deb     # creates the theabbs user, directories and service
sudo -u theabbs thea-admin init              # board name, admin account, join mode, first screens
sudo systemctl enable --now thea-server
```

`init` asks for the **join mode** (open, admin approval, invitation code or closed; Enter picks approval, **D-17**), which can be changed later in the settings. It then installs a **starter board**: a working set of screens (sign-in, new member, welcome, main menu, files, forums, mail, chat, who's online, sign out), templates (new member, member, guest, admin), one forum with a library and a forum, and the documents they point to. It is the board you edit into your own. When `thea-admin user create <username> --admin` makes the board's first admin, it also posts a welcome topic in General, signed by that admin, for the first members to answer.

## 2. Two places to work

- **`thea-admin`** on the host, for things that need the machine: `init`, `backup`, `restore` (§2a), `check` (validate every screen, expression and add-on), `user` (create, reset password, set flags), `addon install|remove|list`, `import` (later: data from other boards), `logs`, `status`.
- **The Admin menu in the terminal**, for day-to-day work from anywhere: who's online (with messages and disconnecting), the activity log, approving new members and uploads, and broadcasting. Setting the board up is the configuration app's job. Access follows the admin powers in `accounts.md` §4.2. It does not need to run on the host.

## 2a. Backups

A backup is one zip file holding the whole board: the settings, a consistent snapshot of the database (taken while the board runs), the screens, documents, certificates and mail attachments, and, when asked for, the files of libraries inside the board folder. Make one with **Backups → Back up now** in `thea-conf`, or `thea-admin backup [--folder <folder>] [--library-files]`; they go to `backups/` in the board folder unless another folder is named. Backups are readable by their owner only.

The two-step key, `keys/secret.key`, is never in a backup: it unseals the two-step secrets in the database, so a stolen backup must not carry both. Keep a copy of it somewhere apart.

**Restore** (the page's **Restore…**, or `thea-admin restore <file>`) needs the board stopped: `thea-server` holds a lock on `thea-server.lock` in the board folder while it runs, and a second server, or a restore, is refused. A restore deletes nothing. What it replaces goes to a `before-restore-<time>` folder in the board folder. Library folders the backup did not hold, and the two-step key, are left where they are.

**Scheduled backups.** The job **Back up the board** (`backup`, section 2b) makes the same backup every night at 04:00, after the tidying jobs, into its own folder (`backups/` unless the admin names another; a relative folder is in the board folder) and with library files only when asked. Its files are called `theabbs-auto-<time>.zip`, and after each run the oldest of them past the number kept (7 at first) are deleted; backups made by hand (`theabbs-backup-<time>.zip`) are never deleted. Neither kind of backup takes the other's folder. The settings are on the Backups page and in `thea-admin backup schedule`, `backup keep <n>`, `backup library-files on|off` and `backup folder <folder>|default`; the time and the on/off switch are the job's. It is on from the start, on new boards and on boards made before it.

## 2b. Scheduled jobs

The board tidies up after itself, and backs itself up. Six jobs run on their own, at night in the board's time zone unless you change it:

| Job | What it does | At first |
|---|---|---|
| Prune the activity log | Deletes entries older than the log keeps (90 days; the Activity log page sets it) | daily at 03:10 |
| Fold old time records | Folds members' minute-by-minute time older than 100 days into a record a day; totals stay the same | daily at 03:20 |
| Apply end dates | Moves members past their end date to the template the board names, as their next sign-in would | daily at 00:05 |
| Clear unsent attachments | Deletes files uploaded for letters not sent within a day, sealed files no letter needs, and uploads left half done for a week | daily at 03:30 |
| Clear expired records | Deletes remember-me tokens past their date, sign-in attempts older than the log keeps, used-up invitations, and holds on removed members' usernames that ran out | daily at 03:40 |
| Back up the board | Makes a backup as **Back up now** does and keeps the newest (7; section 2a) | daily at 04:00 |

On `thea-conf`'s **Scheduled jobs** page each job has an on/off switch, its timetable (hourly, daily, weekly on a day, or monthly on a day from 1 to 28, at a time), when it runs next, how its last run went, and **Run now**. The same from the command line: `thea-admin job list`, `job on|off <job>`, `job at <job> daily at 03:15`, `job run <job>`. A job that was due while the board was stopped runs once when it starts. Every run writes a line in the activity log.

## 2b2. Add-ons

Add-ons (`addons.md`, D-80) are installed into the board's `addons/` folder (`paths.addons`) with `thea-conf`'s **Add-ons** page or `thea-admin addon install`, from a folder or a `.theaaddon` file (a zip of the folder). Installing checks the add-on by loading it and lists what it asks to do in words; a new add-on is off with nothing granted. Granting gives it everything its `addon.toml` asks for; a running board starts what is on and granted within a second, one thread per add-on, and keeps it in step with the table `addons` and the folder. A new version waits until nobody has its window open, and one asking for more waits for a new grant while the old one runs on. Settings, and the notes an add-on keeps for the board and for members, are in the database (migration 0028); a member's notes go with the member.

## 2c. Profile fields

Members can say more about themselves than where they are and a line: the admin decides what. In `thea-conf`, **Members → Profile fields…** lists the fields in the order members see them, with ↑ ↓ to reorder, **Change** and **Remove…**, and a form to add one: a key (how screens name it, `user.field.<key>`), the name members see, the kind (a line of text, a paragraph, a number, a date, yes or no, or a choice from a list), a line of help, and who sees it (every member, in Search too, or only you). Members fill them in from **Settings → More about you…**; each member's answers are under **About them** in their details. From the command line: `thea-admin profile-field list`, `profile-field add <key> <kind> <name> [--choices a,b] [--shown-to members|admin]`, `profile-field set|up|down|remove`, and `thea-admin user field <username> <key> [<value>]`. The full rules are in `accounts.md` §2.

Members may also have a **picture**, shown at once, and every member's profile can be **reported** to you from Search. When 3 different members have reported one (Members → **Reports…** sets the number; 0 turns it off), it is hidden from members until you look. Reported profiles wait in the terminal's **Admin → Waiting for approval** and on the Reports pane: **Looks fine** shows it again and clears the reports; you can also hide one yourself, remove the picture, or clear what they wrote. `thea-admin report list`, `report fine|hide <username>`, `report limit <n>`, `user picture <username> <file>|remove`.

## 3. Building screens without an editor

Until there is a graphical editor (**D-22**), screens are RON files written by hand, with fast feedback:

- **Unpacked screens**: a screen being worked on is an unpacked package folder (`main.screen/` with `screen.ron` and its `img/` and `snd/` folders, `screen-format.md` §3). `thea-admin screen unpack main` makes one from a packed screen; `screen pack main` turns it back into one file.
- **Live reload**: the server watches the screen directory. Saving a file re-checks it, and every member on that screen sees the new version at once. An admin with the file open in a text editor and the terminal beside it gets a near-live preview.
- **Errors in place**: a screen that fails its check is not shown to members (they keep the last good version). The admin sees the error with file, line and column in an overlay in the terminal, and in `thea-admin check`.
- **Coordinates**: in admin mode the terminal shows the canvas coordinates under the mouse pointer, and can copy a rectangle by dragging, which makes writing `rect: (…)` easy.
- **Preview as someone else**: render any screen as a chosen user or with chosen flags and facts set, to check conditions.
- **Flag list**: for each screen, the flags and facts it tests, and the screens it links to. `thea-admin check` also lists screens nothing links to, and links to screens that do not exist.
- **Snippets**: `Include("parts/…")` for shared button rows and headers.

## 4. A screen editor later

A graphical editor is a project of its own (**D-22**). The draft assumes:

- It is a mode of `thea-term`, so it uses the same renderer and shows exactly what members see.
- It edits the item list directly, with drawing tools, a properties panel, and a condition editor that shows the screen with and without each flag.
- It saves the same RON files, so hand-editing and the editor can be mixed.
