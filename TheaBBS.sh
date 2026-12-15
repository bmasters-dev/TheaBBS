#!/bin/bash
# TheaBBS launcher: click it (or run it) to start your board and call it.
# The first time, it builds the programs and sets up a board in ~/myboard
# (another folder: THEABBS_BOARD=/path/to/board ./TheaBBS.sh).

# The board runs in a window of its own, showing its log. Closing that
# window is the clear way to stop it: the board stops, and so does every
# TheaBBS program this launcher opened (terminals, viewer, thea-conf and
# the menu). Nothing else is touched.

# Clicked in the file manager: open in a terminal window, to show the menu.
if [ ! -t 0 ] && [ "${1:-}" != --board-window ]; then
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
# The programs this launcher opened, one "pid name" a line, so closing
# the board's window closes them and nothing else.
OPENED="$BOARD/launcher.pids"

pause() { read -rp "Press Enter to go on. " _; }

# Is the board running? Its server holds this lock while it runs.
running() {
    [ -f "$BOARD/thea-server.lock" ] && ! flock -n "$BOARD/thea-server.lock" true 2>/dev/null
}

# Notes a program opened here, to close with the board.
opened() { # pid name
    echo "$1 $2" >> "$OPENED"
}

# Closes the programs opened here that are still the same programs.
close_opened() {
    [ -f "$OPENED" ] || return 0
    while read -r pid name; do
        if [ "$(cat "/proc/$pid/comm" 2>/dev/null)" = "${name:0:15}" ]; then
            kill -TERM "$pid" 2>/dev/null
        fi
    done < "$OPENED"
    rm -f "$OPENED"
}

