# End-of-M4 test session (D-46)

Fable 5.2 at max effort worked through `guides/terminal.md` and
`guides/sysop.md` on 2026-12-13, on a private test board, reading no
source code. This is its report, kept as the list the fixes after it work
from; `ISSUES.md` records what was fixed. Its screenshots were in a
temporary folder and are not kept.

## Summary

I ran a board ("Harbor Light BBS", 127.0.0.1:28820) for about two and a half hours and worked through both guides section by section: as Sam the sysop on the command line, and as Ann, Bob, Pat, Kim and a guest on up to four terminals at once, plus two fresh terminal homes and a copy of the board started from a backup on 28822. Most of what the guides describe works as written. The serious problems are few: changing the key passphrase leaves this computer's keys on the old passphrase; approval does not actually close Mail and Chat; "Visit as a guest" can't be pressed without typing a handle and a password; the login screen mishandles Tab and Enter; and after a lost session the old windows stay open and silently swallow input. Behind those come smaller bugs, about twenty places where a guide and the program disagree, and gaps for the reader. I read no Rust source; where I name a cause, it comes from the starter screen files the guides point to. My private X server had no window manager, so I left out anything that could be an artifact of that (window placement and stacking).


## A. Program bugs (most serious first)

**A1. "Change the key passphrase" leaves this computer's keys on the old passphrase.**
- Where: terminal §9, Window → Keys and safety numbers (no system keyring).
- Did: as Pat, unlocked with the old passphrase, chose Change the key passphrase, typed a new one twice, left "Also make a recovery code" ticked, Save. Logged off and called again. Earlier the same as Bob with the box unticked.
- Expected: the dialog says "This computer has no system keyring, so the passphrase also unlocks your keys here, once per call", so the new passphrase should unlock.
- Got: the server logs "key backup stored", but the key file under `keys/` is not rewritten (same modification time). At the next call, Unlock refuses the new passphrase ("That is not the key passphrase.") and opens with the old one. The board's backup does take the new one (a fresh terminal home restored with it). The member ends up with two passphrases without knowing it. The way out I found: "I forgot it", type the new passphrase there, Restore.
- Related: the change never asks for the current passphrase; with the box unticked, the old recovery code stops working with no warning; the status bar says "Keys not backed up" while the dialog is open.

**A2. Approval does not close Mail and Chat.**
- Where: terminal §3, sysop §4 (`join approval`, `locked gray|hide`).
- Did: Pat joined and was waiting for approval. Pressed F3, Write to the sysop, Send. Then Board menu → Chat → The lobby and typed a line. Same with Ann in gray mode.
- Expected: terminal §3: "Files, Mail and Chat show as closed ("after approval") until the sysop approves you"; sysop §4: "areas they can't use yet".
- Got: only the main-menu tiles are hidden or grayed. F3 opens the Mail screen and the letter is sent (mail window "Sent.", server log "mail sent from=Pat to=1"). The Board menu still lists Files, Mail and Chat, and Pat's line appears in Sam's lobby. An unapproved account can write to members and chat.

**A3. "Visit as a guest" needs a handle and a password.**
- Where: login screen; sysop §4 `guests on`; terminal §3.
- Did: clicked Visit as a guest with empty fields, then with only a handle.
- Expected: in as a guest, "without an account".
- Got: 'Please fill in "Your handle".', then 'Please fill in "Your password".' Only junk in both fields gets a guest in. Cause in the starter login screen: both fields are `required: true` and the guest button is `Submit(to: "guest")`.

**A4. Login screen: Tab leaves the form and Enter does nothing.**
- Did: clicked Handle, typed the handle, Tab, typed the password, Enter. Reproduced on two terminals.
- Expected: Tab goes to Password, Enter logs in (`docs/screen-format.md`: "Tab and the arrow keys move between buttons").
- Got: Tab moves the focus to the menu bar ("Terminal" lights up), the typed password is dropped, and Enter opens the Terminal menu, whose only item is Disconnect. With the password typed after clicking the field, Enter still does nothing; only clicking Log in works.

**A5. After a lost session, the old windows stay open and dead.**
- Where: terminal §2 (line drop).
- Did: dropped the line for over a minute (through my own relay, and by restarting the server), then Call again. That gives the login screen, as the guide says.
- Got: the forum, mail and chat windows of the lost session stay open. Clicks in the old forum window do nothing (server WARN "ignored: message on channel 2, which is not open"). After logging in again, a line typed in the old Lobby window vanishes with no error and reaches nobody. At the login screen the status bar still shows the old handle, "Private messages ready" and "7 new letters".
- Expected: the old windows closed, as Log off does, or marked as dead.

