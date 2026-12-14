# The starter board

The screens a new board starts with (`docs/sysop.md`, plan step 1.4). They
are drafts in a deliberately 1990s style: silver windows with navy title
bars, a gradient banner with the board's name, and a bar of function-key
buttons along the bottom. Every picture is drawn with shapes and the bundled
fonts, so the screens carry no image files.

- `screens/`: one package per screen (`login.screen/screen.ron` and so on).
  `screens/parts/footer.screen` is the shared bottom bar, included by every
  logged-in screen.
- Look at them with `cargo run -p retroview -- starter/screens`. The viewer
  stands in for the login handlers, so you can click from `login` all the
  way to `logoff`.
- `documents/`: the rules, bulletins and sysop documents the screens open.
- `files/main/`: the two files the starter **Main** library begins with,
  a welcome note and a small picture drawn for RetroBBS. `init` copies
  them to the board's `files/main` and records them; **Uploads** starts
  empty.
- `gen_starter.py` wrote the first drafts. From here on, edit the `.ron`
  files by hand; the script is kept only as a record and is not run by the
  build.

| Screen | What it is |
|---|---|
| `login` | First screen of a session: handle, password, "remember this computer" |
| `newuser` | Joining: handle, password twice, optional real name and invitation code, the rules |
| `totp`, `totp_setup`, `change_password` | Login steps (`protocol.md` §5) |
| `welcome` | After login; goes on to `main` after 20 seconds |
| `main` | Eight tiles: forums, files, mail, chat, who is on, rules, bulletins, log off. Until the sysop approves a new member, files, mail and chat show as closed |
| `settings` | A member's own settings: the `games` flag (the flag example) and two-step login |
| `forums`, `files`, `mail`, `chat`, `whoison` | One window each, with buttons that open the real windows |
| `logoff` | Goodbye, fading to black |
| `out_of_time`, `missing`, `error` | Shown by the server when needed |

- `documents/`: the rich-text documents the screens open with
  `Document(name: ...)` (`docs/content.md` §1 and §2): `rules` (the House
  rules tile and the join screen's button), `bulletins` and `sysop`. They
  are RON like the screens, with placeholders such as `{bbs.name}` filled
  in for each caller. `retrobbs-admin doc import file.md <name>` writes one
  from Markdown; `retrobbs-admin doc check` checks them.

The screens' own menu is called "Board", beside the terminal's Go menu
(`ISSUES.md` #24). Open questions about these screens are in
`docs/ISSUES.md`.
