# Frontiers

Two to four members take turns claiming the sixteen regions of a map: place new camps, march on
your neighbors, and hold the most land when the rounds run out. Play live, everyone watching the
same map, or a turn a day.

- **Install:** download `frontiers-<date>.theaaddon` from the
  [TheaBBS add-ons](https://github.com/bmasters-dev/TheaBBS/releases/tag/addons) release, or
  build it in `addons/` with `cargo build --release -p frontiers`; then
  `thea-admin addon install <the file or addons/frontiers>`, `thea-admin addon grant frontiers`
  and `thea-admin addon on frontiers`. It asks to show notices, send letters and give credits
  (for the prize, if there is one).
- **On a screen:** a button with `Plugin(name: "frontiers")` opens the lobby: your games, the
  games waiting for players, and buttons to start a game for 2, 3 or 4. `Plugin(name:
  "frontiers", args: "7")` opens game #7. Values for any screen: `{frontiers.my_turns}` (games
  where it's the member's turn), `{frontiers.open_games}` (games waiting for players) and
  `{frontiers.wins}` (games the member has won).
- **Settings:** `rounds` (20: rounds before a game ends), `days` (3: days a player has for a
  turn), `letters` (yes: a letter when it's your turn, as well as a notice if you are on),
  `prize` (0: credits for the winner).
- **How it plays:**
  - The map is four by four. Regions touch side to side, and two passes cross the middle (the ✕):
    Amber Fields to Copper Hills, and Stonebridge to Mill Crossing.
  - Each player starts in a corner with 3 camps. The four middle regions hold 2 neutral camps
    each; the rest stand empty.
  - A turn: place new camps on your own regions (2, and 1 more for every 3 regions you hold),
    then up to 3 marches. A march sends all but one camp from one of your regions to a neighbor.
  - A fight is decided by numbers: the bigger side wins the region and keeps the difference; a
    tie leaves it empty and neutral. A player left with no regions is out.
  - After the last round, whoever holds the most regions wins (then the most camps); a game also
    ends when only one player is left. A player can resign at any time; their land goes neutral.
- **Turns:** the next player gets a notice, and a letter if `letters` is on, unless they are
  watching the game. The daily job `slow_turns` (03:00) skips a turn left longer than `days`;
  three skips and the player is out. It also clears games finished a week ago, and games nobody
  joined in two weeks.
- A member can be in 5 unfinished games at a time; the board keeps up to 60 games.
