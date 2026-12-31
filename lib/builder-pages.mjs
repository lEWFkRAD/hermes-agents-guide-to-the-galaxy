import crypto from "node:crypto";
import fs from "node:fs/promises";
import path from "node:path";

const MAX_PAGES = 80;
const MAX_TITLE_CHARS = 80;
const MAX_HTML_BYTES = 1_500_000;
const MAX_BINARY_BYTES = 25_000_000;
const VALID_FORMATS = new Set(["html", "pdf", "image", "docx", "xlsx"]);

function sha256(bufOrText) {
  return "sha256:" + crypto.createHash("sha256").update(bufOrText).digest("hex");
}

function cleanTitle(raw, fallback = "Untitled Page") {
  const s = String(raw || "")
    .replace(/[\r\n\t]+/g, " ")
    .replace(/\s+/g, " ")
    .trim()
    .slice(0, MAX_TITLE_CHARS);
  return s || fallback;
}

function slugify(text, fallback = "app") {
  const s = String(text || "")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, 42);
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

function isValidSlug(slug) {
  return typeof slug === "string" && /^[a-z0-9][a-z0-9-]{0,63}$/.test(slug);
}

function normalizeFormat(fmt) {
  const f = String(fmt || "html").trim().toLowerCase();
  return VALID_FORMATS.has(f) ? f : "html";
}

function extForFormat(format, originalExt = "") {
  if (format === "html") return ".html";
  if (format === "pdf") return ".pdf";
  if (format === "docx") return ".docx";
  if (format === "xlsx") return originalExt === ".csv" ? ".csv" : ".xlsx";
  if (format === "image") {
    const clean = String(originalExt || "").toLowerCase();
    if (clean === ".jpg" || clean === ".jpeg" || clean === ".webp" || clean === ".png") return clean;
    return ".png";
  }
  return ".html";
}

async function writeAtomic(filePath, data, encoding = "utf8") {
  const tmp = `${filePath}.${crypto.randomBytes(4).toString("hex")}.tmp`;
  if (Buffer.isBuffer(data)) {
    await fs.writeFile(tmp, data);
  } else {
    await fs.writeFile(tmp, data, encoding);
  }
  await fs.rename(tmp, filePath);
}

