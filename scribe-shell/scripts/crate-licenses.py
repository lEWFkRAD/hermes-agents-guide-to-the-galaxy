#!/usr/bin/env python3
"""Prints the licence texts of every crate that is built into the program: crate-licenses.py TARGET"""
import json
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
NAMES = ("LICENSE", "LICENCE", "COPYING", "NOTICE", "UNLICENSE")
meta = json.loads(subprocess.run(
    ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", sys.argv[1]],
    cwd=ROOT, check=True, capture_output=True, text=True).stdout)
packages = {p["id"]: p for p in meta["packages"]}
nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
root = meta["resolve"]["root"]
used, todo = set(), [root]
while todo:
    current = todo.pop()
    if current in used:
        continue
    used.add(current)
    todo += [d["pkg"] for d in nodes[current]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
missing = []
for package in sorted((packages[i] for i in used if i != root), key=lambda p: p["name"]):
    folder = Path(package["manifest_path"]).parent
    texts = sorted(f for f in folder.iterdir() if f.is_file() and f.name.upper().startswith(NAMES))
    if not texts:
        missing.append(f"{package['name']} ({package['license']})")
    print(f"{'=' * 78}\n{package['name']} {package['version']}  ·  {package['license']}  ·  {package['repository'] or ''}\n")
    for text in texts:
        print(text.read_text(errors="replace").strip() + "\n")
if missing:
    print("No licence file in the package:", ", ".join(missing), file=sys.stderr)
