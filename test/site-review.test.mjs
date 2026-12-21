import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import fs from "node:fs/promises";
import http from "node:http";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import { createSiteReviewStore } from "../lib/site-review.mjs";

// Minimal 1x1 valid PNG buffer (white pixel)
const SAMPLE_PNG = Buffer.from(
  "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGP4//8/AAX+Av4N70a4AAAAAElFTkSuQmCC",
  "base64"
);

async function createSamplePacket(srcPacketDir, id = "demo-site-20261210") {
  await fs.mkdir(path.join(srcPacketDir, "pages"), { recursive: true });
  await fs.writeFile(path.join(srcPacketDir, "pages", "sheet-001.png"), SAMPLE_PNG);
  await fs.writeFile(path.join(srcPacketDir, "pages", "sheet-002.png"), SAMPLE_PNG);
  await fs.writeFile(path.join(srcPacketDir, "demo.pdf"), "%PDF-1.4\n%%EOF\n", "utf8");
  const manifest = {
    version: 1,
    id,
    revision: "rev-demo001",
    title: "Demo Site",
    siteUrl: "https://example.com",
    sourceDir: srcPacketDir,
    capturedAt: "2026-12-10T19:00:00Z",
    routeCount: 1,
    pageCount: 2,
    pdfFile: "demo.pdf",
    pages: [
      {
        page: 1,
        kind: "cover",
        route: "COVER / INDEX",
        title: "Cover",
        url: "https://example.com",
        sourceFile: "",
        sheetIndex: 1,
        sheetTotal: 1,
        imageFile: "pages/sheet-001.png",
        width: 1488,
        height: 1984
      },
      {
        page: 2,
        kind: "route",
        route: "/modesty/",
        title: "Modesty",
        url: "https://example.com/modesty/",
        sourceFile: "app/modesty/page.tsx",
        sheetIndex: 1,
        sheetTotal: 1,
        imageFile: "pages/sheet-002.png",
        width: 1488,
        height: 1984
      }
    ]
  };
  await fs.writeFile(path.join(srcPacketDir, "manifest.json"), JSON.stringify(manifest, null, 2) + "\n", "utf8");
}

async function freePort() {
  const probe = http.createServer();
  await new Promise(resolve => probe.listen(0, "127.0.0.1", resolve));
  const { port } = probe.address();
  await new Promise(resolve => probe.close(resolve));
  return port;
}

async function waitForServer(url) {
  const deadline = Date.now() + 20_000;
  while (Date.now() < deadline) {
    try {
      const res = await fetch(url);
      if (res.status < 500) return;
    } catch {}
    await new Promise(resolve => setTimeout(resolve, 60));
  }
  throw new Error(`Timed out waiting for ${url}`);
}

test("site review store publishes packets, persists per-page ink, composites redlines, and mirrors callback", async () => {
  const root = await fs.mkdtemp(path.join(os.tmpdir(), "hermes-site-review-"));
  const dataDir = path.join(root, "data");
  const srcPacketDir = path.join(root, "src-packet");
  const callbackDir = path.join(root, "callback");
  try {
    await createSamplePacket(srcPacketDir);

    const store = createSiteReviewStore(dataDir);
    await store.init();
    const published = await store.publishFromDirectory({
      packetDir: srcPacketDir,
      callbackDir
    });
    assert.equal(published.id, "demo-site-20261210");
    assert.equal(published.pageCount, 2);

    const packets = await store.listPackets();
    assert.equal(packets.length, 1);
    assert.equal(packets[0].markedPages, 0);
    assert.equal(packets[0].hasPdf, true);

    const saved = await store.savePageInk("demo-site-20261210", 2, [
      {
        id: "stroke-1",
        points: [
          { x: 0.1, y: 0.2 },
          { x: 0.4, y: 0.3 },
          { x: 0.6, y: 0.35 }
        ]
      }
    ]);
    assert.equal(saved.strokeCount, 1);
    assert.equal(saved.markedPages, 1);

    const loaded = await store.getPageInk("demo-site-20261210", 2);
    assert.equal(loaded.strokes.length, 1);
    assert.equal(loaded.strokes[0].points.length, 3);

    const submitted = await store.submitEdits("demo-site-20261210", {
      note: "Tighten hero headline spacing",
      transcribePage: async ({ pageMeta }) => `Circle on ${pageMeta.route}: tighten copy`
    });
    assert.equal(submitted.markedCount, 1);
    assert.equal(submitted.items[0].route, "/modesty/");
    assert.equal(submitted.items[0].ocrText, "Circle on /modesty/: tighten copy");

    const redlineStat = await fs.stat(submitted.items[0].redlineAbsPath);
    assert.ok(redlineStat.size > 50, "redline PNG should be written");
    const cbEditsMd = await fs.readFile(path.join(callbackDir, "returns", "latest", "EDITS.md"), "utf8");
    assert.match(cbEditsMd, /Tighten hero headline spacing/);
    assert.match(cbEditsMd, /app\/modesty\/page\.tsx/);
    assert.match(cbEditsMd, /Circle on \/modesty\/: tighten copy/);

    const returns = await store.listReturns("demo-site-20261210");
    assert.equal(returns.length, 1);
    assert.equal(returns[0].markedCount, 1);
  } finally {
    await fs.rm(root, { recursive: true, force: true });
  }
});

