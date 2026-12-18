# TheaBBS add-ons

Add-ons made by TheaBBS for any board (D-120), each in its own folder here with its source and
its page. Ready-built files are on the
[TheaBBS add-ons](https://github.com/bmasters-dev/TheaBBS/releases/tag/addons) release: download
one and `thea-admin addon install <file>`, then `addon grant` and `addon on` it.

Add-ons have no version numbers: each is known by its release date, and a newer one replaces
the older on the release page and on a board.

| Add-on | Released | What it does |
|---|---|---|
| [Lucky Draw](lucky_draw/README.md) | 2026-12-18 | Members buy tickets with credits; each night one ticket wins the whole pot |
| [Strongbox](strongbox/README.md) | 2026-12-18 | Turn three dials to find the combination; every try puts credits in the box, and whoever opens it takes everything |
| [Leaderboards](leaderboards/README.md) | 2026-12-18 | Who posts, uploads, visits and chats most, and the most-fetched files, by month and for all time |
| [In Between](in_between/README.md) | 2026-12-18 | Two cards are dealt; stake credits that the third falls between them |
| [Go Words](go_words/README.md) | 2026-12-18 | Type a word such as home or games to go straight to that screen; the admin keeps the words |
| [Frontiers](frontiers/README.md) | 2026-12-18 | Two to four members take turns claiming the regions of a map, live or a turn a day |

Still to make: [LIST.md](LIST.md).

The samples that show how to write add-ons (`trivia`, `poll`, `tricks`, `daily_code`,
`greeter`, and the tiny `hello` and `probe`) are in this folder too; they come with TheaBBS and
are described in [the add-on guide](../guides/addons.md).
