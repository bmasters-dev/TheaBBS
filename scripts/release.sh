#!/usr/bin/env bash
# Builds a TheaBBS release, and with "publish" puts it on GitHub (D-77).
#
#   scripts/release.sh build      the Linux build in target/dist/, for any version
#   scripts/release.sh publish    build, tag vX.Y.Z, push the tag, make the GitHub release,
#                                 and add the Debian packages to the package source
#
# The packages (D-86) are built for each of DEB_ARCHES (default amd64, D-108)
# and signed for the package source with the release key (scripts/apt-repo.sh).
# Until that key exists, THEABBS_NO_SOURCE=1 releases the packages without the
# package source (D-110): they install from the release page, and update by
# installing a newer one. Each release also carries the Cloud Nine demo board.
#
# The version is the one in Cargo.toml. docs/releasing.md has the whole routine.
set -euo pipefail
cd "$(dirname "$0")/.."

REPO="bmasters-dev/TheaBBS"
PROGRAMS=(thea-server thea-term thea-admin thea-conf thea-build thea-view)
VERSION=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)
ARCH=$(uname -m)
NAME="theabbs-$VERSION-linux-$ARCH"
DIST="$PWD/target/dist"
TARBALL="$DIST/$NAME.tar.gz"

die() { echo "release: $*" >&2; exit 1; }

build() {
    echo "== building TheaBBS $VERSION for $ARCH"
    scripts/build-addons.sh
    CARGO_TARGET_DIR="$DIST/build" cargo build --release --locked \
        $(printf -- '-p %s ' "${PROGRAMS[@]}")
    local out="$DIST/$NAME"
    rm -rf "$out" "$TARBALL" "$TARBALL.sha256"
    mkdir -p "$out/bin" "$out/share/theabbs"
    for p in "${PROGRAMS[@]}"; do
        install -m 755 "$DIST/build/release/$p" "$out/bin/$p"
        strip "$out/bin/$p"
    done
    cp -r assets/fonts assets/icons "$out/share/theabbs/"
    cp -r starter "$out/share/theabbs/starter"
    rm -f "$out/share/theabbs/starter/gen_starter.py"
    cp -r guides "$out/guides"
    cp LICENSE CHANGELOG.md TheaBBS.sh "$out/"
    cat > "$out/README.txt" <<TXT
TheaBBS $VERSION for Linux ($ARCH). Alpha software: keep backups.

Needs GTK 4 and GStreamer. On Debian 13 or Ubuntu 24.04 and later:

    sudo apt install libgtk-4-1 gstreamer1.0-plugins-base gstreamer1.0-plugins-good gstreamer1.0-libav

Then run ./TheaBBS.sh: it sets up a board in ~/myboard and calls it.

The programs are in bin/: thea-server (the board), thea-term (the terminal callers use),
thea-conf (the configuration app), thea-admin (the same from the command line),
thea-build (the screen builder) and thea-view (the screen viewer). They find their fonts, icons and starter board in
share/theabbs/, so keep the folders together, or copy bin/ and share/ under a prefix such
as /usr/local. The guides are in guides/.

https://github.com/$REPO
TXT

    echo "== trying it"
    local try
    try=$(mktemp -d)
    "$out/bin/thea-admin" --version | grep -qx "thea-admin $VERSION" || die "wrong version in thea-admin"
    for p in "${PROGRAMS[@]}"; do "$out/bin/$p" --version >/dev/null || die "$p --version failed"; done
    # A board made by the packaged admin, which must take the packaged
    # starter board (marked for the test) and not the source tree's.
    touch "$out/share/theabbs/starter/documents/release-check"
    env -u THEABBS_SHARE "$out/bin/thea-admin" init "$try/board" --name "Release check" >/dev/null \
        || die "thea-admin init failed"
    rm "$out/share/theabbs/starter/documents/release-check"
    [ -f "$try/board/documents/release-check" ] || die "the release did not find its own starter board"
    rm -rf "$try"

    tar -C "$DIST" -czf "$TARBALL" "$NAME"
    (cd "$DIST" && sha256sum "$NAME.tar.gz" > "$NAME.tar.gz.sha256")
    echo "== $TARBALL ($(du -h "$TARBALL" | cut -f1))"
}

