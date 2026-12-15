# End-of-M6 test session (D-46)

Fable 5.2 at max effort worked through `guides/terminal.md`, `guides/admin.md`
and `guides/conf.md` on 2026-12-14, on a private test board, reading no source
code. This is its report, kept as the list the fixes after it work from. Its
screenshots and logs were in a temporary folder and are not kept.

## Summary

I worked through all three guides as a new sysop and as callers (Sam the sysop, and Ann, bob, Cat, Dot and Eve), on a fresh board on 127.0.0.1:28830, with up to four terminals on at once and thea-conf open beside them, on 2026-12-14. Covered: every thea-conf page with the board running and stopped; the Sysop menu (Who is on, Activity log, Waiting for approval, Broadcast), including a helper holding only `admin.monitor`; time limits, ratios, last days and the three `expired` choices; credits, file prices and a `Purchase` screen; Settings (About you, More about you, password, remembered computers, Someone else); Search, Report and the sysop's answers in both programs; Remove and Remove and erase; invitations; scheduled jobs; the activity log; backups and restore.

Most of it holds up. Time limits warn and hang up as described. The credit ledger is exact (ask first, pay once, uploader free, share to the uploader). Ratios work. Reports hide a profile at the limit. Sysop-only profile fields stay private in Search. A staff-only conference's posts cannot be seen or searched. thea-conf refuses bad input with clear messages and logs what it changes. Jobs run on time and catch up after a stop. Restore is refused while the board runs (even from a stale thea-conf page), deletes nothing, keeps `keys/secret.key`, skips a zip entry that points outside the board folder, and leaves the board alone for a file that is not a backup.

The most serious findings: the terminal crashes when **Upload a file** is clicked with the mouse (A1) and can die when the forum window is closed (A2); board-screen fields dropped every punctuation character I typed (A3, needs one check on a real keyboard); two privacy leaks (a library inside a staff-only conference is open to every member, A4; closing a chat room leaves those inside reading it, A5); the only sysop can be demoted with one click (A6); a list of irreversible actions that do not ask first (A7); restore accepts a backup with an unreadable database and says "Restored" (A8); and thea-conf keeps editing the replaced database after a command-line restore (A9).

How it was run: Xvfb with no window manager, so every window opened at 0,0, and all input was synthetic key presses and clicks. Where that could matter I say so. The logs and screenshots named below were in the test folder and are not kept.

## A. Program bugs (most serious first)

**A1. thea-term crashes when Upload is clicked with the mouse.**
- Where: terminal, Files screen, **Upload a file**; also **Upload…** in the "General files" window.
- Did: (a) Log in, go to Files, click **Upload a file** with the mouse: 2 of 2. (b) On the Files screen, with the pointer resting on the status bar, press **U**: Send a file opens and works. Send a file, then click **Upload…** in the "General files" window that opened: 2 of 2, after it first happened by accident.
- Expected: the Send a file window.
- Got: the terminal is gone (exit status 134). Its log: `thread 'main' (…) panicked at crates/thea-canvas/src/gtk_view.rs:112:22:` / `RefCell already borrowed`, then `panic in a function that cannot unwind` and `thread caused non-unwinding panic. aborting.` The backtrace runs `App::update`, `App::slot_windows`, `SlotWin::show`, `files::View::refresh`, `View::upload_form`, `files::upload_window`, `gtk_ui::modal`, and ends in the `connect_leave` handler of `thea_canvas::gtk_view::ScreenArea`. The activity log then says "the line dropped and they did not come back". No crash: **U** with the pointer off the board screen; Browse the libraries, then **Upload…** (2 tries). Logs: `crash-thea-term-upload.log`, `crash-thea-term-upload-button.log`.
- Note: with no window manager the new window opened under the pointer, which is what makes the pointer "leave" the screen. A desktop that centers the dialog over the button should do the same.