test("site review HTTP API enforces credentials, remote bookmarks, and full draw/submit round-trip", async () => {
  const root = await fs.realpath(await fs.mkdtemp(path.join(os.tmpdir(), "hermes-review-http-")));
  const dataDir = path.join(root, "data");
  const srcPacketDir = path.join(root, "src-packet");
  const callbackDir = path.join(root, "callback");
  await createSamplePacket(srcPacketDir, "http-demo-20261210");

  const port = await freePort();
  const repoRoot = path.resolve(import.meta.dirname, "..");
  const child = spawn(process.execPath, ["server.mjs"], {
    cwd: repoRoot,
    env: {
      ...process.env,
      NODE_ENV: "test",
      HERMES_HOME: "",
      HERMES_PROFILE_NAME: "",
      HERMES_CONFIG: "",
      LOCALAPPDATA: path.join(root, "local-app-data"),
      DIARY_HOST: "127.0.0.1",
      DIARY_PORT: String(port),
      DIARY_DATA_DIR: dataDir,
      DIARY_AUTH_TOKEN: "test-diary-secret",
      DIARY_REMOTE_KEY: "test-remote-secret",
      DIARY_LIVE_WRITE_TOKEN: "test-write-secret"
    },
    stdio: ["ignore", "ignore", "pipe"]
  });
  const base = `http://127.0.0.1:${port}`;
  try {
    await waitForServer(`${base}/review`);

    // Unauthenticated requests are rejected
    assert.equal((await fetch(`${base}/api/review/packets`)).status, 401);
    assert.equal((await fetch(`${base}/remote/wrong-key/review`)).status, 401);

    // Valid remote bookmark serves review shell
    const reviewHtmlRes = await fetch(`${base}/remote/test-remote-secret/review`);
    assert.equal(reviewHtmlRes.status, 200);
    assert.match(await reviewHtmlRes.text(), /id="sendReviewBtn"/);

    // Browser credential alone cannot publish packets (must use local write token)
    const deniedPub = await fetch(`${base}/api/review/packets`, {
      method: "PUT",
      headers: { "content-type": "application/json", "x-diary-remote-key": "test-remote-secret" },
      body: JSON.stringify({ packetDir: srcPacketDir })
    });
    assert.equal(deniedPub.status, 403);

    // Loopback + write token publishes packet
    const pubRes = await fetch(`${base}/api/review/packets`, {
      method: "PUT",
      headers: { "content-type": "application/json", "x-diary-live-write": "test-write-secret" },
      body: JSON.stringify({ packetDir: srcPacketDir, callbackDir })
    });
    assert.equal(pubRes.status, 200);
    const pubJson = await pubRes.json();
    assert.equal(pubJson.packet.id, "http-demo-20261210");

    // Authenticated client reads packet, sheet PNG, PDF, saves ink, and submits edits
    const authHeaders = { "x-diary-remote-key": "test-remote-secret", "content-type": "application/json" };
    const listRes = await fetch(`${base}/api/review/packets`, { headers: authHeaders });
    assert.equal(listRes.status, 200);
    assert.equal((await listRes.json()).packets.length, 1);

    const pngRes = await fetch(`${base}/api/review/packets/http-demo-20261210/page/2.png`, { headers: authHeaders });
    assert.equal(pngRes.status, 200);
    assert.equal(pngRes.headers.get("content-type"), "image/png");

    const pdfRes = await fetch(`${base}/api/review/packets/http-demo-20261210/pdf`, { headers: authHeaders });
    assert.equal(pdfRes.status, 200);
    assert.equal(pdfRes.headers.get("content-type"), "application/pdf");

    const inkSave = await fetch(`${base}/api/review/packets/http-demo-20261210/pages/2/ink`, {
      method: "PUT",
      headers: authHeaders,
      body: JSON.stringify({ strokes: [{ id: "s1", points: [{ x: 0.2, y: 0.2 }, { x: 0.5, y: 0.5 }] }] })
    });
    assert.equal(inkSave.status, 200);
    assert.equal((await inkSave.json()).markedPages, 1);

    const submitRes = await fetch(`${base}/api/review/packets/http-demo-20261210/submit`, {
      method: "POST",
      headers: authHeaders,
      body: JSON.stringify({ note: "Ship it", skipOcr: true, skipNotify: true })
    });
    assert.equal(submitRes.status, 200);
    const subJson = await submitRes.json();
    assert.equal(subJson.result.markedCount, 1);

    const cbMd = await fs.readFile(path.join(callbackDir, "returns", "latest", "EDITS.md"), "utf8");
    assert.match(cbMd, /Ship it/);
  } finally {
    child.kill("SIGTERM");
    await new Promise(resolve => child.once("exit", resolve));
    await fs.rm(root, { recursive: true, force: true });
  }
});