# The Cloud Nine demo board (D-108), filled and ready, for the release page.
# Its keys are left out, so each copy makes its own when it first starts.
DEMO="$DIST/cloud-nine-demo-$VERSION.tar.gz"
demo() {
    [ -d demo/cloud-nine/raw ] || die "demo/cloud-nine/raw/ is missing: the demo's art is made with ComfyUI (demo/cloud-nine/README.md)"
    local work="$DIST/demo"
    rm -rf "$work" "$DEMO" "$DEMO.sha256"
    mkdir -p "$work"
    demo/cloud-nine/build.sh "$work/cloud-nine" 28930
    rm -rf "$work/cloud-nine/tls" "$work/cloud-nine/keys" "$work/cloud-nine/thea-server.lock"
    tar -C "$work" -czf "$DEMO" cloud-nine
    (cd "$DIST" && sha256sum "$(basename "$DEMO")" > "$(basename "$DEMO").sha256")
    echo "== $DEMO ($(du -h "$DEMO" | cut -f1))"
}

# The CHANGELOG section of this version, without its heading.
notes() {
    awk -v v="## [$VERSION]" '
        index($0, v) == 1 { on = 1; next }
        on && /^## / { exit }
        on { print }' CHANGELOG.md
}

publish() {
    [[ "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || die "Cargo.toml says $VERSION: set the release version first"
    [ "$(git branch --show-current)" = main ] || die "not on main"
    [ -z "$(git status --porcelain)" ] || die "uncommitted changes"
    git fetch -q origin main
    [ "$(git rev-parse HEAD)" = "$(git rev-parse origin/main)" ] || die "main is not the same as on GitHub: push first"
    git rev-parse -q --verify "refs/tags/v$VERSION" >/dev/null && die "v$VERSION is already tagged"
    [ -n "$(notes | tr -d '[:space:]')" ] || die "CHANGELOG.md has no section ## [$VERSION]"
    if [ -n "${THEABBS_NO_SOURCE:-}" ]; then
        echo "== THEABBS_NO_SOURCE: the packages go on the release page only, with no package source"
        export THEABBS_NO_SOURCE
    else
        [ -n "${THEABBS_SIGNING_KEY:-}" ] || die "THEABBS_SIGNING_KEY is not set: the packages can't be signed (THEABBS_NO_SOURCE=1 releases them without the package source)"
    fi

    scripts/check.sh
    build
    rm -rf "$DIST/debs"
    local arch
    for arch in ${DEB_ARCHES:-amd64}; do
        scripts/build-debs.sh "$arch"
    done
    lintian --fail-on error,warning "$DIST"/debs/*.deb || die "lintian found problems in the packages"
    demo

    local token
    token=$(printf 'protocol=https\nhost=github.com\n\n' | git credential fill | sed -n 's/^password=//p')
    [ -n "$token" ] || die "no GitHub token from the git credential helper"
    api() { curl -fsS -H @<(printf 'Authorization: Bearer %s\nAccept: application/vnd.github+json\n' "$token") "$@"; }

    git tag -a "v$VERSION" -m "TheaBBS $VERSION"
    git push -q origin "v$VERSION"

    local body id
    # Alpha (0.x) releases are marked as pre-releases on GitHub.
    body=$(notes | python3 -I -c 'import json,sys
v, pre = sys.argv[1], sys.argv[1].startswith("0.")
print(json.dumps({"tag_name": "v"+v, "name": "TheaBBS "+v, "body": sys.stdin.read().strip(), "prerelease": pre}))' "$VERSION")
    id=$(api -X POST "https://api.github.com/repos/$REPO/releases" -d "$body" \
        | python3 -I -c 'import json,sys; print(json.load(sys.stdin)["id"])')
    for f in "$TARBALL" "$TARBALL.sha256" "$DIST"/debs/*.deb "$DEMO" "$DEMO.sha256"; do
        api -X POST -H "Content-Type: application/octet-stream" --data-binary @"$f" \
            "https://uploads.github.com/repos/$REPO/releases/$id/assets?name=$(basename "$f")" >/dev/null
    done
    [ -n "${THEABBS_NO_SOURCE:-}" ] || scripts/apt-repo.sh publish
    echo "== released: https://github.com/$REPO/releases/tag/v$VERSION"
}

case "${1:-}" in
    build) build ;;
    demo) demo ;;
    publish) publish ;;
    *) echo "usage: scripts/release.sh build|demo|publish" >&2; exit 2 ;;
esac
