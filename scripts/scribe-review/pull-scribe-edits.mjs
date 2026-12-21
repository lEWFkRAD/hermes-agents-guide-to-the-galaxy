#!/usr/bin/env node
/**
 * pull-scribe-edits.mjs — Print the latest returned Kindle Scribe site markup
 * bundle (EDITS.md or edits.json) for reviewing or applying redline edits.
 *
 * Usage:
 *   node scripts/scribe-review/pull-scribe-edits.mjs --packet my-site-20261210
 *   node scripts/scribe-review/pull-scribe-edits.mjs --dir ./scribe-reviews
 */

import fs from "node:fs/promises";
import os from "node:os";
import path from "node:path";

const DEFAULT_DATA_DIR = process.env.DIARY_DATA_DIR || (
  process.env.HERMES_HOME
    ? path.join(process.env.HERMES_HOME, "notebook", "data")
    : path.join(os.homedir(), process.platform === "win32" ? "AppData\\Local\\hermes" : ".hermes", "notebook", "data")
);

function parseArgs(argv) {
  const opts = { packet: "", dir: "", dataDir: DEFAULT_DATA_DIR, json: false };
  for (let i = 0; i < argv.length; i += 1) {
    const a = argv[i];
    if (a === "--packet") opts.packet = argv[++i] || "";
    else if (a === "--dir") opts.dir = argv[++i] || "";
    else if (a === "--data-dir") opts.dataDir = argv[++i] || DEFAULT_DATA_DIR;
    else if (a === "--json") opts.json = true;
  }
  return opts;
}

async function main() {
  const opts = parseArgs(process.argv.slice(2));
  let latestDir = "";
  if (opts.dir) {
    latestDir = path.join(path.resolve(opts.dir), "returns", "latest");
  } else {
    const reviewsRoot = path.join(opts.dataDir, "site-reviews");
    let packetId = opts.packet;
    if (!packetId) {
      const entries = await fs.readdir(reviewsRoot, { withFileTypes: true }).catch(() => []);
      const dirs = entries.filter(e => e.isDirectory()).map(e => e.name).sort().reverse();
      packetId = dirs[0] || "";
    }
    if (!packetId) {
      console.error("No site review packets found.");
      process.exit(1);
    }
    latestDir = path.join(reviewsRoot, packetId, "returns", "latest");
  }

  const targetFile = path.join(latestDir, opts.json ? "edits.json" : "EDITS.md");
  try {
    const content = await fs.readFile(targetFile, "utf8");
    process.stdout.write(content);
  } catch {
    console.error(`No returned Scribe edits found yet at ${targetFile}`);
    process.exit(1);
  }
}

main().catch(err => {
  console.error(err);
  process.exit(1);
});