**A2. thea-term dies after the forum window is closed with the pointer over the conference dropdown.**
- Where: terminal, forum window (Forums, General discussion).
- Did: opened the forum window; rested the pointer on the conference dropdown at its top left (without opening it); closed the window (the close request that a title bar's X or Alt+F4 sends); within about a second clicked in the main window (**Search the forums**).
- Expected: the window closes.
- Got: 3 of 4 times thea-term ended with status 139 (segmentation fault) and printed nothing. The run that survived logged `Gtk-CRITICAL … gtk_widget_get_mapped: assertion 'GTK_IS_WIDGET (widget)' failed` and `gtk_widget_unset_state_flags: assertion 'GTK_IS_WIDGET (widget)' failed`. With the pointer over the window's empty area it survives; over **New topic** it survives with one Gtk-CRITICAL. Log: `thea-term-bob.log`.
- Note: no window manager; the windows overlapped at 0,0.

**A3. Fields on board screens drop all punctuation (please confirm on a real keyboard).**
- Where: every text field drawn by a board screen that I used: login handle and password, the join form, the invitation code, Settings "Where you are".
- Did: clicked "Where you are" on the Settings screen and typed `Portland, Oregon. A-b_c!d?e:f/g@h'i` (synthetic key presses, US layout).
- Expected: the text as typed.
- Got: "Portland Oregon Abcdefghi". Letters, capitals, digits and spaces arrive; `, . - _ ! ? : / @ '` do not. The same key presses keep every character in the terminal's own boxes (dates with dashes in the About you window, paths in Send a file, a comma in a Sysop window's message). Seen as a result: a member whose password was set to `pass-word.1234` with thea-admin gets "Wrong handle or password."; a handle typed "a.b_c-d e,f" shows as "abcd ef" though handles may hold `_ - .`; "Portland, Oregon" is saved as "Portland Oregon".
- Note: I had no real keyboard. If one does the same, this belongs at the top of the list. Typing a comma into "Where you are" settles it.

**A4. A library in a staff-only conference can be found and downloaded by every member.**
- Where: admin.md §7: "A caller who may not `read` a conference never sees it. … So `permission set read sysop --conference staff` makes a staff-only room." §8: "Libraries belong to a forum **conference**".
- Did: in thea-conf Areas made the conference `games` and set its read to `sysop`; made the library `gamefiles` in it, put `staffsecret.txt` in its folder, **Scan**. As Dot, an ordinary member, searched for "staffsecret".
- Expected: nothing found.
- Got: "Files (1) staffsecret.txt — Game files · 46 bytes". Clicking it opened the library's window with **Download** and **Upload…**; the download worked (log: "download Dot (node 3): staffsecret.txt"). The file also showed under new files. The forum side is right: the conference is not in her dropdown and Search finds none of its posts.
- Cause, as far as use shows: `view` and `download` do not follow the conference's `read` (§8 says unset ones "follow the library's conference, then the whole board", meaning the conference's own `view`). After `permission set view sysop --conference games` and the same for `download`, she finds nothing. Either let them follow `read`, or have thea-conf warn when a library sits in a conference with a `read` condition, and say it in §7.

**A5. Closing a chat room to members leaves those already inside reading and talking.**
- Where: thea-conf, Areas, Chat rooms, **Who may come in**.
- Did: Dot and Sam were in the Lobby. Set Who may come in to `sysop`: "Lobby is open to members for whom sysop."
- Expected: Dot is put out of the room (admin.md §16 says of the Sysop windows: "A window closes by itself if its power is taken away while it is open.").
- Got: Dot stayed in. She still received "Sam: staff only line three", and her own line "Dot can still talk here" went to the room. Only after she left and tried to come back: "That chat room is not open to you."

**A6. The board's only sysop can be demoted with no question.**
- Where: admin.md §5: "The board's only sysop can't be removed." (That part holds, in both tools: "Sam is the board's only sysop: make someone else a sysop first".)
- Did: thea-conf, Members, Sam (the only sysop). (a) Emptied **Their own flags** and pressed Enter. (b) Pressed **Back to the waiting room**, then **Approve**.
- Expected: the same refusal, or at least a question.
- Got: (a) "Sam holds: no flags of their own." (b) "Sam is back in the waiting room until approved.", and the approval put him on new user: `user show Sam` then says "template: new user / flags: helper / own: none". Either way the board has no sysop. `thea-admin user flag Sam -sysop` ("Sam no longer has sysop.") and `user wait Sam` do the same. It is easy to do by accident: typing one new flag into the box replaces the list. (To mend: type `sysop` back into the box, or `thea-admin user flag Sam +sysop`.)

