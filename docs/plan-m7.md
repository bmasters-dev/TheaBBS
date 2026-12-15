# TheaBBS M7 work plan: add-ons

Status: **agreed** 2026-12-14, every question answered by the sysop (D-80). Follows `roadmap.md`
(M7) and builds on M6 (`plan-m6.md`). Specs: `addons.md`, D-23 (WebAssembly
components run by Wasmtime), D-35 (screen items cross as RON text),
`screen-format.md` §9.2 and §11 (`Plugin`, `Generated`, `Callback`,
`Submit`), `expressions.md` §2 (reserved names).

**M7 is done when**, on this machine: the sysop installs the sample game
from `thea-conf`, reads the list of what it may do and grants it; two
callers open it from a screen and play together in its window, each
seeing the other's moves at once; the winner's credits go up. The sample
form handler takes a form from a screen and its result shows on another
screen through a value and a generated list. A new version of the game
dropped into the board's `addons` folder is picked up without a restart,
and one that asks for more than was granted waits for the sysop.
Screenshots go to the sysop.

Not in M7 (Q3): upload checks, mail filters, file viewers, outgoing HTTP,
the forum and file capabilities, SDKs for languages other than Rust, and
the door-game bridge (D-21).

## Questions for the sysop

Asked one at a time; the sysop took each recommendation (D-80).

- **Q1. The sample game.** **Answer: (a), trivia.** (a) **Trivia for everyone on at once**: one
  question at a time to every player, a timer, scores, credits for the
  winner; (b) a **card game** for 2 to 4 (a shedding game, on the board's
  card items); (c) **four in a row** for two. *Recommended: (a)*: it
  uses the most of what add-ons can do (shared state, timer ticks,
  storage, credits), and the questions are written for TheaBBS. A card
  game can follow as a second sample.
- **Q2. The sample form handler.** **Answer: (a), a poll.** (a) **A poll**: the sysop sets the
  question and answers in the add-on's settings, members vote through a
  form, the results show as bars (`Generated`) and `poll.voted` works in
  conditions; (b) a **suggestion box** that mails the sysop; (c) a
  **guestbook** shown on a screen. *Recommended: (a)*: it covers forms,
  settings, values, generated items and storage in one small add-on.
- **Q3. Which hooks in M7.** **Answer: as recommended.** *Recommended*: windows with shared state,
  values and functions, generated items, form handlers, events and
  scheduled jobs; with the capabilities `storage`, `log`, `clock`, `ui`,
  `users.read`, `users.flags`, `users.credits`, `mail.send`, `notify` and
  `screens.navigate`. Upload checks, mail filters, viewers, `http`,
  `forums.*`, `files.*` and `users.allowances` wait for a later milestone,
  where a real add-on needs them.
- **Q4. Installing.** **Answer: as recommended.** *Recommended*: an add-on is a folder or a
  `.theaaddon` file (a zip of the folder), installed from `thea-conf`'s
  new **Add-ons** page or `thea-admin addon install`. Installing shows
  what it asks to do, in words, and nothing runs until the sysop grants
  it. No signatures in M7: the sandbox and the grant are the protection.

## 7.0 Foundations

- **`thea-addon`** (new crate, the host): a Wasmtime engine with limits
  for each call (memory, and fuel so a runaway loop stops), the WIT
  interface `theabbs:addon@1.0.0` in `wit/`, `addon.toml` read and
  checked, and a component loaded only if every interface it imports is
  a granted capability (`addons.md` §4.1).
- **`thea-addon-sdk`** (new crate, for add-on authors): the bindings, a
  macro to declare an add-on, and helpers to build screen items. Add-ons
  build for `wasm32-wasip2`, added to `rust-toolchain.toml`.
- A tiny test add-on (`addons/hello`), built by the tests, proves the
  round trip: load, call, refuse an ungranted import, stop a loop.
- **Done when**: the host's tests load `hello`, call it, and refuse it
  when a capability is not granted.
- **Done** (2026-12-14): `crates/thea-addon` (Wasmtime 51) with the
  interface in `wit/addon.wit`: the capabilities `log`, `clock`,
  `storage`, `ui`, `users-read`, `users-flags`, `users-credits`,
  `mail-send`, `notify`, `screens-navigate` and the hooks `lifecycle`,
  `window`, `values`, `generator`, `form-handler`, `events`, `scheduled`,
  each linked only when granted and found by its exports. The board's
  side of the capabilities is a trait (`Services`); what an add-on asks
  the board to do for callers comes back as `Out`. The add-ons workspace
  is `addons/` (the SDK and `hello`), and `scripts/check.sh` formats and
  lints it. The tests (`crates/thea-addon/tests/hello.rs`) cover drawing,
  notes, settings, a refusal the add-on makes, an ungranted capability,
  a manifest that hides one, a loop stopped by fuel and memory stopped
  at 64 MB.

  **Notes**: WASI is linked because Rust's standard library imports it,
  but with no files, network, environment or arguments, and output going
  nowhere. Names in the interface may not repeat a type's (`by-id`,
  `on-input`, `happened`). Generated bindings use `unsafe`, so the
  add-ons workspace does not forbid it: an add-on can reach nothing
  outside its sandbox.