**A6. A picture in a letter is never shown.**
- Where: terminal §12 (Picture) and §10.
- Did: Bob sent Ann a letter with Picture → `lighthouse.png`; Ann also sent one to herself.
- Got: the reader sees the text "[picture: A small lighthouse]", even in Ann's own letter just after seeing the picture in the editor. The same picture in a forum message and in a document shows for everyone.

**A7. No way to make or unlock keys after "Not now" or "Later".**
- Where: terminal §9; Window → Keys and safety numbers.
- Did: chose "Not now (no keys yet)" at the first-time dialog (Sam, Kim) and "Later" at Unlock (Bob), then opened Mail and the Keys window.
- Expected: terminal §9: "you can't read or send private messages until you unlock". The Mail window says "Unlock or set them up from Window ▯ Keys and safety numbers" (with a missing-glyph box where an arrow should be).
- Got: the Keys window has no button to make, unlock or restore keys. With locked keys, the status bar even says "No keys on this computer". The only way is to log off and call again.

**A8. A caller without keys can page, and an accepted page leaves a broken chat.**
- Did: Kim (a member who chose Not now) pressed F5 and Sam accepted. Same with a guest.
- Got: Sam sees "Not secure: closed — Kim has no keys for private messages yet." Kim's window is headed "Private chat with " (name missing), stays on "Connecting…" for good, and says "Waiting for your keys (No keys on this computer). Open the Keys window to unlock them." The Keys window offers nothing (A7). For the guest the text is "Waiting for your keys ()".
- Expected: the page refused with a reason. Terminal §3 also says guests "can read but not write", yet a guest can ring the sysop.

**A9. `user template … --minimum` shows no effect.**
- Where: sysop §5.
- Did: Pat on `restricted` (0 download_bytes and 0 download_files per day); ran `user template Pat "new user" --minimum`.
- Expected: "With it, they get only what is better than what they have." The tool prints "Pat has at least what new user gives."
- Got: `user show Pat` is unchanged: template restricted, allowances 0 and 0. Same earlier with Bob on a template with limits. Either the command does nothing or `user show` doesn't show what it did.

**A10. Signature verdicts are wrong after "Accept their new keys".**
- Where: terminal §9 and §10.
- Did: Bob accepted Ann's new keys, pressed Refresh and reopened the letters; looked again on his next call.
- Got: in the same call, the letter signed with the new keys still shows red "Careful: this is not signed with the keys you know as Ann's. It may not be from them." On the next call it flips: every genuine older letter from Ann is now red.

**A11. A refused private chat leaves the other side on "Connecting…".**
- Did: Bob had not yet accepted Ann's new keys; Bob paged Ann and Ann accepted.
- Got: Bob's window correctly says "Not secure: closed — The secure connection could not be made…". Ann's window stays on "Connecting to Bob…" until Bob closes his.

**A12. The terminal treats your own handle as a contact whose keys changed.**
- Did: Ann made new keys on a second computer, restored them on the first, then wrote to "Ann, Sam".
- Got: Send is blocked with "Ann's keys have changed…" and the dialog "A contact's keys changed … Ask Ann by voice or in person". Accept, then it sends.

**A13. The temporary password can be kept.**
- Where: sysop §5 ("The member picks a new one").
- Did: at "Choose a new password", typed the same temporary password twice.
- Got: accepted (log "password changed user=Bob").

**A14. `board.db` is world-readable.**
- `init` makes it mode 0644, while `tls/key.pem` and `keys/secret.key` are 0600. Sysop §13 says "Keep the copy private". I did not look inside the database.

**A15. The admin tool accepts things without checking.**
- `user flag Ann +nosuch` accepts an undefined flag silently; `template flags` does too.
- `template flags supporter` with no flags clears them all without a word. The usage shows the flags as optional, so it looks like a "show" command.
- `handles reserve Sam` (an existing member) and `handles allow Nosuch` are accepted silently.

**A16. `doc check` says "ok" for a document whose picture file doesn't exist** (sysop §10: "`doc check` checks every document").

