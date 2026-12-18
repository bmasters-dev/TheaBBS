#!/usr/bin/env bash
# Everything a change must pass before it is committed. Run from anywhere.
set -euo pipefail
cd "$(dirname "$0")/.."

step() { printf '\n== %s\n' "$*"; }

step "format"
cargo fmt --all --check

step "clippy (warnings are errors)"
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings

step "tests"
cargo test --workspace --all-features --locked

step "packaging: undoing an update (M9 9.4)"
cargo build --locked --quiet -p thea-admin
packaging/tests/undo-update.sh "${CARGO_TARGET_DIR:-target}/debug"

step "add-ons: format, clippy (built for wasm32-wasip2)"
cargo fmt --manifest-path addons/Cargo.toml --all --check
# One add-on at a time: checked together, cargo would give each the hooks
# (features of theabbs-addon) of every other.
for pkg in $(sed -n '/^members = \[/,/\]/p' addons/Cargo.toml | grep -o '"[a-z_-]*"' | tr -d '"'); do
    cargo clippy --manifest-path addons/Cargo.toml -p "$pkg" --all-targets --locked \
        --target-dir target/addons -- -D warnings
done
# The add-on crate also builds for the computer, where its pretend board
# runs an add-on's tests: checked and tested that way, every hook on.
host=$(rustc -vV | sed -n 's/^host: //p')
cargo clippy --manifest-path addons/Cargo.toml -p theabbs-addon --all-targets --all-features \
    --locked --target "$host" --target-dir target/addons -- -D warnings
cargo test --manifest-path addons/Cargo.toml -p theabbs-addon --all-features --locked \
    --target "$host" --target-dir target/addons
# The samples' own tests, on the pretend board, one at a time as above.
for pkg in $(sed -n '/^members = \[/,/\]/p' addons/Cargo.toml | grep -o '"[a-z_-]*"' | tr -d '"'); do
    [ "$pkg" = theabbs-addon ] && continue
    cargo test --manifest-path addons/Cargo.toml -p "$pkg" --locked --quiet \
        --target "$host" --target-dir target/addons
done

step "security advisories"
if command -v cargo-audit >/dev/null; then
    cargo audit --deny warnings
else
    echo "cargo-audit not installed: skipped (cargo install cargo-audit)"
fi

step "version and changelog"
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)
case "$version" in
    *-dev) heading="## [Unreleased]" ;;
    *) heading="## [$version]" ;;
esac
grep -qF "$heading" CHANGELOG.md || { echo "CHANGELOG.md needs a section $heading (version $version)"; exit 1; }
echo "$version: CHANGELOG.md has $heading"
addons=$(sed -n 's/^version = "\(.*\)"$/\1/p' addons/Cargo.toml | head -n 1)
[ "$addons" = "$version" ] || { echo "addons/Cargo.toml says $addons, Cargo.toml $version: keep them the same"; exit 1; }

step "forbidden names"
scripts/check-names.sh --if-listed

printf '\nAll checks passed.\n'
