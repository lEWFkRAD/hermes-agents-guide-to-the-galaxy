import assert from "node:assert/strict";
import fs from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import {
  createPaperAttachmentsStore,
  extractPaperAttachmentRefs,
  readPngDimensions
} from "../lib/paper-attachments.mjs";

// Minimal valid 2x2 white PNG
const TINY_PNG_B64 =
  "iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAIAAAD91JpzAAAADklEQVR4nGP4z8DwHwwABAgB/gO0a6QAAAAASUVORK5CYII=";
const TINY_PNG_BUF = Buffer.from(TINY_PNG_B64, "base64");

test("extractPaperAttachmentRefs finds MEDIA paths, markdown links, and inline data URLs", () => {
  const reply = [
    "Here is the Q3 chart and summary report.",
    "MEDIA: /tmp/q3-revenue-chart.png",
    "See also [Board Deck](/tmp/board-deck.pdf) and /tmp/model.xlsx.",
    `![Inline](data:image/png;base64,${TINY_PNG_B64})`
  ].join("\n");

  const refs = extractPaperAttachmentRefs(reply);
  assert.equal(refs.dataUrls.length, 1);
  assert.ok(refs.paths.includes("/tmp/q3-revenue-chart.png"));
  assert.ok(refs.paths.includes("/tmp/board-deck.pdf"));
  assert.ok(refs.paths.includes("/tmp/model.xlsx"));
  assert.ok(refs.cleanText.includes("Here is the Q3 chart and summary report."));
  assert.ok(!refs.cleanText.includes("MEDIA:"));
  assert.ok(!refs.cleanText.includes("data:image/png;base64"));
});

test("createPaperAttachmentsStore imports images, reads PNG dimensions, and serves cached renders", async () => {
  const tmpRoot = await fs.mkdtemp(path.join(os.tmpdir(), "paper-att-test-"));
  try {
    const dims = readPngDimensions(TINY_PNG_BUF);
    assert.deepEqual(dims, { width: 2, height: 2 });

    const samplePath = path.join(tmpRoot, "chart.png");
    await fs.writeFile(samplePath, TINY_PNG_BUF);

    const store = createPaperAttachmentsStore(tmpRoot);
    const meta = await store.importFromPath(samplePath, { enforceRoots: true });
    assert.equal(meta.format, "image");
    assert.equal(meta.page, 1);
    assert.equal(meta.pageCount, 1);
    assert.equal(meta.width, 2);
    assert.equal(meta.height, 2);

    const rendered = await store.renderById(meta.id, 1, 1200);
    assert.equal(rendered.width, 2);
    assert.equal(rendered.height, 2);
    assert.ok(rendered.buffer.length > 24);

    // Reply extraction imports existing file and skips non-existent path cleanly
    const extracted = await store.extractAndImportFromReply(
      `Done!\nMEDIA: ${samplePath}\nMEDIA: /tmp/definitely-does-not-exist-99999.pdf`
    );
    assert.equal(extracted.attachments.length, 1);
    assert.equal(extracted.attachments[0].title, "chart.png");
    assert.equal(extracted.cleanText, "Done!");
  } finally {
    await fs.rm(tmpRoot, { recursive: true, force: true }).catch(() => {});
  }
});

test("extractPaperAttachmentRefs strips raw HTML and SVG code so Paper renders visuals instead of code", () => {
  const htmlReply = `Here is the diagram:\n<!DOCTYPE html><html><head><title>How TIR Works</title></head><body><h1>TIR</h1></body></html>`;
  const r1 = extractPaperAttachmentRefs(htmlReply);
  assert.equal(r1.htmlDocs.length, 1);
  assert.equal(r1.htmlDocs[0].title, "How TIR Works");
  assert.equal(r1.cleanText, "Here is the diagram:");
  assert.ok(!r1.cleanText.includes("<!DOCTYPE"));

  const svgReply = "Quick chart:\n```svg\n<svg width=\"100\" height=\"50\"><rect width=\"100\" height=\"50\"/></svg>\n```";
  const r2 = extractPaperAttachmentRefs(svgReply);
  assert.equal(r2.htmlDocs.length, 1);
  assert.equal(r2.cleanText, "Quick chart:");
  assert.ok(!r2.cleanText.includes("<svg"));
});
