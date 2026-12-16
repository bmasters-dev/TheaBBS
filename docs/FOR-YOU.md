# For the admin, when you are back at the machine

Things only you can do, and choices I made on your behalf so work could
go on. Nothing here blocks the work; each choice can be changed later.
Items are deleted as they're done (tell Claude, which keeps this file).

## To do

- [ ] **For M8: a key to sign the packages (D-86, question 2).** When
  you are at the machine, tell Claude and it walks you through it step
  by step: a new OpenPGP key for TheaBBS releases only, its main key
  saved to a USB stick that then lives in a drawer, and a signing
  subkey left in `~/TheaBBS_Secrets`. Have a USB stick ready, and pick
  a passphrase you will keep somewhere safe; nobody can recover it.
  (Claude then commits the *public* half as `packaging/apt/theabbs.asc`,
  which the terminal package carries; until then the packages build
  only with a test key.)
- [ ] **For M8: building for the Raspberry Pi (arm64, D-86 question
  4).** The packages for ordinary PCs build here already. For arm64,
  the programs have to be linked against the arm64 versions of GTK and
  GStreamer, which only an admin can add to this computer. When you're
  at the keyboard, run:

  ```
  sudo dpkg --add-architecture arm64
  sudo apt update
  sudo apt install gcc-aarch64-linux-gnu libgtk-4-dev:arm64 \
      libgstreamer1.0-dev:arm64 libgstreamer-plugins-base1.0-dev:arm64
  ```

  It adds libraries only, nothing that runs; Claude does the rest
  (`scripts/build-debs.sh arm64`). If you'd rather not, a Raspberry Pi
  with Debian 13 can build them itself; tell Claude which you prefer.
- [ ] **For M8: switching on GitHub Pages for the package source (D-86,
  question 1).** The package source lives on a branch called
  `gh-pages`, which the first 0.8 release makes. GitHub serves it only
  once Pages is switched on: on GitHub, **Settings → Pages → Build and
  deployment**, Source "Deploy from a branch", branch `gh-pages`,
  folder `/ (root)`, Save. It's a repository setting, so Claude hasn't
  touched it; if you'd rather Claude did it for you, just say so. Nothing
  is needed before the release.
- [ ] **For M8: a Debian 13 virtual machine to try the packages on
  (D-86, question 9).** In VirtualBox, a new VM from the official
  Debian 13 netinst image (amd64), 2 CPUs, 4 GB memory, 25 GB disk,
  with the KDE desktop and the SSH server ticked during install, a user
  `tester`, and the network set to **Bridged** (or NAT with port 2222
  forwarded to 22). Tell Claude its address and the password, and
  Claude takes it from there: adds its own SSH key and takes the clean
  snapshot every test starts from.
  What waits for it (2026-12-15: you'll be testing later, so the work
  goes on without it): M8's package tests and M9's guide test session
  (9.5): installing with one command, the terminal `.deb` double-clicked,
  a real `apt upgrade` under an open board (the notice and the bar in
  `thea-conf`), and a real `sudo theabbs-setup --undo-update` downgrade.
- [ ] **High priority, whenever you get to it: Windows support for the
  terminal.** Not a milestone; nothing waits for it (roadmap,
  "Whenever"). Development stays on Debian: the terminal is
  cross-compiled for Windows here, and a Windows 11 guest in VirtualBox
  is needed only to try the result. When you're ready to start, say so
  and we plan it together: the build, an installer, and how it gets its
  updates (Windows has no `.deb`).
- [ ] **Pin the welcome in Discussions (D-78).** I posted "Welcome to
  TheaBBS" in Announcements
  (https://github.com/bmasters-dev/TheaBBS/discussions/83), but GitHub
  doesn't let programs pin. Open it and click **Pin discussion** in the
  right-hand column.
- [ ] **Turn on security reporting, now that the repository is public
  (D-76).** On GitHub, **Settings → Code security**: turn on **Private
  vulnerability reporting** (SECURITY.md sends people there), **Dependabot
  alerts** and **Dependabot security updates**. All three are off (I
  checked). The `main` branch is already protected from force pushes and
  deletion by your "Protect main" ruleset.
- [ ] **Your board and the modern words (D-83, #103).** Updating the
  server renames everything in your board's database by itself (admin,
  username, forums, visits…), and old names in your own screens and
  settings keep working. Two things it can't do for you:
  - Your board keeps its own copy of the screens, so its tiles still say
    "Who is on", "Bulletins" and "Log off". For the new words, copy
    `starter/screens/` over `~/myboard/screens/` (keep a copy of any
    screen you changed yourself and put it back), and copy
    `starter/documents/announcements.rtext` and `admin.rtext` into
    `~/myboard/documents/`.
  - Add-ons built before the change don't load any more (the add-on
    interface uses the new words too). If you installed any, install
    them again from `starter/addons/` with `thea-conf`'s Add-ons page.
