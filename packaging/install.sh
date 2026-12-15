#!/bin/bash
# Installs TheaBBS on Debian 13 (D-87):
#
#   curl -fsSL https://bmasters-dev.github.io/TheaBBS/install.sh | sudo bash
#
# It adds the signed TheaBBS package source, installs the board (and the
# terminal with it) with apt, and runs theabbs-setup to make the board.
# From then on TheaBBS updates with your other packages. With
# --terminal it installs only the terminal, for visiting boards.
set -euo pipefail
BASE=https://bmasters-dev.github.io/TheaBBS/apt
PKG=theabbs
case "${1:-}" in
    --terminal) PKG=theabbs-terminal ;;
    "") ;;
    *) echo "usage: install.sh [--terminal]" >&2; exit 2 ;;
esac
die() { echo "install.sh: $*" >&2; exit 1; }

[ "$(id -u)" = 0 ] || die "run it as root: curl -fsSL $BASE/../install.sh | sudo bash"
. /etc/os-release
[ "${ID:-}" = debian ] && [ "${VERSION_ID:-}" = 13 ] \
    || die "TheaBBS packages are for Debian 13; this is ${PRETTY_NAME:-an unknown system}"
case "$(dpkg --print-architecture)" in
    amd64|arm64) ;;
    *) die "TheaBBS packages are for amd64 and arm64 only" ;;
esac
command -v curl >/dev/null || die "curl is needed: apt install curl"

if grep -rqs 'bmasters-dev\.github\.io/TheaBBS/apt' /etc/apt/sources.list /etc/apt/sources.list.d/; then
    echo "== The TheaBBS package source is there already"
else
    echo "== Adding the TheaBBS package source"
    tmp=$(mktemp -d)
    trap 'rm -rf "$tmp"' EXIT
    curl -fsSL "$BASE/theabbs.asc" -o "$tmp/theabbs.asc"
    curl -fsSL "$BASE/theabbs.sources" -o "$tmp/theabbs.sources"
    grep -q 'BEGIN PGP PUBLIC KEY BLOCK' "$tmp/theabbs.asc" || die "the key didn't download properly"
    install -m 644 "$tmp/theabbs.asc" /usr/share/keyrings/theabbs.asc
    install -m 644 "$tmp/theabbs.sources" /etc/apt/sources.list.d/theabbs.sources
fi

echo "== Installing $PKG"
apt-get update
apt-get install -y "$PKG"

if [ "$PKG" = theabbs ]; then
    if [ -e /var/lib/theabbs/thea-server.toml ]; then
        echo "== The board is set up already: it updates with your other packages from now on."
    elif [ -r /dev/tty ]; then
        echo "== Making the board"
        theabbs-setup < /dev/tty
    else
        echo "== Installed. Make the board with: sudo theabbs-setup"
    fi
else
    echo "== Installed. Find TheaBBS Terminal in your menu."
fi