**A7. Actions that cannot be undone and do not ask first.**
- Where: conf.md §1: "Anything hard to undo asks first." The terminal's Sysop windows make no such promise, but act the same.
- Did: pressed each button once.
- Expected: a question first, as thea-conf does for a member's **Remove…**, a file's or library's **Remove…**, **Reject…**, turning off Keep a log, a profile field's **Remove…**, a left message's **Delete…** and **Restore…** (all of those ask, with good text).
- Got, at once and with no question:
  - Terminal, Waiting for approval, **Turn away** (a red button beside Approve): "Turned Bob away: the account is gone, and the handle held for a while."
  - Terminal, Waiting for approval, uploads, **Turn down**, even with the reason box empty: "Turned down dotfile.txt, and deleted it."
  - Terminal, Reported, **Remove the picture** ("Ann's picture is gone.") and **Clear what they wrote** ("What Ann wrote about themselves is cleared."; it clears her sysop-only answers too).
  - thea-conf, Members, Reports…: **Remove picture** and **Clear words** (and **Hide**, which **Looks fine** undoes).
  - thea-conf, a member's picture, **Remove**.
  - thea-conf, Board, an invitation's **Revoke**: "Invitation #1 can no longer be used."
  - `thea-admin user remove Ann --erase`: posts, files and mail gone with no question and no list of what will go.
- Made worse by C3: after each of these the other buttons move, so the pointer is left on a different one.

**A8. Restore puts an unreadable database in place and says "Restored".**
- Where: `thea-admin restore <backup file>`.
- Did: with the board stopped, took a good backup, replaced `database.db` inside the zip with 2200 bytes of garbage (the zip stays valid; this stands in for a backup damaged on disk), and restored it.
- Expected: refused with the board untouched, as for other bad files ("not a zip file: invalid Zip archive: Could not find EOCD", "not a TheaBBS backup (it has no backup.json)").
- Got: "Restored from the backup made 2026-12-14 08:33:43 -07:00. The files it replaced are in …/before-restore-2026-12-14-084255." then "thea-admin: database: database: error returned from database: (code: 26) file is not a database", exit 1. `board.db` was the garbage and `thea-admin user list` failed with the same error. Nothing was lost (restoring a good backup mended it), but the sysop has to work that out from a raw database error.

**A9. thea-conf goes on changing the replaced database after `thea-admin restore`.**
- Where: thea-conf open on a stopped board while a restore is run from the command line.
- Did: board stopped, thea-conf open. Ran `thea-admin restore` with a good backup. Then in thea-conf: Members, Ann (who exists only in the replaced database), **Give** 3 credits.
- Expected: the restore refused while thea-conf has the board open (as it is while thea-server runs), or thea-conf reopening the board.
- Got: thea-conf still listed the old members and said "Ann now has 8 credits."; on the live board `thea-admin credits Ann` says `no user called "Ann"`. thea-conf's open files were `board/before-restore-2026-12-14-084255/board.db`, `-wal` and `-shm`, and that `-wal` changed at the moment of the Give. Everything done in thea-conf from then on goes to the dead copy until it is restarted, with no sign of it. (After a restore done in thea-conf itself, it shows the restored board correctly.)

**A10. Purchase takes the credits when its `ApplyTemplate` is refused.**
- Where: admin.md §15, a `Purchase` button: `Purchase(item: "VIP with a message", price: 2, then: [ApplyTemplate(id: "VIP", mode: Absolute), Message("You are VIP now.")])`.
- Did: `thea-admin template screens VIP off`, then pressed the button as a member and answered Yes.
- Expected: nothing spent when what is sold cannot be given.
- Got: 2 credits spent, template unchanged, and the caller is told "You are VIP now." Only the server's log knows: a WARN "a screen tried to apply a template that is not screen-applicable".

