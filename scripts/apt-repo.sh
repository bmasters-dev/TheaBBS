#!/bin/bash
# apt-repo.sh build|publish: the TheaBBS package source (D-86, plan-m8.md
# 8.5), served by GitHub Pages from the repository's gh-pages branch at
# https://bmasters-dev.github.io/TheaBBS/apt
#
#   build    makes target/dist/pages/apt from the gh-pages branch (if any)
#            plus the packages in target/dist/debs, and signs it
#   publish  build, then commits and pushes the gh-pages branch
#
# Signing: THEABBS_GNUPGHOME (default ~/TheaBBS_Secrets/gnupg) holds the
# release key's signing subkey; THEABBS_SIGNING_KEY names it (a
# fingerprint). Keeps the newest KEEP versions of each package (default 3).
set -euo pipefail
cd "$(dirname "$0")/.."

MODE=${1:-}
case "$MODE" in build|publish) ;; *) echo "usage: scripts/apt-repo.sh build|publish" >&2; exit 2 ;; esac
REPO=bmasters-dev/TheaBBS
PAGES=target/dist/pages
APT=$PAGES/apt
SUITE=stable
KEEP=${KEEP:-3}
export GNUPGHOME=${THEABBS_GNUPGHOME:-$HOME/TheaBBS_Secrets/gnupg}
KEY=${THEABBS_SIGNING_KEY:-}

die() { echo "apt-repo: $*" >&2; exit 1; }
[ -n "$KEY" ] || die "THEABBS_SIGNING_KEY is not set (the signing subkey's fingerprint)"
gpg --batch --list-secret-keys "$KEY" >/dev/null 2>&1 || die "no secret key $KEY in $GNUPGHOME"
ls target/dist/debs/*.deb >/dev/null 2>&1 || die "no packages in target/dist/debs: run scripts/build-debs.sh first"

# The branch as it is on GitHub, or a new one.
rm -rf "$PAGES"
if git ls-remote --exit-code --heads origin gh-pages >/dev/null 2>&1; then
    git clone -q --depth 1 --branch gh-pages "https://github.com/$REPO.git" "$PAGES"
else
    mkdir -p "$PAGES" && git -C "$PAGES" init -q -b gh-pages
fi
mkdir -p "$APT/pool/main"
touch "$PAGES/.nojekyll"

cp target/dist/debs/*.deb "$APT/pool/main/"
# The newest $KEEP versions of each package and architecture stay.
for group in $(ls "$APT/pool/main" | sed -n 's/^\([^_]*\)_[^_]*_\([^.]*\)\.deb$/\1_\2/p' | sort -u); do
    pkg=${group%_*} arch=${group##*_}
    ls "$APT"/pool/main/"${pkg}"_*_"${arch}".deb \
        | while read -r f; do printf '%s\t%s\n' "$(dpkg-deb -f "$f" Version)" "$f"; done \
        | sort -t$'\t' -k1,1 -V -r | tail -n +$((KEEP + 1)) | cut -f2 | xargs -r rm -f
done

rm -rf "$APT/dists"
for arch in amd64 arm64; do
    dir=$APT/dists/$SUITE/main/binary-$arch
    mkdir -p "$dir"
    (cd "$APT" && apt-ftparchive --arch "$arch" packages pool/main) > "$dir/Packages"
    gzip -9nk "$dir/Packages"
done
(cd "$APT" && apt-ftparchive \
    -o APT::FTPArchive::Release::Origin=TheaBBS \
    -o APT::FTPArchive::Release::Label=TheaBBS \
    -o APT::FTPArchive::Release::Suite=$SUITE \
    -o APT::FTPArchive::Release::Codename=$SUITE \
    -o APT::FTPArchive::Release::Architectures="amd64 arm64" \
    -o APT::FTPArchive::Release::Components=main \
    -o APT::FTPArchive::Release::Description="TheaBBS packages for Debian 13" \
    release "dists/$SUITE") > "$APT/release.tmp"
mv "$APT/release.tmp" "$APT/dists/$SUITE/Release"
gpg --batch --yes --local-user "$KEY!" --clearsign -o "$APT/dists/$SUITE/InRelease" "$APT/dists/$SUITE/Release"
gpg --batch --yes --local-user "$KEY!" --armor --detach-sign -o "$APT/dists/$SUITE/Release.gpg" "$APT/dists/$SUITE/Release"
gpg --batch --armor --export "$KEY" > "$APT/theabbs.asc"
# The same file the terminal package adds (D-87).
cp packaging/apt/theabbs.sources "$APT/theabbs.sources"
cp packaging/install.sh "$PAGES/install.sh"
# The key apt checks with must be the one the packages carry.
cmp -s "$APT/theabbs.asc" "${THEABBS_PUBLIC_KEY:-packaging/apt/theabbs.asc}" \
    || die "packaging/apt/theabbs.asc is not $KEY's public key"
cat > "$PAGES/index.html" <<'HTML'
<!DOCTYPE html>
<html lang="en"><meta charset="utf-8"><title>TheaBBS packages</title>
<body style="font-family: sans-serif; max-width: 40em; margin: 2em auto">
<h1>TheaBBS packages for Debian 13</h1>
<p>To run a board:</p>
<pre>curl -fsSL https://bmasters-dev.github.io/TheaBBS/install.sh | sudo bash</pre>
<p>To visit boards, download <code>theabbs-terminal</code> from the
<a href="https://github.com/bmasters-dev/TheaBBS/releases/latest">latest release</a> and open it, or:</p>
<pre>curl -fsSL https://bmasters-dev.github.io/TheaBBS/install.sh | sudo bash -s -- --terminal</pre>
<p>Either way, TheaBBS then updates with your other packages.</p>
<p><a href="https://github.com/bmasters-dev/TheaBBS">TheaBBS on GitHub</a></p>
</body></html>
HTML
echo "== $APT: $(ls "$APT/pool/main" | wc -l) packages, signed by $KEY"

if [ "$MODE" = publish ]; then
    # The main repository's own way of signing in to GitHub, so the token
    # never appears on a command line.
    helper=$(git config --get credential.https://github.com.helper) \
        || die "this repository has no GitHub credential helper"
    git -C "$PAGES" config credential.https://github.com.helper "$helper"
    git -C "$PAGES" add -A
    git -C "$PAGES" -c user.name=bmasters-dev \
        -c user.email=227935806+bmasters-dev@users.noreply.github.com \
        commit -q -m "Package source: $(ls target/dist/debs | tr '\n' ' ')"
    git -C "$PAGES" push -q "https://github.com/$REPO.git" gh-pages
    echo "== published: https://bmasters-dev.github.io/TheaBBS/apt"
fi