- [ ] **Your board's Out of time screen (guide test A22).** Its copy of
  `out_of_time.screen` still logs members off after one minute by
  itself, which also cuts off a chat with you when you take their chat request.
  The starter copy no longer does: the board hangs up two minutes
  later, or a minute after your chat with them ends. To have that, copy
  `starter/screens/out_of_time.screen` over `~/myboard/screens/`
  (or just delete its `timers: [...]` lines).
- [ ] **Optional: starter files that changed since your board was made.** When a membership has
  run out, it says "some areas are closed until the admin renews it",
  which is wrong if accounts past their day carry on (`expired keep`).
  The starter now says "Your membership has run out: ask the admin to
  renew it." Change that line in
  `~/myboard/screens/welcome.screen/screen.ron` with a text editor, or
  leave it. Likewise the starter `settings.screen` now asks before
  **Forget the others** (copy `starter/screens/settings.screen` over
  yours if you haven't changed it), `documents/admin.rtext` now
  names thea-conf, and `screens/parts/footer.screen` shows the time
  left under "on for N min" (copy it over yours the same way).
- [ ] **Try pictures and reports (D-75).** In **Settings → More about
  you…**, **Choose a picture…** and pick any photo: it shows at once,
  and beside you in Search. From a second terminal, as another member,
  find yourself in Search and press **Report…**; with 3 reports (or
  fewer if you lower the number in the configuration app, Members →
  **Reports…**) the profile is hidden from members. **Admin → Waiting for
  approval** lists reported profiles with Looks fine, Hide it, Remove the
  picture and Clear what they wrote. Choices I made: pictures are 256
  pixels square, cropped from the middle; a member reports a profile
  only once; reports are kept by kind so forum posts and files can get a
  Report button later. Say if any should change.
- [ ] **Try profile fields.** In the configuration app, **Members →
  Profile fields…** (the button under the member list): add a few, for
  example a choice of first computers that every member sees and a
  birthday only you see. Then, in the terminal, **Settings → More about
  you…** opens the About you window to fill them in, and Search finds
  members by the fields everyone may see. The button is only on the new
  Settings screen: copy `starter/screens/settings.screen` into
  `~/myboard/screens/` (the item below says the same).
- [ ] **Try your own settings (M6 step 6.7).** On your board, open
  **Settings** from the main menu: fill in **About you** and Save, then
  find yourself in Search (Write to … starts a letter). **Change your
  password** asks for the one you use now. With "Remember this computer"
  ticked at sign-in, Settings lists the computers that remember you; the
  terminal's board list then has **Someone else**, to sign in as another
  member without losing your remembered sign-in. Your board's Settings
  screen is a copy made when the board was set up: it gets the new
  panels only if you copy `starter/screens/settings.screen` and
  `starter/screens/password.screen` into `~/myboard/screens/`.
- [ ] **Look at the Scheduled jobs page (M6 step 6.6).** In the
  configuration app (launcher, 7) there is a new **Scheduled jobs** page:
  five clean-up jobs that run at night by themselves. Nothing to set up;
  each can be turned off, moved to another time, or run now. The Activity
  log page also has a "Keep entries for … days" box now (90 at first).
- [ ] **Try the Admin menu in the terminal (M6 step 6.4).** Call your
  board as yourself (an admin): the menu bar has a **Admin** menu with
  **Who's online (admin)**, **Activity log**, **Waiting for approval** and
  **Broadcast**. Call a second time as an ordinary member from another
  terminal window to have someone to look at: send them a message,
  then disconnect them with a reason, and watch the log follow along.
  An ordinary member sees no Admin menu at all.
- [ ] **Try the configuration app (M6 step 6.5, first part).** Quit the
  launcher with 6 and start it again, then choose **7) Configuration**.
  `thea-conf` opens your board in a window. Two pages are built so far:
  **Board** (joining, guests, two-step, who may call, time zone, chat
  hours, expired accounts, and every setting in `thea-server.toml`, with
  the same checks the board makes) and **Members** (search, the details of
  each member with what they have used and have left, approve, waiting
  room, temporary password, two-step off, template, credits, last day).
  **Templates and flags** (part 2) edits templates (flags, allowances
  typed as 30 min or 5 MB, ratios, starting credits), defines flags, and
  sets who may do what for the whole board; a condition turns red while
  it is not one yet. **Areas** (part 3) has forums, libraries
  (Scan reads the folder while the window stays usable), files, uploads
  waiting for approval, and chat rooms. One path I could only test in
  code: call as a member, upload into a library whose uploads wait for
  approval, then approve or reject it on **Areas → Waiting files**.
  **Messages** (part 4) sends a broadcast to everyone on, or to one
  member, and lists what members left you when nobody answered a chat request.
  **Documents and screens** (part 5) checks every screen and document
  and imports Markdown; worth trying its **Choose…** button, which opens
  KDE's file dialog (I never open file dialogs on my test screen).
  **Statistics** (part 6) shows the `stats` numbers as tables.
  **Activity log** (part 7) reads the log, newest first, and chooses
  which kinds it keeps. **Backups** (part 8) backs the board up into
  one file while it runs, and restores one with the board stopped (quit
  the board with 5 first; Restore is grayed out while it runs). A restore
  deletes nothing: what it replaces goes to a `before-restore-…` folder.
  Its **Choose…** button opens KDE's folder dialog, untested here. Changes reach the running board
  within a second, except the settings file, which is read when the board
  starts (5 restarts it). Worth a look on KDE: the **Open board…**
  folder dialog, and whether it follows your colors.