**A11. Remove and erase leaves the member's name and words behind.**
- Where: thea-conf's dialog: "Remove and erase: for when bob asks you to erase their data. Their posts, uploads (files too), chat lines and activity-log entries are deleted as well, and letters others hold no longer show their name." admin.md §5 adds "the messages they left you".
- Did: erased Cat in thea-conf (while she was on) and Ann with `thea-admin user remove Ann --erase`.
- Expected: no trace of either on the live board.
- Got: what the dialog lists does go, but:
  - Other entries in the activity log still name them: "kicked Sam (node 1): disconnected Cat on node 4: Testing disconnect, sorry Cat", "job -: Apply end dates: Moved Cat to lapsed.", `bad_login -: as "Cat" from 127.0.0.1: wrong handle or password`, "file_approved -: catfile.txt approved". The Scheduled jobs page and `job list` go on saying "last ran …: Moved Cat to lapsed."
  - Sam's copy of a letter from Ann now shows, in red: "Careful: the letter says it is from Ann, but a former member sent it." It names her and reads like a forgery warning. (Cat's letter in Ann's box said only "Signed by a former member.", which is right.)
  - Sam's mailbox keeps the board's letter "A message from Ann — Please approve me, I am Ann", though `sysop-messages` says "No messages for the sysop."
  - The live database files still hold erased text after a clean stop: `strings board.db board.db-wal` finds her real name "Cat Carter", her profile answer, her report's reason, and room-log lines deleted by turning Keep a log off. A fresh backup's database holds none of it, so these are deleted rows not yet overwritten.
  - Ann's erase reported "0 posts, 2 uploads", and one of the two was `sunset.png`, a starter file I had only marked as hers with `thea-admin file uploader main sunset.png Ann`. It was deleted from the library's folder. Neither tool lists the files before erasing.

**A12. A stale Settings screen puts back what the sysop cleared.**
- Where: terminal: the sysop's Reported, **Clear what they wrote**; the member's Settings screen.
- Did: Ann had Settings open, showing where she is and her line. Sam pressed **Clear what they wrote**. Ann pressed **Save** on her screen.
- Expected: her screen shows the cleared state, or she is told; the cleared words do not come back by themselves.
- Got: her screen kept the old words and Save stored them again. She was told nothing about the clearing or about her picture being removed.

**A13. Members without keys never hear what became of an upload.**
- Where: conf.md §5, Waiting files: "the uploader gets a letter either way."
- Did: Eve, who never set up keys, uploaded two files. In thea-conf approved one and rejected the other.
- Expected: Eve is told.
- Got: thea-conf said "Approved evefile3.txt, with a bonus of 2.0 MB. The uploader hears by mail at their next call." and "Turned down evefile4.txt, and deleted it. The uploader hears by mail at their next call." Eve got no notice while on, none at her next login, and Mail says "You have 0 new letters." The terminal's **Approve** does put "Board: Your upload dotfile2.txt was approved: others can see it now." on a keyless member's status line; its **Turn down** told keyless Dot nothing either, and her Transfers window went on saying "In Uploads, waiting for the sysop to approve it" after both outcomes. Members with keys get the letter.

**A14. thea-conf pages show old values.**
- Where: thea-conf, Board, Members, Templates and flags, Scheduled jobs. conf.md §7 says "Read again each time you come to the page." only of Documents and screens.
- Did: with thea-conf open, changed things with thea-admin and from the terminal: join mode, paging hours, `expired lapsed`, new members, new templates, a profile field.
- Expected: the page shows the board as it is, at least when I come back to it.
- Got: Board still showed "How people join: approval" while the board was in `invite` mode, "Paging hours: always" after `paging-hours 09:00-10:00`, and "Accounts past their last day: carry on as they are" while it was `lapsed`. Templates lacked `lapsed` and `VIP`. Members lacked Cat and Dot until I typed in Find a member. Leaving and returning does not reload these pages (Messages, Documents and screens and Backups do reload); no page updates while it is open, and there is no Refresh. A stale box left alone does not write its old value back (checked), but the sysop is reading wrong settings.

