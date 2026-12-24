#!/bin/sh
# Builds the browser version into dist/. Add "serve" to try it on this network.
# Needs: rustup target add wasm32-unknown-unknown
#        cargo install wasm-bindgen-cli --version <the wasm-bindgen version in Cargo.lock>
#        wasm-opt (brew install binaryen), optional but makes the download smaller
set -e
cd "$(dirname "$0")/.."
cargo build --profile web --target wasm32-unknown-unknown
rm -rf dist
mkdir dist
wasm-bindgen --target web --no-typescript --out-name game --out-dir dist \
  target/wasm32-unknown-unknown/web/blender-bevy-playground.wasm
if command -v wasm-opt >/dev/null; then
  wasm-opt -Os --all-features dist/game_bg.wasm -o dist/game_bg.wasm
fi
# Panic messages contain source paths; blank out the home folder (same length, so
# the file stays valid).
perl -pi -e 'BEGIN { $h = $ENV{HOME}; $x = "/" . "x" x (length($h) - 1) } s/\Q$h\E/$x/g' dist/game_bg.wasm
cp web/index.html dist/
cp -R assets dist/assets
touch dist/.nojekyll
echo "dist/ is ready: $(gzip -c dist/game_bg.wasm | wc -c | awk '{printf "%.1f", $1 / 1e6}') MB to download"
if [ "$1" = serve ]; then
  echo "On this computer: http://localhost:8080"
  python3 -m http.server 8080 --directory dist
fi
