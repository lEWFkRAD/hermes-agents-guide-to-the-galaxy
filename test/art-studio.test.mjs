import assert from "node:assert/strict";
import fs from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import test from "node:test";

import { createArtStudioStore, decodeImageDataUrl, extractMediaPaths } from "../lib/art-studio.mjs";

// Valid minimal 1x1 PNG bytes
const SAMPLE_PNG = Buffer.from(
  "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+X2dIAAAAASUVORK5CYII=",
  "base64"
);
const SAMPLE_PNG_DATA_URL = `data:image/png;base64,${SAMPLE_PNG.toString("base64")}`;

test("extractMediaPaths separates MEDIA lines and inline Markdown data URLs from caption text", () => {
  const raw = "Here is your ink-wash castle!\nMEDIA:/tmp/out/castle_01.png\nLet me know what to tweak.";
  const parsed = extractMediaPaths(raw);
  assert.deepEqual(parsed.paths, ["/tmp/out/castle_01.png"]);
  assert.equal(parsed.cleanText, "Here is your ink-wash castle!\nLet me know what to tweak.");

  const inline = `Done!\n![image](${SAMPLE_PNG_DATA_URL})\nLooks crisp.`;
  const parsedInline = extractMediaPaths(inline);
  assert.equal(parsedInline.dataUrls.length, 1);
  assert.equal(parsedInline.dataUrls[0], SAMPLE_PNG_DATA_URL);
  assert.equal(parsedInline.cleanText, "Done!\n\nLooks crisp.");
});

test("decodeImageDataUrl validates real image headers and rejects bogus payloads", () => {
  const valid = decodeImageDataUrl(SAMPLE_PNG_DATA_URL);
  assert.equal(valid.ext, "png");
  assert.equal(valid.contentType, "image/png");
  assert.equal(decodeImageDataUrl("data:image/png;base64,bm90LWEtcG5n"), null);
  assert.equal(decodeImageDataUrl("not-a-data-url"), null);
});

test("ArtStudioStore imports artwork, maintains gallery history, selects, and resets cleanly", async () => {
  const dir = await fs.mkdtemp(path.join(os.tmpdir(), "hermes-art-studio-"));
  try {
    const store = createArtStudioStore({ dataDir: dir });
    await store.init();
    assert.equal(store.snapshot().artwork, null);

    // Save input sketch
    const saved = await store.saveInputImage(SAMPLE_PNG_DATA_URL, "sketch");
    assert.ok(saved.fullPath.endsWith(".png"));
    assert.equal((await fs.readFile(saved.fullPath)).length, SAMPLE_PNG.length);

    // Import generated artwork from file path
    const genPath = path.join(dir, "generated.png");
    await fs.writeFile(genPath, SAMPLE_PNG);
    const first = await store.importArtworkFile(genPath, { title: "Mountain Shrine", prompt: "ink wash shrine" });
    assert.equal(first.entry.title, "Mountain Shrine");
    assert.equal(first.entry.hasImage, true);
    assert.match(first.entry.revision, /^sha256:[0-9a-f]{64}$/);

    // Second version pushes first into history
    const second = await store.importArtworkDataUrl(SAMPLE_PNG_DATA_URL, { title: "Shrine With Dragon" });
    const snap = store.snapshot();
    assert.equal(snap.artwork.id, second.entry.id);
    assert.equal(snap.history.length, 2);

    // Reset canvas clears active artwork without losing gallery history
    const afterReset = await store.resetCanvas();
    assert.equal(afterReset.artwork, null);
    assert.equal(afterReset.history.length, 2);

    // Re-select earlier artwork from gallery
    const restored = await store.selectArtwork(first.entry.id);
    assert.equal(restored.id, first.entry.id);
    const img = await store.readArtworkImage();
    assert.equal(img.contentType, "image/png");
    assert.equal(img.buffer.length, SAMPLE_PNG.length);

    // State persists across restart
    const reloaded = createArtStudioStore({ dataDir: dir });
    await reloaded.init();
    assert.equal(reloaded.snapshot().artwork.id, first.entry.id);
    assert.equal(reloaded.snapshot().history.length, 2);
  } finally {
    await fs.rm(dir, { recursive: true, force: true });
  }
});
