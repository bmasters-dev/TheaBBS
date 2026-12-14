# RetroBBS M3 work plan: who you are

Status: accepted 2026-12-13; **done 2026-12-13** (3.1 to 3.8). Follows `roadmap.md` (M3) and builds on
M2 (`plan-m2.md`). Specs: `expressions.md`, `accounts.md` §1 to §4,
`data-model.md` §3.2 to §3.6.

**M3 is done when**, on this machine with `retroterm` against `retrobbsd`:
a new user joins a board in `approval` mode and sees the restricted menu;
the sysop approves them with `retrobbs-admin` and, while they are still
online, their menu opens up; a button on a screen sets a flag and the
screen changes; the user turns on two-step login with the QR code and
logs in again with a code; a template applied by the sysop changes what
they see. Screenshots go to the sysop.

Not in M3: allowances that actually count time and downloads, credits and
purchases (M6); forums, mail and chat (M4); the sysop windows (M6). The
tables for allowances arrive now, so templates are complete, but nothing
enforces them yet.

## 3.1 `retrobbs-expr`: the expression language (done)

- A new crate, no I/O: lexer, parser to a syntax tree, type checker, and
  evaluator, exactly as `expressions.md` §2 (grammar, keywords, reserved
  first names, bare names are flags, text compares ignore case, `blank`).
- Types: boolean, integer, text, date-time, duration, list. Built-in
  names have fixed types from a table (`expressions.md` §3), so
  `user.handle > 5` is an error when the screen is **loaded**. Unknown
  names are an error too, except bare names (flags) and `<addon>.<name>`
  (checked against add-on manifests from M7; until then an error).
- Functions from §2.2, except `has_flag` and `online` (they need the
  database; the evaluator asks the caller for them through a trait, and
  the server answers).
- Limits: 2,000 characters, nesting depth 64, no loops, no side effects.
  A comparison that fails at run time is `false` and is logged.