export function extractHtmlFromReply(text) {
  const src = String(text || "");
  const fenced = [...src.matchAll(/```(?:html|htm)\s*\r?\n([\s\S]*?)```/gi)];
  for (let i = fenced.length - 1; i >= 0; i -= 1) {
    const candidate = (fenced[i][1] || "").trim();
    if (/<(?:!doctype\s+html|html|body|div|main|section|article|table|h1)\b/i.test(candidate)) {
      const cleanReply = src.replace(fenced[i][0], "").trim();
      return { html: candidate, cleanReply };
    }
  }
  const rawMatch = src.match(/(<!doctype\s+html[\s\S]*?<\/html>|<html\b[\s\S]*?<\/html>)/i);
  if (rawMatch && rawMatch[1]) {
    const html = rawMatch[1].trim();
    const cleanReply = src.replace(rawMatch[0], "").trim();
    return { html, cleanReply };
  }
  // Salvage truncated/unclosed fenced ```html or raw <!doctype html> blocks (e.g. if output hit max_tokens)
  // so Paper renders the HTML visual cleanly instead of dumping thousands of chars of raw HTML tags.
  const unclosedFence = src.match(/```(?:html|htm)\s*\r?\n([\s\S]+)$/i);
  if (unclosedFence && unclosedFence[1]) {
    const rawCandidate = unclosedFence[1].trim();
    if (/<(?:!doctype\s+html|html|body)\b/i.test(rawCandidate) && /<(?:body|main|section|article|div|h1|table)\b/i.test(rawCandidate)) {
      let salvaged = rawCandidate.replace(/<script\b[\s\S]*$/i, "").trim();
      if (!/<\/body>/i.test(salvaged)) salvaged += "\n</body>";
      if (!/<\/html>/i.test(salvaged)) salvaged += "\n</html>";
      const cleanReply = src.slice(0, unclosedFence.index).trim();
      return { html: salvaged, cleanReply };
    }
  }
  const unclosedRaw = src.match(/(<!doctype\s+html[\s\S]+|<html\b[\s\S]+)$/i);
  if (unclosedRaw && unclosedRaw[1]) {
    const rawCandidate = unclosedRaw[1].trim();
    if (/<(?:body|main|section|article|div|h1|table)\b/i.test(rawCandidate)) {
      let salvaged = rawCandidate.replace(/<script\b[\s\S]*$/i, "").trim();
      if (!/<\/body>/i.test(salvaged)) salvaged += "\n</body>";
      if (!/<\/html>/i.test(salvaged)) salvaged += "\n</html>";
      const cleanReply = src.slice(0, unclosedRaw.index).trim();
      return { html: salvaged, cleanReply };
    }
  }
  return { html: "", cleanReply: src.trim() };
}

export function createBuilderPagesStore(dataDir) {
  const pagesDir = path.join(dataDir, "builder-pages");
  const deployedDir = path.join(dataDir, "builder-deployed");
  const indexFile = path.join(pagesDir, "index.json");
  let state = { activeId: null, pages: [], deployed: [] };
  let ready = false;

  function hydratePage(p) {
    const format = normalizeFormat(p.format);
    return {
      id: p.id,
      title: cleanTitle(p.title),
      format,
      stage: p.stage === "deployed" ? "deployed" : "build",
      fileName: p.fileName || `${p.id}${extForFormat(format)}`,
      revision: String(p.revision || ""),
      bytes: Number(p.bytes) || 0,
      pageCount: Math.max(1, Number(p.pageCount) || 1),
      sessionId: typeof p.sessionId === "string" ? p.sessionId : "",
      deploySlug: typeof p.deploySlug === "string" ? p.deploySlug : "",
      deployedAt: typeof p.deployedAt === "string" ? p.deployedAt : "",
      createdAt: String(p.createdAt || new Date().toISOString()),
      updatedAt: String(p.updatedAt || new Date().toISOString())
    };
  }

  async function init() {
    await fs.mkdir(pagesDir, { recursive: true });
    await fs.mkdir(deployedDir, { recursive: true });
    try {
      const raw = await fs.readFile(indexFile, "utf8");
      const parsed = JSON.parse(raw);
      if (parsed && Array.isArray(parsed.pages)) {
        state = {
          activeId: typeof parsed.activeId === "string" ? parsed.activeId : null,
          pages: parsed.pages.filter(p => p && isValidPageId(p.id)).map(hydratePage),
          deployed: Array.isArray(parsed.deployed)
            ? parsed.deployed.filter(d => d && isValidSlug(d.slug)).map(d => ({ ...d }))
            : []
        };
      }
    } catch {
      state = { activeId: null, pages: [], deployed: [] };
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
      pages: state.pages.map(p => ({ ...p })),
      deployed: state.deployed.map(d => ({ ...d }))
    };
  }

  function entryFilePath(entry) {
    return path.join(pagesDir, entry.fileName || `${entry.id}${extForFormat(entry.format)}`);
  }

  function deployedFilePath(slug) {
    return path.join(deployedDir, `${slug}.html`);
  }

  async function savePage({
    id = "",
    title = "",
    html = "",
    sessionId = "",
    format = "html"
  } = {}) {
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
      const existingByRev = state.pages.find(p => p.format === "html" && p.revision === revision);
      if (existingByRev) targetId = existingByRev.id;
    }
    if (!targetId) targetId = makePageId();

    const existingIdx = state.pages.findIndex(p => p.id === targetId);
    const prev = existingIdx >= 0 ? state.pages[existingIdx] : null;
    const normFmt = normalizeFormat(format);
    const fileName = `${targetId}${extForFormat(normFmt)}`;

    await writeAtomic(path.join(pagesDir, fileName), content, "utf8");

    const entry = {
      id: targetId,
      title: resolvedTitle,
      format: normFmt,
      stage: "build",
      fileName,
      revision,
      bytes,
      pageCount: 1,
      sessionId: sessionId || prev?.sessionId || "",
      deploySlug: prev?.deploySlug || "",
      deployedAt: prev?.deployedAt || "",
      createdAt: prev ? prev.createdAt : now,
      updatedAt: now
    };
    if (existingIdx >= 0) state.pages.splice(existingIdx, 1);
    state.pages.unshift(entry);

    while (state.pages.length > MAX_PAGES) {
      const evicted = state.pages.pop();
      if (evicted && evicted.id !== targetId) {
        await fs.unlink(entryFilePath(evicted)).catch(() => {});
      }
    }

    state.activeId = targetId;
    await persistIndex();
    return { entry, ...snapshot() };
  }

  async function importArtifact({
    title = "",
    format = "pdf",
    buffer = null,
    originalExt = "",
    pageCount = 1,
    sessionId = ""
  } = {}) {
    await ensureReady();
    const normFmt = normalizeFormat(format);
    if (!Buffer.isBuffer(buffer) || buffer.length === 0) {
      const err = new Error("Artifact file buffer is empty");
      err.status = 400;
      throw err;
    }
    if (buffer.length > MAX_BINARY_BYTES) {
      const err = new Error("Artifact exceeds 25 MB limit");
      err.status = 413;
      throw err;
    }
    const targetId = makePageId();
    const fileName = `${targetId}${extForFormat(normFmt, originalExt)}`;
    await writeAtomic(path.join(pagesDir, fileName), buffer);

    const now = new Date().toISOString();
    const entry = {
      id: targetId,
      title: cleanTitle(title, `${normFmt.toUpperCase()} Artifact`),
      format: normFmt,
      stage: "build",
      fileName,
      revision: sha256(buffer),
      bytes: buffer.length,
      pageCount: Math.max(1, Number(pageCount) || 1),
      sessionId: sessionId || "",
      deploySlug: "",
      deployedAt: "",
      createdAt: now,
      updatedAt: now
    };
    state.pages.unshift(entry);
    state.activeId = targetId;
    await persistIndex();
    return { entry, filePath: entryFilePath(entry), ...snapshot() };
  }

  async function setSessionId(id, sessionId) {
    await ensureReady();
    const entry = state.pages.find(p => p.id === id);
    if (!entry) return snapshot();
    entry.sessionId = String(sessionId || "");
    await persistIndex();
    return snapshot();
  }

  async function getActiveEntry() {
    await ensureReady();
    if (!state.activeId) return null;
    const entry = state.pages.find(p => p.id === state.activeId);
    if (!entry) return null;
    return { entry: { ...entry }, filePath: entryFilePath(entry) };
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
    const fullPath = entryFilePath(entry);
    const html = entry.format === "html" ? await fs.readFile(fullPath, "utf8") : "";
    state.activeId = id;
    await persistIndex();
    return { entry: { ...entry }, html, filePath: fullPath, ...snapshot() };
  }

  async function deployPage({ id = "", html = "", title = "", slug = "" } = {}) {
    await ensureReady();
    let entry = isValidPageId(id) ? state.pages.find(p => p.id === id) : null;
    let content = String(html || "");
    if (!entry && state.activeId) {
      entry = state.pages.find(p => p.id === state.activeId) || null;
    }
    if (entry && !content && entry.format === "html") {
      content = await fs.readFile(entryFilePath(entry), "utf8").catch(() => "");
    }
    if (!content.trim()) {
      const err = new Error("Only non-empty HTML artifacts can be deployed");
      err.status = 400;
      throw err;
    }

    const resolvedTitle = cleanTitle(title || entry?.title || extractTitleFromHtml(content), "Deployed App");
    let deploySlug = isValidSlug(slug) ? slug : (entry?.deploySlug || slugify(resolvedTitle, "app"));
    // Keep unique slug unless updating the same source artifact
    const clash = state.deployed.find(d => d.slug === deploySlug && (!entry || d.sourceId !== entry.id));
    if (clash) {
      deploySlug = `${deploySlug.slice(0, 50)}-${crypto.randomBytes(2).toString("hex")}`;
    }

    await writeAtomic(deployedFilePath(deploySlug), content, "utf8");
    const now = new Date().toISOString();
    const bytes = Buffer.byteLength(content, "utf8");
    const revision = sha256(content);

    const depEntry = {
      slug: deploySlug,
      title: resolvedTitle,
      sourceId: entry?.id || "",
      sessionId: entry?.sessionId || "",
      format: "html",
      revision,
      bytes,
      deployPath: `/deployed/${deploySlug}`,
      deployedAt: now
    };
    const depIdx = state.deployed.findIndex(d => d.slug === deploySlug);
    if (depIdx >= 0) state.deployed.splice(depIdx, 1);
    state.deployed.unshift(depEntry);

    if (entry) {
      entry.deploySlug = deploySlug;
      entry.deployedAt = now;
      entry.updatedAt = now;
    }
    await persistIndex();
    return { deployedArtifact: depEntry, ...snapshot() };
  }

  async function readDeployedBySlug(slug) {
    await ensureReady();
    if (!isValidSlug(slug)) {
      const err = new Error("Invalid deployment slug");
      err.status = 400;
      throw err;
    }
    const meta = state.deployed.find(d => d.slug === slug);
    if (!meta) {
      const err = new Error("Deployed artifact not found");
      err.status = 404;
      throw err;
    }
    const html = await fs.readFile(deployedFilePath(slug), "utf8");
    return { meta: { ...meta }, html };
  }

  async function unpublishDeployed(slug) {
    await ensureReady();
    if (!isValidSlug(slug)) {
      const err = new Error("Invalid deployment slug");
      err.status = 400;
      throw err;
    }
    const idx = state.deployed.findIndex(d => d.slug === slug);
    if (idx < 0) {
      const err = new Error("Deployed artifact not found");
      err.status = 404;
      throw err;
    }
    const removed = state.deployed.splice(idx, 1)[0];
    await fs.unlink(deployedFilePath(slug)).catch(() => {});
    for (const p of state.pages) {
      if (p.deploySlug === slug) {
        p.deploySlug = "";
        p.deployedAt = "";
      }
    }
    await persistIndex();
    return { removed, ...snapshot() };
  }

  async function forkDeployedToBuild(slug) {
    const { meta, html } = await readDeployedBySlug(slug);
    return savePage({
      title: `${meta.title} (Fork)`,
      html,
      sessionId: meta.sessionId || ""
    });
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
    const removed = state.pages.splice(idx, 1)[0];
    if (state.activeId === id) {
      state.activeId = null;
    }
    await fs.unlink(entryFilePath(removed)).catch(() => {});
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
      if (active && active.format === "html" && active.revision === rev) {
        if (livePage.sessionId && !active.sessionId) {
          active.sessionId = livePage.sessionId;
          await persistIndex();
        }
        return snapshot();
      }
    }
    const existing = state.pages.find(p => p.format === "html" && p.revision === rev);
    if (existing) {
      state.activeId = existing.id;
      if (livePage.sessionId && !existing.sessionId) {
        existing.sessionId = livePage.sessionId;
      }
      await persistIndex();
      return snapshot();
    }
    const saved = await savePage({
      id: state.activeId || "",
      title,
      html: livePage.html,
      sessionId: livePage.sessionId || ""
    });
    return { activeId: saved.activeId, pages: saved.pages, deployed: saved.deployed };
  }

  return {
    init,
    snapshot,
    savePage,
    importArtifact,
    setSessionId,
    getActiveEntry,
    readPage,
    deployPage,
    readDeployedBySlug,
    unpublishDeployed,
    forkDeployedToBuild,
    deletePage,
    clearActive,
    syncFromLivePage
  };
}