**A15. Changes missing from the activity log.**
- Where: conf.md §1: "What you change is written to the activity log"; admin.md §17: "Changes made with `thea-admin` or `thea-conf` end "(by the sysop, with thea-admin)"."
- Did: made each change, then read `thea-admin activity`.
- Expected: an entry for each.
- Got no entry for:
  - thea-admin: `permission set` and `clear`, `user flag` (so giving someone `sysop` leaves no trace), `user template`, `template screens`, `template balance`, `file uploader`, `guests on|off`, `handles reserve|allow`, `flag add`, `activity keep`.
  - thea-conf: the settings-file sections on the Board page (I changed `credit_share_percent`, `flood_lines`, `edit_minutes`), a broadcast from Messages (the terminal's Broadcast is logged), deleting a left message, moving a profile field up or down.
  - Terminal: a member's password change and **Forget the others**; the sysop's **Message** to one caller.
  - Screens: a template applied or a flag set by a screen button (server log only).
- And one wrong entry: **Take** 10 from a member who holds 5 takes 5 (ledger −5), but the log says "took 10 credits from Dot".

**A16. The sysop is not told about profile reports.**
- Where: admin.md §5: "**Report…**: a member says what is wrong, and you are told."
- Did: three members reported Ann's profile while Sam was on.
- Expected: a notice.
- Got: Sam's status line did not change. The reports are found only by opening Waiting for approval, thea-conf's Reports… or `report list`.

**A17. A `Message` after an action that changes the caller is sometimes not shown.**
- Where: screen buttons such as `[SetFlag("games"), Message("Message after SetFlag.")]`, and the `then:` list of a Purchase.
- Did: pressed such buttons repeatedly.
- Expected: the message every time.
- Got: no message box in 3 of 11 presses where the flag really changed (it always came when the flag was already set), and none after an `ApplyTemplate` that changed the template (1 of 1). So a buyer may get no word that the purchase worked.

**A18. Changing a profile field's kind or choices leaves answers the board then refuses.**
- Where: thea-conf, Members, Profile fields…, **Change**; `thea-admin profile-field set <key> kind` does the same.
- Did: Dot's Nickname was "Dotty the quokka fan". Changed Nickname's Kind from "A line of text" to "A number" and saved.
- Expected: a warning that answers exist, or the answers cleared or converted.
- Got: "Saved Nickname." Dot's About you window still shows the old text, and pressing **Save** there without touching anything is refused: "Nickname: a number, like 42 or 2.5." Because saving is all or nothing, she can save nothing else until she mends a field she never touched. Removing a choice she had picked (Home town "Harbor, Hill" changed to "Harbor, Valley") gave "Saved Home town." and her window shows "(not said)".

**A19. thea-conf saves values that make no sense.**
- Where: conf.md §2: "A change is checked the way the board checks the file"; §1: a refused value is "refused with the reason in the status bar".
- Did: typed each value and pressed Enter.
- Expected: a refusal.
- Got:
  - Board, settings file: `credit_share_percent` 150: "Saved files.credit_share_percent. The board uses it from its next start." The board starts with it. (The uploader then got the whole price, so no credits are made from nothing.)
  - `flood_lines` 0 saved; after the next start a caller's second chat line gets "Slow down: at most 0 lines in 10 seconds. That line was not sent."
  - `edit_minutes` "-5" became 0 with no message. (`listen` is checked: "invalid socket address syntax".)
  - Templates: ratio "0:1" accepted ("gold: ratio files is 0:1."), while "1:0" is refused.
  - Areas, a library's Folder: another library's folder ("files/main") and a folder that does not exist ("gamefiles's folder is nothere/sub. Press Scan to read it.") are both taken with no warning. Two libraries on one folder means a file's **Remove…** in one deletes the other's file.
  - Board, reserved handles: "bad name!" accepted.

**A20. The screen check misses broken references.**
- Where: conf.md §7: "each screen with "checks clean" or its problems."
- Did: added screens with mistakes to the board's screens folder.
- Expected: each mistake listed.
- Got: caught: a syntax error ("…/broken.screen:3:3: Unexpected field named `size` in `Screen`, expected one of …") and a missing screen (`items[1].actions[0]: screen "nowhere_at_all" does not exist`). "checks clean" for: an unknown template in `ApplyTemplate`, an unknown room in `Chat`, a document that does not exist in `Document`, and an unknown placeholder `{user.shoe_size}`. The running board's log said only "screens changed: reloading", with no warning for the broken screen.

**A21. The Waiting for approval window never refreshes.**
- Where: terminal, Sysop, Waiting for approval.
- Did: left the window open while a member joined and, later, while a file was uploaded.
- Expected: the new row (the Activity log window does show new entries within a second).
- Got: "Nobody is waiting." more than 70 seconds later. Choosing the menu item again only raises the stale window; it has to be closed and opened again.

**A22. Out of time: other windows keep working, and a page to the sysop is cut off.**
- Where: admin.md §6: the out_of_time screen "that they can't leave".
- Did: as bob, with a forum window open, let the time run out. In another run pressed **Page the sysop** on the Out of time screen.
- Expected: nothing more can be done except log off or page; a chat the sysop accepts is allowed to go on.
- Got: bob posted a forum reply from the open window after the Out of time screen appeared. The sysop accepted the page and the private chat opened, but the board hung up 60 seconds after the screen appeared (Sam saw "bob left the chat.").

**A23. `thea-admin`: the word `help` anywhere on the line prints the whole usage and does nothing.**
- Where: `thea-admin profile-field set <key> help <value>` (its own usage text names it); admin.md §2.
- Did: `profile-field set <key> help "<text>"`; also `broadcast "help"`, `credits give Ann 1 --reason help`, `room topic lobby help`.
- Expected: the command runs.
- Got: the full usage, exit 0, nothing done. A field's help line can be set only in thea-conf.

**A24. A changed timetable shows a "Next run" in the past, and the job then runs at once.**
- Where: thea-conf, Scheduled jobs; `thea-admin job at`.
- Did: at 08:30 changed "Fold old time records" to hourly.
- Expected: the next run counted from now.
- Got: "Next run 2026-12-14 07:20 MST", and the job ran straight away. thea-admin the same: "records hourly at :44; next 2026-12-14 06:44 MST" at about 08:40. Next is counted from the last run.

**A25. A terminal whose remembered login was ended elsewhere says nothing.**
- Where: terminal.md §15: "**Forget the others** (or **Forget them all**, when this computer isn't remembered)".
- Did: on computer 1, **Forget the others**. Then used computer 2.
- Expected: a word that this computer was forgotten.
- Got: computer 2, still logged in, went on offering "Forget the others / Forget this one too", not "Forget them all". After it hung up it kept the dead token in `boards.ron`, kept offering **Someone else**, and Connect showed the Log in screen with no explanation and nothing in the server's log. Cat's token also stopped working after her account was refused as expired, again without a word.

**A26. Joining again with a handle whose old key file is still on the computer.**
- Where: terminal, joining; keys (terminal.md §11).
- Did: Bob was turned away, the handle freed with `handles allow Bob`, and Bob joined again from the same computer.
- Expected: new keys, or a question.
- Got: the terminal quietly reused the old key file ("Unlock your keys"); the server logged only "new public keys"; no backup of them was stored ("There is no backup on the board."); the member was told nothing.

**A27. An upload notice reached the wrong member (seen once).**
- Where: terminal status line.
- Did: approved Cat's `catfile.txt` with thea-admin (server log: "system mail sent to=Cat"), and erased Cat about a minute later. Earlier, Ann had logged in on Cat's computer with **Someone else**, and Cat had mailed Ann.
- Expected: nothing on anyone else's terminal.
- Got: Ann's status line showed "Board: Your upload catfile.txt was approved: others can see it now." Sam and Dot did not get it. Three later tries with other members put every notice on the right terminal. Screenshots `shots/sb-all.png`, `shots/sb2-all.png`.

**A28. Small display errors.**
- Where and got:
  - Who is on (sysop): a caller with no minutes left shows as "just came left"; a new caller as "on just came". The minutes do not tick; the row changes only when something happens.
  - thea-conf, a file's page: "Uploaded by" stayed "the sysop (found in the folder)" after "staffsecret.txt counts as uploaded by Eve."
  - thea-conf, Statistics: the Members column says 1 where two rows are listed ("(removed account)" and Dot).
  - thea-conf: a red error stays in the status bar after going to another page, and after a later change that worked.
  - Activity log texts copied from the status bar: "library gamefiles: gamefiles's folder is files/main. Press Scan to read it"; "room lobby topic" without the topic; "staffsecret.txt retitled" twice for one change; "defined the flag helper" does not say that everyone now has it.
  - Wording: "1 credits", "1 files", "1 posts, 1 uploads", "1 minutes per call", "Cat can't be joined with for 90 days."

## B. Guide errors (the program is right, the guide is wrong)

**B1. Out of time: "two minutes later".** terminal.md §4 ("two minutes later the board hangs up") and admin.md §6 ("two minutes later they are logged off"). The starter `out_of_time` screen logs off after one minute (`Timer(after: 60, actions: [Logoff])`; its own comment says "Logs off by itself after a minute."; measured 60 seconds twice). The server's own stop comes at two.

**B2. admin.md §6: "Each is an `out_of_time` entry in the activity log."** There is one entry per run, "ran out of time", written when the screen appears. The warnings are not entries, and the logoff is a plain "logged off".

**B3. conf.md §5: "Libraries: make one (name, title, conference, folder, callers may upload)".** The form has no folder box. The library gets `files/<name>` ("Made the library Game files. Put files in …/board/files/gamefiles and press Scan."), and the folder is changed afterward on the library's page.

**B4. admin.md §5, a hidden profile: "other members see only the handle".** They also see "Hidden from members after reports, until the sysop looks at it.", "member since … · 1 call · last call …" and **Write to Ann**.

**B5. conf.md §1: "the box shows what is kept."** A member's **Their own flags** box keeps the refused text (after `"Games!" is not a flag name: use letters, digits and _`), even after leaving the box. The Templates page's flags box does go back to what is kept.

**B6. terminal.md §4 lists the Board menu as "Main menu, Back, Forums, Files, Mail, Chat, Who is on and Log off".** It also has **Settings**. The starter main menu's **Sysop** button (it opens "Sysop notes") is not mentioned, and with no windows open the Window menu says "No windows open".

**B7. terminal.md §1: a board called from the command line is "named after the address until the board says its name".** The entry stayed "127.0.0.1:28830" after many calls.

**B8. admin.md §7: "In the list for one conference, `write` and `add_topic` without a value of their own follow `read`."** `permission list --conference games` shows "read sysop / write true / add_topic true".

**B9. admin.md §14: "Library folders the backup didn't hold … stay as they are."** Restoring a backup made with library files moved `files/gamefiles`, a library made after that backup, into the before-restore folder. Nothing is lost, but it does not stay.

**B10. admin.md §15: "Give the VIP template a last day with `expired` (section 5) if a month should end."** A template has no last day: `user expires` sets one member's, and `expired` says what happens to every account past its day. A screen cannot set a last day, so a bought month ends only if the sysop sets `user expires` for each buyer by hand.

**B11. Starter welcome screen under `expired keep`:** "Your membership has run out: some areas are closed until the sysop renews it." Nothing is closed on the starter board; keep means carry on as before.

**B12. conf.md §11: Restore "is grayed out while it runs".** Only if the board was running when the page was opened; a page opened while the board was stopped keeps the button live after the board starts. The lock refuses the restore either way: "the board in … is in use: thea-server is running it, or a restore is under way".

**B13. admin.md §2: "a command it doesn't understand shows the usage of that command only".** True for a wrong word after the command (`"user bogus" is not a command this tool knows. For user: …`), but see A23.

## C. Confusing or missing (suggestions)

**C1. Prices are shown nowhere before Download.** Not in the file list or the file's details, and not by thea-admin (`file show`, `file list`, `library show`). The caller learns the price from the question after pressing Download. **View** of a priced picture is free.

**C2. Purchase.** Nothing stops buying the same thing twice (the games corner four times). Purchase itself says nothing afterward. `{user.balance}` on the screen is not live: it stayed "1" after the sysop gave 60 credits, until the screen was drawn again.

**C3. Buttons move under the pointer after an action.** Terminal, Reported: a status line appears and every button drops about 27 pixels, so a second click lands on **Looks fine**. thea-conf Reports…: **Looks fine** lands where **Hide** or **Remove picture** was. Waiting files: the next file's **Approve** arrives under the pointer. Invitations: **Make one** arrives where **Revoke** was. With A7 this makes a double click costly.

**C4. Boxes keep their text.** In Who is on (sysop), the message just sent becomes the reason of the next **Disconnect**. The Turn down reason stays for the next file.

**C5. A helper holding `admin.monitor` can disconnect the sysop,** who is told "The sysop disconnected you: …". admin.md §16 says of your own window "Your own line has neither."; the helper's window has both buttons on the sysop's line.

**C6. Waiting for approval shows little.** Members by handle only (no real name, time or address); uploads without their title and with no way to open the file; the turn-down reason is not written to the log. thea-conf's Reports… does not show what the member wrote (the terminal's does). The **Reject…** question does not name the file.