- [ ] **Keep your email address off GitHub commits.** GitHub's setup page
  made its first commit with your personal address (it is gone now: the
  history was replaced with a clean commit). To stop that for anything made
  on the website: github.com → your picture → Settings → Emails → tick
  **Keep my email addresses private** and **Block command line pushes that
  expose my email**. Commits made here already use GitHub's no-reply
  address.
- [ ] **Try the terminal on GTK4 (M6 step 6.0).** `thea-term` and
  `thea-view` are GTK4 programs now, like Leah; egui is gone. Everything
  should work as before and only look different. Worth a look on KDE,
  which my test screen can't show: window placement, the KDE file dialog
  (Upload…, Attach…), full screen in the picture viewer (F11), sound in
  videos, and whether the windows follow your KDE colors. Tell me
  anything that changed beyond the look.
- [ ] **A file dialog may have flashed on your desktop (about 00:25
  today).** While testing Mail's Attach… on my test screen, the terminal
  found your desktop's session by itself and asked KDE for a file dialog
  there. I stopped it at once; nothing was chosen or sent, and no request
  was left open. My test terminals now run cut off from your desktop (no
  session bus, no portals, no keyring), checked each time. Nothing to do
  unless you saw something else odd.
- [ ] **Does a question come to the front? (#72)** Write a few words in
  a Mail reply, then close the Mail window: the "Not sent yet" question
  appears in the main window. On my test screen (no desktop) I can't
  tell whether KDE brings the main window forward. Tell me if it stays
  hidden behind the Mail window.
- [ ] **Try the file dialog for uploads (M5).** In Files, open Uploads,
  press **Upload…**, then **Choose…**: KDE's own file dialog should
  open. I could only test typing a path, because my test screen has no
  desktop behind it. Dragging a file from Dolphin onto the form should
  fill it in too.
- [ ] **Try a picture gallery (M5 step 5.5).** Put some photos in a
  library's folder, run `thea-admin library scan <name>`, and
  `thea-admin library set <name> --view thumbnails`. In Files, the
  library opens as a gallery: try the size slider, scroll far down,
  click a picture, step with the left and right arrows, then **F11**.
  On my test screen F11 hid the viewer's bars but could not make the
  window full screen (there's no desktop there to ask), so please check
  it fills your screen on KDE and that F11 again brings the window back.
- [ ] **Try approving a new member (M3, D-17).** In the launcher's menu
  choose 1 for a second terminal and press **New member** there (call it
  Pat, say). Pat sees only Forums. Back in the launcher, choose 3,
  "Approve a new member", and type `Pat`: Pat's Files, Mail and Chat
  open. (Optional, later: `join open`, `join invite`, `join closed` and
  `guests on` change who may join; ask Claude for menu entries.)
- [ ] **Your board's time zone (M3).** Screens show times in the board's
  zone, which is the server's own until you set it:
  `target/release/thea-admin --config ~/myboard time-zone Europe/London`
  (any IANA name; `time-zone` alone shows it).
- [ ] **Try sample values in `thea-view` (M3).** `target/release/thea-view
  starter/screens main`, then tick "Sample values in placeholders" and the
  `admin` box in the side panel (I sent you a screenshot of this).

- [ ] **Two-step sign-in with your phone (M3).** Install an authenticator
  app (any that takes a QR code: Aegis, FreeOTP, Google Authenticator,
  1Password and so on), then make it compulsory for admins and sign in:
  `target/release/thea-admin --config ~/myboard two-step admins`.
  The set-up screen shows a QR code to scan; tell me if your app does not
  take it. There is no menu entry for members who want it by choice yet
  (that comes with the starter board's end check, step 3.8).
- [ ] **Back up `~/myboard/keys/secret.key` (M3).** The server made it on
  its first start; two-step secrets in the database are sealed with it. If
  it is lost, everyone with two-step sign-in needs
  `thea-admin user two-step <username> off`. Keep it out of anything
  that also holds `board.db`, or a stolen backup gives both away. The
  board's own backups (M6) leave it out for that reason, so copy it once,
  by hand, somewhere apart (a USB stick will do).

- [ ] **Grayed out or hidden (your question, M3).** Locked tiles are
  grayed out by default. To hide them instead:
  `target/release/thea-admin --config ~/myboard locked hide`
  (`locked gray` puts them back). Screens you write can follow the same
  setting with `If(when: "not bbs.hide_locked", ...)`.

- [ ] **Read `docs/plan-m4.md` when convenient.** You said "onto the
  next", so I wrote the M4 plan (forums, mail, chat, paging, rich text,
  end-to-end keys) and started on it. Its three questions (editor scope,
  where the terminal keeps private keys, attachments now or with files)
  will each be logged below as I reach them.

- [ ] **Documents (M4 step 4.2).** House rules, Announcements and the Admin
  button now open real documents in their own windows. They live in your
  board's `documents/` folder; to try writing one in Markdown:
  `target/release/thea-admin --config ~/myboard doc import news.md announcements --replace`.
  A board made before this step has no `documents/` folder: copy
  `starter/documents/` into it (or the three tiles say the document is
  not on the board).

- [ ] **Try the editor (M4 step 4.3).** Once signed in, Window → Try the
  editor. Nothing you write there is sent. Markdown shortcuts work as you
  type (`# `, `- `, `**bold**`), misspelled words get a red wave, and a
  right click offers fixes. To offer pictures, put PNG or JPEG files in
  your board's `documents/pictures/` folder. Tell me what feels off: this
  is the editor forums and mail will use.

- [ ] **Forums (M4 step 4.4).** A board made before this step has no
  forum, so the Forums screen's "General discussion" says it is not
  on the board. Make it once:
  `target/release/thea-admin --config ~/myboard forum create main "General"`.
  More forums: `forum create games "Games"`, and to keep one
  for admins only:
  `permission set read admin --forum staff`. How long members may
  change a message after posting is `[forums] edit_minutes` in
  `thea-server.toml` (15 unless you add it).

- [ ] **Chat requests and broadcasts (M4 step 4.5).** With two terminals
  signed in as different members: Who's online → Show the list → Page.
  F5 asks you, the admin, to chat. "Do not disturb" is in the status bar. To send
  everyone a notice:
  `target/release/thea-admin --config ~/myboard broadcast "Back in ten minutes"`
  (`--to <username>` for one member). Your chat hours:
  `chat-hours 18:00-23:00` (or `always`, the default, or `never`);
  messages left outside them: `admin-messages`.

- [ ] **Chat rooms (M4 step 4.6).** A board made before this step has
  no rooms, so the chat screen's buttons say the room is not on the
  board. Make them once:
  `target/release/thea-admin --config ~/myboard room create lobby "Lobby" --topic "Say hello"`
  and `room create games "Games room"`. To keep a log (latecomers see
  the last lines): `room log lobby on`. An admins-only room:
  `room create staff "Staff" ` then `room access staff admin`.

- [ ] **Keys for private messages (M4 step 4.7).** Sign in with the new
  terminal on your own desktop: it makes your keys, saves the master key
  in your keyring (an item called "thea-term master key"; your desktop may
  ask to unlock the keyring once), and asks for a **key passphrase**. Pick
  a few words you won't forget, and write down the recovery code it shows.
  Then Window → "Keys and safety numbers": type another member's username
  to see your safety number with them. I tested only with a throwaway
  keyring in a test session, never yours, so this is the first time it
  meets your real one.

- [ ] **Private mail (M4 step 4.8).** Main menu → Mail → Open my mail,
  then Write. The person you write to needs keys first (they get them at
  their next visit). Your board's `thea-server.toml` has no `[mail]` section
  yet, so the defaults apply (20 recipients, 256 KiB, 50 letters a day);
  copy the section from a new template if you want to change them.

- [ ] **Private chat (M4 step 4.9).** Have someone page you (or page
  them from Who's online) and accept: a "Private chat with …" window opens
  on both sides. Both of you need keys. The history stays on each
  computer only, beside the keys.

## Choices made for you (check when convenient)

- **How star ratings work (#124, M11).** 1 to 5 whole stars on
  pictures, videos and music, in every library; each file shows its
  rating (to one decimal) and how many rated it. Weighted as you asked:
  each rating counts in proportion to its stars (Σ stars² ÷ Σ stars), so
  a 1-star weighs a fifth of a 5-star. Ten 5-stars and one 1-star show
  4.9; ten of each show 4.3; ten 1-stars and one 5-star still show 2.3. Members only (guests
  see ratings but can't rate); one rating per member per file, which
  they can change or take back; nobody rates their own upload. Rate from
  the details, the viewer or the music bar; a **Rating** column sorts by
  it. You can see and clear a file's ratings with `thea-admin`. Say if
  you'd like half stars, ratings on every kind of file, or uploaders
  allowed to rate their own.

- **The music player is a bar in the Files window (#123, M11).** Songs
  stream over the Files window's connection, like videos, so the player
  lives along the bottom of that window rather than in a window of its
  own: cover, song and artist, previous, pause, next, seek, volume and a
  **Queue** list. It keeps playing while you use forums, chat and the
  rest, and stops when you close the Files window. A video starting
  pauses the music. Clicking a song plays it and the ones after it in
  the list. Say if you'd rather have a separate window that outlives
  the Files window (more plumbing, same features).

- **Fill patterns by name, our own (#2, M11).** The screen format used
  to promise numbered pattern sets (`classic2-01` and on, some in 16
  colors) that were never drawn. Now there are 25 two-color patterns
  of our own with plain names: dots in five densities and `confetti`,
  two checkers, grids and stripes, `bricks`, `weave`, `basket`,
  `zigzag`, `diamonds`, `scales`, `waves`, `crosses`, `rings`, `hearts`
  and `triangles`. Any other name is a problem when the screen is
  checked. No 16-color patterns: a picture does that better. Say if
  you'd like more patterns or other names.
- **Removing a member (#62, D-74), as you said: my recommendation, with
  the law in mind.** **Members → Remove…** asks: **Remove** (posts and
  uploads stay, shown as by "a former member"; their mail, keys and the
  rest go) or **Remove and erase** (for someone who asks you to erase
  their data, as the GDPR and similar laws allow: their posts, uploads,
  chat lines and log entries go too, and an erasure is logged without
  their name). Their username is held for 90 days; `thea-admin usernames
  allow <username>` lets it go sooner. The starter house rules for new
  boards now say how to leave; your board's own `rules.rtext` is yours
  to change. Not legal advice: if you run the board for the public, say
  in your rules how to ask, and answer within a month. Backups made
  before a removal still hold the member (accounts.md §8).

- **Backups leave the two-step key out (M6 step 6.5, part 8):** your own
  advice above says `keys/secret.key` must not travel with `board.db`, so
  backups never hold it, and a restore leaves the board's current key in
  place. The TLS certificate and key are in backups, so terminals don't
  warn "the board's key changed" after a restore. Backups are owner-only
  files in `backups/` in the board folder. Mail attachments and the
  thumbnails in `files/.media` are in them; library files only if you
  tick **Library files too**. `thea-server` now refuses to start if
  another one is already running the same board folder.

- **After the M5 test session (2026-12-14):** a duplicate upload of a
  file the member can't see is refused with just "The board has that
  file already." (it can't say less without letting copies in).
  **Cancel** in Transfers still throws away what arrived; I changed the
  guide to say so rather than keep half-files around. A download or
  upload the board refused now waits for **Retry**, even at your next
  call. Recorded in `docs/tests/m5-guide-test.md`; what is left is
  #72 to #78 in `docs/ISSUES.md`.

- **What Search covers (M5 step 5.6, D-58):** every document in your
  `documents/` folder can be found, because documents have no
  permissions of their own. If one is meant only for some members (say,
  admin notes linked from an admin-only screen), hide it from Search in
  `thea-server.toml`: `[search]` then `hide_documents = ["admin-notes"]`
  (a folder's name hides everything in it). Members are found by username,
  location and the first line of their "about", never by real name or
  e-mail, and guests don't get members at all.

- **Galleries and viewing (M5 step 5.5, D-54 to D-57):** thumbnails
  are made when a library is scanned or a file uploaded, and kept in
  `files/.media` in the board folder, along with the large copies the
  viewer makes. Video thumbnails come from `ffmpeg` (you have it), only
  ever reading the one file; `[files] video_frames = false` keeps it away
  from uploads altogether, and videos then get a plain tile. Opening a
  picture counts once a visit against `view_files`; the thumbnails
  themselves cost nothing. The Details list gained **By** and **About**
  (the title, or the description's first line).
- **Uploads (M5 step 5.4):** the largest upload is 100 MiB
  (`[files] max_upload_mib` in `thea-server.toml`). Your own uploads, and
  anyone's holding `admin.files`, skip approval. "Upload credit" (a share
  of an approved upload given back as download allowance) is off;
  `[files] upload_credit = 50` would give half back.
- **Unchecked uploads stay private (D-53):** the permissions for seeing
  and downloading files that wait for your approval (`view_new`,
  `download_new`) were open to everyone by default, like most others.
  Now they are closed until you set them, so only the uploader and you
  see a new upload until you approve it.
- **The M5 plan (files), drafted while you were at work:**
  `docs/plan-m5.md`. Eight steps: libraries, the Files window,
  downloads with a queue and resume, uploads, thumbnails and archive
  listings, search, mail attachments (your D-50 condition), then the
  guides and a test session. Its seven questions have recommended
  answers, which I'm building on until you say otherwise. The two most
  worth a look: **Q2**, downloads go to `Downloads/<board name>` and
  never overwrite; **Q7**, download allowances get counted in M5 with
  the transfers, not in M6 as the roadmap says, so that code is written
  once.
- **Q1, counts in placeholders (M3):** you agreed to the recommendation:
  `{bbs.users:count(member)}` gives "1 member", "3 members";
  `count(person, people)` for irregular words.
- **Q2, which flags screens may change (M3, D-41):** I took the
  recommendation: only flags marked screen-settable
  (`thea-admin flag define games --screen-settable`). I added the same
  rule for templates (`thea-admin template screens <name> on`),
  because otherwise a screen's `ApplyTemplate` could hand out any flag a
  template carries, `admin` included.
- **Q3, the two "Go" menus (M3, #24):** I took the recommendation: the
  starter screens' menu is now called "Board", and the terminal's own Go
  menu (Back, Forward, Home) is unchanged.
- **D-44, closing a forum (M4 4.4):** The rule that `write`
  and `add_topic` imply `read` meant that, with our open defaults,
  setting only `read` to `admin` left a forum open to all. I made
  unset `write` and `add_topic` follow `read` instead, so
  `permission set read admin --forum staff` hides the staff room as
  you would expect. Setting `write` for someone still lets them read.
- **D-45, paging (M4 4.5):** chat hours are "always" until you set
  them; "do not disturb" lasts one visit; guests may ask you to chat but not
  other members; a chat request rings for a minute; F5 rings everyone holding
  `admin.chat`, and the first to accept takes it.
- **D-47, chat (M4 4.6):** guests can't chat; `@username` mentions send a
  notice; 5 lines in 10 seconds is the flood limit (`[chat]` in
  `thea-server.toml`); turning a room's sign out deletes what it kept.
- **D-49, keys (M4 4.7):** the plan said X25519 keys, but the encryption
  library now treats those as legacy, so I used its post-quantum hybrid
  keys instead (still X25519 inside, plus ML-KEM). Bigger public keys,
  and old recordings of mail stay safe from future quantum computers.
  Also, under D-48, it is one key file per board rather than one file
  for all, still with a single keyring entry.
- **D-51, mail (M4 4.8):** each person's copy of a letter is their own;
  limits are in `[mail]`; mail the board writes to someone without keys
  waits for them; messages left for you outside chat hours now also
  arrive as mail; a letter signed with an unexpected key shows a red
  warning rather than being hidden.
- **D-52, private chat (M4 4.9):** the plan put spare one-time chat keys
  on the server; since both people are always online for a private
  chat, I made the keys fresh for each chat and swapped them inside the
  chat itself, signed with each person's normal keys. Nothing new on
  the server, and nothing left behind when the window closes.
- **After the end-of-M4 test session (2026-12-13):** the report is in
  `docs/tests/m4-guide-test.md`; fixes go in three batches, each logged
  in `ISSUES.md` (#37 on). Choices in the first batch:
  - Members waiting for approval can't use Mail, Chat or chat requests (the
    guides already said so; the board didn't hold to it). Their **F5**
    leaves you a message, so they can still ask you for approval.
  - Guests can no longer ask you to chat live: their request is now an encrypted
    private chat, and guests have no keys. Their **F5** leaves you a
    message instead (a change to D-45).
  - Time limits (the guest template's 30 minutes) are not counted yet,
    so the footer now shows how long the member has been on, not
    "30 min left". Counting comes with allowances in a later milestone.
  - Existing boards keep their own copy of the screens: to get the new
    footer on your board, copy
    `starter/screens/parts/footer.screen/screen.ron` over yours.
- **Third batch (2026-12-13):** your own board keeps its copy of the
  starter screens, so these changes only reach new boards unless you copy
  them over: `starter/screens/welcome.screen` (it now goes to your `home`
  screen, greets guests, and moves the mail button clear of the keys
  dialog), `starter/screens/main.screen` (tips name the keys) and
  `starter/documents/sysop.rtext`. What wasn't fixed is open in
  `ISSUES.md` (#57 to #63), mostly for M5 and M6.

- **Mail attachments (M5 5.7, D-59):** I took the plan's recommendation:
  at most 10 files and 25 MiB together per letter, set in `[mail]` as
  `attachments = 10` and `attachment_mib = 25`. Change them there if you
  want other numbers. Each file is encrypted on the sender's computer, so
  the board's `attachments` folder holds only scrambled bytes. Saving an
  attachment doesn't use up anyone's download allowance.
- **New-file counts on the starter screens (M5 5.8):** the main menu's
  Files tile now says "N new" (and Forums says how many new messages),
  and the Files screen says how many files are new since your last
  visit. Your own board keeps its copy of the screens, so to get these,
  copy `starter/screens/main.screen/screen.ron` and
  `starter/screens/files.screen/screen.ron` over yours.

- **Statistics (D-60):** `thea-admin stats` (whole board), `stats
  user Ann` and `stats file main big.bin`, with `--days 7` and `--top 25`.
  The window comes with the other admin windows in M6. The starter house
  rules now say the admin can see what members download and watch: to
  put that line on your own board, copy `starter/documents/rules.rtext`
  over yours (or add the line to your own rules).

- **Upload moderation (D-61):** credit for uploads is now earned when
  other members download the file (`[files] upload_credit`, a percent,
  still 0 = off until you set it; `credit_cap = 10` members per file).
  You (and anyone you give `admin.files`) check uploads in the Files
  window under **Waiting for approval**: free to download, view or play,
  with a "Looks like" warning for near-copies; then Approve, Approve with
  bonus, or Reject with a reason. Command line: `file approve <lib>
  <name> --bonus 50`, `file reject <lib> <name> --reason "…"`.

- **Switching moderation off (D-62):** every library stays moderated
  until you say otherwise: `thea-admin library set uploads
  --moderated no` lets uploads there in at once. To trust a member in
  every library instead: `thea-admin user flag Pat +trusted_uploader`.
  Credit is still earned only by other members' downloads.

- **The activity log (M6 6.1):** the board now keeps a log of sign-ins,
  logoffs, dropped lines, bad sign-ins, joins and approvals, uploads,
  downloads, posts and replies, mail sent (who to, never the words),
  pages, bonuses and setting changes. `thea-admin activity` shows the
  last day (`--days 7`, `--kind download`, `--top 200`, or `activity
  user Pat`). `activity kinds` lists what is kept, and `activity keep
  sign-in,sign-out,bad_login` keeps only those (`activity keep all` undoes
  it). Entries older than 90 days get pruned once the scheduler arrives
  (6.6). I chose to write a page's target but not its note, and a mail's
  recipients but not its subject.

- **Time limits work now (M6 6.2):** a template's minutes (per visit,
  day, week, month, ever) are really counted. Members get a notice at 5
  minutes and at 1 minute left. When time runs out they keep 2 minutes
  to finish, then the Out of time screen (they can only sign out or page
  you), and the board hangs up 2 minutes later. Change it in
  `thea-server.toml` under a new `[time]` section: `finish_minutes = 2`,
  `stop_for_uploads = true`. Your board's file has no `[time]` section
  yet, and the defaults apply until you add one. Watch for this: the
  starter **guest** template allows 30 minutes a visit, and that limit is
  now real.

- **Download ratios (D-72, your "free start" choice):** off until you set
  them on a template, e.g. 3 to 1 after a free first 10 MB:
  `thea-admin template allow Member ratio_bytes ever 3` and
  `thea-admin template allow Member ratio_free_bytes ever 10485760`
  (whole bytes for now; `10 MB` comes with the next part). Files work the
  same with `ratio_files` and `ratio_free_files`. Only approved uploads
  count. **Carry-over** of unused download bytes is off too: `[files]
  carry_over_percent = 50` and `carry_over_cap_mib = 100` in
  `thea-server.toml` turn it on.

- **End dates and typed amounts (M6 6.2, #78):** `thea-admin user
  expires Pat 2027-06-30` (or `never`) sets an account's last day. What
  happens after it is yours to choose with `thea-admin expired`: `keep`
  (the default, nothing changes), `refuse` (turned away at sign-in), or a
  template name (put on it at the next sign-in, after which it no longer
  expires). Amounts can now be typed like `30 min`, `2 h`, `5 MB`,
  `1.5 GB` or `3:1`. `user show Pat` lists each allowance with what is
  used and left. `user wait Pat` puts someone back in the waiting room.

- **Credits (M6 6.3, D-73):** points, no money. `thea-admin credits give
  Pat 50 --reason "contest prize"`, `credits take`, and `credits Pat` for
  the balance and history. `template balance Member 100` gives new
  members a starting balance. Prices: `library price main 5` or `file
  price main big.zip 20` (members are asked before paying, and pay once
  per file). `[files] credit_share_percent = 50` gives uploaders half of
  what others pay (off until you set it). Screens can sell things with
  a `Purchase` button, e.g. VIP for a month that applies a template, and
  show `{user.balance}`. Credit history is in the activity log too.

- **Screens can never hand out `admin` (M6 6.5):** building the Flags
  view showed that nothing stopped the `admin` flag being marked
  "everyone has it" or "screens may set it", or a template that gives
  `admin` being applied by screens. Any of those would have made every
  member an admin. The board now refuses all three, in `thea-conf` and
  `thea-admin` alike. A flag you use in a power's condition yourself
  (`cosysop`, say) is still yours to keep off screens.
