# In Between

Two cards are dealt face up; stake credits that the third falls between them. A narrow gap pays
more than a wide one, and matching an end card costs double.

- **Install:** download `in_between-<date>.theaaddon` from the
  [TheaBBS add-ons](https://github.com/bmasters-dev/TheaBBS/releases/tag/addons) release, or
  build it in `addons/` with `cargo build --release -p in_between`; then
  `thea-admin addon install <the file or addons/in_between>`, `thea-admin addon grant in_between`
  and `thea-admin addon on in_between`. It asks for credits, to take stakes and pay wins.
- **On a screen:** a button with `Plugin(name: "in_between")` opens the table. Values for any
  screen: `{in_between.hands}` and `{in_between.net}` (the member's hands played, and what they
  are up or down), `{in_between.best}` and `{in_between.best_by}` (the board's biggest win).
- **Settings:** `stakes` (the stakes to choose from, in credits, up to three; "5 10 25").
- **How it plays:** cards rank 2 to 10, jack, queen, king, ace. Two cards with no room between
  them (the same rank, or next to each other) are dealt again for nothing. The member stakes or
  passes for new cards, free. The third card strictly between wins; outside loses the stake;
  the same rank as either end card (a post) loses double, so a stake needs twice its credits.
- **What a win pays:** nine tenths of the fair odds for the gap, rounded down, at least one
  credit; the button shows it. One rank between pays about 11 to 1, eleven between about a
  quarter. The board keeps a small edge on every bet, so members can't farm credits with it.
- Every stake shows the board's credits notice; that is the board telling members when their
  credits change.