**A17. Raw technical error texts.**
- The line-dropped dialog and the board list show "connection: peer closed connection without sending TLS close_notify: https://docs.rs/rustls/latest/rustls/manual/_03_howto/index.html#unexpected-eof".
- `localhost:28821` with nothing listening gives "Cannot assign requested address (os error 99)". With `127.0.0.1` the message is a proper "refused".
- `retroview` with no display prints `Error: WinitEventLoop(Os(OsError {…`.
- Small mistakes in `retrobbs-admin` (`access bogus`, `handles reserve` alone, broadcast text without quotes) print the whole 100-line usage with no line saying what was wrong. `--help` and `--version` are "unknown option".
- Outside the board folder with no `--config`, the only message is "/etc/retrobbs/retrobbsd.toml: No such file or directory (os error 2)".

**A18. No warning before an unsent letter is lost.** Terminal → Disconnect with a half-written letter open asks nothing, and the letter is gone.

**A19. Key dialogs: wrong wording and wrong window.**
- "I forgot it" opens "Bring your keys to this computer — You have keys … on another computer", which is wrong for this case. The recovery code is typed blind, and the other button reads "Not now (no keys yet)".
- "A contact's keys changed" pops up in the main window, not in the Mail window where Send was pressed, which only gets a red line.
- The Keys window never lists which contacts changed.

**A20. Small glitches.**
- The wrong two-step code message runs outside its panel: `shots/119-bob-totp-wrong.png`
- The Keys window opens over the menu bar: `shots/466-pat-keys-panel.png`
- The letter editor's toolbar wraps over four rows with a tall empty band: `shots/482-ann-backup-compose.png`
- Toolbar buttons jump sideways when the paragraph menu's label changes. Dark color names are unreadable on the Color menu.
- Ctrl+A in screen form fields doesn't select all. Password fields are emptied after a refused join. An unticked agree box gives 'Please fill in "I agree to the house rules (on the right)".'
- The forum window title stays "General" after switching conference. Each press of Bulletins opens another window.
- On the board list, a stale red error stays after the entry is fixed, and Connect, Edit and Remove shift sideways when the "Last visit" text changes width.
- The screen clock and "Going on by itself in 20 seconds" never change.
- A bare "/me" and unknown slash commands are sent to the room as text.

## B. Guide and program disagree

**B1. Flood limit (terminal §7).** Guide: "Sending lines too quickly holds the next ones back for a few seconds". Program: the lines are dropped, with "Slow down: at most 5 lines in 10 seconds. That line was not sent." The settings file's own comment says "Lines past it are not passed on". The guide is wrong. Shot: `shots/480-ann-backup-flood.png`

**B2. Guest time limit (terminal §3 "short visits"; sysop §4 and §6 "30 minutes a call").** A guest was still on and moving around after 31 minutes, and the `out_of_time` screen never showed. The footer says "Guest · 30 min left" the whole time. Sysop §6 itself says allowances "are stored but not yet counted". The guides are ahead of the program, and the footer misleads. Shot: `shots/404-guest-31min.png`

**B3. Underlined letters (terminal §4).** Guide: "Click one, or press its **underlined letter**". The eight tiles show no underlined letter. The keys exist but are hidden: F, I (Files), M, C, W, R (House rules), B, L. The starter screen is wrong, or the guide should list the keys. Shot: `shots/456-sam-main.png`

**B4. Board menu (terminal §4).** Guide: "with the same places as the main menu". On other screens it has Main menu, Back, Forums, Files, Mail, Chat, Who is on and Log off: no House rules, Bulletins or Settings. The guide is wrong, or the menu is incomplete. Shot: `shots/022-board-menu.png`

**B5. Who is on (terminal §8).** Guide: "It updates by itself". Comings, goings and "Doing" do. "On for" does not: two minutes apart the numbers were the same, and Bob showed "1 minute" after six and a half. The program is wrong. Shots: `shots/185-who-before.png`, `shots/186-who-after.png`

**B6. `home` (sysop §3).** Guide: "first screen after login, and where Home goes". With `home = "forums"`, login still goes welcome → Main menu, because the starter welcome screen says `Goto("main")`. Only Go → Home changes. The guide is wrong, or the welcome screen should follow the setting. Shot: `shots/434-ann-backup-home.png`

**B7. New conferences (sysop §7).** Guide: "A new conference needs a button on a screen". The forum window's conference menu lists every conference the caller may read, with no screen change. The guide is wrong. The remark is true for chat rooms instead: a room made with `room create` can't be reached until a screen has a button for it, and §8 doesn't say so. Shot: `shots/106-ann-conference-menu.png`

