# TheaBBS accounts, security and limits (draft)

Status: draft, 2026-12-13. Decisions marked **D-nn** are listed in `DECISIONS.md`. Tables are in `data-model.md`.

## 1. Joining

- **New members** fill in a form on the `new_member` screen: username, password, and whatever else the board asks for (real name, birth date, location, custom fields).
- What happens next is a board setting (**D-17**):
  - `open`: the account works at once with the new-user template;
  - `approval`: the account works with a restricted template until an admin approves it;
  - `invite`: joining needs an invitation code a member or admin created;
  - `closed`: only admins create accounts.
- Usernames are 2 to 24 characters: ASCII letters, digits, space, `_`, `-` and `.`, starting with a letter (**D-33**). Uniqueness ignores case and repeated spaces (`data-model.md` §3.2), so "Night Owl" and "night  owl" are the same username. ASCII only rules out look-alike letters from other alphabets (a Cyrillic "Ѕysop"). A list of reserved usernames (`admin`, `guest`, …) is a setting, checked the same way.
- A **guest** account, if the board enables it, signs in with no password and gets the guest template. Several people can be guests at once. A guest visit makes no account, is never remembered, and cannot change flags.
- **The walled garden** (**D-84**), the setting `board.walled_garden` (`thea-admin walled-garden on|off`, or `thea-conf`'s Board page): while it is on, joining works as `closed` and guests are off whatever their own settings say, and the board makes no outgoing connection of any kind. Turning it off brings back the join mode and guests as they were set. Each change goes to the activity log.
- These are board settings in the database (`board.join_mode`, `board.guests`, `board.reserved_usernames`, `board.walled_garden`), changed with `thea-admin join`, `guests` and `usernames` until the admin windows (M6). Invitation codes (`thea-admin invite create`) are stored hashed, with a number of uses and an expiry. Approval mode marks the account as waiting (`user.approved` is false) and gives it the `restricted` template; `thea-admin user approve` gives it the new-user template.

## 2. Signing in

- Username and password, through the `sign_in` screen's form. Passwords are hashed with **Argon2id** and never stored or logged.
- **Remember me**: a random token stored by the terminal for this board, stored hashed on the server, revocable by the user and the admin. The Settings screen lists the computers that remember the member (what the terminal calls itself, and the day it last signed in) and forgets the others, or this one too (#77). In the terminal's board list, **Someone else** signs in without the remembered sign-in, for another member at the same computer; the remembered one stays unless the new sign-in is remembered instead.
- **Changing one's own password**: Settings → **Change your password** (the `password` screen) asks for the password in use, then the new one twice. Other computers that remember the member must sign in again; this one carries on.
- **Where I am and about me**: two lines on the Settings screen (at most 40 and 160 characters), which Search finds members by. A member found in Search has **Write to …**, which starts a letter.
- **Profile fields the admin defines**: up to 40 extra fields, each a line of text (up to 100 characters), a paragraph (up to 1,000), a number, a date, yes or no, or a choice from a list of up to 30. Each has a key (lower case letters, digits and `_`, fixed once made), a name members see, an optional line of help, and who else sees it: **every member** (shown in Search and found by it) or **only the admin** (shown to members with the `admin.users` power, marked "admin only"; a member always sees their own). Members fill them in from Settings → **More about you…**, the **About you** window, which also holds where they are and their line; nothing is required, and a choice or yes/no can be left as "(not said)". A save is checked as a whole: one bad value (a date that does not exist, a number that is not one) saves nothing. Dates are kept as `YYYY-MM-DD`. The admin edits the fields in `thea-conf` (Members → **Profile fields…**) or with `thea-admin profile-field list | add <key> <kind> <name> [--choices a,b] [--shown-to members|admin] | set <key> name|kind|help|choices|shown-to <value> | up | down <key> | remove <key>`, and sees or sets a member's answers in their details or with `thea-admin user field <username> <key> [<value>]`. Removing a field removes every answer to it. Screens show them as `user.field.<key>`.
- **A picture** (**D-75**): the About you window's **Choose a picture…** takes any PNG, JPEG, GIF, WebP or BMP (the terminal makes a big one smaller before sending; at most 900 KB arrive). The board decodes it under strict limits, turns it the way the camera says, crops the middle square, and keeps a JPEG of 256 pixels and one of 96 for lists, nothing else of the file. Members see it at once, in About you and beside the member in Search. One new picture every 5 seconds at most. The admin removes one from the Waiting for approval window, `thea-conf` (a member's details, or Reports…), or `thea-admin user picture <username> remove`; `thea-admin user picture <username> <file>` gives a member one.
- **Reports** (**D-75**): every member in Search has **Report…**, which asks for a reason (one line, at most 200 characters) and sends it to the admin. A member reports a profile once, never their own. When `moderation.report_limit` different members have (3 at first; 0: never by reports alone), the profile is **hidden**: other members see the username with "hidden" and none of the picture, the place, the line or the fields, and Search no longer finds them by those. Its member sees a note in About you. The admin sees it all, in the **Waiting for approval** window (Reported) and in `thea-conf` (Members → **Reports…**), with **Looks fine** (the reports go and it is shown again), **Hide it**, **Remove the picture** and **Clear what they wrote**; `thea-admin report list | fine <username> | hide <username> | limit [<n>]` does the same. Every report, hiding and answer is in the activity log (`report`, `picture`).
- **Two-step sign-in** with a TOTP code from an authenticator app: optional per user (**D-18**). The board setting `require_two_step` (`none`, `admins` or `everyone`; default `none`) lets the admin make it compulsory. A user who must have it but has not set it up is sent to a `totp_setup` screen right after the password check (QR code, then one code to confirm) and can reach nothing else until it is done, like the temporary-password flow below. After the password, the `totp` screen asks for the code. A remember-me token issued after a two-step sign-in marks a trusted device and skips the code for its lifetime, at most 90 days (**D-34**). The profile lists trusted devices (label, last used) and can revoke any or all of them. Codes are RFC 6238 (six digits, 30 seconds, one step either side allowed), each usable once; wrong codes count toward the sign-in limits like wrong passwords. For a lost phone, `thea-admin user two-step <username> off` turns it off, and the user's devices stop being trusted; `thea-admin two-step [none | admins | everyone]` sets `require_two_step`.
- Failed sign-ins: after 5 failures for one account, a growing delay; after 20 from one address in an hour, that address waits an hour. Everything goes to the activity log (`bad_sign_in`).
- **Forgotten passwords**: an admin sets a temporary password (`must_change_password`). At the next sign-in the `change_password` screen comes straight after the password check, and nothing else is reachable until it is done. E-mail reset only if the board configures outgoing mail (off by default).
- Only one session per account at a time, unless the template allows more. A second sign-in offers to end the first.

## 3. Flags

- A flag is a name a user holds: ASCII letters, digits and `_`, starting with a letter, up to 32 characters, case-insensitive, and not one of the expression keywords (`expressions.md` §2).
- Flags are set and cleared by screen actions, templates, admins, add-ons and scheduled jobs. Changes take effect at once, including for a member who's online.
- `flag_definitions` describes flags for pick lists; flags need not be defined to be held.
- **Screens** change only flags defined as screen-settable, and apply only templates marked screen-applicable (**D-41**), so a mistake in a screen cannot hand out `admin` or other powers. The board enforces it for `admin` itself: that flag can never be screen-settable or given to everyone, and a template that gives it can never be screen-applicable. Other flags a power's expression names (`coadmin`, say) are the admin's to keep off screens. `ClearFlag` removes the member's own flag; a flag that comes from their template stays.
- Flags are visible in expressions as bare names (`games`) or `flag.games`.

## 4. Permissions

### 4.1 Areas

Eleven permissions, with "implies" rules:

| Permission | Lets the user | Implies |
|---|---|---|
| `view` | See a library's file list | |
| `download` | Download | `view` |
| `view_new` | See files waiting for approval | `view` |
| `download_new` | Download files waiting for approval | `view_new`, `download`, `view` |
| `upload` | Add files | |
| `replace` | Replace or delete files | `upload` |
| `read` | Read a forum's forums | |
| `write` | Reply | `read` |
| `add_topic` | Start topics | `write`, `read` |
| `delete_own` | Delete own messages | |
| `delete_any` | Delete anyone's messages | |

- Each is an expression at system, forum or library level (forum permissions stop at forum level). The most specific level that sets a permission wins.
- A missing permission is **open**, except `replace` and `delete_any`, which are **closed** until set (**D-16**), so nobody can overwrite or delete other people's files by accident.
- `view_new` and `download_new` are **closed** until set too (**D-53**): an upload nobody has looked at yet is seen only by its uploader and those holding `admin.files`.
- An area the member cannot see at all (no `view`, `upload`, `read`) does not appear in lists.
- **Unset forum permissions follow the one below them (D-44)**: an unset `write` is as open as `read`, an unset `add_topic` and `delete_own` as open as `write`. Only a permission that is set gives the ones it implies. So `thea-admin permission set read admin --forum staff` closes the staff forum to everyone else. A library's unset `view` and `upload` follow a `read` that its forum sets, so the forum's libraries close with it.
- On screens, things a member may not use yet (Files before approval, say) are grayed out by default, so members see what opens up later. `thea-admin locked hide` hides them instead (`board.hide_locked`, `bbs.hide_locked` in conditions); `locked gray` goes back.

### 4.2 Admin powers

TheaBBS splits the admin's powers into permissions, each an expression that defaults to `admin` (**D-19**):

| Power | Allows |
|---|---|
| `admin.users` | Edit accounts, flags, allowances, templates; approve new members |
| `admin.files` | Approve uploads, edit and move files, manage libraries |
| `admin.forums` | Moderate: edit, move, lock and delete topics and messages; manage forums |
| `admin.screens` | Reload screens, see screen errors, preview as another user |
| `admin.settings` | Board settings, add-on settings, scheduled jobs |
| `admin.chat` | Moderate chat rooms, page and break into chat |
| `admin.monitor` | See who's online, what each slot is doing, the activity log; disconnect members |

A co-admin can then be trusted with forums without seeing accounts: `thea-admin permission set admin.forums "admin or coadmin"` (`permission list` shows them all; `permission clear` goes back to the default). Screens test a power with `user.may.admin.forums` (`expressions.md` §3.1), and the server checks the same expression before it does the thing.

## 5. Allowances

Allowances come in full, with **unlimited** defaults (**D-15**):

- **Time**: minutes per visit, day, week, month and ever. The clock runs while the member is connected. It can be stopped during uploads (setting). A warning comes at 5 minutes and 1 minute left. At zero the member gets the board's "minimum time" (setting) to finish, then the `out_of_time` screen, then sign-out.
- **Downloads**: bytes and files per visit, day, week, month and ever. A download that would exceed what is left is refused before it starts.
- **Ratios** (D-72): download:upload by bytes and by files, N to 1 against the member's approved uploads, after a free start set on the template. Upload credit (D-61) is earned when others download a member's upload.
- **Carry-over** (D-72): a percentage of unused daily, weekly and monthly download bytes carries into the next period, up to a cap; off until set.
- **Periods** follow the board's time zone: days start at midnight, weeks on a board-set weekday, months on the 1st.
- **Expiry**: an account past `expires_at` (`thea-admin user expires <username> <last day>`) gets what the board says at its next sign-in (`thea-admin expired`): put on a template, after which it no longer expires; refused at the door; or, by default, kept as it is with `session.expired` true for screens. Each is an `expired` entry in the activity log.
- **Applying a template** (`ApplyTemplate`, admin action, new member, expiry): Absolute or Minimum, as in `data-model.md` §3.4.

## 6. Credits

A balance of whole points per user (`user.balance` on screens), changed only by ledger entries: starting balance from a template, admin grants, add-ons (game prizes, with the `users.credits` capability), file prices (per library or per file, paid once, with a share for the uploader if the board gives one, D-73), and `Purchase` actions on screens. No real money (**D-14**). A purchase spends points: a screen offers "VIP for a month, 50 credits" with `Purchase(item: "VIP month", price: 50, then: [ApplyTemplate(…)])`. The server asks the member to confirm, writes the ledger entry, then runs the `then` actions.

## 7. Privacy and one account per person

- **Collect the minimum** (**D-13**): a username, and optionally a real name. Boards may add fields, but each extra field is optional for the member unless the admin marks it required and explains why on the join screen. This follows data-protection laws such as the GDPR.
- The admin sees usernames, profile fields, the activity log and IP addresses. Members see only what each user chose to show.
- No machine fingerprinting to stop second accounts; TheaBBS relies on the `approval` or `invite` join modes instead.
- A user can ask for their account to be deleted, and for their data to be erased (§8). Downloading their own data comes later.

## 8. Removing a member

The admin removes a member on `thea-conf`'s Members page (**Remove…**) or with `thea-admin user remove <username> [--erase]` (**D-74**).

- **Remove** closes the account. They can no longer sign in, and if they are on they are signed out within a second. What they wrote for others stays, shown as by "a former member": posts, uploads, chat lines. What was theirs alone goes: their copies of mail, keys, flags, allowances, credits and remembered sign-ins. Letters they sent stay with the people who received them.
- **Remove and erase** is for a member who asks the board to erase their data. Data-protection laws such as the GDPR give people that right, with some exceptions. It also deletes their posts (each keeps its place in the thread, empty, so replies still make sense), their uploads and the files, their chat lines, what they left for the admin, their activity-log entries and sign-in records. Letters others hold show "a former member" instead of their username. The activity log records that an erasure was done, without the name.
- Either way **the username is held for 90 days**, so nobody can join as them straight away and pass for them. Someone trying is told only that the username is taken. `thea-admin usernames allow <username>` lets go of it sooner.
- The board's only admin cannot be removed: make another admin first.
- **Backups** made before a removal still hold the member. Old backups age out as new ones replace them. A board restored from an older backup should repeat the removal.
- Not legal advice: what a board must do depends on where it and its members are. An admin who runs a board for others should say in the house rules how to ask for removal and erasure, and answer such requests without undue delay (the GDPR says within a month).

