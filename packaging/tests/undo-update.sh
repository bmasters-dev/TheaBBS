#!/usr/bin/env bash
# Tries undoing an update (M9 9.4) without root or apt: the package's preinst
# notes the backup, the board changes, then `theabbs-setup --undo-update`
# puts the earlier version back and restores the board. Runs in a user
# namespace (where `id -u` is 0) with stand-ins for apt, dpkg and runuser.
#
#   packaging/tests/undo-update.sh [folder with thea-admin]   (default target/debug)
set -euo pipefail
cd "$(dirname "$0")/../.."
BIN=$(realpath "${1:-target/debug}")
[ -x "$BIN/thea-admin" ] || { echo "undo-update: no thea-admin in $BIN (cargo build -p thea-admin)" >&2; exit 2; }
if ! unshare -r true 2>/dev/null; then
    echo "undo-update: skipped, user namespaces are off here"
    exit 0
fi

T=$(mktemp -d)
trap 'rm -rf "$T"' EXIT
B=$T/board
fail() { echo "undo-update: FAILED: $*" >&2; exit 1; }

# ----- stand-ins -------------------------------------------------------------
S=$T/stub
mkdir -p "$S"
ln -s "$BIN/thea-admin" "$S/thea-admin"
cat > "$S/runuser" <<'EOF'
#!/bin/sh
# runuser -u <user> -- command...: here, the same user.
shift 3; exec "$@"
EOF
cat > "$S/getent" <<EOF
#!/bin/sh
# The admin's home, where Check for updates keeps the version before.
[ "\$1" = passwd ] && echo "admin:x:1000:1000::$T/home:/bin/sh"
exit 0
EOF
cat > "$S/dpkg-query" <<EOF
#!/bin/sh
cat "$T/installed"
EOF
# What apt's lists have: one "package=version" a line.
cat > "$S/apt-cache" <<EOF
#!/bin/sh
[ "\$1" = show ] && grep -qx "\$2" "$T/available"
EOF
# Installs by noting the version, and runs the earlier version's preinst the
# way dpkg does for a downgrade: "upgrade <version being replaced>".
cat > "$S/apt-get" <<EOF
#!/bin/sh
echo "\$*" >> "$T/apt.log"
old=\$(cat "$T/installed")
for a in "\$@"; do
    case "\$a" in
        theabbs=*) new=\${a#theabbs=} ;;
        */theabbs_*_*.deb) v=\${a##*/theabbs_}; new=\${v%%_*} ;;
    esac
done
"$T/preinst" upgrade "\$old" || exit 1
echo "\$new" > "$T/installed"
EOF
chmod +x "$S"/*
sed -e "s#^BOARD=/var/lib/theabbs#BOARD=$B#" -e "s#/usr/bin/thea-admin#$BIN/thea-admin#" \
    packaging/debian/theabbs/preinst > "$T/preinst"
chmod +x "$T/preinst"

as_root() {
    PATH="$S:$PATH" THEABBS_BOARD_DIR=$B THEABBS_ADMIN=$BIN/thea-admin \
        THEABBS_APT_PREFS=$T/prefs unshare -r "$@"
}
join_mode() { "$BIN/thea-admin" --config "$B" join | cut -d: -f2 | tr -d ' '; }

# ----- an update from 0.8.0 to 0.9.0 ---------------------------------------
"$BIN/thea-admin" init "$B" --name "Undo test" >/dev/null
mkdir -p "$B/backups"
echo 0.8.0 > "$T/installed"
printf 'theabbs=0.8.0\ntheabbs-terminal=0.8.0\n' > "$T/available"
as_root "$T/preinst" upgrade 0.8.0 >/dev/null || fail "preinst"
[ -f "$B/backups/update-undo" ] || fail "preinst noted no backup"
grep -qx 'from=0.8.0' "$B/backups/update-undo" || fail "the note doesn't say 0.8.0"
backup=$(sed -n 's/^backup=//p' "$B/backups/update-undo")
[ -f "$backup" ] || fail "the noted backup $backup isn't there"
echo 0.9.0 > "$T/installed"
# The new version changed the board after the backup.
"$BIN/thea-admin" --config "$B" join open >/dev/null
[ "$(join_mode)" = open ] || fail "join open didn't take"

# ----- undo it ---------------------------------------------------------------
out=$(as_root bash packaging/theabbs-setup --undo-update 2>&1) || fail "--undo-update: $out"
grep -q 'install -y --allow-downgrades theabbs=0.8.0 theabbs-terminal=0.8.0' "$T/apt.log" \
    || fail "apt was asked: $(cat "$T/apt.log")"
[ "$(cat "$T/installed")" = 0.8.0 ] || fail "0.8.0 isn't installed again"
grep -qx 'Pin: version 0.9.0' "$T/prefs" || fail "0.9.0 isn't kept away"
[ "$(join_mode)" = approval ] || fail "the board wasn't restored (join is $(join_mode))"
[ ! -e "$B/backups/update-undo" ] || fail "the note is still there"
[ ! -e "$B/backups/undoing-update" ] || fail "the undoing mark is still there"
# The earlier version's preinst made no backup of the failed board.
[ "$(ls "$B"/backups/*.zip | wc -l)" = 1 ] || fail "the downgrade backed the board up again"
echo "$out" | grep -q 'Done. TheaBBS 0.8.0 is installed' || fail "it didn't say what it did: $out"

# ----- nothing to undo, and a version no longer to be had --------------------
out=$(as_root bash packaging/theabbs-setup --undo-update 2>&1) && fail "a second undo went on"
echo "$out" | grep -q "there's no update to undo" || fail "second undo said: $out"
echo 0.8.0 > "$T/installed"
as_root "$T/preinst" upgrade 0.8.0 >/dev/null || fail "preinst, second time"
echo 0.9.1 > "$T/installed"
: > "$T/available"
out=$(as_root bash packaging/theabbs-setup --undo-update 2>&1) && fail "undo without the package went on"
echo "$out" | grep -q "isn't in apt's cache or what Check for updates kept" || fail "missing package said: $out"
[ "$(cat "$T/installed")" = 0.9.1 ] || fail "the installed version changed"
[ -f "$B/backups/update-undo" ] || fail "the note went, though nothing was undone"

# ----- the version before, kept by Check for updates (D-115) ----------------
K=$T/home/.cache/theabbs/updates
mkdir -p "$K"
touch "$K/theabbs_0.8.0_amd64.deb" "$K/theabbs-terminal_0.8.0_amd64.deb"
out=$(as_root bash packaging/theabbs-setup --undo-update 2>&1) || fail "undo from the kept packages: $out"
tail -1 "$T/apt.log" | grep -q "$K/theabbs_0.8.0_amd64.deb" || fail "apt wasn't given the kept packages: $(tail -1 "$T/apt.log")"
[ "$(cat "$T/installed")" = 0.8.0 ] || fail "0.8.0 isn't installed from the kept packages"

echo "undo-update: all good"