## 7.1 Installing, granting, reloading

- The board's `addons/` folder, one folder per add-on; a migration for
  what the board knows of each (version, granted capabilities, on or
  off, settings) and the add-ons' own storage.
- `thea-admin addon list|install|grant|on|off|remove|settings`; a
  `thea-conf` **Add-ons** page with the same.
- **Hot reload**: a changed add-on is loaded when its current users have
  left it; one that asks for a capability not granted waits for the
  sysop, and the old one keeps running.
- **Done when**: a call test installs, grants, reloads and refuses as
  above.
- **Done** (2026-12-14): migration 0028 (`addons`, `addon_settings`,
  `addon_notes`, `addon_member_notes`), `thea_server::addons` (install
  from a folder or a `.theaaddon` zip, checked by loading it; grant;
  settings; remove; the runtime with one thread per add-on, reconciled
  every second), `thea-admin addon …` and the `thea-conf` **Add-ons**
  page, the guides' sections (sysop §18, conf §12). The call test is
  `crates/thea-server/tests/addons.rs`.

  **Notes**: granting is all or nothing: a manifest asking for more
  than is granted keeps the add-on from loading, used yet or not, so a
  new version asking more waits. An add-on that ran too long or ran out
  of memory is started again after 30 seconds. A changed setting starts
  the add-on again. The activity log has a new kind, `addon`.

## 7.2 Windows and shared state

- `Plugin(name, args)` opens an `AddOn` slot in the terminal: a window
  drawn with screen items. One instance of each add-on serves every
  caller, so multi-user games need nothing special.
- Items cross as RON (D-35), checked by the screen parser and the add-on
  item rule (`Callback`, and `Goto`, `Back`, `Home` only with
  `screens.navigate`). Clicks, keys and timer ticks go back to the
  add-on.
- **Done when**: two test callers open one add-on and see each other's
  moves.
- **Done** (2026-12-14): protocol 1.1; the `AddOn` window in the
  session (`thea-server/src/session/addon.rs`) and in the terminal (a
  screen area of its own); `ui.show` takes a whole screen, checked by
  `thea_addon::items`; what an add-on asks for callers travels as a live
  event (`Live::AddOn`), notices as notices; `tick` once a second while
  any window is open. `hello` now shows every click in every open
  window. The call test is `two_callers_share_an_addon_window` in
  `crates/thea-server/tests/calls.rs`.

  **Notes**: an add-on's session number is the caller's node. The
  window's screen is resolved for each caller, so `{user.handle}` and
  `If` work in it. Menus, timers, includes, generated items, pictures
  and sounds are refused in add-on windows for now. An add-on that stops
  working closes its windows and tells the callers; it starts again
  after 30 seconds as before. Pictures in add-on windows wait for a
  later step (they need the add-on's own files served as assets).

## 7.3 Values, generated items, forms

- `{<addon>.<name>}` and add-on functions in expressions, typed by the
  manifest and checked when screens load.
- `Generated(plugin: ..., args: ...)` and `Submit(to: "<addon>")`.
- **Done** (2026-12-14): `[values]` and `[functions]` in `addon.toml`
  (`thea_addon::Declared`, `Function`); `thea_expr::Declared` as the
  schema for checking and deciding; `thea_screen::uses` lists what a
  screen uses, and the session asks the add-ons for it before resolving
  (`addon_facts`), so resolving never waits; generated items checked
  and their callbacks tagged `<add-on>/<name>`; add-on form handlers;
  the board's screen check knows installed add-ons. `hello` gained all
  four. The call test is `addon_values_generated_items_and_forms`.

  **Notes**: a screen asks at most 64 things of add-ons; past that the
  rest are blank. Conditions in actions (`If` in a button's actions) are
  asked for when the button is pressed.

## 7.4 Events and scheduled jobs

- Events (login, logoff, new member, upload, download, post, mail, flag
  change, chat, credit) for add-ons that ask for them.
- Add-on jobs in the scheduler, on the Scheduled jobs page with the
  board's own.
- **Done** (2026-12-14): the `events` variant gained upload, download,
  post, mail and chat; the session tells the add-ons (`happened`) after
  login, joining, a post, an upload in (or approved), a download, each
  letter's recipient, a chat line, a flag change, credits spent, and
  logoff. `Runtime::event` queues to every running add-on with the hook
  and finishes off the session's task. `[jobs.<name>]` in `addon.toml`
  (title, about, `when`); the scheduler (`addon_tick`, every 30 seconds)
  makes their rows (`<add-on>.<job>`), runs them when due and logs them
  as "<title>: <job>: <what it said>". Migration 0029 adds `jobs.asked`:
  `thea-conf` and `thea-admin job run` ask the running board
  (`scheduler::ask`); `scheduler::described` lists the board's jobs and
  the add-ons' for both. `hello` hears events (`{hello.seen}`,
  `{hello.logins}`) and has a `report` job. Tests: `events_and_jobs` in
  `tests/addons.rs`; the login and logoff part of
  `addon_values_generated_items_and_forms`.

  **Notes**: an event comes only from a member's own action, never from
  an add-on's (so add-ons can't set each other off), and says nothing of
  what a letter or chat line holds. A dropped line is held for resuming,
  so logoff comes when the caller is really gone. Events are not sent
  in order across add-ons, and one that is slow to answer delays only
  itself.