**B8. Bulletins folder (sysop §10).** Guide: "shows one at random on each call". It picks a new one at each opening within the same call (four openings gave three, two, one, two). `in-turn` does advance once per call. The guide's wording is wrong. The folder also silently replaces `bulletins.rtext`, which the guide doesn't say. Shot: `shots/190-bob-bull-all.png`

**B9. Keys "for each board" (terminal §15).** Keys, the remembered board key and window sizes are stored per address text. The same board as `localhost:28820` and `127.0.0.1:28820` is two boards. Changing an entry's address makes the Key column "not yet seen" and login says "Bring your keys to this computer", though the key file is there. The guide should warn, or the program should go by the board's key. Shot: `shots/384-bob2-localhost-login.png`

**B10. "Back up my keys" (terminal §9).** Guide: the Keys window "offers **Back up my keys** or **Change the key passphrase**". I only ever saw Change the key passphrase, or no button at all. I think the guide is wrong; see also A7.

**B11. Two-step off (sysop §5).** Guide: "their trusted devices are forgotten". After `user two-step Bob off`, Bob's remembered computer still logged in with no password (log "token login user=Bob trusted=false"). The guide's wording misleads. `user password`, on the other hand, does sign remembered computers out ("has been signed out everywhere"), and the guide doesn't mention it.

**B12. Mail to a member without keys (sysop §9).** Guide: "Mail to a member who has no keys yet waits, and is sealed when they get keys at their next call". That holds only for system mail. A member's letter is refused ("Sam has not set up private mail yet. They will at their next call."), as terminal §10 says. The sysop guide's wording is wrong.

**B13. Screen checks (sysop §11).** Guide: "A screen that fails its check is never shown". `retroview` lists a `Goto` to a missing screen as a problem, yet the board serves that screen. A syntax error does give the `error` screen, but it is only found when a caller opens the screen. The guide should say which problems block a screen.

**B14. `docs/screen-format.md` (sysop §11 points to it).** Its header says "Nothing is implemented yet". It names `screen pack`, `screen unpack` and `check` commands that `retrobbs-admin` doesn't have, and cites "terminal.md §1" for Tab, which is "Getting the terminal". The document is stale.

**B15. The board's own "Sysop notes" document.** It says `join open|approve|invite|closed`; the tool answers '"approve" is not a join mode: open, approval, invite or closed'. The Sysop button's tooltip says "the sysop windows are in the terminal's Sysop menu", and there is no such menu. The document and tooltip are wrong. Shot: `shots/455-sam-sysop-notes.png`

**B16. Usage text of `retrobbs-admin`.** `init`: "Makes a development board". `time-zone`: "Callers who chose their own zone see theirs", though callers have no such choice. `flag list` cites "accounts.md §4.2". The usage text is stale.

**B17. Cache location (terminal §15).** With `RETROTERM_HOME` set, the cache is `cache/assets` inside that folder, not `~/.cache/retrobbs`. The guide is incomplete.

**B18. Spelling (terminal §12).** Guide: "**both**"; the menu item is "Either". The guide is wrong.

**B19. "You have mail!" (terminal §10).** The button exists, but without a keyring the Unlock dialog sits exactly on top of it and the welcome screen moves on after 20 seconds. It's a layout problem. Shots: `shots/476-ann-backup-login.png`, `shots/477-ann-backup-unlocked.png`

**B20. Line-dropped dialog (terminal §2).** It says "The board keeps your place for a minute" even after the board was restarted, when Call again leads to the login screen. The program's text is wrong for that case.

## C. Confusing or missing for the reader

1. **Password and handle rules** are in neither guide. Passwords need 10 to 1024 characters (first seen as an error). Nothing is said about handle length or characters, or that login ignores case. `user create "Lee Two"` accepts a space.
2. **What `user create` gives** (sysop §5): the account has "template: none" and counts as approved. Not said either: invite-mode joiners are approved at once, and a member put on `restricted` by hand doesn't show in `user pending`.
3. **Moderation.** Sysop §7 only says "can moderate topics". Neither guide describes Pin to the top, Lock, Rename, Move to, or Change and Delete on others' messages. All of them work.
4. **Key dialogs the terminal guide never mentions.**
   - "The board has other keys for you — [Restore from the backup] [Keep this computer's keys] [Later]". Shot: `shots/356-ann-old-unlock.png`
   - "Make new keys" asks no confirmation, though it can't be undone.
   - Changing the passphrase replaces the recovery code.
