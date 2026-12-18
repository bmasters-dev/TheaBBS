#!/usr/bin/env bash
# Cloud Nine BBS demo: builds the whole demo board in one go.
#
#   demo/cloud-nine/build.sh [--reuse-media] [folder] [port]
#
#   folder  where the board goes (default demo/cloud-nine/build/board); it must not
#           exist yet, or be empty
#   port    the port it listens on, on this computer only (default 28930); never 28800,
#           the port every new board starts on, so it can't clash with your own board
#   --reuse-media   keep demo/cloud-nine/build/media from an earlier build instead of
#           making it again with make_media.py (which takes a few minutes)
#
# It builds thea-admin, thea-server and thea-demo (cargo build), the sample add-ons if
# they aren't built, the screens' pictures (prepare_art.py, from the Flux art in raw/)
# and the media (make_media.py); makes the board with `thea-admin init`, sets its port, puts in the
# Cloud Nine screens, fills it with `thea-demo` and checks the screens against it.
# Nothing is started: it prints how to start the board at the end.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
repo="$(cd "$here/../.." && pwd)"

reuse_media=no
args=()
for a in "$@"; do
    case "$a" in
        --reuse-media) reuse_media=yes ;;
        -h|--help) sed -n '2,19p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
        -*) echo "build.sh: $a is not an option (try --help)" >&2; exit 2 ;;
        *) args+=("$a") ;;
    esac
done
if [ "${#args[@]}" -gt 2 ]; then
    echo "build.sh: at most a folder and a port (try --help)" >&2
    exit 2
fi
if [ "${#args[@]}" -ge 1 ] && [[ "${args[0]}" =~ ^[0-9]+$ ]]; then
    echo "build.sh: ${args[0]} looks like a port: give the folder first (build.sh <folder> <port>)" >&2
    exit 2
fi
board="${args[0]:-$here/build/board}"
port="${args[1]:-28930}"

if ! [[ "$port" =~ ^[0-9]+$ ]] || [ "$port" -lt 1024 ] || [ "$port" -gt 65535 ]; then
    echo "build.sh: the port is a number from 1024 to 65535, not $port" >&2
    exit 2
fi
if [ "$port" -eq 28800 ]; then
    echo "build.sh: not port 28800: that is where your own board listens. Pick another, such as 28930." >&2
    exit 2
fi
if [ -e "$board" ] && [ -n "$(ls -A "$board" 2>/dev/null)" ]; then
    echo "build.sh: $board is there already and not empty; give a new folder, or move that one away" >&2
    exit 2
fi
mkdir -p "$(dirname "$board")"
board="$(cd "$(dirname "$board")" && pwd)/$(basename "$board")"

cd "$repo"
step() { printf '\n== %s\n' "$*"; }

step "Building thea-admin, thea-server and thea-demo"
cargo build --quiet -p thea-admin -p thea-server -p thea-demo
bin="$repo/target/debug"

for a in trivia poll tricks daily_code greeter; do
    if [ ! -f "starter/addons/$a/$a.wasm" ]; then
        step "Building the sample add-ons"
        scripts/build-addons.sh
        break
    fi
done

step "Preparing the screens' pictures"
python3 -I "$here/prepare_art.py"

media="$here/build/media"
if [ "$reuse_media" = yes ] && [ -f "$media/manifest.json" ]; then
    step "Keeping the media made before ($media)"
else
    step "Making the media: pictures, songs, videos, documents, member pictures"
    python3 -I "$here/make_media.py" --jobs 8
fi

step "Making the board in $board"
"$bin/thea-admin" init "$board" --name "Cloud Nine BBS" >/dev/null
# The port, before anything starts: this computer only.
toml="$board/thea-server.toml"
sed -i "s|^listen = \\[.*\\]|listen = [\"127.0.0.1:$port\"]|" "$toml"
grep -q "^listen = \\[\"127.0.0.1:$port\"\\]" "$toml" || {
    echo "build.sh: could not set the port in $toml" >&2
    exit 1
}

# Go Words is not a sample: one of TheaBBS's own add-ons (addons/README.md),
# put on the demo's board here.
step "Building and installing Go Words"
(cd addons && env -u CARGO_TARGET_DIR -u RUSTFLAGS cargo build --release --locked --quiet -p go_words)
"$bin/thea-admin" --config "$board" addon install addons/go_words >/dev/null

step "Putting in the Cloud Nine screens"
rm -rf "$board/screens"
cp -r "$here/screens" "$board/screens"
mkdir -p "$board/screens/shared/img"
cp "$here"/build/art/*.png "$here"/build/art/*.jpg "$board/screens/shared/img/"

step "Filling the board with the demo (thea-demo)"
"$bin/thea-demo" "$board" --media "$media"

# The screens name the demo's forums, libraries and chat rooms, so they are
# checked once thea-demo has made them.
step "Checking the screens against the board"
if ! out="$("$bin/thea-admin" --config "$board" screen check 2>&1)"; then
    echo "$out"
    echo "build.sh: the screens have problems (above)" >&2
    exit 1
fi
echo "$out"

cat <<EOF

Cloud Nine BBS is ready in $board.

Start it (it runs while its window or terminal stays open; Ctrl+C stops it):
  $bin/thea-server $board

Then call it from a TheaBBS terminal:
  $bin/thea-term localhost:$port

Sign in as one of the two demo accounts, both with the password "cloud nine demo":
  Skywatcher   the admin
  Visitor      a member who has been around a while (a shared account: the first
               person to set up its mail keys gets the letters waiting for it)

The board listens on this computer only (127.0.0.1:$port). To call it from
another computer, change listen in $toml.
EOF
