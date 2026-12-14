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

step "forbidden names"
scripts/check-names.sh --if-listed

printf '\nAll checks passed.\n'
