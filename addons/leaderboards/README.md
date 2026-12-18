# Leaderboards

Who posts, uploads, visits and chats most, and the files fetched most: this month, last month and
for all time, as lists and names for any screen. It counts what members do from the day it is
turned on; it can't see what happened before.

- **Install:** download `leaderboards-<date>.theaaddon` from the
  [TheaBBS add-ons](https://github.com/bmasters-dev/TheaBBS/releases/tag/addons) release, or
  build it in `addons/` with `cargo build --release -p leaderboards`; then
  `thea-admin addon install <the file or addons/leaderboards>`,
  `thea-admin addon grant leaderboards` and `thea-admin addon on leaderboards`. It asks only to
  hear what members do (sign-ins, posts, uploads, downloads, chat), never what they write.
- **A list on a screen:**
  `Generated(plugin: "leaderboards", args: "<list> <period> [how many] [x y width]")`. The list
  is `posters`, `uploaders`, `visitors`, `chatters` or `files`; the period `month`,
  `last_month` or `all`. For example `args: "posters month 10 100 300 600"` draws the top ten
  posters this month at (100, 300), 600 wide. Without numbers it shows ten at (100, 300).
- **Names for any screen:** `{leaderboards.poster_month}`, `{leaderboards.poster_all}`, and the
  same for `uploader`, `visitor`, `chatter` and `file`: the one at the top, or blank.
- **Settings:** `admins` (yes): whether admins are counted with everyone else.
- **The new month** is the job `leaderboards.new_month`, on the 1st at midnight, which makes
  this month's lists last month's. If the board is closed then, it runs when the board opens.
- Each list keeps its top 1,000; a file is counted by its name.
