# TheaBBS expression language (draft)

Status: draft, 2026-12-13, revised after review. Used by screen conditions (`If(when: …)`), permissions, chat room access and scheduled job conditions. Placeholders (`{…}` in text) use the same value names.

## 1. Examples

```
admin
flag.games and not session.local
user.visits > 50 or user.age >= 21
date.weekday in ["sat", "sun"] and time.hour >= 18
user.username == "Zephyr"                      // text compares ignore case
user.balance >= 500                          // credits are whole points
user.expires_at != blank and user.expires_at < date.today + days(7)
"vip" in user.flags or user.left.download_files.day > 0
trivia.score(user.username) > 100              // a function an add-on provides
```

## 2. Grammar

```
expr       = or
or         = and ("or" and)*
and        = not ("and" not)*
not        = "not" not | compare
compare    = sum (("==" | "!=" | "<" | "<=" | ">" | ">=" | "in" | "not" "in") sum)?
sum        = term (("+" | "-") term)*
term       = "(" expr ")" | literal | list | call | name
call       = name "(" (expr ("," expr)*)? ")"
name       = ident ("." ident)*
ident      = letter (letter | digit | "_")*
literal    = integer | string | "true" | "false" | "blank"
list       = "[" (expr ("," expr)*)? "]"
```

- `and` binds tighter than `or`; parentheses as usual.
- **Keywords** `and`, `or`, `not`, `in`, `true`, `false` and `blank` cannot be flag names.
- **Reserved first names**: `user`, `session`, `client`, `bbs`, `time`, `date`, `form` and `flag`, the function names in this document, and the keywords. Add-ons cannot take these names (`addons.md` §5).
- A **bare name** (no dot, no brackets) is a **flag**: true if the member holds it. `flag.<name>` says the same thing explicitly.
- A **dotted name** is a value (section 3). A name followed by brackets is a function call; add-on functions are dotted (`trivia.score(…)`).
- Identifiers use ASCII letters, digits and `_`. That matches the rule for flag names (`accounts.md` §3), so every flag can be written bare.
- Strings use double quotes. Comparisons of text ignore case.
- `blank` is "no value": an unlimited allowance, no expiry date, an empty field. `blank` is not zero.

### 2.1 Types and checking

- Types: boolean, integer, text, date-time, duration, list.
- Built-in names have fixed types, so a mismatch such as `user.username > 5` is an error when the screen or permission is **loaded**, not when it runs. Mistakes show up when the admin saves the file.
- **Add-on values and functions** declare their types in the add-on's manifest, so they are checked at load time too.
- **`form.*` values** are typed by the `Field` that produced them where the server can tell (the form was submitted from a known screen); otherwise they are text. A comparison that fails at run time evaluates to `false` and is logged for the admin.
- Evaluation cannot loop and has no side effects. Expressions longer than 2,000 characters are rejected.

### 2.2 Functions

`date("2027-01-31")`, `days(n)`, `hours(n)`, `minutes(n)`, `len(list)`, `lower(text)`, `contains(text, part)`, `starts_with(text, part)`, `has_flag(username, flag)` (another user), `online(username)`. Add-ons add functions under their own name: `trivia.score(username)`.

## 3. Names

### 3.1 The member: `user.*`

