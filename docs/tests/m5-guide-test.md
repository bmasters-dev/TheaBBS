# End-of-M5 test session (D-46)

Fable 5.2 at max effort worked through `guides/terminal.md` and
`guides/sysop.md` on 2026-12-13 and 14, on a private test board, reading no
source code. It ran binaries built before D-60 to D-62, so statistics,
moderation, earned credit and the moderation switch were left out. This is
its report, kept as the list the fixes after it work from; `ISSUES.md`
records what was fixed. Its screenshots were in a temporary folder and are
not kept.

## Summary

I worked through both guides on a throwaway board (Harbor Light BBS, 127.0.0.1:28820) as sysop Sam and as callers Ann, Bob, Pat, Dee, Eve and a guest, with up to three terminals at once, a second "computer" (fresh RETROTERM_HOME) and a small TCP forwarder of my own on 28822 to cut the line mid-transfer. The M5 parts hold up well: libraries, scan, galleries, viewer, video, the queue, resume (after a dropped line, an expired session, a killed terminal and a restarted board), approval of uploads, allowances (exact to the byte), Search and mail attachments did what the guides say, and every file I moved compared identical. The serious finding is a privacy leak: the refusal of a duplicate upload names files the caller may not see (a hidden library; another member's upload still waiting). After that: refused transfers retry by themselves at the next login and spend allowance; the key passphrase ends up different on two computers after a recovery-code restore; "New files (N)" disagrees with its own list once a second conference has a library; a guest can fill in the whole upload form before being refused. The guides are right in most places; disagreements are small (Cancel/Retry, which columns sort, what Search shows for members, one contradictory sentence about approval).

## A. Program bugs (most serious first)

**A1. Duplicate-upload refusal names files the caller may not see.**
- Where: Files window, Upload… / Transfers. terminal §7: "A file the board already has is refused, with where to find it." sysop §8: "A caller who may not `view` a library never sees it, in the Files window or in Search." and "only the uploader and the moderators see them until a moderator approves them".
- Did: (a) library `crew` with `permission set view "flag.crew or sysop" --library crew`. Bob (flags: games only; the library is absent from his Files window and Search) uploaded a copy of one of its files under another name to Uploads. (b) Bob uploaded up4.bin to Swap Shop; while it was still pending, Ann uploaded the same file.
- Expected: a refusal that gives away nothing the caller can't see.
- Got: (a) "That file is here already, as lanterns.txt in Crew Only." (b) "That file is here already, as up4.bin in Swap Shop (members)." Anyone can test whether a file sits in a hidden library or in the pending queue, and learns the library's title.

**A2. Refused transfers retry by themselves at the next login and spend allowance.**
- Where: Transfers window. terminal §7 promises only: "If the line drops, the queue is kept: the next call carries on from where it stopped."
- Did: Bob (small limits) queued movie.mp4 (11.0 MB), pic3.png and pic6.png with nothing left; each was refused (Retry and Remove buttons) and left there. Later the sysop raised his allowance; Bob logged in again and touched nothing.
- Expected: refused entries wait until Retry is pressed.
- Got: at login the Transfers window opened by itself and all three downloaded (12,262,321 bytes charged). Ann's refused uploads were re-sent at each login too.

**A3. After a recovery-code restore on a second computer, the first computer still wants the old key passphrase.**
- Where: "Bring your keys to this computer" / "Unlock your keys" (terminal §11), without a keyring.
- Did: Ann, on a second computer, restored with her recovery code ("Now choose a new key passphrase: the old one and the old code stop working"), chose a new one, then logged in on her first computer.
- Got: the new one is refused ("That is not the key passphrase."), the old one still unlocks, and nothing says this computer still uses the old one.

**A4. "New files (N)" disagrees with its own list and with the Files screen.**
- Did: a second conference `sailing` with library `charts` (6 files). Bob opened "Browse the libraries" (conference main).
- Got: label "New files (60)"; the list holds 66 rows, 6 from a library not in that window's list. The Files screen says "66 new". For Ann on a second computer the label had no number while the list had 6 rows.

**A5. A guest can open and fill in "Send a file"; the refusal comes only afterwards.**
- Did: as a guest pressed the starter Files screen's "Upload a file", typed a path and a title, Send.
- Got: Transfers shows "Guests cannot upload. Join the board to send files." with a Retry button. (The Files window's own Upload… is grayed for a guest.)

**A6. "Call again" after the session expired ignores "Remember this computer".**
- Did: Bob (remembered) lost the line mid-download, waited over a minute, chose "Call again".
- Got: an empty login form, "The board did not keep your place: log in again". Disconnect then Connect logged him in at once.

**A7. Questions appear in the main window, not the window you are in.**
- The "Not sent yet" question when closing the Mail window with an unsent letter, and the "line dropped" dialog, are drawn in the main window. Transfers showed only a stalled bar. (No window manager: whether a desktop raises the main window is untested.)

**A8. `retrobbs-admin library show <name> | head` panics** ("failed printing to stdout: Broken pipe", exit 101).

**A9. Stopping the board during a download logs three warnings**: "charging a download: database: attempted to acquire a connection on a closed pool". The resume after restart worked; the last bytes before the stop were likely not charged.

**A10. `{bbs.files}` on the starter Files screen counts files the caller can't see** ("92 files" for Bob, who may see 90; guests too). It gives away that hidden files exist.

**A11. Small things.**
- Transfers: an upload's line stays "waiting for the sysop to approve it" after approval or removal.
- "X is in your transfers." stays after the transfer ends, also shows in the Mail window, and pushes the window down 19 px.
- Things move under the pointer: Send a file re-centers as the size line appears; Find adds a Clear button; the board list shifts with the "Goodbye" line; in Mail a moved row led to Delete instead of Archive (it asks first).
- A file's details panel is not refreshed with the list (Downloads 1 vs 0).
- The Mail screen's "N new letters" stays stale; a forum's "(1 new)" stays after reading through Search.
- Who is on says "moving files" whenever the Transfers window is open.
- Video: seeking while paused doesn't change the picture until Play; Sound resets for each video.
- Chat flood: the refused line is cleared from the input box.
- "Protect your keys" floats over every screen, including Log off, covering its buttons.
- Clipped: an archive's "What it holds" list; the Mail editor's "Size" at 800 px; the play badge over the word VIDEO.
- `library scan` takes dotfiles as library files.
- A wrong attachment path shows the raw system error.
- The board's log line for a dropped TLS line carries a docs.rs web address.
- `invite create --days 1` says "for 1 days"; `invite list` "1 days left".
- Guest main menu: Files tile says "26 new" though guests get no new counts; Mail and Chat tiles look open and refuse only on click.
- After `locked gray`, an open main menu kept tiles hidden for 3 s or more.
- A Files window opened before a library was created doesn't list it until reopened.

## B. Guide and program disagree

- **B1.** sysop §5: "Approving doesn't send the member a message" is wrong; a notice is sent (and §4 says so).
- **B2.** terminal §7: "Cancel stops one, Retry tries again": Cancel removes the entry and deletes the partial file (on the board too, for uploads); Retry exists only for refused entries; the cancelled part stays spent.
- **B3.** terminal §7: "Click a column heading to sort by it": By, About and Library don't sort.
- **B4.** terminal §8: members are said to be found by where they are and an "about" line; the terminal has nowhere to set them, the result shows only dates and calls, and clicking it does nothing.
- **B5.** terminal §7 says to give a title; the dialog says it is optional, and it is.
- **B6.** `retrobbs-admin --help` lists three allowance resources under `template allow`; there are five.
- **B7.** `user two-step <h> off` says "no device of theirs is trusted" but remembered computers still log in (as the guide says); `user password` says "signed out everywhere" while the current call carries on.
- **B8.** sysop §3 shows `min_terminal`, which `init` doesn't write: say it is optional.
- **B9.** sysop §1 says Rust and nothing else; terminal §1 needs the GStreamer dev packages, and `cargo build --release` builds both.

## C. Confusing or missing for the reader

- **C1.** `view_new`, `download_new` and `replace` are named but never explained.
- **C2.** `library show` uses "uploads"/"view" for both a library setting and a permission.
- **C3.** "The launcher's menu" is never explained.
- **C4.** A library in another conference shows up nowhere until a screen button opens that conference, yet its files are counted and found.
- **C5.** Allowance amounts are whole bytes (no "5MB"); `user show` doesn't show what is used or left.
- **C6.** A member put on `restricted` by hand keeps Mail and Chat on the starter board; there is no documented way back to the waiting room.
- **C7.** Not said that invited members are approved at once; codes work in lower case.
- **C8.** No way to undo "Remember this computer", log in under another handle from a remembered computer, or change one's own password.
- **C9.** `RETROTERM_DOWNLOADS` and the hidden `.part` files are not mentioned.
- **C10.** terminal §11 doesn't say a recovery-code restore asks for a new passphrase and code, nor what happens on the other computer.
- **C11.** Forward leaves attachments behind unsaid; folder search ignores attachment names; "opened on arrival" means unsealed.
- **C12.** Downloads keep the original's EXIF, GPS included; uploaders aren't warned.
- **C13.** Double quotes in a downloaded name become underscores, unsaid.
- **C14.** The terminal's MB/GB are binary while settings say MiB.
- **C15.** The board's log times are UTC, unsaid.
- **C16.** `retroterm host:port` adds a board-list entry named after the address; one member may be on two terminals at once.
- **C17.** Backups: `board.db-wal`/`-shm`, `keys/` and `attachments/` exist only sometimes.
- **C18.** `{bbs.files:count(file)}` is not in screen-format.md or expressions.md; what a relative `--folder` is relative to is only in `--help`.
- **C19.** Transfers has no "waiting for the line" state and reopens at each login while old entries remain.

## What worked as described

Setting up; libraries (create with every option, scan, file set, approval with a notice, remove, per-library permissions, hidden libraries); settings (`max_upload_mib`, `video_frames`, attachment limits, `hide_documents`); allowances exact to the byte across two dropped lines, streaming and viewing limits apart, template changes reaching a member who is on; transfers (queue order, both ways at once, resume after a dropped line, an expired session, a killed terminal and a restarted board, a 1.9 GB duplicate refused before a byte, "name (2)"); gallery, viewer and video, with a clear message when GStreamer plugins are missing; Search; mail attachments saved identical on two computers, keys restored by passphrase and by recovery code; backup and restore on another port; and the older parts (joining, guests, two-step, temporary passwords, forums, chat, who is on, paging, private chat, safety numbers, broadcast, F10, retroview).

## Not tested, and why

- Left out on instructions: `stats`, moderation and Waiting for approval, earned credit, `--moderated` and `trusted_uploader` (built after the test binaries).
- `cargo build --release` and the package lists (told not to build).
- Full screen and window raising: no window manager.
- File pickers and drag and drop: paths were typed.
- Sound and the system keyring (`RETROTERM_NO_AUDIO=1`, `RETROTERM_NO_KEYRING=1`), so A3 is confirmed only without a keyring.
- The one-day cleanup of unsent attachments, `access local`, `handles reserve`, forum moderator tools.

## Cleanup

All 19 processes it started were stopped by PID (checked again afterwards: none alive, nothing listening on 28820 to 28829). Everything it made was in the session's scratch folder. No file in the repository changed.
