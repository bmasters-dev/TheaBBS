#!/usr/bin/env bash
# Builds the sample add-ons (addons/trivia, addons/poll) and puts each,
# ready to install, in starter/addons/<name>/: its addon.toml and its
# .wasm. `thea-admin init` installs what it finds there on a new board,
# off until the sysop grants it; scripts/release.sh ships the folder.
# starter/addons/ is made here and not kept in git.
set -euo pipefail
cd "$(dirname "$0")/.."

SAMPLES=(trivia poll)
target="$PWD/target/addons"
(cd addons && env -u CARGO_TARGET_DIR -u RUSTFLAGS \
    cargo build --release --locked --quiet --target-dir "$target" $(printf -- '-p %s ' "${SAMPLES[@]}"))
rm -rf starter/addons
for name in "${SAMPLES[@]}"; do
    mkdir -p "starter/addons/$name"
    cp "addons/$name/addon.toml" "starter/addons/$name/"
    cp "$target/wasm32-wasip2/release/$name.wasm" "starter/addons/$name/"
done
echo "build-addons: ${SAMPLES[*]} in starter/addons/"
