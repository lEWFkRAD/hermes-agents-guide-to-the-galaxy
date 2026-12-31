#!/usr/bin/env bash
# Builds Archanum for the Kindle Scribe and packs the ZIP for a release: package.sh OUTPUT_FOLDER
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
mkdir -p "${1:?Give the folder for the ZIP}"
OUT="$(cd "$1" && pwd)"
TARGET=armv7-unknown-linux-musleabihf
cd "$ROOT"
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
NAME="archanum-kindle-scribe-$VERSION"
if [ -e "$OUT/$NAME.zip" ]; then
    echo "$OUT/$NAME.zip is already there. Choose an empty folder." >&2
    exit 1
fi

# The folder names of the building computer stay out of the program.
cargo build --release --locked --target "$TARGET" --config "target.$TARGET.rustflags=[\"--remap-path-prefix=$HOME=/build\"]"

STAGE="$(mktemp -d)"
mkdir -p "$STAGE/hermes-shell/licenses" "$STAGE/documents"
cp "${CARGO_TARGET_DIR:-$ROOT/target}/$TARGET/release/hermes-shell" "$STAGE/hermes-shell/hermes-shell"
cp scripts/HermesOS.sh "$STAGE/documents/HermesOS.sh"
cp ../LICENSE "$STAGE/hermes-shell/licenses/Archanum-MIT.txt"
cp assets/licenses/*.txt src/games/SCOWL.txt "$STAGE/hermes-shell/licenses/"
python3 scripts/crate-licenses.py "$TARGET" > "$STAGE/hermes-shell/licenses/Rust-crates.txt"
sed 's#(\.\./#(https://github.com/lEWFkRAD/hermes-agents-guide-to-the-galaxy/blob/main/#g' ../docs/ARCHANUM.md > "$STAGE/INSTALL.md"

(cd "$STAGE" && zip -q -X -r "$OUT/$NAME.zip" INSTALL.md hermes-shell documents)
(cd "$OUT" && sha256sum "$NAME.zip" > "$NAME.zip.sha256" && cat "$NAME.zip.sha256")