## 7.5 The capabilities

- The host functions of Q3, each checked once at load (imports) and
  written to the activity log where they change something.
- **Done** (2026-12-14): most of the board's side came with 7.1
  (`BoardServices`); this step went through each one against a running
  board with a new test add-on, `addons/probe`, which imports every
  capability and runs one command at a time through a function. Found
  and fixed: an add-on's `goto` was dropped unless the caller had its
  window open, and could have sent a caller to the login screen (which
  ends a logged-in call as hostile) or to `out_of_time`; now it goes
  only for callers logged in with time left, never to those screens or
  one that is missing, and is otherwise only logged. Credits are capped
  at 1,000,000 a call (the ledger's sum could have overflowed), and
  letters an add-on sends are in the activity log with their subject.
  The call test is `addons_reach_the_board_through_their_capabilities`.

  **Notes**: there is no limit on how many notices or letters an add-on
  sends; the activity log shows the letters, and an add-on that spams
  is switched off. A limit can come if one is needed.

## 7.6 The samples

- The sample game (Q1) and the sample form handler (Q2), in `addons/`,
  installed on the starter board but off until granted.
- A guide for add-on authors: `guides/addons.md`.
- **Done** (2026-12-14): `addons/trivia` (a window shared by every
  player, questions written for TheaBBS, `tick` for the clock, points
  and wins kept for each member, credits to the winner of a game with
  two players or more, a notice to everyone) and `addons/poll` (question
  and answers in its settings, a form it generates, bars for results,
  `poll.voted`). `scripts/build-addons.sh` builds them into
  `starter/addons/` (not in git); `thea-admin init` installs what it
  finds there, off; `scripts/release.sh` ships them. The starter's
  games corner flag now shows a **Games corner** button on the main
  menu, to a new `games` screen with both. `guides/addons.md` is the
  authors' guide (on the wiki as Add-on-Guide). Host tests in
  `crates/thea-addon/tests/samples.rs`; call tests
  `two_members_play_a_game_of_trivia` and `a_member_votes_in_the_poll`.

  **Changed on the way**: generated items may send a form to the add-on
  that made them (the item rule had no way for the poll to make its own
  form). A form handler's `goto` and a window's `Goto` button now go
  through the same check as `screens.navigate` (7.5), and a form
  handler's `say` shows the screen again first, so what the add-on made
  for it is up to date.

## 7.7 The guides and the test session

- The terminal, sysop and `thea-conf` guides brought up to date, then a
  test session from them (D-46), its findings fixed before 0.7.0.
- **Done** 2026-12-15. The session (`docs/tests/m7-guide-test.md`) found
  25 program bugs, 13 guide errors and 16 confusing spots, filed as
  issues #84 to #102 and fixed in three batches: add-on safety (moves,
  flags, replacing, manifests, password fields), add-ons on the board
  (windows, values, waiting changes, start and stop order, storage and
  limits, credits), and the guides (with `events` made a capability and
  `min`/`max` for number settings). One finding (A6, thea-conf's Grant
  dialog) did not reproduce.

## 7.8 Before 0.7.0: modern words and the walled garden

- The D-83 sweep (the new words everywhere, code included; old names kept
  as aliases), after the 7.7 test session.
- The walled garden (D-84): `board.walled_garden`; while on, joining reads
  as closed and guests as off; a switch in `thea-conf` and in `thea-admin`;
  the activity log; tests that a join attempt and a guest sign-in are
  refused while it is on and work again once it is off.
  **Done** (#103, #104): the sweep in six layers, then the switch
  (`thea_server::join::walled_garden`, `joining_now`, `guests_now`).
