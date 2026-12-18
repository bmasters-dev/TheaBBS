#!/bin/bash
# build-debs.sh [amd64|arm64]: the two Debian packages (D-86, D-87,
# plan-m8.md 8.1) into target/dist/debs/:
#   theabbs           the board: thea-server, thea-admin, thea-conf, setup,
#                     and theabbs-board, which runs it in a window (D-89);
#                     needs the terminal
#   theabbs-terminal  for members: thea-term, thea-view, the fonts and
#                     icons, and the package source with its key, so a
#                     downloaded .deb installs alone and then keeps itself
#                     up to date
# The source's public key is packaging/apt/theabbs.asc, or the file
# THEABBS_PUBLIC_KEY names. With THEABBS_NO_SOURCE=1 the terminal carries
# no package source and no key (D-110: before the release key exists);
# it then updates only by installing a newer .deb.
# Built with dpkg-deb, the libraries each program needs found by
# dpkg-shlibdeps. Release builds go to $CARGO_TARGET_DIR (default
# target/dist/build).
set -euo pipefail
cd "$(dirname "$0")/.."

ARCH=${1:-$(dpkg --print-architecture)}
case "$ARCH" in
    amd64) TRIPLE=x86_64-unknown-linux-gnu ;;
    arm64) TRIPLE=aarch64-unknown-linux-gnu ;;
    *) echo "build-debs: unknown architecture $ARCH (amd64 or arm64)" >&2; exit 2 ;;
esac
CRATE_VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
# Debian sorts ~ before anything: 0.8.0~dev comes before 0.8.0.
VERSION=${CRATE_VERSION/-/\~}
OUT=target/dist/debs
STAGE=target/dist/stage
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$PWD/target/dist/build}
MAINTAINER="TheaBBS <227935806+bmasters-dev@users.noreply.github.com>"
HOMEPAGE=https://github.com/bmasters-dev/TheaBBS

die() { echo "build-debs: $*" >&2; exit 1; }

PUBLIC_KEY=${THEABBS_PUBLIC_KEY:-packaging/apt/theabbs.asc}
NO_SOURCE=${THEABBS_NO_SOURCE:-}
if [ -n "$NO_SOURCE" ]; then
    echo "build-debs: THEABBS_NO_SOURCE is set: the terminal carries no package source or key"
else
[ -f "$PUBLIC_KEY" ] || die "no public key at $PUBLIC_KEY (made with the release key, FOR-YOU.md; THEABBS_PUBLIC_KEY names another)"
grep -q 'BEGIN PGP PUBLIC KEY BLOCK' "$PUBLIC_KEY" || die "$PUBLIC_KEY is not an armored public key"
fi

echo "== building TheaBBS $VERSION for $ARCH"
scripts/build-addons.sh
if [ "$ARCH" = "$(dpkg --print-architecture)" ]; then
    cargo build --release --locked -p thea-server -p thea-admin -p thea-conf -p thea-build -p thea-term -p thea-view
    BIN=$CARGO_TARGET_DIR/release
    STRIP=strip
else
    cargo build --release --locked --target "$TRIPLE" \
        -p thea-server -p thea-admin -p thea-conf -p thea-build -p thea-term -p thea-view
    BIN=$CARGO_TARGET_DIR/$TRIPLE/release
    STRIP=${TRIPLE%%-unknown*}-linux-gnu-strip
fi
rm -rf "$STAGE" && mkdir -p "$OUT" "$STAGE"

# A man page from a program's --help (or usage) text.
man_page() { # program summary out
    local text
    text=$("$BIN/$1" --help 2>&1 || true)
    [ "$ARCH" = "$(dpkg --print-architecture)" ] || text="See $1 --help."
    {
        echo ".TH ${1^^} 1 \"\" \"TheaBBS $CRATE_VERSION\" \"TheaBBS\""
        echo ".SH NAME"
        echo "$1 \\- $2"
        echo ".SH DESCRIPTION"
        echo ".nf"
        printf '%s\n' "$text" | sed 's/\\/\\\\/g; s/^\./\\\&./; s/^'"'"'/\\\&'"'"'/'
        echo ".fi"
        echo ".SH SEE ALSO"
        echo "The guides: $HOMEPAGE/wiki"
    } | gzip -9n > "$3"
}

