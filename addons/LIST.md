# Add-ons to make

TheaBBS's own add-ons, beyond the samples: ideas any board might want, made one at a time with
the add-on SDK (guides/addons.md) and kept here in `addons/`, each in its own folder. Some will
suit only a few boards; that's fine.

**No version numbers.** An add-on is known by its release date. Its `addon.toml` says
`version = "YYYY.M.D"` (for example `2026.12.18`), which boards compare like any version, so a
newer release replaces an older one. One release per add-on per day.

When one is made it is published and leaves this list: the made ones, with their release dates,
are in [README.md](README.md). Tracked in issue #156.

## Games

| Add-on | Folder | What it does | Size |
|---|---|---|---|
| Four Up | `four_up` | Drop discs to get four in a row, against another member or the board | S |
| Crosses | `crosses` | Three in a row on a 3 × 3 grid, against another member or the board | S |
| High or Low | `high_low` | Say whether the next card is higher or lower; a run of right calls multiplies the credits staked | S |
| In Between | `in_between` | Two cards are dealt; stake credits that the third falls between them | S |
| Slide Puzzle | `slide_puzzle` | A sliding tile picture puzzle with the same start for everyone each day, and the day's fewest moves | S |
| Hidden Mines | `hidden_mines` | Clear a grid without hitting the hidden mines, from number clues; one shared board a day, best times kept | S |
| Letter Race | `letter_race` | Everyone in the window sees the same jumbled word; the first to type it scores | S |
| Last Letter | `last_letter` | Guess a word a letter at a time before the balloon runs out of air; solo, or everyone online on the same word | S |
| Treasure Dig | `treasure_dig` | Dig squares of a sand grid for buried credits, with hints from each hole; a few digs a day | S |
| Five Dice | `five_dice` | Roll five dice three times a turn to fill a score card of thirteen boxes; solo for the high score, or two to four at a table | M |
| Casino Night | `casino` | Blackjack, video poker, slots and a dice table in one add-on, with credits as stakes and one jackpot shared by the whole board | M |
| Backgammon | `backgammon` | The old race game for two members, live or a move a day, with "your move" notices and an optional board player | M |
| Echo Pads | `echo_pads` | Four colored pads light up in a growing pattern to repeat; the longest pattern is the record | M |
| Tilewright | `tilewright` | A word game with letter tiles on a board of its own design: two to four members, live or a turn a day, onlookers welcome, the admin can allow or ban words | L |
| Frontiers | `frontiers` | Two to four members take turns claiming the regions of a map of our own, with a lobby of open games and "your turn" notices | L |
| Realm of Days | `realm_of_days` | A fantasy adventure with daily turns: fights in the arena, a bank, shops and news, and letters between players | L |
| Starholds | `starholds` | A slow strategy game for the whole board: each member builds a star empire, a turn each day | L |

## For the board and its members

| Add-on | Folder | What it does | Size |
|---|---|---|---|
| Recent Visitors | `recent_visitors` | The last members to sign in, and today's and yesterday's visitors, as lists for any screen; members can choose to stay off them | S |
| Last Word | `last_word` | Leave a one-line note for the next member to sign in ("You just missed Ann, who scribbled: …") | S |
| Quote of the Day | `quote_of_the_day` | A new quote each day from a list the admin keeps, for any screen | S |
| Birthdays | `birthdays` | Members give their birthday (day and month) if they like; on the day the board wishes them well, sets a flag for screens and can give a credit gift | S |
| Doorbell | `doorbell` | Notices when someone signs in: members choose whom to hear about, and admins can hear of guests and new members | S |
| Admin Hours | `admin_hours` | Admins set the hours they are usually around; screens can show them and test whether one is due now | S |
| Area Lock | `area_lock` | A password or a personal PIN in front of part of the board: right answers set a flag and go on, wrong ones are counted | S |
| Go Words | `go_words` | Type a word to go straight to a screen ("games", "help"), from a list the admin keeps | S |
| Ticker | `ticker` | A box that shows the admin's news lines one after another | S |
| Banner | `banner` | A box that shows the next of its pictures on each visit, counts views and clicks, and takes a click to a screen | S |
| Hit Counter | `hit_counter` | Counts how often marked screens are seen, and shows the admin which parts of the board are used | S |
| Wish List | `wish_list` | Members ask for files they're looking for; whoever finds one marks it done, and the asker gets a letter | S |
| Upload Helper | `upload_helper` | Checks uploads by the admin's rules (names, types) before they are taken, and thanks uploaders with credits | S |
| Form Keeper | `form_keeper` | Keeps what members send in a form (questionnaires, guestbooks, farewell notes), lists it on screens and tells the admin | M |
| Classifieds | `classifieds` | Members post ads that expire after a while, optionally for credits and after the admin's look | M |
| Board Calendar | `calendar` | A month of events: members suggest them, the admin approves, screens show what's coming up, and members get reminders | M |
| Leaderboards | `leaderboards` | Top posters, uploaders, visitors and most-fetched files, by month and for all time, counted from the day it's turned on | M |
| Member Polls | `member_polls` | Polls members make themselves, with write-in answers and results as bars | M |
| Board Directory | `board_directory` | A list of other boards that members add to, rate and report | M |
| Help Desk | `help_desk` | Members type a question; answers the admin keeps are matched to it, and unanswered questions go to the admin | M |
| Lookup Table | `lookup_table` | A searchable table the admin fills (a recipe book, a parts list, a club roster) | M |

## Waiting on the SDK

These need something the add-on SDK can't do yet, so they wait.

| Add-on | What it would do | Waits on |
|---|---|---|
| Time Bank | Save unused minutes or downloads for another day | changing a member's allowances while they are on |
| Membership Shop | Buy more days of membership with credits | the same |
| Feed Reader | News from a web feed on a screen | outgoing web requests |
| Feed to Forum | A web feed copied into a forum | web requests and forum posting |

## Better in TheaBBS itself

Ideas that fit the board better than an add-on: screens that don't count against a member's
time; counting the clicks on chosen buttons; lists of recent sign-ins and top members that start
from the board's whole history; and an editor for the Trivia sample's questions.
