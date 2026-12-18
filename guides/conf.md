# Setting up a TheaBBS board: the configuration guide

This guide is for the **admin**. It covers `thea-conf`, the
configuration app, as of milestone M11: one window where you
set up nearly the whole board without typing a command. A few things are
still only in `thea-admin`: making an account (`user create`, for a
walled garden), choosing the template new members get (`join template`),
and the profile pictures you give members. The admin guide
(`admin.md`) explains what each thing does and gives the `thea-admin`
command for it. This guide says where to find it in the window.

**Buttons show icons.** Its buttons are small squares with an icon and no
words. Rest the pointer on one to see its name and what it does: the
names in **bold** in this guide are those names. Screen readers say them
too. Boxes that ask before something hard to undo keep their words, with
an icon beside each.

## 1. Opening it

- From the launcher (`TheaBBS.sh` in the TheaBBS folder), choose
  **7) Configuration**.
- Or run `thea-conf ~/myboard` (the board folder, or its
  `thea-server.toml`). With no folder, it opens the board it had last
  time, or asks for one.
- **Open board…** (top left) switches to another board folder.
- **What's new** (top right) shows what changed in this version of
  TheaBBS. After an update it opens by itself, once, the first time you
  open `thea-conf`, with every change since the version you had.

`thea-conf` runs on the board's own computer and works on the board's
files directly. The board may be running or stopped: **changes reach a
running board within a second**, as the status bar at the bottom says.
The few things that need the board stopped (a restore) say so. What you
change is written to the activity log, ending "(by the admin, with
thea-conf)".

The pages are listed on the left. Text boxes save when you press
**Enter** or leave the box. A value the board would refuse (a
misspelled time zone, an expression that doesn't parse) is refused with
the reason in the status bar, and the box shows what is kept. Anything
hard to undo asks first. Each page is read again from the board every
time you come to it, so it shows changes made with thea-admin, from the
terminal or by the board itself; a page you stay on does not change by
itself.

## 2. Board

How people join and connect, the time, and the settings file.

- **Joining and connecting**: **Walled garden** (on: only you make
  accounts, no joining, invitations or guests, and the board never
  connects out; see the admin guide), **How people join** (open,
  approval, invite, closed), **Guests**, **Hide locked tiles** (gray or hide what members
  can't use yet), **Two-step sign-in** (up to each member, admins, or
  everyone), **Who may connect** (this computer and the local network, or the
  internet too), **Reserved usernames**.
- **Uploads**: **Keep the camera's notes**. Off (the usual), members'
  terminals leave out of uploads the notes a camera or phone writes into a
  photo, such as where and when it was taken, unless a member chooses to
  keep them. On, uploads keep them, and members are warned before sending
  a photo that has them.
- **Invitations**, for the invite way of joining: **Make an invitation**
  for so many joins and so many days (0: no end date) and **Make one**.
  The new code is shown under **Make one**, with its number, until you leave the
  page: give it to whoever you invite. The codes still good are listed
  by number, each with **Revoke**.
- **Time**: the board's **Time zone** (a name such as
  `America/Chicago`; empty for the server's own), **Chat hours**
  (`always`, `never`, or `18:00-23:00`), and **Accounts past their last
  day** (kept as they are, refused at sign-in, or put on a template).
- **The settings file**: every setting of `thea-server.toml`, section by
  section (`[board]`, `[server]`, `[files]`, `[time]` and so on). A change
  is checked the way the board checks the file and saved with your
  comments kept: numbers must be whole numbers, percents 0 to 100, and a
  **home** screen that isn't in the screens folder is saved but said in
  red at once (the board warns of it at each start too, and `thea-admin
  screen check` lists it). The `[paths]` section is shown, not changed:
  edit those by hand with the board stopped. These are used the **next time the board starts**:
  restart it from the launcher (**5) Restart the board**).

## 3. Members

The member list is on the left; **Find a member** narrows it. Choose one
to see their details on the right:

- **Account**: approved or waiting, template, flags (all, and their own),
  visits, last visit, credits, two-step, last day.
