#!/usr/bin/env bash
# Builds the sample add-ons and puts each, ready to install, in
# starter/addons/<name>/: its addon.toml, its .wasm, and its pictures and
# sounds (img/, sound/). `thea-admin init` installs what it finds there on a
# new board, off until the admin grants it; scripts/release.sh ships the
# folder. starter/addons/ is made here and not kept in git.
set -euo pipefail
cd "$(dirname "$0")/.."

SAMPLES=(trivia poll tricks daily_code greeter)
target="$PWD/target/addons"
rm -rf starter/addons
for name in "${SAMPLES[@]}"; do
    # One at a time: built together, cargo would give each the hooks
    # (features of theabbs-addon) of every other.
    (cd addons && env -u CARGO_TARGET_DIR -u RUSTFLAGS \
        cargo build --release --locked --quiet --target-dir "$target" -p "$name")
    mkdir -p "starter/addons/$name"
    cp "addons/$name/addon.toml" "starter/addons/$name/"
    cp "$target/wasm32-wasip2/release/$name.wasm" "starter/addons/$name/"
    for folder in img sound; do
        if [ -d "addons/$name/$folder" ]; then
            cp -r "addons/$name/$folder" "starter/addons/$name/"
        fi
    done
done
echo "build-addons: ${SAMPLES[*]} in starter/addons/"
