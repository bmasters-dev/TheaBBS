# Cloud Nine BBS

Cloud Nine is a demo board for TheaBBS: a whole board, filled and ready to call.
It has members, forums with long threads, chat rooms with history, file libraries
with pictures, songs and videos, mail, reports waiting for the admin, and its own
screens. The look is clouds, torn paper and the glossy "Frutiger Aero" style of
2007, with the cheer of a mid-90s graphical BBS.

Pictures of it are in [`screenshots/`](../../screenshots/README.md) at the top of
the repository.

**Everything in it is made up.** The members, their names, home towns and
pictures, the posts, chat lines, letters, bands and songs are all invented. Any
likeness to a real person or board is a coincidence.

## Build it

From the top of the repository:

```sh
demo/cloud-nine/build.sh                  # into demo/cloud-nine/build/board, port 28930
demo/cloud-nine/build.sh ~/cloud9 28931   # another folder and port
```

`build.sh [--reuse-media] [folder] [port]` does everything in one go:

1. builds thea-admin, thea-server and thea-demo (`cargo build`), and the sample
   add-ons if they aren't built yet;
2. makes the screens' pictures (`prepare_art.py`) and the media for the libraries
   (`make_media.py`);
3. makes the board with `thea-admin init` and sets its port before anything starts;
4. puts in the Cloud Nine screens, fills the board with `thea-demo`, and checks
   the screens against it.

It refuses a folder that already has something in it, and port 28800, so it can't
clash with your own board. `--reuse-media` keeps the media from an earlier build,
which saves a few minutes. Nothing is started for you: at the end it prints how to
start the board.

It needs Rust, Python 3 with Pillow, and `ffmpeg`, `ffprobe` and `sox` for the
media. If the Quicksand font (Debian's `fonts-quicksand`) is installed, the screen
titles use it; otherwise they use the bundled Liberation Sans.

## Run it

```sh
target/debug/thea-server demo/cloud-nine/build/board   # runs while this stays open
target/debug/thea-term localhost:28930                 # in another terminal
```

The board listens on this computer only (127.0.0.1). To call it from another
computer, change `listen` in the board's `thea-server.toml`.

## The two accounts

Both have the password **cloud nine demo**.

| Username | What it is |
|---|---|
| Skywatcher | the admin |
| Visitor | a member who has been around a while |

**Visitor is a shared account.** Anyone trying the demo signs in with it. Mail is
end-to-end encrypted, and a member's mail keys are made on the first terminal
that sets them up. So the first person to set up Visitor's mail keys gets the
letters waiting for it, and the next people can't read those letters. On a fresh
build nobody has set them up yet.

Every member, Visitor included, starts with the board's starter bookmarks: a
**Favorites** category (the Games corner, Daily Code, the Lobby and General
chat) and **Read and listen** (the news, the house rules, the cloud atlas, Songs
and Cloud pictures). Press **Ctrl+B** to show them.

Under the main menu's tiles is a **Go word** box, from the Go Words add-on
(`addons/go_words`, built and installed by `build.sh`): type `chat`, `games`,
`daily`, `who`, `bye` or `home.com` and press Enter. Skywatcher can change the
words with `thea-admin addon set go_words words "word=screen; ..."`.

## How the art was made

The pictures, songs and videos were made on a local computer with ComfyUI. The
scripts here queue them, with fixed seeds:

- `comfy_flux.py`: the pictures with Flux (screen backgrounds, icons, paper, the
  mascot, the library pictures, member pictures and album covers), from the
  prompts in `PROMPTS.md`;
- `comfy_ace.py`: the eight songs with ACE-Step, by made-up bands with made-up
  words;
- `comfy_wan.py`: the six videos with Wan 2.2, each starting from one of the Flux
  pictures.

They save into `raw/`. That folder is not in the repository, so a fresh clone has
no `raw/`, and the outputs are there only when you make them yourself:

- `make_media.py` draws or synthesizes a stand-in for every library file that has
  no raw art, so the media step always works;
- `prepare_art.py` has no stand-ins. It needs the Flux backgrounds, icons, paper
  and mascot in `raw/`, and stops at once if any are missing. It cuts them out,
  crops and sizes them, and adds the glass buttons, bars and lettering it draws
  itself, into `build/art/`.

## The screens

`screens/` holds the board's screens. They are written by `gen_screens.py`, so
edit that and run it again (`python3 -I demo/cloud-nine/gen_screens.py`) rather
than editing the `.ron` files. Every starter screen is there, with every function
the starter offers. The Files screen also leads into the demo's libraries
(pictures, songs, videos and documents), and Chat into the Café and Music Lounge
rooms.

To look at them without a board running, after a build:

```sh
target/debug/thea-view demo/cloud-nine/build/board/screens
```
