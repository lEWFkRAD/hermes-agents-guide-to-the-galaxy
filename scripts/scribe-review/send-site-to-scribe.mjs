#!/usr/bin/env node
/**
 * send-site-to-scribe.mjs — Capture any website into Kindle Scribe review sheets
 * and publish directly into the live Notebook bridge (/review), plus optionally
 * push the standalone bookmarked PDF via SSH if KINDLE_SSH_HOST is configured.
 *
 * Examples:
 *   node scripts/scribe-review/send-site-to-scribe.mjs --url https://example.com --source ./site
 *   node scripts/scribe-review/send-site-to-scribe.mjs --packet-dir ./scribe-reviews/packet
 */

import { spawnSync } from "node:child_process";
import fs from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const CAPTURE_SCRIPT = path.join(__dirname, "capture_site.py");
const DEFAULT_BRIDGE = process.env.SCRIBE_BRIDGE_URL || "http://127.0.0.1:8791";
const DEFAULT_DATA_DIR = process.env.DIARY_DATA_DIR || (
  process.env.HERMES_HOME
    ? path.join(process.env.HERMES_HOME, "notebook", "data")
    : path.join(os.homedir(), process.platform === "win32" ? "AppData\\Local\\hermes" : ".hermes", "notebook", "data")
);
const DEFAULT_KINDLE_HOST = process.env.KINDLE_SSH_HOST || "";
const DEFAULT_PYTHON = process.env.SCRIBE_PYTHON_BIN || (process.platform === "win32" ? "python" : "python3");

function parseArgs(argv) {
  const opts = {
    url: "",
    sitemap: "",
    title: "",
    source: "",
    out: "",
    pdf: "",
    packetId: "",
    packetDir: "",
    callbackDir: "",
    bridge: DEFAULT_BRIDGE,
    dataDir: DEFAULT_DATA_DIR,
    kindleHost: DEFAULT_KINDLE_HOST,
    clearInk: false,
    skipScp: false
  };
  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === "--url") opts.url = argv[++i] || "";
    else if (arg === "--sitemap") opts.sitemap = argv[++i] || "";
    else if (arg === "--title") opts.title = argv[++i] || "";
    else if (arg === "--source") opts.source = argv[++i] || "";
    else if (arg === "--out") opts.out = argv[++i] || "";
    else if (arg === "--pdf") opts.pdf = argv[++i] || "";
    else if (arg === "--packet-id") opts.packetId = argv[++i] || "";
    else if (arg === "--packet-dir") opts.packetDir = argv[++i] || "";
    else if (arg === "--callback-dir") opts.callbackDir = argv[++i] || "";
    else if (arg === "--bridge") opts.bridge = argv[++i] || DEFAULT_BRIDGE;
    else if (arg === "--data-dir") opts.dataDir = argv[++i] || DEFAULT_DATA_DIR;
    else if (arg === "--kindle-host") opts.kindleHost = argv[++i] || DEFAULT_KINDLE_HOST;
    else if (arg === "--clear-ink") opts.clearInk = true;
    else if (arg === "--skip-scp") opts.skipScp = true;
  }
  return opts;
}

async function main() {
  const opts = parseArgs(process.argv.slice(2));
  let packetDir = opts.packetDir ? path.resolve(opts.packetDir) : "";

  if (!packetDir) {
    if (!opts.url) {
      console.error("Usage: node send-site-to-scribe.mjs --url <https://...> [--source <dir>] OR --packet-dir <dir>");
      process.exit(2);
    }
    const hostSlug = new URL(opts.url).hostname.replace(/[^a-z0-9]+/gi, "-").toLowerCase();
    const dateTag = new Date().toISOString().slice(0, 10).replace(/-/g, "");
    const baseOut = opts.out
      ? path.resolve(opts.out)
      : path.resolve(opts.source || process.cwd(), "scribe-reviews", `packet-${hostSlug}-${dateTag}`);
    const callbackDir = opts.callbackDir
      ? path.resolve(opts.callbackDir)
      : path.resolve(opts.source || process.cwd(), "scribe-reviews");

    const pyArgs = [CAPTURE_SCRIPT, "--url", opts.url, "--out", baseOut, "--callback-dir", callbackDir];
    if (opts.sitemap) pyArgs.push("--sitemap", opts.sitemap);
    if (opts.title) pyArgs.push("--title", opts.title);
    if (opts.source) pyArgs.push("--source", path.resolve(opts.source));
    if (opts.pdf) pyArgs.push("--pdf", path.resolve(opts.pdf));
    if (opts.packetId) pyArgs.push("--packet-id", opts.packetId);

    const cap = spawnSync(DEFAULT_PYTHON, pyArgs, { stdio: "inherit" });
    if (cap.status !== 0) {
      process.exit(cap.status || 1);
    }
    packetDir = baseOut;
  }

  const manifest = JSON.parse(await fs.readFile(path.join(packetDir, "manifest.json"), "utf8"));
  const tokenPath = path.join(opts.dataDir, "live-page-write.token");
  const writeToken = (process.env.DIARY_LIVE_WRITE_TOKEN || await fs.readFile(tokenPath, "utf8")).trim();

  const publishUrl = `${opts.bridge.replace(/\/$/, "")}/api/review/packets`;
  const resp = await fetch(publishUrl, {
    method: "PUT",
    headers: {
      "content-type": "application/json",
      "x-diary-live-write": writeToken
    },
    body: JSON.stringify({
      packetDir,
      packetId: opts.packetId || manifest.id,
      callbackDir: opts.callbackDir ? path.resolve(opts.callbackDir) : (manifest.callbackDir || ""),
      clearExistingInk: opts.clearInk
    })
  });
  const body = await resp.json().catch(() => ({}));
  if (!resp.ok || !body.ok) {
    console.error(`[publish] Failed (${resp.status}):`, body.error || JSON.stringify(body));
    process.exit(1);
  }
  console.log(`[publish] Live on Kindle Scribe Review Studio: id=${body.packet.id} (${body.packet.pageCount} sheets)`);

  if (!opts.skipScp && opts.kindleHost && manifest.pdfFile) {
    const localPdf = path.join(packetDir, path.basename(manifest.pdfFile));
    const hasPdf = await fs.access(localPdf).then(() => true).catch(() => false);
    if (hasPdf) {
      const remoteName = `Site-Review-${body.packet.id}.pdf`;
      const scp = spawnSync(
        "scp",
        ["-o", "ConnectTimeout=3", "-o", "BatchMode=yes", localPdf, `${opts.kindleHost}:/mnt/us/documents/${remoteName}`],
        { encoding: "utf8" }
      );
      if (scp.status === 0) {
        console.log(`[kindle-scp] Pushed offline PDF to ${opts.kindleHost}:/mnt/us/documents/${remoteName}`);
      } else {
        console.log("[kindle-scp] Kindle Scribe unreachable over SSH — packet is immediately available on /review.");
      }
    }
  }
}

main().catch(err => {
  console.error(err);
  process.exit(1);
});
