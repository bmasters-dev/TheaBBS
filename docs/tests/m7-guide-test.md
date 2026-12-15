# End-of-M7 test session (D-46)

Fable 5.2 at max effort worked through `guides/addons.md`, `guides/admin.md`,
`guides/terminal.md` and `guides/conf.md` on 2026-12-14 and the small hours of
2026-12-15, on a private test board of its own (Quokka Cove BBS, 127.0.0.1:28830),
reading no source code beyond the add-on samples and `crates/thea-addon/wit/addon.wit`,
which `addons.md` points an author to. This is its report. Its screenshots and
logs were in a temporary folder and are not kept.

## Summary

I set a board up from nothing with `thea-admin init`, ran it, and worked on it as
a sysop (thea-admin and thea-conf), as three callers in three terminals (Sam the
sysop, Ann, Bob), and as an add-on author. M7's new parts got most of the time:
installing add-ons from a folder and from a `.theaaddon` zip, granting, switching
on and off, settings, removing, replacing with a new version and with one that
asks for more, add-on jobs on the Scheduled jobs page and in `thea-admin job`,
what add-ons write to the activity log, add-ons on screens (`Plugin`, values,
functions in conditions, `Generated`, `Submit`, `{form.error}`), the screen check,
the sample add-ons and the starter's Games corner, trivia with three players at
once, and the poll. I then wrote an add-on of my own from `addons.md` alone (a
guest book: a window with typed input, four values, two functions, a generated
form, a form handler, an event hook and a job) and a second one whose only purpose
is to misbehave, and used it to push at the sandbox: every screen action and item
kind an add-on may draw, 256 KB and 2,000-item limits, deep nesting, broken RON,
flooding of storage, mail, notices and the activity log, hooks that never return,
hooks that panic, and values of the wrong kind. Finally a lighter pass over the
three older guides (login, forums, files and an upload, mail, chat, who is on,
settings, the Sysop menu, thea-conf's pages, backups, a board restart).

Most of M7 holds up, and the sandbox is the strong part. Every forbidden action
in an add-on's window and in its generated items is refused with a plain message
("an add-on's buttons may only use Callback (and Goto, Back, Home with
screens.navigate), not SetFlag"), as are menus, timers, includes, nested
generated items, pictures and sounds, screens over 256 KB, more than 2,000 items
and badly written RON. An add-on that runs forever is stopped in about a third of
a second, in a value, in a window tick, in an event and in a job, with the
activity log saying so and the callers told; the board itself never slowed down.
Capability refusals are right: no `screens.navigate` means no `Goto`, the login
screens and `out_of_time` are refused, credits are capped at 1,000,000 a call and
never go below zero, the last sysop cannot be demoted, and an add-on cannot draw
in the window of a caller who has not opened it. Install checks manifests
thoroughly (26 bad ones refused with reasons). Trivia with three players, one
leaving mid-game, worked exactly as `terminal.md` §15 describes. A board restart
brought all five add-ons back with their grants, settings and notes, and ran the
job that had come due while it was stopped.

The most serious findings: a screen whose condition calls an add-on function that
navigates traps the caller for good and pins the server and the terminal at full
CPU (A1); thea-conf locks up on the Activity log page after a single long log
line, which `thea-admin addon set` will write for you (A2); an add-on granted
`users.flags` can make any member a sysop, with nothing in the grant text saying
so (A3); installing any package whose manifest carries the name of an installed
add-on silently replaces it, keeping the old grant, even from another author
(A4); manifest text with newlines and escape codes is printed raw by `thea-admin`,
so a package can fake the lines a sysop reads before granting (A5); and in
thea-conf the **Grant what it asks** dialog worked once and then stopped opening
for the rest of the run, with the first press granting nothing (A6).

How it was run: Xvfb with no window manager, so every window opened at 0,0 and
overlapped, and all input was synthetic key presses and clicks. Where that could
matter I say so. Nothing outside my own test folder was changed except this file.

## A. Program bugs (most serious first)

**A1. An add-on that navigates from a screen value traps the caller and pins the CPU.**
- Where: board screen with `If(when: "probe.run(\"go p\") != blank", ...)` on the screen `p` itself; the probe sample holds `screens.navigate`.
- Did: put the condition on the screen it sends the caller to, then went to that screen as Sam: 1 of 1.
- Expected: at worst a message. `addons.md` §5 only limits *which* screens an add-on may send callers to.
- Got: the terminal never drew anything again. thea-server and thea-term each sat at 110–130% CPU for the 70 seconds I left it. Nothing in the server log. F2, the footer's **Main menu** button and the Go menu's Alt+Home did nothing. Other callers were still served. The only way out I found was `thea-admin addon off probe` from another window; the caller's screen then came back.
- Note: the add-on is doing something silly, but the board should break the loop (a depth or a per-draw limit) rather than hand a caller a dead terminal. A sysop with the add-on on cannot help that caller from inside the board.

**A2. thea-conf locks up on the Activity log page when one entry is very long, and `addon set` writes such entries.**
- Where: thea-conf, **Activity log**; `thea-admin addon set`.
- Did: (a) On my test board (253 log entries, the longest 100,113 characters) clicked **Activity log**: 3 of 3, in two separate runs of thea-conf. (b) Smallest case, from nothing: `thea-admin init board2`, `thea-admin --config board2 addon set poll question "<100,000 characters>"`, `thea-conf board2`, click **Activity log**: 1 of 1. (c) The same fresh board without that one entry: the page opens at once.
- Expected: the page, as `conf.md` §9 describes ("It works with the board stopped too").
- Got: the sidebar highlight moves to Activity log, the content pane keeps showing whatever page was open, and the process sits at 30–65% CPU. I left it for two and a half minutes; nothing changed. No other page can be opened after that either, so the whole program is lost and has to be killed.
- Note: `thea-admin addon set <add-on> <text setting> <100,000 characters>` is accepted and the whole value is written to the activity log; `addons.md` §8 says an activity line is kept to 500 characters, but that is only for lines add-ons write themselves. Two 2,000-character entries (an add-on refusing to start, and a job's failure message) were also in the log; they did not hang the page on their own but see A10.

**A3. An add-on with `users.flags` can make a member a sysop.**
- Where: the probe sample (`users.flags`), used from a screen condition as Sam.
- Did: `probe.run("flag Ann sysop on")` from a screen: 1 of 1. Also `flag Bob trusted_uploader on` and `flag Bob nosuchflag on` (a flag no template or screen defines): both taken.
- Expected: something narrower. Screens may only set flags "the sysop defined as screen-settable" (`screen-format.md` §11, D-41), and `admin.md` §18 is careful about credits (capped) and screens (login screens refused), so an add-on handing out the board's own powers is out of step.
- Got: "Ann: Probe gave the flag sysop" in the activity log, and Ann's next screen had the **Sysop** menu and the Sysop button. The one guard that is there: taking `sysop` from the only sysop is refused ("that would leave the board with no sysop: make someone else a sysop first").
- Note: what the sysop reads before granting says only "read, set and clear members' flags (users.flags)". It should say that this includes `sysop`, or the capability should refuse `sysop` and unknown flags.

**A4. A package silently replaces another author's add-on that has the same name, and keeps its grant.**
- Where: `thea-admin addon install <folder>`.
- Did: made a folder called `foo` whose `addon.toml` said `name = "hello"`, `version = "0.2.0"`, `author = "Tester"`, with a different wasm, and installed it while the real hello was installed, granted and running: 1 of 1.
- Expected: at least a question, or a refusal: `addons.md` §2 says an add-on lives "in a folder named after the add-on", and nothing warns that the name alone decides what is replaced.
- Got: "Updated Hello from foo 0.2.0 by Tester." The new code was running within a second with the old grant and the old settings and notes, and callers who had the window open kept using it. The folder's name is not looked at. Installing 0.1.0 over 0.2.0 is also accepted without a word ("Updated Hello 0.1.0 by TheaBBS."), though `admin.md` §18 speaks only of "a new version".
- Note: add-ons are not signed, which the guide says plainly; but a sysop who installs a second, innocent-looking package should not silently lose the grant decision they made for the first.

**A5. Manifest text and error text are printed raw, so a package can fake what the sysop reads.**
- Where: `thea-admin addon install`, `thea-admin addon list`.
- Did: `title`, `version`, `author` and `about` each holding newlines and ANSI escape codes; separately an add-on whose `init` refuses with 2,000 characters: 1 of 1 each.
- Expected: one line per field, with control characters shown or dropped.
- Got: the text is printed as it stands. A manifest can therefore add lines of its own to the listing a sysop reads before granting — I made it print "It asks to: nothing at all" and "Fake line: granted: everything" under a real add-on's entry — and can color the output. The 2,000-character refusal is printed in full by `addon list` (the activity log cut the same text at 500).

**A6. thea-conf: Grant what it asks works once per run, and the first press granted nothing.**
- Where: thea-conf, **Add-ons**, a newly installed add-on switched on but not granted.
- Did: pressed **Grant what it asks**, the dialog opened ("Grant rogue what it asks?" with the four capabilities and Cancel/Grant), pressed **Grant**: the dialog closed, the status line did not change, `thea-admin addon list` still said "It asks for ui, users.credits, mail.send, notify, which the sysop has not granted." Pressed the button three more times (once after leaving the page and coming back): nothing happened at all, no dialog. Restarted thea-conf, pressed it once: the dialog came up and **Grant** worked ("Granted rogue what it asks for."). 2 runs, same both times for the second press onwards.
- Expected: `conf.md` §12, "**Grant what it asks** asks you once more, listing everything, then grants it all."
- Got: as above. A sysop who cancels, or whose first press does nothing, has no way to grant from thea-conf without restarting it.

**A7. `addon off` and `addon remove` leave callers' add-on windows open and dead.**
- Where: terminal, any add-on window; `thea-admin addon off|remove`.
- Did: (a) Two callers with the trivia window open, `thea-admin addon off trivia`; looked after 2 and after 10 seconds: 2 of 2. (b) A caller with the Hello window open, `thea-admin addon remove hello`: 1 of 1.
- Expected: `terminal.md` §4: "If the sysop has one switched off, or it stops working, it says 'That is not working just now' and any window it had open closes."
- Got: the window stays, showing the old screen. A click in it gives "That is not working just now. Please try again later." and the window still stays after OK. After `addon on` the stale window is still dead: clicks do nothing at all, no message, and **Play trivia** on the board screen only raises that dead window, so the caller must close it by hand and press the button again. The crash path is right: when an add-on is stopped for running too long, the open window does close and the caller gets "Rogue stopped working. Please try again in a minute."

**A8. An add-on that is off leaves raw `{braces}` on screens, not blank values.**
- Where: any board screen using an add-on's values; the starter's `games` screen on a new board.
- Did: a new board, as `admin.md` §18 describes (trivia and poll installed but off), Games corner on, looked at the games screen: 1 of 1. The same for my own screens after `addon off` and after `addon remove`.
- Expected: `admin.md` §12: "An add-on that is off leaves its values blank and its generated items out."
- Got: the panel reads "Playing now: {trivia.playing}" and "Your points: {trivia.points} · games won: {trivia.wins}". Conditions do go the "else" way, with a warning in the log (`condition "hello.clicks > 2": at character 1: hello.clicks is not known (add-on values come with add-ons)`), and generated items are left out as promised; only the text placeholders show through. This is the first thing a sysop sees on a new board if they switch the games corner on before granting the samples.
- Note: `screen-format.md` §10 says an unknown placeholder "shows as itself and is logged", which is what happens for a removed add-on; for an add-on that is merely off the two guides disagree, and the sysop guide is the kinder rule.

**A9. A changed setting, and a new version, wait for every window to close, with nothing saying so.**
- Where: `thea-admin addon set`, `thea-admin addon install` of a new version; thea-conf's Settings boxes.
- Did: (a) Changed `seconds` while one caller had the trivia window open: the game kept saying "20 seconds each" until the window was closed, then the log showed the restart: 2 of 2. (b) Changed two settings of an add-on with one window open and watched `addon list`: no sign of anything pending; the new settings arrived only when the window closed, minutes later.
- Expected: `admin.md` §18, "A changed setting starts the add-on again with it"; thea-conf says the same ("A running add-on starts again with it") and `addons.md` §9 mentions the wait only for a new version ("once nobody has its window open").
- Got: the wait is real and can be long, and neither program says the change is waiting. `addon list` and `addon show` show the new value as though it were in force.

**A10. One long "Last run" message stretches the whole thea-conf window off the screen.**
- Where: thea-conf, any page, after an add-on job failed with a long message.
- Did: a job whose failure message is 2,000 characters, run once, then started thea-conf: 2 of 2 (and the window came back to 1180 px wide as soon as that add-on was removed).
- Expected: a window that fits the screen.
- Got: the window opens 14,227 pixels wide on a 1400-pixel screen. Every switch, every value and every **Run now** button is off the right edge, on every page, not just Scheduled jobs. Resizing it smaller is refused (GTK keeps the natural width). With no window manager I could only read the right-hand side by moving the window to x = −12,900.

**A11. A job from an older version keeps being scheduled, and fails with the wrong reason.**
- Where: `thea-admin job list`, `job run`, after installing a version whose manifest no longer declares that job.
- Did: hello 0.1.0 with a job `report`, then a 0.2.0 without it: 1 of 1.
- Expected: `admin.md` §17: "Removing the add-on removes its jobs" — the same should hold for a job the add-on no longer has.
- Got: `job list` still shows "hello.report  (hello.report)" (the title is gone, so it falls back to the name) and it stays on the timetable. `job run hello.report` answers "Failed: its add-on is not running." while the add-on is running happily.

**A12. thea-conf's add-on list keeps the pre-grant line after granting.**
- Where: thea-conf, **Add-ons**.
- Did: granted an add-on with the dialog; the status line under it: 1 of 1.
- Expected: "On." or "Waits for you to grant it." as the state now is (`conf.md` §12).
- Got: the status line still read "It asks for ui, users.credits, mail.send, notify, which the sysop has not granted." while the bottom of the window said "Granted rogue what it asks for." and **Grant what it asks** had gone gray. `thea-admin addon list` showed the grant correctly. (This is the M6 finding A14 again, in the new page.)

**A13. `addon list` keeps the "not granted" reason after a grant that is waiting for windows.**
- Where: `thea-admin addon list`.
- Did: installed hello 0.3.0, which asks for more than 0.1.0, while a caller had the window open, then granted: 1 of 1.
- Expected: one state.
- Got: both lines at once — "granted: ui, users.credits, notify" and, under it, "It asks for users.credits, notify, which the sysop has not granted." — until the caller closed the window and 0.3.0 started.

**A14. The new instance's `init` runs before the old one's `shutdown`.**
- Where: server log, on every replace and restart.
- Did: watched the log on an install over a running add-on, and on a setting change: 4 of 4.
- Expected: `addon.wit` says `shutdown` is "called before the add-on is unloaded or replaced".
- Got: the lines come in the other order, for example "the guest book is open" (new) then "the guest book closes" (old), then "started addon=guestbook version=0.2.0". An add-on that tidies up in `shutdown` would do it after its successor has already read the same storage. The log also shows "started" lines without a matching "stopped" on restarts.

**A15. Storage silently loses large keys and values.**
- Where: the always-granted `storage` capability.
- Did: `storage::set` with a 100 KB key, then `get`: nothing comes back. `set` with a 1 MB value, then `get`: nothing. The same with 40 MB: nothing. 600 keys of 64 KB each: all kept. 2 of 2 each.
- Expected: either it is kept or the add-on is told. The WIT gives `set` no result, so the add-on cannot tell.
- Got: the write is dropped with no error and nothing in the server log. An add-on that keeps a game's state would lose it without knowing.
- Note: there is no quota either: one screen draw wrote 600 keys of 64 KB (the board folder grew from 7 MB to 33 MB in about four seconds) and nothing complained. See C10.

**A16. An add-on cannot write notes in `shutdown` when the board stops.**
- Where: server log, `thea-server` stopping.
- Did: stopped the board with add-ons running: 1 of 1 (the hello sample does this by itself).
- Expected: `shutdown` is the add-on's chance to save what it has.
- Got: `WARN thea_server::addons: keeping a note: database: attempted to acquire a connection on a closed pool addon=hello`. The storage is already closed when `shutdown` is called.

**A17. The memory limit is reported as raw wasm text.**
- Where: activity log, and the notice callers get.
- Did: an add-on that allocates until it is stopped: 2 of 2.
- Expected: something like the time limit's message, which is good: "It ran too long and was stopped. It starts again in 30 seconds."
- Got: "Hello: It stopped: error while executing at wasm backtrace:. It starts again in 30 seconds." The sentence has lost its backtrace and never says the add-on ran out of memory.

**A18. Credits: the activity log and the ledger disagree, and no-op changes are logged.**
- Where: `thea-admin activity`, the member's ledger.
- Did: an add-on gave −40 credits to a member whose balance was 15: 1 of 1. Also gave 0 credits: 1 of 1. Also `thea-admin addon grant poll`, which needs nothing: 1 of 1.
- Expected: the log to say what happened.
- Got: the ledger says −15 and the balance is 0, but the activity log says "Ann: -40 credits from Probe: take more than she has". Giving 0 writes "Ann: +0 credits from Probe: nothing". Granting an add-on that asks for nothing answers "The add-on poll needs nothing granted." and still writes a grant line to the activity log. (The first of these is the M6 finding A15/C16 again.)

**A19. A function call in a text placeholder shows raw and nothing reports it.**
- Where: board screens, `{hello.shout(user.handle)}` in `Text`.
- Did: put it on a screen and reloaded: 1 of 1, and the same for my own add-on's functions.
- Expected: either the answer, or a screen problem.
- Got: the caller sees `{hello.shout(user.handle)}`. The board's screen check says nothing, the log says nothing, and thea-conf's Documents and screens page says "checks clean". The same function in a condition works. No guide says functions are for conditions only (`admin.md` §12 lists "its functions as `hello.shout(user.handle)`" right beside the values that do work in text).

**A20. An add-on can send a caller to a screen part.**
- Where: `screens.navigate`, and a form handler's `goto` reply.
- Did: `goto("parts/footer")`, which is an `Include` part of the starter screens, not a screen: 2 of 2 (once through the capability, once through a form reply).
- Expected: the same refusal as the login screens ("not sent to the screen: add-ons may not send callers there") or as a name that does not exist.
- Got: the caller lands on a black screen holding nothing but the footer bar, with no title and no way back except F2 or the Go menu.
- Note: a form handler's `goto` works without `screens.navigate` at all, which the capability table does not lead you to expect; the forbidden-screen guard does apply to it, so this is about `parts/` only.

**A21. An add-on's generated items can swallow the board's own buttons.**
- Where: `Generated(plugin: ..., args: ...)` on a board screen.
- Did: an add-on returned one `Button(rect: (0, 0, 1920, 1080), style: Hotspot, actions: [Callback("covered")])` and some text: 1 of 1.
- Expected: at least a warning. `screen-format.md` §7.1 says the button earlier in the list wins, so items generated above the footer cover it.
- Got: every click anywhere on the screen, the footer's **F2 Main menu** button included, went to the add-on instead. The function keys still worked, so the caller was not trapped, but a caller who uses the mouse is. The item rule stops an add-on from *doing* anything with such a button; it does not stop it from taking the board's clicks.

**A22. A new add-on's jobs cannot be seen or run for about twenty seconds.**
- Where: `thea-admin job list`, `job run`.
- Did: installed, granted and switched on an add-on that declares a job, then asked at once: 2 of 2.
- Expected: `admin.md` §17: add-on jobs appear "once the add-on has run", which it had.
- Got: for about 20 seconds `job list` does not show it and `job run hello.report` answers `there is no job called "hello.report": the jobs are activity-log, …`. After that it appears and runs. Nothing says to wait.

**A23. `ui.show` answers "ok" for a caller with no window, and for sessions that do not exist.**
- Where: the `ui` capability.
- Did: an add-on drew into sessions 1 to 12 every second while only session 1 had a window: 1 of 1, four ticks.
- Expected: the WIT says `show` "says why when the screen is refused"; nothing happens for a caller with no window, which is right, but the add-on should know.
- Got: `Ok` for all twelve, including numbers with no session at all. Nothing appeared in the other caller's terminal (good), and nothing was logged.

**A24. A job's failure message is not shortened.**
- Where: `thea-admin job list`.
- Did: a job that fails with 2,000 characters: 1 of 1.
- Expected: `addons.md` §8: "A job's answer … kept short (300 and 500 characters)."
- Got: a successful answer is cut to 300 characters, as promised; the failure text is printed whole (2,070 characters in the entry). See A10 for what that does to thea-conf.

**A25. Small display errors.**
- The Settings screen with the games corner **off**: the Games panel's text ("… Turn it on any time.") overlaps the red "Games corner: off" line at the terminal's 1280×800. With games on, the text is one line shorter and it reads fine.
- A value whose text holds newlines is drawn with real line breaks and runs over the item below it; a right-to-left override character in a value reverses the rest of the line. Both came from an add-on, which the sysop did not write.
- An add-on's window is always 720×480 whatever `canvas` the add-on gives (I tried 800×520, 640×200, 1×1, 0×0 and 1,000,000×1,000,000); a canvas of 0 or 1 draws nothing at all and the window is simply blank. `addons.md` §6 shows a canvas but never says what it is for.

## B. Guide errors (the program is right, the guide is wrong)

**B1. `terminal.md` §4: "it says 'That is not working just now'".** There are two messages and neither matches: pressing a button for an add-on that is off or missing gives "That is not running on this board just now."; a click inside a window whose add-on has gone gives "That is not working just now. Please try again later."

**B2. `terminal.md` §4: "and any window it had open closes".** Only when the add-on stops working by itself. See A7.

**B3. `admin.md` §12: "An add-on that is off leaves its values blank".** It leaves `{the.placeholder}` on the screen. See A8.

**B4. `admin.md` §18: "A new version replaces the old one when you install it".** Any version replaces any other, older ones included, with no warning; and the name in the manifest, not the folder, decides what is replaced (A4).

**B5. `admin.md` §18: "A changed setting starts the add-on again with it".** Not while anyone has its window open, and nothing says so (A9).

**B6. `admin.md` §3, the `thea-server.toml` listing.** The file `thea-admin init` writes has a `[paths]` key the section does not show: `addons = "addons"`.

**B7. `admin.md` §14, what a backup holds.** "the settings, a snapshot of the database …, the screens, documents, certificates and mail attachments" leaves out the add-ons, which are in it: a backup of my board held `board/addons/<name>/addon.toml` and the `.wasm` of every installed add-on.

**B8. `admin.md` §18: "Events: an add-on can ask to hear what members do".** There is no asking: an add-on that exports the `events` hook is given every event, `events` is not a capability, and nothing in `addon install`, `addon show`, `addon list` or thea-conf tells the sysop that this add-on watches the members. `addons.md` §4 is the honest one ("Only members' own actions make them"): a flag the sysop set with `thea-admin user flag` made no event at all, though §18's list reads as though it would.

**B9. `addons.md` §9: "thea-admin addon install addons/myaddon-folder".** That folder holds `Cargo.toml`, `src/` and `addon.toml`, but not the built `.wasm`, which cargo puts in `target/addons/wasm32-wasip2/release/`. The install fails with "…/guestbook.wasm: No such file or directory (os error 2)" until you copy the wasm next to the manifest. The step the guide is missing is the one everybody will hit first.

**B10. `addons.md` §2: "in a folder named after the add-on".** Nothing checks it (A4).

**B11. `conf.md` §12, the four status lines.** An add-on that is installed, not granted and switched off shows "Off.", not "Waits for you to grant it."; that line appears only once the switch is on.

**B12. The four guides still say "as of milestone M6"** in their opening lines, though they now describe M7's add-ons.

**B13. `addons.md` §7: "A screen asks the add-ons at most 64 things".** True — the 65th and later asks are not made — but the caller is given the `else` branch and the log blames the add-on: `condition "rogue.run(\"long 65\") != blank": rogue.run() has no answer`. Neither the guide nor the message says the screen's budget ran out.

## C. Confusing or missing (suggestions)

**C1. Nothing on a screen is live.** A screen already drawn keeps its add-on values until the caller leaves and comes back: the Games corner said "Playing now: 0" and "Your points: 0" while the same caller was in a game with 39 points, and switching an add-on on, off or removing it changes nothing on screens already shown. The guides never promise live values, but `admin.md` §12's "callers see the new version at once" (of screens) sets the opposite expectation.

**C2. Notices from an add-on are signed "Board".** Trivia's "Ann won a game of trivia with 15 points." and my own add-on's notices all show under the title "Board", so a caller cannot tell which add-on is talking, and a sysop reading a complaint cannot either.

**C3. Manifest fields have no sizes and no shape.** Accepted without a word: a 5,000-character title, a 200,000-character `about`, 3,000 settings, an empty title, author and about (the install then prints "Installed  1 ."), and `version = "not a version at all; rm -rf /"` (any text at all, so "newer" has no meaning — see B4).

**C4. `addon show` leaves things out.** It does not list a choice setting's choices (you learn them from the refusal "ink: one of gold, white, lime"), and it shows a job's time from the manifest, not the one the sysop set with `job at`.

**C5. Install copies the whole package into the board.** `README.md`, `run-me.sh`, a `screens/` folder, dotfiles and sub-folders all landed in `board/addons/<name>/`. Nothing uses them, nothing says they were taken.

**C6. Install errors show the board's temporary path.** A package with no manifest fails with "…/board/addons/.installing-2068/addon.toml: No such file or directory (os error 2)" — the same for a zip holding two add-ons, a nested folder or nothing at all. "This add-on has no addon.toml" would be kinder.

**C7. The 64 MB package limit is nowhere in the guides.** A 600 MB zip is refused with "This add-on is larger than 64 MB.", which is good; `addons.md` §8's limits are about running, not about the package.

**C8. `addons.md` left me guessing, as an author, about:** the `wasm` key in the manifest (undocumented, and needed when the file is not `<name>.wasm`; `wasm = "../x.wasm"` is refused with "name a file in the add-on's folder"); that `Plugin(name, args)` passes `args` to `window.open` (only `Plugin(name: "trivia")` is shown, though the hello sample uses args); the key names `on-input` gets ("Enter", "Backspace", "Space", "ArrowUp", "F8", single letters as capitals — the WIT says "as screens name keys", but `screen-format.md` §7.1 lists a different set and nothing says what arrives when nothing matches); whether a window may hold fields (it may, and a `Password` field in one is accepted — see C13); that functions work only in conditions (A19); that a yes-no setting arrives as "yes"/"no"; that a choice setting needs a `choices` list (it is only in a sample's comment); the `Cargo.toml` an add-on needs (I copied the hello sample's); and the binding paths (`exports::theabbs::addon::…` for hooks, `theabbs::addon::…` for capabilities, with `users.read` becoming `users-read`), which I could only learn by reading the samples and the WIT.

**C9. `docs/addons.md`, which `addons.md` does not link but shares a name with, describes a different design** (the SDK generating the world from `addon.toml`, screens and assets inside the package). An author who finds it will write the wrong thing.

**C10. No budget for anything an add-on does in one call.** In a single screen draw an add-on sent 30 letters to one member, showed 40 notices to everyone (the terminal stacks the last four), wrote 40 activity lines and 200 server-log lines, gave 300 credits in three goes, and wrote 26 MB of storage. Each one is inside the rules as written; together they are a way to fill a disk or a mailbox.

**C11. Removing an add-on does not re-check the screens.** Screens naming it keep "checks clean" until something else changes; the problems ("add-on \"rogue\" does not exist on this board", "{rogue.n}: no add-on called rogue is installed") appear as soon as any screen file is touched or the board restarts, and thea-conf's page shows them right away because it checks when you open it.

**C12. The member is not told about credits an add-on gives.** `addons.md` §5 promises "a reason the member sees"; the ledger does show it, but no notice reached the member while she was on, and trivia's own announcement is the only thing a winner sees.

**C13. A `Password` field in an add-on's window or generated items is accepted, and the add-on is handed what is typed.** I drew a window headed like a session that had expired, with a `Password` field and a **Log in** button, typed into it, and the add-on's form handler was given `[("line", "Sam"), ("password", "hunter2")]` in plain text (the board's own rule is that `Password` values are "never shown, stored in `form.*` or logged" — they are, however, passed to the handler, and an add-on is a handler). The windows are titled with the add-on's name, which helps a careful caller; refusing `Password` in add-on items would help more.

**C14. The install text does not fit a new version.** Installing 0.3.0 of an add-on that is already granted still ends with "Nothing runs until you grant it: thea-admin addon grant hello" — right only if it asks for more than before.

**C15. thea-conf says "A running add-on starts again with it" after a settings change** even when the add-on is switched off.

**C16. `addon set` takes numbers no add-on can use.** `seconds 9999` (the add-on's own limit is 60) and `prize -50` are accepted and kept; the add-on clamps them silently and `addon show` goes on showing 9999. Out-of-range numbers are refused for the kinds that have a range in the manifest only — `addon.toml` has no `min`/`max`, so there is nothing for the board to check against; that could be worth adding.

## D. Not tried, and why

**D1. Every file chooser.** The session's rules forbade opening a GTK file chooser (it can hang the virtual display), so **Choose a file…** on thea-conf's Add-ons page and **Choose…**/**Attach…** in Send a file and in mail were never clicked. Paths were typed into the boxes beside them instead, and that worked for installing an add-on and for an upload.

**D2. The add-on host's tests** (`crates/thea-addon/tests/`), which `addons.md` §9 recommends to authors: reading source outside the guides was not allowed this session, so I cannot say whether they are the quickest way to try a game's rules.

**D3. A real keyboard, a window manager, sound and the keyring.** All input was synthetic on Xvfb, windows opened at 0,0 and overlapped, and the terminals ran with the keyring and audio switched off.

**D4. Guests.** The board takes no guest callers (the starter default), so an add-on's view of a caller with no member — my own add-on refuses its "members" window to one — was only tested from the member side.

**D5. An older terminal.** `terminal.md` §4 says add-on windows "need this version of the terminal or later; an older one is told to update"; I had only the one build.

**D6. Restoring a backup.** I made one and read its contents (B7) but did not restore it; restore needs the board stopped and was covered at the end of M6.

**D7. thea-view.** `admin.md` §12 recommends it for checking screens; I used the board's own check and thea-conf's Documents and screens page instead.

**D8. The internet.** Everything ran on 127.0.0.1; the board's own `listen` was moved to port 28830 for this session.

## Which M6 findings I saw again

- **A1 (terminal crashes when Upload is clicked with the mouse): not seen.** Clicking **Upload a file** opened Send a file, and an upload by typed path went through.
- **A2 (terminal dies after the forum window is closed with the pointer over the dropdown): not seen** in one try with the pointer on the dropdown.
- **A3 (board-screen fields drop punctuation): not seen.** "Hello, chat! It works: yes?" and a full file path with `/` and `.` arrived whole.
- **A14 (thea-conf pages show old values): still happens**, now on the Add-ons page after a grant (A12 above).
- **A15 / C16 (changes missing from the activity log; a take beyond the balance logs the amount asked for): partly fixed, partly still there.** `thea-admin user flag` is logged now ("gave the flag games to Bob (by the sysop, with thea-admin)"); the credits mismatch still happens through an add-on (A18 above).
- **A24 (a changed timetable shows a "Next run" in the past): still happens.** After the board was restarted, `job list` showed "next 2026-12-14 21:38 MST" for a job whose time had passed while the board was stopped; it then ran at once, which is what `admin.md` §17 promises, so only the display is wrong.
- **C22 (`thea-server` given the board folder fails): fixed.** `thea-server <board folder>` is what I used all session.
- The other M6 findings were not re-checked; this session's lighter pass covered logging in, forums, files and an upload, mail, chat, who is on, the Settings screen, the Sysop menu and thea-conf's pages, and nothing else from the M6 list turned up on the way.
