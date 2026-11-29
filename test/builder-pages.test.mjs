import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import { createBuilderPagesStore } from "../lib/builder-pages.mjs";

test("BuilderPagesStore saves, lists, opens, updates, and deletes HTML pages cleanly", async () => {
  const dir = await fs.mkdtemp(path.join(os.tmpdir(), "hermes-builder-pages-"));
  try {
    const store = createBuilderPagesStore(dir);
    await store.init();
    assert.deepEqual(store.snapshot(), { activeId: null, pages: [] });

    const html1 = "<!doctype html><html><head><title>Weekly Plan</title></head><body><h1>Weekly Plan</h1></body></html>";
    const saved1 = await store.savePage({ html: html1 });
    assert.equal(saved1.entry.title, "Weekly Plan");
    assert.equal(saved1.pages.length, 1);
    assert.equal(saved1.activeId, saved1.entry.id);

    const html2 = "<!doctype html><html><head><title>Budget Grid</title></head><body><h1>Budget</h1></body></html>";
    const saved2 = await store.savePage({ html: html2 });
    assert.equal(saved2.entry.title, "Budget Grid");
    assert.equal(saved2.pages.length, 2);
    assert.equal(saved2.activeId, saved2.entry.id);

    // Reopen page 1 and verify persistence across restart
    const reopened = createBuilderPagesStore(dir);
    await reopened.init();
    const loaded = await reopened.readPage(saved1.entry.id);
    assert.equal(loaded.entry.title, "Weekly Plan");
    assert.equal(loaded.html, html1);
    assert.equal(loaded.activeId, saved1.entry.id);

    // Updating active page via syncFromLivePage updates in place
    const html1v2 = "<!doctype html><html><head><title>Weekly Plan v2</title></head><body><h1>v2</h1></body></html>";
    const synced = await reopened.syncFromLivePage({ title: "Weekly Plan v2", html: html1v2 });
    assert.equal(synced.pages.length, 2);
    assert.equal(synced.activeId, saved1.entry.id);
    assert.equal(synced.pages[0].title, "Weekly Plan v2");

    // Delete page 2
    const afterDel = await reopened.deletePage(saved2.entry.id);
    assert.equal(afterDel.pages.length, 1);
    assert.equal(afterDel.pages[0].id, saved1.entry.id);
  } finally {
    await fs.rm(dir, { recursive: true, force: true });
  }
});