**C7. Nobody is told the outcome of moderation.** The member is not told when the sysop removes the picture or clears the words (see A12). A hidden member learns it only from the red line in About you.

**C8. Report… and Write to… are offered on your own profile** ("That is your own profile: change it in About you."). The same member can report again after **Looks fine**.

**C9. Back to the waiting room, then Approve, drops the member's template and own flags** (Dot lost `short`), with no word. Starting credits are given only once, which is right.

**C10. A removed (not erased) member's log entries lose the name** ("- (node 3): from 127.0.0.1") while their texts still say "bob joined…"; `activity user bob` says `no user called "bob"`, so their history cannot be listed.

**C11. Remembered computers look alike:** "thea-term 0.1.0 on Linux, last here December 14, 2026" twice, with nothing marking this one. **Forget the others** does not ask.

**C12. Raw names in what the sysop reads:** "ratio bytes 3:1 allowed", "ratio free bytes 1.0 MB allowed", "gold: download files per ever is 0.", "allowed: 3 ratio_bytes per ever", "1048576 ratio_free_bytes per ever".

**C13. The ratio refusal is cut off in Transfers:** "Upload something to download more: this board's ratio is 2 files to 1, and your free start is us…". `user show` gives no used or left figure for ratios or minutes.

**C14. `thea-admin user field <handle> <key>` with no value clears the answer** (the usage says so), and no command shows a member's answers, so looking first is not possible. `user show` does not list them.