| Name | Type | Meaning |
|---|---|---|
| `user.id`, `user.username`, `user.real_name` | | identity |
| `user.approved` | boolean | false while a new account waits for the admin's approval (join mode `approval`) |
| `user.two_step` | boolean | two-step sign-in is on for this account |
| `user.visits`, `user.created_at`, `user.first_visit_at`, `user.last_visit_at` | | history |
| `user.age` | integer | from the birth date; `blank` if unknown |
| `user.expires_at`, `user.days_left` | | expiry, and days until it |
| `user.language`, `user.template` | text | |
| `user.balance` | integer | credits (points) |
| `user.uploads`, `user.upload_bytes`, `user.downloads`, `user.download_bytes` | integer | lifetime counters |
| `user.flags` | list | the member's flags |
| `user.allow.<resource>.<period>` | integer | the allowance; `blank` = unlimited |
| `user.left.<resource>.<period>` | integer | what is left in that period |
| `user.left.<resource>` | integer | what is left now: the smallest of all periods |
| `user.ratio.bytes`, `user.ratio.files` | integer | the download ratio, N to 1 (D-72); `blank` = no ratio |
| `user.left.ratio_bytes`, `user.left.ratio_files` | integer | what the ratio leaves: the free start plus N per approved upload, less everything downloaded; `user.left.download_bytes` and `_files` already count it |
| `user.new.mail`, `user.new.files`, `user.new.messages` | integer | counts since the last call |
| `user.field.<key>` | text | a profile field the admin defined (`accounts.md` §2), as the member filled it in; blank if not. Dates read `YYYY-MM-DD`, yes or no `yes`/`no` |
| `user.location`, `user.about` | text | where the member is and their line about themselves (#77), set on the Settings screen; Search finds members by them |
| `user.remembered` | integer | how many computers remember this member's sign-in |
| `user.remembered.list` | text | those computers, one per line, newest first: "thea-term 0.6.0 on Linux, last here December 14, 2026" (at most six) |
| `user.may.admin.<power>` | boolean | the member holds that admin power (`accounts.md` §4.2): `users`, `files`, `forums`, `screens`, `settings`, `chat` or `monitor` |

`<resource>` is `minutes`, `download_bytes`, `download_files`, `stream_bytes` (bytes of video watched in the viewer), `music_bytes` (bytes of music played, D-103) or `view_files` (pictures opened in the viewer); `<period>` is `call`, `day`, `week`, `month` or `ever`. Example: `user.left.minutes` is the time the member has left right now.

### 3.2 The session: `session.*`

| Name | True when |
|---|---|
| `session.new_member` | first session of a new account |
| `session.guest` | signed in as a guest |
| `session.local` | connected from the server machine itself |
| `session.expired` | account past its expiry date |
| `session.adult` | age at or over the board's adult age |
| `session.out_of_time` | time allowance used up |
| `session.new_mail` | unread mail waiting |
| `session.remembered` | this computer remembers the sign-in (it holds a remember-me token) |
| `session.connection` | connection number (integer) |
| `session.minutes_on` | minutes into this session (integer) |
| `session.time_left` | the time left in words, for a footer: "45 min left", or "no time limit" |
| `session.address` | the member's IP address (text); blank unless the member holds `admin.monitor` |

### 3.3 The terminal: `client.*`

`client.current` (terminal at or above the board's minimum version), `client.version`, `client.os`, `client.window_width`, `client.window_height` (kept up to date as the window is resized; `protocol.md` §7).

There are no line-speed or Member ID facts; they have no meaning on the Internet.

### 3.4 The board and the clock

- `bbs.*`: `name`, `admin` (the admin's username), `users`, `online`, `visits_today`, `files`, `messages`, `admin_available` (inside chat-request hours, and a member holding `admin.chat` is on and not on "do not disturb"), `join_mode` (`"open"`, `"approval"`, `"invite"` or `"closed"`), `guests` (the board takes guests), `hide_locked` (the admin wants things a member may not use yet hidden rather than grayed out; `thea-admin locked`).
- `time.*` and `date.*` in the **member's** time zone: `time.now`, `time.hour`, `time.minute`, `date.today`, `date.weekday` (`"mon"`…`"sun"`), `date.day`, `date.month`, `date.year`.

### 3.5 Forms and add-ons

`form.<field>` (values of the form just submitted; never password fields) and `<addon>.<name>` (values an add-on declares in its manifest, `addons.md` §5; blank when it has no answer). Add-on functions are called the same way, `trivia.rank(user.username)`; their arguments are worked out first, and a call with no answer makes the condition false.

`totp.secret` is the two-step secret being set up, in groups of four letters for typing into an authenticator app. It has a value only on the `totp_setup` screen, until the first code confirms it; at any other time it is blank.

### 3.6 Old names

Boards written before 0.7 used older words (D-83). These still work everywhere a name is typed (conditions, placeholders, permissions, jobs) and read as the new name:

| Old | New |
|---|---|
| `user.handle` | `user.username` |
| `user.calls` | `user.visits` |
| `user.first_call_at`, `user.last_call_at` | `user.first_visit_at`, `user.last_visit_at` |
| `session.newuser` | `session.new_member` |
| `session.node` | `session.connection` |
| `bbs.sysop`, `bbs.sysop_available` | `bbs.admin`, `bbs.admin_available` |
| `bbs.calls_today` | `bbs.visits_today` |
| the flag `sysop` | the flag `admin` (stored flags were renamed when the board was updated) |

## 4. Placeholders

`{name}` in screen text is any value name from section 3, with an optional format after a colon: `{user.last_visit_at:date}`, `{user.last_visit_at:relative}` ("3 days ago"), `{bbs.users:thousands}`, `{user.username:upper}`, `{user.username:lower}`, and `{bbs.files:count(file)}` ("1 file", "1,204 files"; `count(person, people)` gives the plural itself). Formats are `date`, `time`, `relative`, `thousands`, `upper`, `lower` and `count(...)`; checking a screen reports any other. Flags cannot be placeholders. Placeholders are filled in on the server and the result is plain text. In screens it goes into a text item. In rich-text documents it is inserted inside text runs only (`content.md` §1.3), so a member's username can never inject formatting or links.
