#!/bin/bash
# TheaBBS launcher: click it (or run it) to start your board and call it.
# The first time, it builds the programs and sets up a board in ~/myboard
# (another folder: THEABBS_BOARD=/path/to/board ./TheaBBS.sh).

# Clicked in the file manager: open in a terminal window, to show the menu.
if [ ! -t 0 ]; then
    exec x-terminal-emulator -e "$(readlink -f "$0")" "$@"
fi

SRC="$(dirname "$(readlink -f "$0")")"
BOARD="${THEABBS_BOARD:-$HOME/myboard}"
# Boards made before the rename (D-70) have the old file names: rename once.
for f in toml log; do
    if [ -f "$BOARD/retrobbsd.$f" ] && [ ! -e "$BOARD/thea-server.$f" ]; then
        mv "$BOARD/retrobbsd.$f" "$BOARD/thea-server.$f"
    fi
done
# A release (D-77) has its programs ready in bin/; the source tree builds them.
if [ -x "$SRC/bin/thea-server" ] && [ ! -f "$SRC/Cargo.toml" ]; then
    BIN="$SRC/bin"
else
    BIN="$SRC/target/release"
fi
PATH="$HOME/.cargo/bin:$PATH"
ADDRESS="localhost:28800"
SERVER_PID=""

pause() { read -rp "Press Enter to go on. " _; }

stop_board() {
    if [ -n "$SERVER_PID" ] && kill -0 "$SERVER_PID" 2>/dev/null; then
        echo "Stopping the board..."
        kill -INT "$SERVER_PID"
        wait "$SERVER_PID" 2>/dev/null
    fi
    SERVER_PID=""
}
trap 'stop_board; exit' EXIT INT TERM HUP

echo "== TheaBBS =="
echo
if [ "$BIN" = "$SRC/target/release" ]; then
    echo "Building the programs (only what changed; the first time takes a few minutes)..."
    if ! (cd "$SRC" && cargo build --release --quiet); then
        echo "The build failed: see the messages above."
        pause
        exit 1
    fi
else
    echo "TheaBBS $("$BIN/thea-admin" --version | cut -d' ' -f2)"
fi

if [ ! -f "$BOARD/thea-server.toml" ]; then
    echo
    echo "There is no board in $BOARD yet. Let's make one."
    read -rp "The board's name [My TheaBBS]: " NAME
    NAME="${NAME:-My TheaBBS}"
    "$BIN/thea-admin" init "$BOARD" --name "$NAME" || { pause; exit 1; }
    # For testing at home: only this computer and your own network may connect.
    "$BIN/thea-admin" --config "$BOARD" access local
    echo
    read -rp "Your username (your name on the board, e.g. Sam): " ADMIN_NAME
    until "$BIN/thea-admin" --config "$BOARD" user create "$ADMIN_NAME" --admin; do
        read -rp "Try again. Your username: " ADMIN_NAME
    done
    echo
    echo "Done. Write down the board key printed above: your terminal shows it too."
    pause
fi

start_board() {
    if [ -n "$SERVER_PID" ] && kill -0 "$SERVER_PID" 2>/dev/null; then
        return
    fi
    "$BIN/thea-server" "$BOARD/thea-server.toml" >>"$BOARD/thea-server.log" 2>&1 &
    SERVER_PID=$!
    sleep 1
    if kill -0 "$SERVER_PID" 2>/dev/null; then
        echo "The board is running (its log: $BOARD/thea-server.log)."
    else
        echo "The board did not start. The end of its log:"
        tail -n 15 "$BOARD/thea-server.log"
        SERVER_PID=""
    fi
}

terminal() {
    # Its own window; it carries on if this menu is closed.
    setsid "$BIN/thea-term" "$@" >/dev/null 2>&1 &
}

approve() {
    echo "Waiting for your approval:"
    "$BIN/thea-admin" --config "$BOARD" user pending
    read -rp "Username to approve (Enter for none): " WHO
    if [ -n "$WHO" ]; then
        "$BIN/thea-admin" --config "$BOARD" user approve "$WHO"
    fi
}

start_board
terminal "$ADDRESS"

while true; do
    echo
    echo "Board: $BOARD  ($ADDRESS)"
    echo "  1) Another terminal (to call as a second member)"
    echo "  2) Screen viewer (thea-view)"
    echo "  3) Approve a new member"
    echo "  4) Show the board's log (q to come back)"
    echo "  5) Restart the board (after changing thea-server.toml)"
    echo "  6) Stop the board and quit"
    echo "  7) Configuration (thea-conf: settings and members)"
    read -rp "Choose: " CHOICE
    case "$CHOICE" in
        1) terminal "$ADDRESS" ;;
        2) setsid "$BIN/thea-view" "$BOARD/screens" >/dev/null 2>&1 & ;;
        3) approve ;;
        4) less +G "$BOARD/thea-server.log" ;;
        5) stop_board; start_board ;;
        6) exit 0 ;;
        7) setsid "$BIN/thea-conf" "$BOARD" >/dev/null 2>&1 & ;;
        *) echo "Type a number from 1 to 7." ;;
    esac
done
