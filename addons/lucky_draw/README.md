# Lucky Draw

Members buy tickets with credits; each night one ticket is drawn and wins the whole pot.

- **Install:** download `lucky_draw-<date>.theaaddon` from the
  [TheaBBS add-ons](https://github.com/bmasters-dev/TheaBBS/releases/tag/addons) release, or
  build it in `addons/` with `cargo build --release -p lucky_draw`; then
  `thea-admin addon install <the file or addons/lucky_draw>`, `thea-admin addon grant lucky_draw` and
  `thea-admin addon on lucky_draw`. It asks for credits (to sell tickets and pay the winner),
  mail (a letter to the winner) and notices (to tell everyone who won).
- **On a screen:** a button with `Plugin(name: "lucky_draw")` opens the window where members
  buy tickets. Values for any screen: `{lucky_draw.pot}`, `{lucky_draw.tickets}` (the member's),
  `{lucky_draw.sold}`, `{lucky_draw.last_winner}` and `{lucky_draw.last_prize}`.
- **Settings:** `price` (credits a ticket, 10), `most` (tickets one member can hold, 10) and
  `boost` (credits the board adds to each new pot, 0).
- **The draw** is the job `lucky_draw.draw`, daily at 20:00; change it with
  `thea-admin job at lucky_draw.draw daily at 21:30`. It runs only while the board is open: a
  night it is closed, or with no tickets sold, the pot waits for the next draw.
