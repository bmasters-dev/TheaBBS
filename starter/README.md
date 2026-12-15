# The starter board

The screens a new board starts with (`docs/admin.md`, plan step 1.4). They
are drafts in a deliberately 1990s style: silver windows with navy title
bars, a gradient banner with the board's name, and a bar of function-key
buttons along the bottom. Every picture is drawn with shapes and the bundled
fonts, so the screens carry no image files.

- `screens/`: one package per screen (`sign_in.screen/screen.ron` and so on).
  `screens/parts/footer.screen` is the shared bottom bar, included by every
  screen for members who are signed in.
- Look at them with `cargo run -p thea-view -- starter/screens`. The viewer
  stands in for the sign-in handlers, so you can click from `sign_in` all the
  way to `sign_out`.
- `documents/`: the rules, announcements and admin documents the screens open.
- `files/main/`: the two files the starter **Main** library begins with,
  a welcome note and a small picture drawn for TheaBBS. `init` copies
  them to the board's `files/main` and records them; **Uploads** starts
  empty.
- `gen_starter.py` wrote the first drafts. From here on, edit the `.ron`
  files by hand; the script is kept only as a record and is not run by the
  build.

| Screen | What it is |
|---|---|
| `sign_in` | First screen of a visit: username, password, "remember this computer" |
| `new_member` | Joining: username, password twice, optional real name and invitation code, the rules |
| `totp`, `totp_setup`, `change_password`, `password` | Sign-in steps (`protocol.md` §5) |
| `welcome` | After signing in; goes on to `main` after 20 seconds |
| `main` | Eight tiles: forums, files, mail, chat, who's online, house rules, news, sign out. Until the admin approves a new member, files, mail and chat show as closed |
| `settings` | A member's own settings: the `games` flag (the flag example) and two-step sign-in |
| `forums`, `files`, `mail`, `chat`, `whos_online`, `games` | One window each, with buttons that open the real windows |
| `sign_out` | Goodbye, fading to black |
| `out_of_time`, `missing`, `error` | Shown by the server when needed |

- `documents/`: the rich-text documents the screens open with
  `Document(name: ...)` (`docs/content.md` §1 and §2): `rules` (the House
  rules tile and the join screen's button), `announcements` and `admin`. They
  are RON like the screens, with placeholders such as `{bbs.name}` filled
  in for each visitor. `thea-admin doc import file.md <name>` writes one
  from Markdown; `thea-admin doc check` checks them.

The screens' own menu is called "Board", beside the terminal's Go menu
(`ISSUES.md` #24). Open questions about these screens are in
`docs/ISSUES.md`.
