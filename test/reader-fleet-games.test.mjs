import assert from "node:assert/strict";
import fs from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import { createReaderStore, parseArxivId } from "../lib/reader-store.mjs";
import { createMangaStore, parseMangaEntryName } from "../lib/manga-store.mjs";
import { buildFleetOpsSnapshot, collectLocalVitals } from "../lib/fleet-ops.mjs";
import {
  buildGameGeneratePrompt,
  parseGeneratedConnections,
  parseGeneratedCrossword
} from "../lib/games-ai.mjs";

test("parseArxivId extracts IDs from plain IDs and arxiv.org URLs", () => {
  assert.equal(parseArxivId("2305.14314"), "2305.14314");
  assert.equal(parseArxivId("https://arxiv.org/abs/1706.03762v7"), "1706.03762v7");
  assert.equal(parseArxivId("https://arxiv.org/pdf/2401.00001.pdf"), "2401.00001");
  assert.equal(parseArxivId("not-an-arxiv-id"), "");
});

test("readerStore opens and extracts text from markdown documents", async () => {
  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), "hermes-reader-test-"));
  try {
    const mdPath = path.join(tmpDir, "notes.md");
    await fs.writeFile(mdPath, "# Hermes Reader\n\nParagraph one about e-ink typography.\n", "utf8");
    const store = createReaderStore(tmpDir);
    await store.init();
    const doc = await store.openDocument(mdPath, { enforceRoots: false });
    assert.equal(doc.format, "md");
    assert.equal(doc.pageCount, 1);
    const pageText = await store.extractPageText(doc.id, 1);
    assert.match(pageText, /e-ink typography/);
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true });
  }
});

test("fleetOps collects local vitals and probes fleet hosts", async () => {
  const vitals = await collectLocalVitals();
  assert.ok(vitals.hostname.length > 0);
  assert.ok(vitals.cpuCount >= 1);
  assert.ok(vitals.memTotalGb > 0);

  const mockRegistry = {
    localId: "onyx",
    loadAll: () => [{ id: "onyx", label: "Onyx Linux", machine: "onyx", isLocal: true, token: "" }],
    probeHost: async () => ({ ok: true, status: "online" })
  };
  const snap = await buildFleetOpsSnapshot({
    fleetRegistry: mockRegistry,
    sessions: [{ id: "s1", title: "Test Session", messages: [{ role: "user", text: "hi" }], updatedAt: "2026-11-30" }],
    bridgeStartedAt: Date.now() - 5000
  });
  assert.equal(snap.ok, true);
  assert.equal(snap.onlineCount, 1);
  assert.equal(snap.sessionCount, 1);
  assert.equal(snap.recentSessions[0].title, "Test Session");
});

test("games-ai parses valid Connections and Mini Crossword JSON blocks", () => {
  assert.match(buildGameGeneratePrompt("connections", "Space"), /Space/);

  const connRaw = '```json\n{"title":"Orbit","groups":['
    + '{"name":"G1","level":1,"words":["A1","A2","A3","A4"]},'
    + '{"name":"G2","level":2,"words":["B1","B2","B3","B4"]},'
    + '{"name":"G3","level":3,"words":["C1","C2","C3","C4"]},'
    + '{"name":"G4","level":4,"words":["D1","D2","D3","D4"]}'
    + ']}\n```';
  const conn = parseGeneratedConnections(connRaw);
  assert.equal(conn.title, "Orbit");
  assert.equal(conn.groups.length, 4);
  for (const empty of ["", "Category 1", "GROUP 1", "What these 4 share"]) {
    assert.throws(() => parseGeneratedConnections(connRaw.replace('"G1"', JSON.stringify(empty))), /no real name/);
  }

  const crossRaw = '```json\n{"title":"Mini","grid":["#SPY#","ATLAS","REACH","CACHE","#MET#"],'
    + '"across":[{"num":1,"clue":"Agent"}],"down":[{"num":1,"clue":"Vapor"}]}\n```';
  const cross = parseGeneratedCrossword(crossRaw);
  assert.equal(cross.grid.length, 5);
  assert.equal(cross.across[0].clue, "Agent");
});

test("manga-store parses series names, deduplicates dir+cbz, and sorts chapters numerically", async () => {
  assert.deepEqual(parseMangaEntryName("Berserk - ch004.cbz"), {
    series: "Berserk",
    chapterNum: 4,
    chapterLabel: "Ch. 4"
  });
  assert.deepEqual(parseMangaEntryName("Hunter x Hunter - ch123.5"), {
    series: "Hunter x Hunter",
    chapterNum: 123.5,
    chapterLabel: "Ch. 123.5"
  });
  assert.equal(parseMangaEntryName("ch0  EXTRA  Chapter 216 Vivis Adventure").series, "One-Shots & Extras");

  const tmpRoot = await fs.mkdtemp(path.join(os.tmpdir(), "hermes-manga-test-"));
  const libDir = path.join(tmpRoot, "library");
  const dataDir = path.join(tmpRoot, "data");
  try {
    await fs.mkdir(path.join(libDir, "Vagabond - ch010"), { recursive: true });
    await fs.mkdir(path.join(libDir, "Vagabond - ch002"), { recursive: true });
    await fs.mkdir(path.join(libDir, "Berserk - ch001"), { recursive: true });
    await fs.writeFile(path.join(libDir, "Vagabond - ch010", "001.jpg"), Buffer.from([0xff, 0xd8, 0xff]));
    await fs.writeFile(path.join(libDir, "Vagabond - ch002", "001.jpg"), Buffer.from([0xff, 0xd8, 0xff]));
    await fs.writeFile(path.join(libDir, "Berserk - ch001", "001.jpg"), Buffer.from([0xff, 0xd8, 0xff]));
    // Duplicate CBZ alongside extracted folder should deduplicate cleanly
    await fs.writeFile(path.join(libDir, "Vagabond - ch002.cbz"), Buffer.from("PK"));

    const store = createMangaStore(dataDir, { mangaDir: libDir, coversDir: path.join(tmpRoot, "covers") });
    await store.init();
    const series = await store.listSeries({ sort: "alpha" });
    assert.deepEqual(series.map(s => s.title), ["Berserk", "Vagabond"]);
    assert.equal(series[1].chapterCount, 2);

    const detail = await store.getSeriesDetail(series[1].id, { page: 1, limit: 10 });
    assert.deepEqual(detail.chapters.map(c => c.label), ["Ch. 2", "Ch. 10"]);
    assert.equal(detail.chapters[0].kind, "dir");

    const jumped = await store.findChapterByNumber(series[1].id, "9");
    assert.equal(jumped.label, "Ch. 10");
  } finally {
    await fs.rm(tmpRoot, { recursive: true, force: true });
  }
});
