import assert from "node:assert/strict";
import fs from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import { createReviewDesk } from "../lib/review-desk.mjs";

test("pages queue up, the same thread and title updates one item, and answers close it", async () => {
  const dataDir = await fs.mkdtemp(path.join(os.tmpdir(), "desk-test-"));
  let tick = 0;
  const now = () => new Date(2026, 11, 25, 9, tick++, 0);
  const desk = createReviewDesk({ dataDir, now });
  const origin = { source: "modesty", sessionId: "s-1", sessionTitle: "Forecast" };

  assert.equal(desk.record({ title: "Empty", html: "  " }), null);
  const a = desk.record({ title: "Forecast draft", html: "<p>v1</p>", origin, revision: "r1" });
  const b = desk.record({ title: "Logo options", html: "<p>logos</p>", origin: { source: "hermes" }, revision: "r2" });
  assert.notEqual(a.id, b.id);
  assert.deepEqual(desk.list().items.map(i => i.title), ["Logo options", "Forecast draft"]);
  assert.equal(desk.list().unread, 2);

  assert.equal(desk.markSeen(a.id, "r1b").state, "seen");
  assert.equal(desk.list().unread, 1);
  assert.equal(desk.get(a.id).html, "<p>v1</p>");
  assert.deepEqual(desk.get(a.id).origin, origin);

  // The agent revises the page: same item, new again, newest first.
  const a2 = desk.record({ title: "forecast DRAFT", html: "<p>v2</p>", origin, revision: "r3" });
  assert.equal(a2.id, a.id);
  assert.equal(a2.version, 2);
  assert.equal(a2.state, "new");
  assert.equal(desk.get(a.id).html, "<p>v2</p>");
  assert.equal(desk.list().items[0].id, a.id);

  assert.equal(desk.markAnswered("nope"), null);
  assert.equal(desk.markAnswered("r3").state, "answered");
  assert.equal(desk.markSeen(a.id).state, "answered", "reopening an answered page keeps it answered");
  assert.equal(desk.list().open, 1);

  // A new process reads the same desk.
  const again = createReviewDesk({ dataDir, now });
  assert.equal(again.list().items.length, 2);
  assert.equal(again.get(b.id).html, "<p>logos</p>");

  assert.equal(again.dismiss(b.id), true);
  assert.equal(again.dismiss(b.id), false);
  assert.equal(again.get(b.id), null);
  await fs.rm(dataDir, { recursive: true, force: true });
});

test("older versions stay readable, a verdict closes the page, a new version reopens it", async () => {
  const dataDir = await fs.mkdtemp(path.join(os.tmpdir(), "desk-test-"));
  let tick = 0;
  const desk = createReviewDesk({ dataDir, now: () => new Date(2026, 11, 25, 9, tick++, 0) });
  const origin = { source: "modesty", sessionId: "s-9" };
  let item;
  for (let n = 1; n <= 7; n++) item = desk.record({ title: "Plan", html: `<p>v${n}</p>`, origin, revision: `r${n}` });
  assert.equal(item.version, 7);
  assert.equal(item.versionCount, 5);
  assert.equal(desk.get(item.id).html, "<p>v7</p>");
  assert.equal(desk.get(item.id).viewing, 7);
  assert.deepEqual(desk.get(item.id).versions, [3, 4, 5, 6, 7]);
  assert.equal(desk.get(item.id, 4).html, "<p>v4</p>");
  assert.equal(desk.get(item.id, 1).viewing, 7, "a version no longer kept falls back to the newest");
  assert.equal(desk.list("r7").currentId, item.id);
  assert.equal(desk.list("other").currentId, "");

  assert.equal(desk.setVerdict(item.id, "nonsense"), null);
  const approved = desk.setVerdict(item.id, "approved");
  assert.equal(approved.state, "answered");
  assert.equal(approved.verdict, "approved");
  const reopened = desk.record({ title: "Plan", html: "<p>v8</p>", origin, revision: "r8" });
  assert.equal(reopened.state, "new");
  assert.equal(reopened.verdict, "");
  assert.equal(desk.markAnswered("r8").verdict, "replied");
  assert.equal((await fs.readdir(path.join(dataDir, "review-desk"))).length, 5);
  desk.dismiss(item.id);
  assert.equal((await fs.readdir(path.join(dataDir, "review-desk"))).length, 0);
  await fs.rm(dataDir, { recursive: true, force: true });
});

test("a desk saved before versions were kept still opens", async () => {
  const dataDir = await fs.mkdtemp(path.join(os.tmpdir(), "desk-test-"));
  await fs.mkdir(path.join(dataDir, "review-desk"));
  const id = "0123456789abcdef";
  await fs.writeFile(path.join(dataDir, "review-desk", `${id}.html`), "<p>old</p>");
  await fs.writeFile(path.join(dataDir, "review-desk.json"), JSON.stringify({ items: [
    { id, title: "Old page", origin: null, state: "seen", version: 1, createdAt: "2026-12-25T10:00:00.000Z", updatedAt: "2026-12-25T10:00:00.000Z", revision: "r-old" }
  ] }));
  const desk = createReviewDesk({ dataDir });
  assert.equal(desk.get(id).html, "<p>old</p>");
  assert.equal(desk.list().items[0].versionCount, 1);
  await fs.rm(dataDir, { recursive: true, force: true });
});

test("the desk keeps at most 40 pages and drops answered ones first", async () => {
  const dataDir = await fs.mkdtemp(path.join(os.tmpdir(), "desk-test-"));
  let tick = 0;
  const desk = createReviewDesk({ dataDir, now: () => new Date(2026, 11, 25, 9, 0, tick++) });
  const first = desk.record({ title: "Page 0", html: "x", revision: "rev-0" });
  const second = desk.record({ title: "Page 1", html: "x", revision: "rev-1" });
  desk.markAnswered("rev-1");
  for (let i = 2; i <= 40; i++) desk.record({ title: `Page ${i}`, html: "x", revision: `rev-${i}` });
  const ids = desk.list().items.map(i => i.id);
  assert.equal(ids.length, 40);
  assert.ok(ids.includes(first.id), "the unanswered oldest page stays");
  assert.ok(!ids.includes(second.id), "the answered page went first");
  await fs.rm(dataDir, { recursive: true, force: true });
});
