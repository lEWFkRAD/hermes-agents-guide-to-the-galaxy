#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
SCRIBE_MOUNT="${SCRIBE_MOUNT:-}"

if [[ -z "$SCRIBE_MOUNT" ]]; then
    for candidate in /run/user/"$(id -u)"/gvfs/mtp:host=*Kindle_Scribe*/"Internal Storage"; do
        if [[ -d "$candidate/koreader/plugins" ]]; then
            SCRIBE_MOUNT="$candidate"
            break
        fi
    done
fi

if [[ -z "$SCRIBE_MOUNT" || ! -d "$SCRIBE_MOUNT/koreader/plugins" ]]; then
    echo "ERROR: Kindle Scribe GVFS mount not found." >&2
    echo "Plug in the Scribe or set SCRIBE_MOUNT=/path/to/Internal Storage" >&2
    exit 1
fi

echo "==> Running Lua verification before deploy..."
bash "$ROOT/koreader/test/run.sh"

BACKUP_DIR="${BACKUP_DIR:-$HOME/backups/scribe-koreader-$(date +%Y%m%d-%H%M%S)}"
echo "==> Backing up existing Scribe plugins to $BACKUP_DIR..."
mkdir -p "$BACKUP_DIR"
for plugin in hermes-deck.koplugin notebook.koplugin artstudio.koplugin; do
    if [[ -d "$SCRIBE_MOUNT/koreader/plugins/$plugin" ]]; then
        cp -r "$SCRIBE_MOUNT/koreader/plugins/$plugin" "$BACKUP_DIR/" || true
    fi
done
cp "$SCRIBE_MOUNT/koreader/settings.reader.lua" "$BACKUP_DIR/" || true

deploy_plugin() {
    local plugin="$1"
    local src="$ROOT/koreader/plugins/$plugin"
    local dst="$SCRIBE_MOUNT/koreader/plugins/$plugin"
    echo "==> Deploying $plugin..."
    mkdir -p "$dst"
    for f in "$src"/*.lua; do
        local base
        base="$(basename "$f")"
        gio copy "$f" "$dst/$base"
    done
}

deploy_plugin "hermes-deck.koplugin"
deploy_plugin "notebook.koplugin"
deploy_plugin "artstudio.koplugin"

# Remove obsolete bundled json.lua from notebook.koplugin if present (KOReader ships native json).
if [[ -f "$SCRIBE_MOUNT/koreader/plugins/notebook.koplugin/json.lua" ]]; then
    gio remove "$SCRIBE_MOUNT/koreader/plugins/notebook.koplugin/json.lua" || true
fi

echo "==> Deploy complete! Backup saved at: $BACKUP_DIR"
echo "    Eject/unplug the Scribe and relaunch KOReader."
