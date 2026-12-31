import assert from "node:assert/strict";
import fs from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import zlib from "node:zlib";
import { inkPicture } from "../lib/ink-picture.mjs";
import { createPaperPages, inkPieces } from "../lib/paper-pages.mjs";
import { createSendOnce } from "../lib/send-once.mjs";

const line = (y, x = 200) => ({ color: 0, points: [[x, y, 6], [x + 300, y + 30, 6]] });
const page = (id, ys, replies = []) => ({ id, title: id, strokes: ys.map(y => line(y)), replies });

async function setup(t, options = {}) {
  const dataDir = await fs.mkdtemp(path.join(os.tmpdir(), "paper-pages-"));
  t.after(() => fs.rm(dataDir, { recursive: true, force: true }));
  const seen = [];
  const clock = { at: 1_800_000_000_000 };
  const open = () => createPaperPages({
    dataDir, readAfterMs: 0, now: () => clock.at,
    read: async picture => { seen.push(picture); return { kind: "text", text: `note ${seen.length}` }; },
    ...options
  });
  return { dataDir, seen, clock, open, pages: open() };
}

test("a page is kept, read once, and only its new writing is read again", async t => {
  const { pages, seen } = await setup(t);
  await pages.put("page-1", { rev: "a", page: page("page-1", [300]) });
  await pages.settled();
  assert.deepEqual(await pages.list(), [{ id: "page-1", rev: "a", read: true, text: [{ y: 300, text: "note 1" }] }]);
  const more = page("page-1", [300]);
  more.strokes.push(line(900, 240));
  more.strokes[1].points.push([700, 800, 6]);
  await pages.put("page-1", { rev: "b", page: more });
  await pages.settled();
  assert.equal(seen.length, 2);
  assert.deepEqual((await pages.list())[0].text, [{ y: 300, text: "note 1" }, { y: 800, text: "note 2" }]);
  assert.equal((await pages.put("page-1", { rev: "b", page: more })).same, true);
});

test("writing that moved down the page keeps its text", async t => {
  const { pages, seen } = await setup(t);
  await pages.put("page-1", { rev: "a", page: page("page-1", [300]) });
  await pages.settled();
  await pages.put("page-1", { rev: "b", page: page("page-1", [552]) });
  await pages.settled();
  assert.equal(seen.length, 1);
  assert.deepEqual((await pages.list())[0].text, [{ y: 552, text: "note 1" }]);
});

test("a cleared page still has what was on it, and a restart remembers everything", async t => {
  const { pages, dataDir, open } = await setup(t);
  await pages.put("page-7", { rev: "a", page: page("page-7", [300, 384, 468]) });
  await pages.put("page-7", { rev: "b", page: page("page-7", []) });
  await pages.settled();
  const own = path.join(dataDir, "paper-pages", "older", "page-7");
  const [older] = await fs.readdir(own);
  assert.equal(JSON.parse(await fs.readFile(path.join(own, older), "utf8")).strokes.length, 3);
  // Windows has no owner, group and other bits; the page inherits the folder's access list there.
  if (process.platform !== "win32") {
    assert.equal((await fs.stat(path.join(dataDir, "paper-pages", "page-7.json"))).mode & 0o077, 0);
  }
  assert.deepEqual((await open().list()).map(p => [p.id, p.rev, p.read]), [["page-7", "b", true]]);
});

test("a damaged list is made again from the pages", async t => {
  const { pages, dataDir, open } = await setup(t);
  await pages.put("page-2", { rev: "a", page: page("page-2", [300]) });
  await pages.settled();
  await fs.writeFile(path.join(dataDir, "paper-pages", "index.json"), "{\"pages\":");
  const again = open();
  await again.settled();
  assert.deepEqual((await again.list()).map(p => [p.id, p.rev, p.text.length]), [["page-2", "", 1]]);
});

test("when the reader is off the page stays unread and is tried again later", async t => {
  let on = false;
  const { pages, clock } = await setup(t, { read: async () => on ? { kind: "text", text: "milk" } : null });
  await pages.put("page-1", { rev: "a", page: page("page-1", [300]) });
  await pages.settled();
  assert.equal((await pages.list())[0].read, false);
  on = true;
  clock.at += 6 * 60_000;
  await pages.put("page-2", { rev: "a", page: page("page-2", [300]) });
  await pages.settled();
  assert.deepEqual((await pages.list()).map(p => p.text[0]?.text), ["milk", "milk"]);
});

test("names and pages that do not fit are refused", async t => {
  const { pages } = await setup(t);
  for (const id of ["../sessions", "page-1/../x", "index", ""]) {
    assert.throws(() => pages.put(id, { rev: "a", page: page(id, [1]) }), { status: 400 });
  }
  assert.throws(() => pages.put("page-1", { rev: "a", page: page("page-2", [1]) }), { status: 400 });
  assert.throws(() => pages.put("page-1", { rev: "a", page: { id: "page-1", strokes: [{ points: [["x", 1]] }] } }), { status: 400 });
});

test("an answer in between and a wide gap part the writing, stray dots do not count", () => {
  const dot = { color: 0, points: [[900, 700, 6], [901, 701, 6]] };
  const answered = page("page-1", [300, 384, 560], [{ text: "Sure.", start_y: 460 }]);
  answered.strokes.push(dot);
  assert.deepEqual(inkPieces(answered).map(p => [p.top, p.strokes.length]), [[300, 2], [560, 1]]);
  assert.deepEqual(inkPieces(page("page-1", [300, 384, 1200])).map(p => p.top), [300, 1200]);
});

test("the ink picture is a whole PNG with the line on it", () => {
  const png = inkPicture([{ points: [[1000, 5000, 8], [1200, 5000, 8]] }]);
  const width = png.readUInt32BE(16), height = png.readUInt32BE(20);
  assert.deepEqual([width, height], [256, 64]);
  const start = png.indexOf("IDAT") + 4;
  const rows = zlib.inflateSync(png.subarray(start, start + png.readUInt32BE(start - 8)));
  assert.equal(rows.length, (width + 1) * height);
  assert.equal(rows[28 * (width + 1) + 1 + 128], 0);
  assert.equal(rows[5 * (width + 1) + 1 + 128], 255);
});

test("a note sent twice gets the first answer, and may be sent again when the first one failed", async () => {
  const once = createSendOnce();
  assert.equal(once.claim(""), null);
  const first = once.claim("ob-000001-1");
  assert.equal(first.earlier, undefined);
  const second = once.claim("ob-000001-1");
  first.finish({ ok: true, text: "Done." });
  first.release();
  assert.deepEqual(await second.earlier, { ok: true, text: "Done." });
  assert.deepEqual(await once.claim("ob-000001-1").earlier, { ok: true, text: "Done." });

  const failed = once.claim("ob-000002-1");
  const waiting = once.claim("ob-000002-1");
  failed.release();
  assert.equal(await waiting.earlier, null);
  assert.equal(once.claim("ob-000002-1").earlier, undefined);
});