- **About them**: their picture (with **Remove**), where they are, their
  line, and their answers to the profile fields ("only the admin sees
  it" under the private ones). If reports hid their profile, **Hidden**
  has **Looks fine**.
- **Allowances**: each limit with what is used and left.
- **Change**: **Approve**, or **Back to the waiting room**; **Turn
  two-step sign-in off**; a **Temporary password** (type it and press
  Enter: they choose their own at their next sign-in); **Template** (with
  **only what is better** for the gentle way) and **Apply**; **Their own
  flags**; **Credits** to **Give** or **Take**, with a reason; and their
  **last day** (`2027-06-30`, or `never`).
- **Remove**: **Remove…** asks how: **Remove** (what they wrote for
  others stays, as by "a former member") or **Remove and erase** (for a
  member who asks you to erase their data). The admin guide, section 5,
  says what each deletes.

Under the list:

- **Profile fields…** opens the fields members fill in about themselves
  (the admin guide, section 5): the fields in order, with **Move up** and **Move down**,
  **Change** and **Remove…**, and a form to add one: **Key** (how screens
  name it; it can't change later), **Name** (shown over the box and over
  each answer in Search, so "Age" rather than "Your age"), **Kind** (a line of text, a
  paragraph, a number, a date, yes or no, a choice from a list),
  **Choices** for a list, **Help** (a line under the field), and **Who
  sees it** (every member, or only you). A change that some members'
  answers would no longer fit (words where a number is now asked for,
  a choice taken off the list) asks first, then clears those answers.
- **Reports…** opens the reported profiles: **Reports that hide a
  profile** (3 at first; 0 means reports never hide anything by
  themselves), then each reported or hidden profile with its picture,
  every reason and what the member wrote, and **Looks fine** (shown
  again, reports cleared), **Hide**, **Remove picture** and **Clear
  words** (where they are, their line and their fields).
- **Starter bookmarks…** opens the bookmarks each new member's sidebar
  begins with (the terminal guide, section 4); members who joined before
  keep their own. The easy way to make them: arrange your own bookmarks
  in the terminal, then type your username under **Copy a member's
  bookmarks** and press **Copy…** (it asks first, and replaces the set).
  Then tidy them: each bookmark has its name (change it and press Enter),
  **Move up**, **Move down**, **Move to** another category and **Remove**;
  each category its name, place and **Remove the category** (its
  bookmarks go to Unsorted). **New category** adds one; **Start again**
  empties the set.

## 4. Templates and flags

Three tabs at the top.

- **Templates**: the list on the left, and **Make the template** under
  it (a name and what it is for). Choose one to set:
  - **Gives**: its **Flags**, its **Starting credits**, and whether
    **Screens may apply it** (for `ApplyTemplate`, as in a `Purchase`).
  - **Allowances**: minutes online, download size, files downloaded,
    streamed size (videos), music streamed and files viewed, per visit, day, week, month and ever.
    Type amounts as you'd say them (`30 min`, `5 MB`, `10`); empty is
    unlimited.
  - **Ratios**: download ratio by size and by files (`3:1`), and the free
    start before each counts.
  A change reaches every member on the template. **Remove…** takes a
  template away: its members lose its flags and its allowances, and with
  them its limits (a member on a template that allowed 5 MB a day has no
  download limit afterwards, unless their own allowances set one); they
  keep their own. It says first how many members are on it. The templates for joining, approval and
  guests, and the one ended accounts move to, can't be removed.
- **Flags**: the **Defined flags**, each with **Change…**, and **Define a
  flag, or change one**: its name, **What it means**, and **Who has it**
  (**everyone has it**; **screens may set it**). **Remove…** takes a flag
  away from its definition and from every member and template that has
  it, after saying how many members and templates have it (and whether
  it is given to everyone); the `admin` flag stays. Screens that test it
  find it off afterwards.
- **Permissions**: who may do what on the whole board. **Admin powers**
  (`admin.users`, `admin.files`, `admin.forums`, `admin.screens`,
  `admin.settings`, `admin.chat`, `admin.monitor`) and **Files and
  forums** (read, write, upload and the rest), each a condition such as
  `admin or coadmin`, checked as you type. Empty goes back to the
  default.

## 5. Areas

Four tabs: **Forums**, **Libraries**, **Waiting files** and **Chat
rooms**.

- **Forums**: the list in the order members see it; make one with
  a short name (what screens use, such as `games`) and a title (what
  members see). Choose one for its **Title**, **Description**, **Order**,
  its libraries, and **Who may, in this forum** (read, write, start
  topics, delete). **Remove…** deletes the forum with its topics and
  messages, after asking; a forum that still has libraries can't go, so
  move them (**Forum** on each library's page) or remove them first.
- **Libraries**: make one (name, title, forum, **members may
  upload**); its folder is `files/<name>` in the board folder, to change
  on the library's page. Choose one for its title, description, folder
  and **Forum** (moving a library takes its files, counts, ratings and
  permissions along; those it leaves unset follow the new forum), **Members**
  (**Uploads**; **Uploads wait for approval**; **Shown as** a list or a
  gallery at first), **Who may, in this library** (view, download, upload
  and the rest, each a condition, empty to follow the forum),
  **Folder and library** (**Scan** reads the folder for new and
  changed files, in the background; **Remove…** forgets the library but
  keeps the folder, after saying how many files' records go), and **Files**. Choose a file (**Open…**) for its
  details: title and description (**Save the description**), **Price and
  uploader**, and **Approve or remove**. **Back to the library** (Alt+Left) goes
  back.
- **Waiting files**: uploads waiting for approval, in every library. Choose
  one to **Approve**, or **Reject…** with a reason; the uploader gets a
  letter either way.
- **Chat rooms**: make one, and set each room's **Topic**, **Who may come
  in** (a condition, or empty for every member) and **Keep a log**
  (turning it off deletes what was kept). A new room
  needs a button on a screen before members can reach it. **Remove…**
  puts out anyone in the room and deletes it with its log.

## 6. Messages

- **Broadcast**: a **Message** (up to 500 characters) **To** one member
  or, left empty, everyone who's online now; **Send**. Members who come
  later don't see it.
- **Left for you**: what members left when nobody answered "Ask the
  admin to chat", newest first, each with **Delete…**.

## 7. Documents and screens

- **Screens**: the screens folder, with **Open thea-view** to see them
  as members do, and each screen with "checks clean" or its problems,
  including names this board doesn't have: a template, chat room,
  document, library, forum or profile field, or a placeholder
  TheaBBS doesn't know.
  **Screen builder** opens the builder (the admin guide's section 19,
  "The screen builder"), and **Edit** beside a screen opens it there.
  Beside each, **Make one file** or **Make a folder**: a screen is
  either one file (as the screen builder makes new ones; it keeps a
  screen in the form it finds it) or a folder you can edit by hand
  (`screen.ron` and its pictures); the button turns it
  into the other, and members see no difference.
- **Documents**: each document, checked the same way.
- **Import a document from Markdown**: **Choose…** a Markdown file, give
  the **Document name** screens will open it by, tick **write over one
  already there** if you mean to, and **Import**.

## 8. Statistics

Views, streams, songs and downloads of the board's files. Choose what about
(**the whole board**, **one member** by username, or **one file** as
`library/file`, such as `main/welcome.txt`), how far back the lists go
(ever, or the last 7, 30 or 365 days),
and **Show**: the counts today, this week, this month and ever, then the
**most used files** and the **most active members**. Each use counts
once per member, file and day.

## 9. Activity log

What happened on the board, newest first. Choose a kind (or every kind),
a member (or everyone) and how far back, then **Show**. It works with
the board stopped too. **What the log keeps** opens the kinds the board
writes (tick or untick each) and **Keep entries for … days** (90 at
first; older entries go each night).

## 10. Scheduled jobs

The six jobs that keep the board tidy at night and back it up (the
admin guide, section 17). Each has **On**, its timetable (hourly, daily, weekly on a
day, or monthly on a day from 1 to 28, at a time, in the board's time
zone), **Next run**, **Last run** (when, and what it did), and **Run
now**. Jobs run only inside the running board: **Run now** asks the
board, which runs the job within a minute, and is refused while the
board is stopped. **Last run** shows how it went once it has.

Add-ons' own jobs follow, titled with the add-on's title ("Hello:
Report"), and work the same.

## 11. Backups

- **Back up now** makes one file holding the whole board, into the
  **Folder** shown (the board's `backups/` at first). Tick **Library
  files too** to include the files of libraries inside the board folder.
  It works while the board runs.
- **Backups in the folder** lists them, newest first, each with
  **Restore…**. Restoring needs the board stopped: the button is grayed
  out if the board was running when you came to the page, and a restore
  tried while it runs is refused either way ("the board in … is in
  use"). It deletes nothing: what it replaces is moved to a
  `before-restore-<time>` folder in the board folder.
- **Scheduled backups** are made every night by the job **Back up the
  board** (04:00 at first). **When** and **Last run** show what it does;
  change the time, or turn it off, on the Scheduled jobs page.
  - **Keep**: how many it keeps (7 at first). After each run the oldest
    past that number are deleted. Only scheduled backups are counted:
    one made with **Back up now** is never deleted.
  - **Library files**: whether they take library files too.
  - **Folder**: where they go. Empty is the board's `backups/`; a name
    without a `/` is a folder in the board folder. A folder on another
    disk keeps them safe if this one fails.

  When the scheduled backups go to another folder, the list below shows
  that folder too.
- The two-step key, `keys/secret.key`, is never in a backup. Keep a copy
  of it somewhere apart, and copy backups off this computer now and then.

## 12. Add-ons

Games, forms and more, each in a sandbox that can do only what you
grant it (the admin guide, section 18).

- **Install an add-on**: type the add-on's folder or its `.theaaddon`
  file, or **Choose a file…**, then **Install**. A newer version by the
  same author replaces the one installed; for anything else with the
  same name (an older version, or another author's) it asks **Install it
  anyway?** first. Another author's starts afresh: off, with nothing
  granted and none of the old one's settings or notes, and the old one
  stops at once.
- Each add-on in the list shows its name and version, who made it, and
  **It asks to:** what it wants to do, in words. Read that before you
  grant it.
- The line under it says how it is: **Off.** (whether granted or not),
  **Waits for you to grant it.** (on, but not granted), **On.**, or why
  it isn't running, such as a change waiting for members to close its
  window.
- **Grant what it asks** asks you once more, listing everything, then
  grants it all. It is grayed out when there is nothing left to grant.
- The **switch** turns it on or off; a running board follows within a
  second.
- **Settings** opens its own settings. Type a value and press Enter;
  the add-on starts again with it.
- **Remove…** deletes it, with its settings and everything it noted.
