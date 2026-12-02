#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

echo "==> Building static ARMv7 Kindle Scribe binary..."
cargo build --release --target armv7-unknown-linux-musleabihf
BIN="$ROOT/target/armv7-unknown-linux-musleabihf/release/hermes-shell"
ls -lh "$BIN"

SCRIBE_HOST="${SCRIBE_HOST:-root@kindle.local}"
SCRIBE_PORT="${SCRIBE_PORT:-2222}"

if timeout 3 ssh -o ConnectTimeout=2 -o BatchMode=yes -p "$SCRIBE_PORT" "$SCRIBE_HOST" 'echo OK' >/dev/null 2>&1; then
    echo "==> Deploying over SSH ($SCRIBE_HOST:$SCRIBE_PORT)..."
    ssh -p "$SCRIBE_PORT" "$SCRIBE_HOST" 'mkdir -p /mnt/us/hermes-shell'
    scp -P "$SCRIBE_PORT" "$BIN" "$SCRIBE_HOST:/mnt/us/hermes-shell/hermes-shell"
    scp -P "$SCRIBE_PORT" "$ROOT/scripts/HermesOS.sh" "$SCRIBE_HOST:/mnt/us/documents/HermesOS.sh"
    echo "==> Deployed via SSH!"
    exit 0
fi

SCRIBE_MOUNT="${SCRIBE_MOUNT:-}"
if [[ -z "$SCRIBE_MOUNT" ]]; then
    for candidate in /run/user/"$(id -u)"/gvfs/mtp:host=*Kindle_Scribe*/"Internal Storage"; do
        if [[ -d "$candidate/documents" ]]; then
            SCRIBE_MOUNT="$candidate"
            break
        fi
    done
fi

if [[ -z "$SCRIBE_MOUNT" || ! -d "$SCRIBE_MOUNT/documents" ]]; then
    echo "ERROR: Neither SSH ($SCRIBE_HOST:$SCRIBE_PORT) nor USB MTP mount found." >&2
    exit 1
fi

echo "==> Deploying over USB MTP ($SCRIBE_MOUNT)..."
mkdir -p "$SCRIBE_MOUNT/hermes-shell"
gio copy "$BIN" "$SCRIBE_MOUNT/hermes-shell/hermes-shell"
gio copy "$ROOT/scripts/HermesOS.sh" "$SCRIBE_MOUNT/documents/HermesOS.sh"
echo "==> Deployed via USB MTP! Unplug and tap 'Hermes OS' in your Kindle Library."