5. **Files.** The terminal guide never says Files isn't there yet. The tile opens "File libraries — 0 files" with buttons that answer "That is not on this board yet."
6. **Seeing the whole board key.** The list shows only the first three groups, and the rest is in a tooltip. The sysop guide doesn't say where to find the key again after `init`.
7. **Commands a sysop will look for** and not find, in the tool or the guide: list members, delete a member, delete or rename a room, delete a conference, remove a template or flag.
8. **Account details.** `user show` omits the real name typed at joining. A member gets no notice on approval, the log has no line for it, and "session ended" lines carry no handle.
9. **`min_terminal`** is a `[server]` setting (named in the misspelling error) that isn't in sysop §3.
10. **Silent replacement.** A missing `tls/` or `keys/secret.key` is replaced at start with no warning line. A member's valid code then gets "The board could not check that just now. Please try again."
11. **Building and installing.** Both guides show bare commands (`retroterm`, `retrobbs-admin`), but `cargo build --release` leaves them in `target/release/`. There is no word on PATH, prerequisites or where the source is. I did not run cargo. The existing `target/release` (built 00:15) has no `retroview`, while the debug build has all four; check that a release build makes it.
12. **Picture button.** It lists only pictures present when the call began; until the next login it says "This board has no pictures to choose from yet."
13. **Two-step details.**
    - A member can't turn it off themselves (Settings: "Ask Sysop to turn it off for you").
    - "Remember this computer" also skips the code.
    - Log out at the forced set-up screen forgets the remembered login.
14. **Log levels** (sysop §2). `debug` prints about four SQL lines a second for ever. `warn` printed nothing in a whole run, not even the board key. A log written to a file contains color codes.
15. **`permission list`** shows file permissions that §7 doesn't explain. The per-conference list shows `write` and `add_topic` with no mark that they follow `read`.
16. **Smaller things.** Replying in a forum hides the topic you're answering. Notes typed in "Add a board" show only in Edit. `retroterm <address>` adds a list entry named by the address.

## What worked as described

- **Set-up:** `init`, the sysop account and welcome topic, the server; settings reaching a running board within a second.
- **Board list:** add, edit, remove; key learned and checked; the red key-changed warning with both choices.
- **Joining:** all four join modes, invitations, approval while online, `locked`, `handles`, forced two-step set-up, login with a code, `user two-step off`, `user password`.
- **Permissions:** staff-only conference, flags and templates on callers, room access.
- **Forums:** new counts, Next unread, Mark all read, tree view, To: notices, Reply, Quote, Change within `edit_minutes`, Delete.
- **Chat and paging:** /me, @mentions, room log, flood settings, Who is on, paging with a note, Accept, Not now, Do not disturb, the one-minute ring, paging hours, messages left for the sysop.
- **Keys:** first-time passphrase and recovery code, Unlock, Later, "I forgot it" with the recovery code, restore on a fresh home, equal safety numbers on both sides, the changed-keys warning and Accept, Make new keys.
- **Mail and private chat:** reply, reply to all, forward, archive, delete, search, system mail, the three `[mail]` limits; private chat with history.
- **Editor and documents:** every editor feature in §12; `doc import` of my Markdown file (headings, list, link, table, picture, placeholders); the bulletins folder.
- **Screens:** live edits, the `error` and `missing` screens with log lines, `retroview`.
- **Sysop extras:** broadcast, time zone, a misspelled setting refused by name, `greeting`.
- **Line and backup:** Call again within a minute resumes without a password; the backup steps and running the copy; lost `tls/` and lost `secret.key` behave as §13 says.
- **Leaving:** log off, Disconnect, closing the window (server logs "session ended" at once); window sizes remembered; files where §15 says.

## Not tested, and why

- `cargo build --release`: told not to run it.
- The system keyring, and the default `~/.config/retrobbs` and `~/.cache/retrobbs`: the rules required `RETROTERM_NO_KEYRING=1` and `RETROTERM_HOME`.
- `access local` turning away outside callers, a misspelled host name, and opening a web link: all would leave this machine.
- Port 28800 and `retroterm host` without a port: outside my port range.
- "Keep this computer's keys", `two-step sysops`, `template screens on`, and scanning the QR code with a phone: not reached. I used the text key for two-step.
- Resizing by mouse: no window manager, so I resized through X.

## Cleanup

All 18 process ids recorded in `pids` are stopped, and I stopped only those. Nothing listens on 28820 to 28829 and the Xvfb :92 server is gone. `~/.config/retrobbs` and `~/.cache/retrobbs` were never created. No file in the RetroBBS folder changed, and `git status` is clean.
