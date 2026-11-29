import crypto from "node:crypto";
import fs from "node:fs/promises";
import path from "node:path";

const MAX_PAGES = 60;
const MAX_TITLE_CHARS = 80;
const MAX_HTML_BYTES = 1_500_000;

function sha256(text) {
  return "sha256:" + crypto.createHash("sha256").update(text, "utf8").digest("hex");
}

function cleanTitle(raw, fallback = "Untitled Page") {
  const s = String(raw || "")
    .replace(/[\r\n\t]+/g, " ")
    .replace(/\s+/g, " ")
    .trim()
    .slice(0, MAX_TITLE_CHARS);
  return s || fallback;
}

function extractTitleFromHtml(html, fallback = "Untitled Page") {
  const m = String(html || "").match(/<title[^>]*>([\s\S]*?)<\/title>/i);
  if (m && m[1]) {
    const cleaned = cleanTitle(m[1].replace(/<[^>]+>/g, ""), "");
    if (cleaned) return cleaned;
  }
  const h1 = String(html || "").match(/<h1[^>]*>([\s\S]*?)<\/h1>/i);
  if (h1 && h1[1]) {
    const cleaned = cleanTitle(h1[1].replace(/<[^>]+>/g, ""), "");
    if (cleaned) return cleaned;
  }
  return fallback;
}

function makePageId() {
  return "pg-" + Date.now().toString(36) + "-" + crypto.randomBytes(3).toString("hex");
}

function isValidPageId(id) {
  return typeof id === "string" && /^pg-[a-z0-9-]+$/i.test(id) && id.length <= 64;
}

async function writeAtomic(filePath, data) {
  const tmp = `${filePath}.${crypto.randomBytes(4).toString("hex")}.tmp`;
  await fs.writeFile(tmp, data, "utf8");
  await fs.rename(tmp, filePath);
}

export function createBuilderPagesStore(dataDir) {
  const pagesDir = path.join(dataDir, "builder-pages");
  const indexFile = path.join(pagesDir, "index.json");
  let state = { activeId: null, pages: [] };
  let ready = false;

  async function init() {
    await fs.mkdir(pagesDir, { recursive: true });
    try {
      const raw = await fs.readFile(indexFile, "utf8");
      const parsed = JSON.parse(raw);
      if (parsed && Array.isArray(parsed.pages)) {
        state = {
          activeId: typeof parsed.activeId === "string" ? parsed.activeId : null,
          pages: parsed.pages.filter(p => p && isValidPageId(p.id))
        };
      }
    } catch {
      state = { activeId: null, pages: [] };
    }
    ready = true;
    return snapshot();
  }

  async function ensureReady() {
    if (!ready) await init();
  }

  async function persistIndex() {
    await writeAtomic(indexFile, JSON.stringify(state, null, 2));
  }

  function snapshot() {
    return {
      activeId: state.activeId,
      pages: state.pages.map(p => ({ ...p }))
    };
  }

  function pagePath(id) {
    return path.join(pagesDir, `${id}.html`);
  }

  async function savePage({ id = "", title = "", html = "" } = {}) {
    await ensureReady();
    const content = String(html || "");
    if (!content.trim()) {
      const err = new Error("Cannot save an empty HTML page");
      err.status = 400;
      throw err;
    }
    const bytes = Buffer.byteLength(content, "utf8");
    if (bytes > MAX_HTML_BYTES) {
      const err = new Error("HTML page exceeds maximum size");
      err.status = 413;
      throw err;
    }

    const revision = sha256(content);
    const resolvedTitle = cleanTitle(title || extractTitleFromHtml(content));
    const now = new Date().toISOString();

    let targetId = isValidPageId(id) ? id : null;
    if (targetId && !state.pages.some(p => p.id === targetId)) {
      targetId = null;
    }
    if (!targetId) {
      const existingByRev = state.pages.find(p => p.revision === revision);
      if (existingByRev) {
        targetId = existingByRev.id;
      }
    }
    if (!targetId) {
      targetId = makePageId();
    }

    await writeAtomic(pagePath(targetId), content);

    const existingIdx = state.pages.findIndex(p => p.id === targetId);
    const entry = {
      id: targetId,
      title: resolvedTitle,
      revision,
      bytes,
      createdAt: existingIdx >= 0 ? state.pages[existingIdx].createdAt : now,
      updatedAt: now
    };
    if (existingIdx >= 0) {
      state.pages.splice(existingIdx, 1);
    }
    state.pages.unshift(entry);

    while (state.pages.length > MAX_PAGES) {
      const evicted = state.pages.pop();
      if (evicted && evicted.id !== targetId) {
        await fs.unlink(pagePath(evicted.id)).catch(() => {});
      }
    }

    state.activeId = targetId;
    await persistIndex();
    return { entry, ...snapshot() };
  }

  async function readPage(id) {
    await ensureReady();
    if (!isValidPageId(id)) {
      const err = new Error("Invalid page id");
      err.status = 400;
      throw err;
    }
    const entry = state.pages.find(p => p.id === id);
    if (!entry) {
      const err = new Error("Page not found");
      err.status = 404;
      throw err;
    }
    const html = await fs.readFile(pagePath(id), "utf8");
    state.activeId = id;
    await persistIndex();
    return { entry: { ...entry }, html, ...snapshot() };
  }

  async function deletePage(id) {
    await ensureReady();
    if (!isValidPageId(id)) {
      const err = new Error("Invalid page id");
      err.status = 400;
      throw err;
    }
    const idx = state.pages.findIndex(p => p.id === id);
    if (idx < 0) {
      const err = new Error("Page not found");
      err.status = 404;
      throw err;
    }
    state.pages.splice(idx, 1);
    if (state.activeId === id) {
      state.activeId = null;
    }
    await fs.unlink(pagePath(id)).catch(() => {});
    await persistIndex();
    return snapshot();
  }

  async function clearActive() {
    await ensureReady();
    state.activeId = null;
    await persistIndex();
    return snapshot();
  }

  async function syncFromLivePage(livePage) {
    await ensureReady();
    if (!livePage || typeof livePage.html !== "string" || !livePage.html.trim()) {
      return snapshot();
    }
    const title = String(livePage.title || "").trim();
    if (!title || title.toLowerCase() === "blank page") {
      return snapshot();
    }
    const rev = sha256(livePage.html);
    if (state.activeId) {
      const active = state.pages.find(p => p.id === state.activeId);
      if (active && active.revision === rev) {
        return snapshot();
      }
    }
    const existing = state.pages.find(p => p.revision === rev);
    if (existing) {
      state.activeId = existing.id;
      await persistIndex();
      return snapshot();
    }
    const saved = await savePage({
      id: state.activeId || "",
      title,
      html: livePage.html
    });
    return { activeId: saved.activeId, pages: saved.pages };
  }

  return {
    init,
    snapshot,
    savePage,
    readPage,
    deletePage,
    clearActive,
    syncFromLivePage
  };
}
