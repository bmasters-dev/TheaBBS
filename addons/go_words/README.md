# Go Words

Type a word to go straight to a screen. The admin keeps the words and the screens they go to:
`home=main` sends anyone who types "home" to the screen called main.

- **Install:** download `go_words-<date>.theaaddon` from the
  [TheaBBS add-ons](https://github.com/bmasters-dev/TheaBBS/releases/tag/addons) release, or
  build it in `addons/` with `cargo build --release -p go_words`; then
  `thea-admin addon install <the file or addons/go_words>`, `thea-admin addon grant go_words`
  and `thea-admin addon on go_words`. It asks to send members to other screens.
- **The words:** the setting `words`, as `word=screen` with semicolons between:

  ```
  thea-admin addon set go_words words "home=main; home.com=main; games=games; who=whos_online"
  ```

  Words may hold letters, digits, spaces, dots, dashes and underscores; upper and lower case are
  the same. A screen can have several words. A word for a screen the board doesn't have does
  nothing (the board's log says why), so try each word once.
- **On any screen**, one line puts the box there; `x y width` place it on the screen's canvas
  (48 high):
  - `Generated(plugin: "go_words", args: "box 100 900 700")`: a field and a **Go** button.
  - `Generated(plugin: "go_words", args: "field 100 900 400")`: just the field; Enter goes.
  - `Generated(plugin: "go_words", args: "list 100 600 700")`: every word as a button.
- **Its window:** a button with `Plugin(name: "go_words")` opens a list of the words; type one
  and press Enter, or click it. The window closes once it has sent the member on. A window hears
  letters and digits but no dots, so "homecom" there finds home.com.
- **Finding a word:** the word itself, or its first letters when only one word starts that way
  ("ga" is not enough for games and gallery; "gam" is). Anything else says which words there are.
- **Value for any screen:** `{go_words.count}`, how many words there are.
- Go words are for members: a guest is asked to sign in.