- Placeholder formats (`expressions.md` §4): `date`, `relative`,
  `thousands`, `upper`, `lower`, and a new one for counts, so the login
  screen stops saying "1 members" (`ISSUES.md` #25): proposed
  `{bbs.users:count(member)}` → "1 member", "3 members" (question Q1).
- Fuzz-style tests: random input never panics; parse → print → parse is
  stable.
- **Done when**: every example in `expressions.md` §1 parses, type-checks
  and evaluates against a test table; the §4 conversion examples parse.

## 3.2 Conditions in screens (done)

- `retrobbs-screen`'s checker type-checks every `If(when: …)` in items,
  menus and actions, with the location of the mistake
  (`items[4].when: 'user.handle' is text, cannot compare with 5`).
- The resolver evaluates conditions with `retrobbs-expr` instead of the M2
  stand-ins.
- `retroview`: the Conditions panel lists the **names** a screen uses:
  a tick box for each flag and boolean, and an editable sample value for
  the rest (this also covers `ISSUES.md` #18), with sensible sample
  defaults (`user.handle` = "Ann", `bbs.name` = "Castle BBS").
- **Done when**: the starter board checks clean with real type checking,
  and a deliberately wrong condition is reported with its place.

## 3.3 The server's facts (done)

- Every name in `expressions.md` §3 that M3 can know: `user.*` (identity,
  history, `age`, `expires_at`, `days_left`, `template`, `flags`,
  `field.<key>`), `session.*` (`newuser`, `guest`, `local`, `expired`,
  `adult`, `minutes_on`, `address` for sysops), `client.*` including
  `current` (`ISSUES.md` #23), `bbs.*`, `time.*` and `date.*`, `form.*`.
  Allowance and credit names exist with "unlimited" and 0 until M6.
- Time zones (`ISSUES.md` #21): a board setting `board.time_zone` (IANA
  name, default the server's), a user's own `time_zone` overriding it;
  `jiff` for the conversions.
- **Done when**: a test screen showing every name resolves for a test
  user with no unknown placeholders.

## 3.4 Flags and templates (done)

- Migration `0002`: `flag_definitions`, `template_flags`,
  `template_allowances`, `user_allowances`, `user_fields`, and the
  remaining `users` columns of `data-model.md` §3.2.
- Flags as `accounts.md` §3: name rules, case-insensitive. A user's flags
  are their template's plus their own.
- Screen actions `SetFlag`, `ClearFlag`, `ToggleFlag` change the caller's
  own flags. Which flags a screen may set is limited: a flag defined
  with `screen_settable` in `flag_definitions` (so a screen cannot hand
  out `sysop`). Question Q2.
- `ApplyTemplate` (Absolute and Minimum, `data-model.md` §3.4).
- Changes reach a caller who is online at once: their screen is resolved
  again (the same way live reload works).
- Starter templates made by `init`: `new user`, `restricted` (for
  approval mode), `guest`.
- `retrobbs-admin`: `user flag <handle> +name -name`, `user template
  <handle> <template> [--minimum]`, `template list | show | create`,
  `flag list | define`.
- **Done when**: tests for both ways of applying a template, and a call
  test where the sysop's change reaches an online caller's screen.

## 3.5 Joining (done)

- Join modes (D-17): `open`, `approval`, `invite`, `closed`, a board
  setting, visible to screens as `bbs.join_mode` (`ISSUES.md` #17).
- `approval`: the new account gets the `restricted` template;
  `retrobbs-admin user approve <handle>` applies the new-user template.
- `invite`: codes made with `retrobbs-admin invite create [--uses n]
  [--days n]`, stored hashed, single- or multi-use, with an expiry.
- Reserved handles become a board setting (default list as now).
- Guest logins, if the board enables them: no password, the `guest`
  template, several at once.
- Starter `newuser` screen: the invite field only in `invite` mode, a
  closed-board message in `closed` mode, the house rules shown on the
  screen itself (documents come with M4).
- **Done when**: call tests for each join mode and for guests.

## 3.6 Two-step login (done)

- TOTP (RFC 6238: 6 digits, 30 seconds, one step either side allowed),
  each code usable once.
- The secret is stored encrypted (`data-model.md` §3.2), with a key in a
  file beside the settings (`tls/` style, owner-only; `/etc/retrobbs/`
  for the system board in M8).
- `totp_setup` screen: a QR code drawn by the server as an image asset
  (`Generated(plugin: "totp_qr")` becomes a built-in generator,
  `ISSUES.md` #16), the secret as text for typing in, one code to confirm.
- `totp` screen after the password. A remember-me token issued after a
  two-step login is a trusted device and skips the code (D-34).
- `require_two_step` (`none`, `sysops`, `everyone`): a user who must have
  it is sent to `totp_setup` and can reach nothing else until done.
- Failed codes count toward the login limits.
- `retrobbs-admin user two-step <handle> off` for a lost phone.
- **Done when**: call tests for setup, login with a code, a wrong code, a
  reused code, a trusted device, and the compulsory flow.

## 3.7 Permissions (done)

- The `permissions` table and evaluation (`data-model.md` §3.6): most
  specific scope wins; area permissions open by default except `replace`
  and `delete_any`; every `admin.*` power defaults to `sysop`.
- M3 uses them only for the sysop's own screens; forums and files use
  them from M4 and M5.
- **Done when**: the test from `data-model.md` §3.6: a fresh board grants
  no admin power to a caller without the `sysop` flag.

## 3.8 Starter board and the end of M3 (done)

**Checked 2026-12-13** with `retroterm` against `retrobbsd` (release
builds) under Xvfb, on a throwaway board in approval mode: Pat joined and
saw Files, Mail and Chat closed; `retrobbs-admin user approve Pat` opened
them while Pat was on; Settings turned the `games` flag on and both the
settings screen and the main menu changed; two-step set-up showed a QR
code that a decoder read back from the screenshot, and its code turned
two-step on; after logging off, the password led to the code screen and
the next code logged Pat in; `retrobbs-admin user template Pat
restricted` changed the Files screen's allowance from ∞ to 0 while Pat
was on it. Screenshots were sent to the sysop. One fault found and fixed:
a message sent just before a new screen was lost with the old screen.

- The starter screens use the new pieces: counts with the new format,
  the join modes, a "games" flag toggled from a settings screen as the
  flag example, a restricted main menu for unapproved users.
- The "Go" menu clash (`ISSUES.md` #24), decided before this step
  (question Q3).
- The M3 "done when" check above, under Xvfb, with screenshots.

## Questions, asked one at a time when their step comes

- **Q1** (3.1): the count format's spelling. Recommendation
  `{bbs.users:count(member)}`, with an optional irregular plural
  `count(person, people)`.
- **Q2** (3.4): may screens set any flag, or only flags the sysop marks as
  screen-settable? Recommendation: only marked ones, so a screen mistake
  cannot grant `sysop` or other powers.
- **Q3** (3.8): the two "Go" menus (#24). Recommendation: rename the
  starter's menu to "Board", and keep the terminal's Go menu as
  `terminal.md` describes it.

## Order

3.1 and 3.2 first (everything else needs expressions), then 3.3, 3.4, 3.5,
3.6, 3.7, and 3.8 last. Each step is committed on its own with
`scripts/check.sh` passing.
