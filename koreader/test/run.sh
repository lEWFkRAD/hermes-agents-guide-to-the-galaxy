#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$ROOT"

echo "==> Checking Lua 5.1 syntax..."
for f in koreader/plugins/*/*.lua koreader/test/*.lua; do
    lua5.1 -e "assert(loadfile('$f'))"
done

echo "==> Running Hermes Deck tests..."
lua5.1 koreader/test/test_deck.lua

echo "==> Running Hermes Notebook tests..."
lua5.1 koreader/test/test_notebook.lua

echo "==> Running Hermes Art Studio tests..."
lua5.1 koreader/test/test_artstudio.lua

echo "ALL KOREADER LUA TESTS PASSED"