**C15. `thea-admin handles` does not list the handles held after removals,** or until when.

**C16. `credits take` beyond the balance takes less without saying so;** the ledger lists a take as "grant" with a minus.

**C17. `user show`** says "expires: 2027-07-01 00:00" for a last day of 2027-06-30, and "hidden from members after reports" when the sysop hid the profile by hand.

**C18. Invitations.** thea-conf makes one with no end date (days 0, as conf.md §2 says); `thea-admin invite create --days 0` says "an invitation lasts 1 to 3650 days". thea-admin numbers them by place in the list, so a new one is "#1" again after a revoke. In thea-conf the new code's row vanishes at the next action on the page.

**C19. A refused expired member is told "Your account has expired. Please contact the sysop."** and has no way on the board to do so.

**C20. Time notices** ("1 minute left on the board.") show only in the main window; a caller writing in a forum or mail window on top of it can miss them. The footer's "on for N min" is not live and never says how much is left. A caller who starts with a minute or less gets no notice until "Your time is up." Afterward the board list says only "Goodbye. Thanks for calling."

**C21. An empty broadcast and an empty report are ignored with no message.**

**C22. `thea-server` given the board folder fails with "…/board: Is a directory (os error 21)";** thea-admin and thea-conf take the folder.

**C23. thea-conf, Profile fields…: Change fills a form that is below the bottom of the window,** so nothing seems to happen (only a heading far down changes to "Change Nickname"). Moving a field shows no message.

