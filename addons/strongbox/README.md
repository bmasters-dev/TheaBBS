# Strongbox

Turn three dials to find the combination. Each dial says how close it is (cold, warm, hot or
right); every try puts credits in the box, and whoever opens it takes everything inside.

- **Install:** download `strongbox-<date>.theaaddon` from the
  [TheaBBS add-ons](https://github.com/bmasters-dev/TheaBBS/releases/tag/addons) release, or
  build it in `addons/` with `cargo build --release -p strongbox`; then
  `thea-admin addon install <the file or addons/strongbox>`, `thea-admin addon grant strongbox`
  and `thea-admin addon on strongbox`. It asks for credits (to take each try's price and pay
  whoever opens the box) and notices (to tell everyone the box was opened).
- **On a screen:** a button with `Plugin(name: "strongbox")` opens the box. Values for any
  screen: `{strongbox.box}` (the credits inside), `{strongbox.tries_left}` (the member's),
  `{strongbox.last_opener}` and `{strongbox.last_prize}`.
- **Settings:** `price` (credits a try, 5), `tries` (tries a member has in any 24 hours, 5) and
  `start` (credits the board puts in each new box, 100).
- **How it plays:** the dials run from 0 to 39 and wrap round. One combination is the same for
  everybody until someone opens the box; each member sees the hints of their own last tries.
  A dial is hot within 3, warm within 8, and cold further away.