# ----- the board's own window ------------------------------------------------
if [ "${1:-}" = --board-window ]; then
    printf '\033]0;TheaBBS board: %s\007' "$BOARD"
    echo "== The TheaBBS board in $BOARD"
    echo "== Close this window (or press Ctrl+C) to stop the board"
    echo "== and every TheaBBS program the launcher opened."
    echo
    touch "$BOARD/thea-server.log"
    tail -n 0 -F "$BOARD/thea-server.log" &
    TAIL=$!
    serve() {
        "$BIN/thea-server" "$BOARD/thea-server.toml" >>"$BOARD/thea-server.log" 2>&1 &
        SERVER=$!
        STARTED=$SECONDS
        echo "$SERVER" > "$BOARD/thea-server.pid"
    }
    echo $$ > "$BOARD/board-window.pid"
    serve
    # The menu's "Restart": the board stops and starts again, and the
    # programs it opened stay open.
    RESTART=0
    trap 'RESTART=1; kill -INT "$SERVER" 2>/dev/null' USR1
    stop() {
        trap '' HUP INT TERM
        kill -INT "$SERVER" 2>/dev/null
        wait "$SERVER" 2>/dev/null
        rm -f "$BOARD/thea-server.pid" "$BOARD/board-window.pid"
        close_opened
        kill "$TAIL" 2>/dev/null
        exit 0
    }
    trap stop HUP INT TERM
    while true; do
        wait "$SERVER"
        STATUS=$?
        # A signal ends the wait early: wait again until the server is gone.
        kill -0 "$SERVER" 2>/dev/null && continue
        [ "$RESTART" = 1 ] || break
        RESTART=0
        echo "== Restarting the board"
        serve
    done
    # The board stopped by itself (or from the menu): say why, then close.
    echo
    echo "== The board has stopped. The end of its log is above."
    # Stopped with an error as it started (M9 9.4): a newer build may not
    # open the board. From the source folder there is no package to go back
    # to: name the newest backup, and how to restore it.
    if [ "$STATUS" != 0 ] && [ $((SECONDS - STARTED)) -lt 60 ]; then
        newest=$(ls -1t "$BOARD"/backups/*.zip 2>/dev/null | head -1)
        echo
        echo "The board stopped as it started: the log above says why."
        if [ -n "$newest" ]; then
            echo "If it began after building a newer TheaBBS, go back to the version"
            echo "you had (git checkout, then this launcher builds it), and restore"
            echo "the newest backup, from $(date -r "$newest" '+%Y-%m-%d %H:%M'):"
            echo
            echo "    $BIN/thea-admin --config $BOARD restore $newest"
            echo
        fi
        read -rp "Press Enter to close this window. " _
        close_opened
        kill "$TAIL" 2>/dev/null
        rm -f "$BOARD/thea-server.pid" "$BOARD/board-window.pid"
        exit 1
    fi
    close_opened
    kill "$TAIL" 2>/dev/null
    rm -f "$BOARD/thea-server.pid" "$BOARD/board-window.pid"
    read -rt 30 -p "This window closes in 30 seconds (or press Enter). " _
    exit 0
fi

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
    if running; then
        echo "The board is running (its window shows its log)."
        return
    fi
    setsid x-terminal-emulator -e "$SRC/TheaBBS.sh" --board-window >/dev/null 2>&1 &
    for _ in $(seq 20); do
        sleep 0.5
        running && break
    done
    if running; then
        echo "The board is running in its own window. Close that window to stop it."
    else
        echo "The board did not start. The end of its log:"
        tail -n 15 "$BOARD/thea-server.log"
    fi
}

# Restarts the board in its window (after changing thea-server.toml).
restart_board() {
    local pid
    pid=$(cat "$BOARD/board-window.pid" 2>/dev/null)
    if [ -n "$pid" ] && [ "$(cat "/proc/$pid/comm" 2>/dev/null)" = TheaBBS.sh ]; then
        echo "Restarting the board..."
        kill -USR1 "$pid"
        sleep 1
        for _ in $(seq 20); do running && break; sleep 0.5; done
        running && echo "The board is running again." || echo "The board did not start again: see its window."
    else
        start_board
    fi
}

# Stops the board the way closing its window does.
stop_board() {
    local pid
    pid=$(cat "$BOARD/thea-server.pid" 2>/dev/null)
    if [ -n "$pid" ] && [ "$(cat "/proc/$pid/comm" 2>/dev/null)" = thea-server ]; then
        echo "Stopping the board..."
        kill -INT "$pid"
        while running; do sleep 0.3; done
    fi
}

terminal() {
    # Its own window; it closes with the board.
    setsid "$BIN/thea-term" "$@" >/dev/null 2>&1 &
    opened $! thea-term
}

approve() {
    echo "Waiting for your approval:"
    "$BIN/thea-admin" --config "$BOARD" user pending
    read -rp "Username to approve (Enter for none): " WHO
    if [ -n "$WHO" ]; then
        "$BIN/thea-admin" --config "$BOARD" user approve "$WHO"
    fi
}

# A list left from a board that has stopped names nothing of ours now.
running || rm -f "$OPENED"
# The board's window closes this menu too.
opened $$ TheaBBS.sh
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
    echo "  6) Stop the board and everything TheaBBS (same as closing its window)"
    echo "  7) Configuration (thea-conf: settings and members)"
    echo "  8) Screen builder (thea-build: make and change screens)"
    read -rp "Choose: " CHOICE
    case "$CHOICE" in
        1) terminal "$ADDRESS" ;;
        2) setsid "$BIN/thea-view" "$BOARD/screens" >/dev/null 2>&1 &
           opened $! thea-view ;;
        3) approve ;;
        4) less +G "$BOARD/thea-server.log" ;;
        5) restart_board ;;
        6) stop_board; exit 0 ;;
        7) setsid "$BIN/thea-conf" "$BOARD" >/dev/null 2>&1 &
           opened $! thea-conf ;;
        8) setsid "$BIN/thea-build" "$BOARD" >/dev/null 2>&1 &
           opened $! thea-build ;;
        *) echo "Type a number from 1 to 8." ;;
    esac
done