**C24. thea-conf, Documents and screens: after an import the page jumps back to the top.**

**C25. The library list does not mark the uploader's own files that still wait for approval.**

**C26. Activity log.** "approved Ann (node 1)" shows the sysop's node as if it were hers; a broadcast and a turn-away are kind "setting". `thea-admin activity days` with no number is "not a command this tool knows", so the current value cannot be read there.

**C27. The starter "Sysop notes" document does not mention thea-conf.**

**C28. Search shows field names as labels** ("More about you: …", "Your age: …"); a hidden profile already open in a Search window stays as it was until the search is run again.

## D. Not tried, and why

**D1. Anything that opens a file chooser or hands a file or link to another program** (not allowed in this session): every **Choose…** (Send a file, mail's Attach, Import, the Backups folder), **Open board…**, **Choose a picture…** in About you, and links to the web in documents. Paths were typed where a box allows it (Send a file, Attach, Import). Members' pictures were set with `thea-admin user picture`. **Open thea-view** in thea-conf was pressed once on my own display: it started thea-view on the screens folder.

**D2. Two-step login set-up:** no authenticator app. I saw the three choices of the two-step rule in thea-conf and did not change them.

**D3. A real keyboard, a window manager, sound and the keyring.** All input was synthetic on Xvfb (see A1 to A3 for where that matters); the terminal ran with `THEA_TERM_NO_KEYRING=1` and `THEA_TERM_NO_AUDIO=1`.

**D4. Guests and the closed join mode from a caller's side.** Both were switched in thea-conf (applied and logged); nobody called as a guest.

**D5. Restoring a backup kept in another folder from thea-conf,** and `thea-admin room access` on a room with people in it (A5 was done in thea-conf).

**D6. Whether Search still shows a member's old answer after the field's kind or choices change** (A18).

**D7. Weekly timetables and a time zone change's effect on jobs in thea-conf** (daily, hourly, monthly and off were tried there; weekly only with thea-admin).

**D8. The internet:** everything ran on 127.0.0.1.