copyright() { # package out
    cat > "$2" <<TXT
Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/
Upstream-Name: TheaBBS
Source: $HOMEPAGE

Files: *
Copyright: 2026 The TheaBBS authors
License: Apache-2.0
 On Debian systems, the full text of the Apache License 2.0 is in
 /usr/share/common-licenses/Apache-2.0.
TXT
    if [ "$1" = theabbs-terminal ]; then
        cat >> "$2" <<TXT

Files: usr/share/theabbs/fonts/*
Copyright: Their authors, as each font's LICENSE file beside it says
License: OFL-1.1
 Each font's licence is in usr/share/theabbs/fonts/LICENSE-*.txt.
TXT
    fi
}

changelog() { # package out
    printf '%s (%s) unstable; urgency=medium\n\n  * What changed: /usr/share/doc/%s/CHANGELOG.md.gz\n    and %s/releases\n\n -- %s  %s\n' \
        "$1" "$VERSION" "$1" "$HOMEPAGE" "$MAINTAINER" "$(date -R -d @"$(git log -1 --format=%ct)")" \
        | gzip -9n > "$2"
}

# Fills in a package's control file and builds it.
finish() { # package arch depends recommends description...
    local pkg=$1 arch=$2 depends=$3 recommends=$4 desc=$5 long=$6
    local root=$STAGE/$pkg
    mkdir -p "$root/DEBIAN" "$root/usr/share/doc/$pkg"
    copyright "$pkg" "$root/usr/share/doc/$pkg/copyright"
    changelog "$pkg" "$root/usr/share/doc/$pkg/changelog.gz"
    if [ -f "packaging/lintian/$pkg" ]; then
        mkdir -p "$root/usr/share/lintian/overrides"
        cp "packaging/lintian/$pkg" "$root/usr/share/lintian/overrides/$pkg"
    fi
    gzip -9nc CHANGELOG.md > "$root/usr/share/doc/$pkg/CHANGELOG.md.gz"
    local size
    size=$(du -sk --exclude=DEBIAN "$root" | cut -f1)
    {
        echo "Package: $pkg"
        echo "Version: $VERSION"
        echo "Architecture: $arch"
        echo "Maintainer: $MAINTAINER"
        echo "Installed-Size: $size"
        [ -z "$depends" ] || echo "Depends: $depends"
        [ -z "$recommends" ] || echo "Recommends: $recommends"
        echo "Section: net"
        echo "Priority: optional"
        echo "Homepage: $HOMEPAGE"
        echo "Description: $desc"
        printf '%s\n' "$long" | fold -s -w 72 | sed 's/ *$//; s/^/ /; s/^ $/ ./'
    } > "$root/DEBIAN/control"
    find "$root" -type d -exec chmod 755 {} +
    find "$root/usr" -type f -exec chmod 644 {} +
    [ ! -d "$root/usr/bin" ] || chmod 755 "$root"/usr/bin/*
    [ ! -d "$root/usr/sbin" ] || chmod 755 "$root"/usr/sbin/*
    local deb=$OUT/${pkg}_${VERSION}_${arch}.deb
    dpkg-deb --root-owner-group -Zxz --build "$root" "$deb" >/dev/null
    echo "== $deb ($(du -h "$deb" | cut -f1))"
}

# The libraries the programs need, as Debian package names.
shlibs() { # binaries...
    local tmp
    tmp=$(mktemp -d)
    mkdir -p "$tmp/debian"
    printf 'Source: theabbs\n\nPackage: x\nArchitecture: any\n' > "$tmp/debian/control"
    local abs=()
    for b in "$@"; do abs+=("$(realpath "$b")"); done
    (cd "$tmp" && DEB_HOST_ARCH=$ARCH dpkg-shlibdeps -O "${abs[@]}" 2>/dev/null) \
        | sed -n 's/^shlibs:Depends=//p'
    rm -rf "$tmp"
}

# ----- theabbs ---------------------------------------------------------------
root=$STAGE/theabbs
mkdir -p "$root/usr/bin" "$root/usr/sbin" "$root/usr/share/theabbs" "$root/usr/share/man/man1" \
    "$root/usr/share/man/man8" "$root/usr/share/theabbs/board" "$root/usr/lib/sysusers.d" \
    "$root/usr/lib/tmpfiles.d" "$root/usr/share/applications" "$root/usr/share/doc/theabbs"
for p in thea-server thea-admin thea-conf thea-build; do
    install -m 755 "$BIN/$p" "$root/usr/bin/$p"
    $STRIP "$root/usr/bin/$p"
done
install -m 755 packaging/theabbs-setup "$root/usr/sbin/theabbs-setup"
install -m 755 packaging/board/theabbs-board "$root/usr/bin/theabbs-board"
install -m 644 packaging/board/sandbox.conf "$root/usr/share/theabbs/board/sandbox.conf"
{
    echo '.TH THEABBS-BOARD 1 "" "TheaBBS '"$CRATE_VERSION"'" "TheaBBS"'
    echo '.SH NAME'
    echo 'theabbs-board \- runs the TheaBBS board while its window is open'
    echo '.SH DESCRIPTION'
    echo '.nf'
    sed -n '2,6p' packaging/board/theabbs-board | sed 's/^# \{0,1\}//'
    echo '.fi'
} | gzip -9n > "$root/usr/share/man/man1/theabbs-board.1.gz"
man_page thea-server "runs a TheaBBS board" "$root/usr/share/man/man1/thea-server.1.gz"
man_page thea-admin "sets up and looks after a TheaBBS board from the command line" "$root/usr/share/man/man1/thea-admin.1.gz"
man_page thea-conf "sets up and looks after a TheaBBS board in a window" "$root/usr/share/man/man1/thea-conf.1.gz"
man_page thea-build "makes and changes a TheaBBS board's screens in a window" "$root/usr/share/man/man1/thea-build.1.gz"
{
    echo '.TH THEABBS-SETUP 8 "" "TheaBBS '"$CRATE_VERSION"'" "TheaBBS"'
    echo '.SH NAME'
    echo 'theabbs-setup \- makes the packaged TheaBBS board, moves one in, or undoes an update'
    echo '.SH DESCRIPTION'
    echo '.nf'
    sed -n '2,10p' packaging/theabbs-setup | sed 's/^# \{0,1\}//'
    echo '.fi'
} | gzip -9n > "$root/usr/share/man/man8/theabbs-setup.8.gz"
cp -r starter "$root/usr/share/theabbs/starter"
rm -f "$root/usr/share/theabbs/starter/gen_starter.py"
cp packaging/theabbs.sysusers "$root/usr/lib/sysusers.d/theabbs.conf"
cp packaging/theabbs.tmpfiles "$root/usr/lib/tmpfiles.d/theabbs.conf"
cp packaging/applications/org.theabbs.Conf.desktop packaging/applications/org.theabbs.Board.desktop \
    packaging/applications/org.theabbs.Build.desktop \
    "$root/usr/share/applications/"
mkdir -p "$root/usr/share/doc/theabbs/guides"
cp guides/admin.md guides/conf.md guides/addons.md "$root/usr/share/doc/theabbs/guides/"
mkdir -p "$root/DEBIAN"
install -m 755 packaging/debian/theabbs/* "$root/DEBIAN/"
deps=$(shlibs "$root/usr/bin/thea-server" "$root/usr/bin/thea-admin" "$root/usr/bin/thea-conf" "$root/usr/bin/thea-build")
finish theabbs "$ARCH" "theabbs-terminal (= $VERSION), $deps, systemd, libpam-systemd, passwd" \
    "ffmpeg" \
    "graphical bulletin board system: the board" \
    "TheaBBS is a bulletin board system for today, drawn in its own terminal: forums, end-to-end encrypted mail and private chat, chat rooms, file libraries, add-ons and screens the admin designs.

This package is the board: the server, which runs in a sandbox only while its window (TheaBBS Board in the menu) is open, and the tools to set it up and look after it (thea-conf in a window, thea-admin on the command line), and the screen builder (thea-build). Nothing starts with the computer. After installing, make the board with: sudo theabbs-setup"

# ----- theabbs-terminal ------------------------------------------------------
root=$STAGE/theabbs-terminal
mkdir -p "$root/usr/bin" "$root/usr/share/applications" "$root/usr/share/man/man1" "$root/usr/share/doc/theabbs-terminal" \
    "$root/usr/share/theabbs/apt" "$root/usr/share/icons" "$root/usr/share/keyrings"
cp -r assets/fonts "$root/usr/share/theabbs/fonts"
cp -r assets/icons/hicolor "$root/usr/share/icons/hicolor"
# The programs look for share/theabbs/icons/hicolor.
ln -s ../icons "$root/usr/share/theabbs/icons"
if [ -z "$NO_SOURCE" ]; then
    install -m 644 "$PUBLIC_KEY" "$root/usr/share/keyrings/theabbs.asc"
    install -m 644 packaging/apt/theabbs.sources "$root/usr/share/theabbs/apt/theabbs.sources"
    SOURCE_NOTE='It also adds the TheaBBS package source, so TheaBBS updates with the system'"'"'s other packages; put "Enabled: no" in /etc/apt/sources.list.d/theabbs.sources to stop that.'
else
    rmdir "$root/usr/share/theabbs/apt" "$root/usr/share/keyrings"
    SOURCE_NOTE='To update TheaBBS, install the newer .deb from its releases page.'
fi
mkdir -p "$root/DEBIAN"
install -m 755 packaging/debian/theabbs-terminal/* "$root/DEBIAN/"
for p in thea-term thea-view; do
    install -m 755 "$BIN/$p" "$root/usr/bin/$p"
    $STRIP "$root/usr/bin/$p"
done
man_page thea-term "the TheaBBS terminal: visits TheaBBS boards" "$root/usr/share/man/man1/thea-term.1.gz"
man_page thea-view "shows TheaBBS screens while they are made" "$root/usr/share/man/man1/thea-view.1.gz"
# The viewer is opened by the builder and the admin app, not from the menu: its
# entry is hidden, and gives its windows their icon in the panel (D-112).
cp packaging/applications/org.theabbs.Term.desktop packaging/applications/org.theabbs.View.desktop \
    "$root/usr/share/applications/"
mkdir -p "$root/usr/share/doc/theabbs-terminal/guides"
cp guides/terminal.md "$root/usr/share/doc/theabbs-terminal/guides/"
deps=$(shlibs "$root/usr/bin/thea-term" "$root/usr/bin/thea-view")
finish theabbs-terminal "$ARCH" "$deps" \
    "ca-certificates, gstreamer1.0-plugins-base, gstreamer1.0-plugins-good, gstreamer1.0-libav" \
    "graphical bulletin board system: the terminal" \
    "TheaBBS is a bulletin board system for today, drawn in its own terminal: forums, end-to-end encrypted mail and private chat, chat rooms, file libraries and screens each board designs.

This package is the terminal members visit boards with, and thea-view, which shows screens while they are made. $SOURCE_NOTE"
