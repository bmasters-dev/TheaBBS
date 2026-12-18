# TheaBBS data model (draft)

Status: draft, 2026-12-13. Decisions marked **D-nn** are listed in `DECISIONS.md`.

## 1. Storage

- **SQLite**, one database file `/var/lib/theabbs/theabbs.db`, WAL mode, foreign keys on (**D-03**).
- Access through `sqlx` (async, migrations kept in the repository, queries checked at build time).
- **Files** (library files, mail attachments, assets, screens, add-ons) live in directories; the database holds their metadata and a BLAKE3 hash.
- All times are UTC (`INTEGER` Unix seconds). Each user has a time zone for display. Day, week and month boundaries for allowances follow the **board's** time zone, so they are the same for everyone (`accounts.md`).
- Text is UTF-8 with no fixed lengths, apart from sanity limits enforced in code.

## 2. Map

```
settings (key/value)                 flag_definitions        templates ──< template_flags
                                                                 │      ──< template_allowances
users ──< user_flags, user_fields                                │
  │  ──< user_allowances (overrides)   ──< usage                  │ (users.template_id links each user to one)
  │  ──< credit_ledger
  │  ──< auth_tokens, login_attempts, invites
  │  ──< bookmarks, mail_access
  │
forums ──< libraries ──< files ──< file_downloads
     │                          └── thumbnail (asset hash)
     ├──< topics ──< messages (parent_id: tree)
     └──< permissions (also with scope = system or library)

mail ──< mail_recipients        mail ──< mail_attachments
topic_reads, library_seen         (per-user reading state)
chat_rooms ──< chat_lines (optional log)
activity_log, jobs               addons ──< addon_settings, addon_notes, addon_member_notes
```

## 3. Tables

### 3.1 Board settings

`settings(key TEXT PRIMARY KEY, value TEXT)`, with values in JSON. It holds the board-wide settings: board name, admin username, time zone, adult age, whether usernames may be changed, chat hours, accounting rules, what to log, and so on. Things a board may have several of (chat lines, ports, mail hooks) are lists, not a fixed number of slots. Each key is defined in code with a type and a default, so a missing key means "default".

### 3.2 Users

`users`:

| Column | Notes |
|---|---|
| `id` | integer key |
| `username` | what everyone sees and signs in with; ASCII letters, digits, space, `_`, `-` and `.` (**D-33**) |
| `username_key` | the username folded to lower case with spaces collapsed; UNIQUE. Uniqueness and the reserved-name check use this column |
| `real_name` | optional, one free-text field (**D-13**) |
| `email` | optional, for password reset only if the admin turns that on |
| `password_hash` | Argon2id, never the password |
| `must_change_password` | set when an admin gives a temporary password |
| `totp_secret` | for two-step sign-in; sealed (XChaCha20-Poly1305, bound to the account's id) with the key in the file `paths.secret_key` (`keys/secret.key` beside the settings, owner-only, made on the first start; `/etc/theabbs/` for the system board), so a stolen database alone does not reveal it |
| `totp_last_step` | the 30-second step of the last code used, so each code works once |
| `status` | `active`, `locked`, `deleted` |
| `created_at`, `first_visit_at`, `last_visit_at`, `visits` | history |
| `expires_at` | optional account expiry |
| `template_id` | the user's membership template. It stays **linked**: allowances and flags the user does not override come from it, so changing a template changes everyone on it |
| `language`, `time_zone` | presentation |
| `birth_date` | optional; used for the adult check if the board wants one |
| `location`, `about`, `admin_note` | free text; `admin_note` is only visible to admins |
| `uploads`, `upload_bytes`, `downloads`, `download_bytes` | lifetime counters |

- There are no fixed extra profile fields (no title, company, address or phone numbers). A board that wants more defines them in `profile_fields(key, label, kind, choices, help, shown_to, position)` (0025): `kind` is `text`, `paragraph`, `number`, `date`, `yes_no` or `choice`, `choices` one per line, `shown_to` `members` or `admin`. The answers are in `user_fields(user_id, key, value)`, checked and tidied by `thea_store::profile::check_value` (dates `YYYY-MM-DD`, yes/no as `yes` or `no`, a choice as the admin wrote it); a field left empty has no row. `accounts.md` §2.
- Pictures are in `user_pictures(user_id, picture, small, changed_at)` (0026): JPEGs the board drew, 256 and 96 pixels square. Reports are in `reports(what, target, reporter, reason, at)`, one per member and thing, and what they hid in `hidden(what, target, since)`; `what` is `profile` (the target a member's id) and will grow with other kinds (**D-75**). Removing a member removes the reports about their profile; their own reports go by cascade.
- **Removing a user** (**D-74**, accounts.md §8) deletes the row; the foreign keys do the rest: what is theirs alone (flags, allowances, usage, mail copies, keys, credits, sessions) goes with it (`ON DELETE CASCADE`), and what others read (posts, uploads, chat lines, download and view records) stays with its link set to NULL, shown as by "a former member". Erasing also deletes their posts' words, uploads, chat lines, admin messages, activity-log entries and sign-in records, and puts "a former member" in place of the username on letters others hold. `retired_usernames(username_key, until)` holds the username for 90 days.

`user_flags(user_id, flag)`: one row per flag held. `flag_definitions(name, description, granted_to_all, screen_settable)`: the admin's list, used for pick lists and descriptions. A flag does not have to be defined to be held, but screens can change only flags defined as `screen_settable` (**D-41**). Flag names are stored in lower case.

### 3.3 Allowances and usage

TheaBBS stores allowance rules and usage separately, not as a "bytes left today" counter on the user, which makes carry-over and resets simple.

- `template_allowances(template_id, resource, period, amount)` and `user_allowances(user_id, resource, period, amount)`, two tables so both can have real foreign keys. `resource` is `minutes`, `download_bytes`, `download_files`, `stream_bytes`, `music_bytes` (migration 0033, D-103) or `view_files` (from migration 0013, D-57); `period` is `call`, `day`, `week`, `month` or `ever`. A NULL `amount` means unlimited. The effective allowance is the user's row if there is one, else the template's, else unlimited.
- Usage is not a counter: each period's use is summed from event rows since the period began (`facts::period_starts`, in the board's time zone; weeks start on Sunday). Downloads come from `file_downloads`, views and streams from `media_charges`, and time from `time_used(user_id, at, seconds)` (0020), one row per minute a member's clock ran. A guest's time is counted for the call only, in memory, since guests share one account. "Left" = allowance + carried over − used. The scheduler (6.6) folds `time_used` rows older than 100 days into one row per member per day, which keeps every total the same.
- Ratios (D-72) are four more allowance resources for the period `ever` only (migration 0021, which makes both allowance tables again for their CHECK): `ratio_bytes`, `ratio_files`, `ratio_free_bytes`, `ratio_free_files`. They are measured against approved uploads (`files.status = 'approved'`, `uploaded_by`).
- Carry-over (`[files] carry_over_percent`, `carry_over_cap_mib`) and the upload byte credit are board settings; the minutes to finish when time runs out and "stop the clock while uploading" are `[time] finish_minutes` (2) and `stop_for_uploads` (true) in `thea-server.toml`.
- Defaults are **unlimited** everything (**D-15**). The machinery is there for a board that wants the retro feel of time limits.

### 3.4 Templates

`templates(id, name, description, start_balance, screen_applicable)` plus `template_flags` and `template_allowances`. `screen_applicable` lets screens apply it with `ApplyTemplate` (**D-41**). A user's flags are the template's flags plus their own `user_flags`. Applying a template:

- **Absolute**: `template_id` changes to the new template and the user's own overrides (flags and allowances) are removed, so the user gets exactly the template.
- **Minimum**: `template_id` stays. For each allowance where the new template is better than the user's effective value, a user override is written, and the template's flags are added to `user_flags`.

Templates are used for new members (per listener or board setting), for guests, and by the `ApplyTemplate` screen action (for example after a purchase).

### 3.5 Credits

`credit_ledger(id, user_id, at, amount, kind, reason, related)` (0022): every change to a user's balance is a row, in whole points; the balance is the sum, and no spend takes it below 0. `kind` is `start` (a template's `start_balance`, given once when a new account gets its real template), `grant` (the admin), `purchase` (`Purchase` on a screen), `file` (a file's price, `related` = the file; paid once per member and file), `share` (the uploader's share of it, D-73) or `addon`. Prices: `files.price`, else `libraries.price` (0022). Credits are a **points system with no real money** (**D-14**).

### 3.6 Permissions

`permissions(scope, scope_id, permission, expression)`:

- `scope` is `system`, `forum` or `library`; `scope_id` is NULL for `system`.
- `permission` is one of the eleven: `upload`, `view`, `download`, `view_new`, `download_new`, `replace`, `read`, `write`, `add_topic`, `delete_own`, `delete_any`, or one of the admin powers `admin.*` (`accounts.md` §4.2), which exist only at `system` scope.
- `expression` is a condition in the expression language (`expressions.md`).
- The most specific scope that has a row wins (library over forum over system). When no row is set at any level: the eleven area permissions are open, except `delete_any` and `replace`, which are closed (**D-16**); every `admin.*` power defaults to the expression `admin`. A test checks that a fresh board grants no admin power to a member without the `admin` flag.

### 3.7 Forums, libraries, files

- `forums(id, name, title, description, sort_order)`: `name` is the short name screens use (`OpenForums(forum: "main")`), `title` what members see.
- `libraries(id, forum_id, name, title, description, path, writable, sort_order, view, moderated)`: one directory on disk each (`files/<name>` in the board folder unless the admin gives another). Read-only libraries (for example a mounted archive) are allowed. `view` is `details` or `thumbnails`, how the library shows at first (D-54). `moderated` (default 1) makes members' uploads wait for a moderator (D-62). Built in M5 step 5.1 (migration 0011; `view` from 0013, `moderated` from 0018). Members with the flag `trusted_uploader` (defined by 0018) skip moderation everywhere.
- `files(id, library_id, name, title, description, size, hash, file_date, uploaded_at, uploaded_by, status, price, download_count, thumbnail, listing, missing)`. `status` is `pending` (waiting for admin approval) or `approved`. `description` is a rich-text document in CBOR. `hash` is BLAKE3. `thumbnail` is the hash of a small image, made automatically for pictures and videos (`files/.media/<hash>`); `listing` an archive's contents (CBOR: entries of name, size, date and folder, at most 10,000, with the total and any problem in words). `missing` marks a file a scan no longer found in the folder. From migration 0013: `media` (`picture`, `video` or NULL), `preview` (the hash of a picture's large copy, up to 1600 px, made on first view) and `duration` (a video's seconds). From 0017: `look`, a 64-bit "looks like" fingerprint of the thumbnail, worked out when first needed, so moderators see look-alikes (D-61).
- `upload_credits(file_id, downloader_id, at, bytes)` (0017): credit an uploader earned when another member downloaded their file, once per member and file, up to `[files] credit_cap`; the credit itself is a negative row in `file_downloads` (D-61).
- `files_fts`: full-text search over each file's name, title and description (FTS5, rowid = file id), kept by the store.
- `file_downloads(file_id, user_id, at, bytes)` for statistics and "what did I download". With `media_charges` (views and streams), it is what the admin's statistics read (D-60; migration 0016 indexes both by time and by file).
- `file_ratings(file_id, user_id, stars, at)` (migration 0034, D-105): one rating of 1 to 5 stars per member and file, gone with either. A file's rating is Σ stars² ÷ Σ stars over its rows.
- `media_charges(user_id, file_id, at, kind, amount)`: what the viewer used, `kind` `view` (pictures, amount 1), `stream` (video bytes) or `music` (music bytes), counted against `view_files`, `stream_bytes` and `music_bytes` (D-57, D-103). `files.music` (migration 0033) marks a song: `media` stays NULL for it, so older code reading the table sees a plain file.
- `library_seen(user_id, library_id, seen_until)`: for "new files since your last visit".
- `transfer_progress(user_id, file_id, confirmed)`: the furthest a download was confirmed, so a resumed one is never charged twice (`protocol.md` §8).

### 3.8 Forums

- `topics(id, forum_id, title, created_by, created_at, last_post_at, sticky, locked)`.
- `messages(id, topic_id, parent_id, author_id, to_user_id, body, created_at, edited_at, deleted)`. `body` is a rich-text document in CBOR; a deleted message keeps its row (and its place in the reply tree) with an empty body. `parent_id` makes a reply tree. `to_user_id` is for a public message addressed to someone.
- `topic_reads(user_id, topic_id, last_read_message_id)`: unread tracking in the database.
- `messages_fts(title, body)`: full-text search over forum messages (FTS5, rowid = message id): the topic's title and the body as plain text. Kept by the store on posting, editing, deleting and renaming a topic; messages it lacks (a board from before M5 step 5.6) are added when the store opens.

### 3.9 Mail

Private mail is end-to-end encrypted (**D-36**, `e2e.md`); the server stores only what it needs to deliver it.

- `mail(id, sender_id, sender_username, sent_at, size, envelope BLOB, from_system BOOL)`: `envelope` holds the encrypted subject, body and attachment keys. `from_system` marks mail the server or an add-on wrote. `sender_username` keeps the name after an account is gone. Built in M4 step 4.8 (migration 0010).
- `mail_recipients(mail_id, user_id, username)`: who a letter was addressed to.
- `mail_boxes(id, mail_id, user_id, folder, read_at)`: each person's own copy, `sent` for the sender and `inbox` for each recipient, movable to `archive`. Deleting a copy removes its row; the letter goes with its last copy.
- `mail_waiting(id, user_id, created_at, subject, body)`: mail the board wrote to someone without keys yet, sealed and sent when they make them. Only the board's own words ever wait here unsealed.
- `mail_attachments(id, mail_id, size, hash)`: encrypted files kept in the attachment directory under their BLAKE3 hash; names and keys are inside the envelope. Built in M5 step 5.7 (migration 0015), with `attachment_uploads(user_id, hash, size, done, created_at)` for files uploaded but not yet sent with a letter. A file goes when no letter uses it.
- `user_keys(id, user_id, encryption_key, signing_key, created_at, revoked_at)`: public keys only: `encryption_key` is an age hybrid recipient (`age1pq…`, D-49), `signing_key` 32 bytes of Ed25519. Putting new keys sets `revoked_at` on the old row, so at most one row per user is current. Built in M4 step 4.7 (migration 0009).
- `key_backups(user_id PRIMARY KEY, blob, updated_at)`: the locked key backup (**D-37**), at most 64 KiB; the server cannot open it.
- Shared mailboxes apply to system mail only (`e2e.md` §6): `mail_access(owner_id, reader_id)`.

### 3.10 Sessions and security

- `auth_tokens(id, user_id, hash, created_at, last_used_at, expires_at, trusted, label)`: "remember me" tokens, stored hashed; `trusted` if issued after a two-step sign-in.
- `invites(code_hash, created_by, created_at, used_by, used_at, template_id)`: invitation codes for the `invite` join mode.
- `sign_in_attempts(at, user_id, address, ok)`: for rate limiting and the admin's view.

### 3.11 Activity log

`activity_log(id, at, user_id, connection, kind, related_id, text)`, indexed by time and by member; `user_id` becomes NULL when the account is deleted, and is NULL for guests (whose text begins "a guest") and for bad sign-ins. `related_id` points at the file or topic an entry is about. The board writes it from one place, `thea_server::activity`, and a failed write is logged as a warning and never stops the member.

| Kind | Written when | Text, for example |
|---|---|---|
| `sign_in` | a member signs in | `from 203.0.113.5` |
| `sign_out` | a member signs out | `signed out` |
| `lost_connection` | a dropped line is not resumed within the minute | `the line dropped and they did not come back` |
| `bad_sign_in` | a wrong username or password, or a closed account | `as "Pat" from 203.0.113.5: wrong username or password` |
| `new_member` | someone joins, or the admin makes an account | `Ann joined from 203.0.113.5 (approval)` |
| `approved` | the admin approves a waiting member | `Cal approved, now on Member` |
| `upload` | an upload finishes | `song.mp3 to uploads, waiting for approval` |
| `file_approved`, `file_rejected` | a moderator decides on an upload | `good.bin in uploads: Approved good.bin.` |
| `download` | a download finishes | `big.bin` (`(free)` when nothing was charged) |
| `post`, `reply` | a new topic, a reply | `new topic "Welcome"` |
| `mail_sent` | a letter is sent: who to, never its words | `to Ann, Eve` |
| `chat_request`, `admin_chat_request` | a chat request, or a message left for the admin | `asked Ann to chat` |
| `credit` | a bonus given with an approval | `a bonus of 2 MB to Pat, for good.bin` |
| `setting` | a board setting changed with `thea-admin` | `chat hours set to 18:00-23:00` |
| `out_of_time` | a member's time ran out (6.2) | `ran out of time` |
| `expired` | an account past its last day signs in, and is put on a template or refused | `Ann expired, now on Lapsed` |
| `kicked` | the admin disconnects a member (6.4) | `disconnected by Sam: testing` |
| `job` | a scheduled job runs (6.6) | `Prune the activity log: Deleted 12 entries older than 90 days.` |
| `report` | a member reports something, reports hide it, or the admin answers | `reported Sam's profile: rude picture` |
| `picture` | a member's picture changes or is removed | `has a new picture` |

Entries made with `thea-admin` end "(by the admin, with thea-admin)". Which kinds are kept is the setting `activity.kinds`, a JSON list of names (unset: all); `activity.keep_days` (default 90) is how long the scheduler keeps rows (6.6), and sign-in attempts too, since they hold addresses; `thea-admin activity days <n>` or the Activity log page sets it. `thea-admin activity [user <username>] [--days n] [--kind k] [--top n]` reads it, `activity kinds` and `activity keep all|<kind>,<kind>` choose.

### 3.11a Scheduled jobs

`jobs(name, enabled, every, minute, day, since, last_run, last_ok, last_text)` (0024): one row per built-in job (`thea_server::scheduler::JOBS`), made the first time the board sees it. `every` is `hour`, `day`, `week` or `month`; `minute` the minute of the hour or of the day; `day` the weekday (0 is Monday) or the day of the month (1 to 28). A job is due when the first time its timetable names after its last run (or `since`) has come, in the board's time zone, so a job missed while the board was stopped runs once on starting. Each run writes its row and a `job` entry in the activity log.

### 3.12 Navigation

(0037, D-118.) `bookmark_categories(id, user_id, name, sort_order)` and `bookmarks(id, user_id, category_id, kind, target, label, sort_order, created_at)`, kept on the server so they follow the member to any terminal. `kind` is what a bookmark opens (`screen`, `forum`, `topic`, `message`, `library`, `file`, `document`, `chat`) and `target` its name or id, as text; a bookmark with no category is in Unsorted. Rows with no `user_id` are the admin's starter set, which `create_user` copies to each new account. A member's bookmarks go with the account; a category removed sends its bookmarks to Unsorted. At most 500 bookmarks and 50 categories a member. Screen history is per session and not stored.

### 3.13 Chat

`chat_rooms(id, name, title, topic, access, keep_log, sort_order)`: `name` is the short name screens use (`Chat("lobby")`), `access` an expression over the member's facts (NULL: every member). Lines are stored only while the room keeps a log (`chat_lines(id, room_id, at, user_id, username, action, text)`); turning the sign out deletes them. Who is in a room is kept in the server's memory.

### 3.14 Add-ons

(0028, M7.)

- `addons(name, version, granted, enabled, installed, problem)`: each add-on in the board's `addons` folder. `granted` is the capabilities granted, by name, space-separated; an add-on runs when it is on and everything its manifest asks for is granted. `problem` is why one that is on is not running ('' otherwise).
- `addon_settings(addon, key, value)`: the settings the admin changed; the rest keep the defaults in `addon.toml`.
- `addon_notes(addon, key, value)` and `addon_member_notes(addon, user_id, key, value)`: each add-on's own notes, for the board and for a member, text under keys. An add-on cannot see another's. All four go with the add-on (`ON DELETE CASCADE`), and a member's notes with the member.
- Add-on scheduled jobs share `jobs` (3.11a) with the board's own (7.4).

### 3.15 Live events

- `broadcasts(id, text, to_user_id, created_at)`: written by `thea-admin broadcast`; the running server reads new rows every second and shows them to the members who are on (`to_user_id` NULL: everyone). Rows from before the server started are not shown.
- `admin_messages(id, from_user_id, from_username, body, created_at)`: left when "Asks the admin to chat" finds nobody (outside chat hours, or no admin on and free). They become system mail with mail (M4 step 4.8); until then `thea-admin admin-messages` lists them.
- Chat hours are the setting `chat.hours` (`"always"`, `"never"`, or `"18:00-23:00"` in the board's time zone; unset means always). Chat requests themselves and "do not disturb" live only in the server's memory, for the visit.

## 4. Migrations and backup

- Schema changes are numbered migrations applied at server start; the server refuses to start on a database newer than itself.
- `thea-admin backup` and `thea-conf` open the database alongside the running server and take a snapshot with SQLite's `VACUUM INTO` (`Store::snapshot`), which is safe while members are online, then zip it with the board folder (`thea_server::backup`, admin.md §2a). (sqlx has no binding for SQLite's backup API; `VACUUM INTO` needs none.)
