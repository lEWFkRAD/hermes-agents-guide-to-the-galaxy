import crypto from "node:crypto";
import fs from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import { execFile } from "node:child_process";
import { promisify } from "node:util";
import {
  convertDocxToPdf,
  normalizeImageToPng,
  renderPdfPageToPng
} from "./artifact-renderer.mjs";
import { fetchWithTimeout } from "./outbound.mjs";

const execFileAsync = promisify(execFile);

const READER_EXTS = new Set([
  ".pdf",
  ".epub",
  ".md",
  ".txt",
  ".docx",
  ".html",
  ".htm",
  ".png",
  ".jpg",
  ".jpeg",
  ".webp"
]);

const SKIP_DIRS = new Set([
  "node_modules",
  ".git",
  ".venv",
  "venv",
  "__pycache__",
  "target",
  "dist",
  "build",
  "AppData",
  "Library",
  "$RECYCLE.BIN",
  "System Volume Information",
  ".cache"
]);

const DOC_ID_RE = /^rd-[a-f0-9]{12}$/i;

function escapeHtml(text) {
  return String(text || "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

async function runPython(script, args = [], timeout = 25000) {
  const py = process.platform === "win32" ? "python" : "python3";
  const { stdout } = await execFileAsync(py, ["-c", script, ...args], {
    timeout,
    maxBuffer: 16 * 1024 * 1024
  });
  return stdout;
}

function getAllowedReaderRoots(dataDir) {
  const home = os.homedir();
  const candidates = [
    path.join(dataDir, "reader-arxiv"),
    path.join(home, "books"),
    path.join(home, "manga"),
    path.join(home, "Documents"),
    path.join(home, "Downloads"),
    path.join(home, "Desktop"),
    path.join(home, "OneDrive"),
    path.join(home, "OneDrive", "Documents"),
    path.join(home, "hermes-galaxy"),
    path.join(home, "hermes-agent"),
    home,
    dataDir
  ];
  const extra = String(process.env.DIARY_READER_DIRS || process.env.DIARY_PAPER_DIRS || "")
    .split(path.delimiter)
    .map(s => s.trim())
    .filter(Boolean);
  const seen = new Set();
  const out = [];
  for (const dir of [...extra, ...candidates]) {
    const resolved = path.resolve(dir);
    const key = process.platform === "win32" ? resolved.toLowerCase() : resolved;
    if (!seen.has(key)) {
      seen.add(key);
      out.push(resolved);
    }
  }
  return out;
}

function isPathInsideRoot(filePath, rootDir) {
  const rel = path.relative(rootDir, filePath);
  return rel !== "" && !rel.startsWith("..") && !path.isAbsolute(rel);
}

function friendlyFolderLabel(filePath) {
  const home = os.homedir();
  const dir = path.dirname(filePath);
  if (dir === home) return "~";
  if (dir.startsWith(home + path.sep)) {
    return "~/" + dir.slice(home.length + 1).replace(/\\/g, "/");
  }
  return dir.replace(/\\/g, "/");
}

function formatFromExt(ext) {
  const clean = String(ext || "").toLowerCase();
  if (clean === ".pdf") return "pdf";
  if (clean === ".epub") return "epub";
  if (clean === ".md") return "md";
  if (clean === ".txt") return "txt";
  if (clean === ".docx") return "docx";
  if (clean === ".html" || clean === ".htm") return "html";
  if ([".png", ".jpg", ".jpeg", ".webp"].includes(clean)) return "image";
  return "txt";
}

function docIdForPath(resolvedPath) {
  const hash = crypto.createHash("sha256").update(resolvedPath).digest("hex").slice(0, 12);
  return `rd-${hash}`;
}

function paginateTextContent(rawText, charsPerPage = 2100) {
  const text = String(rawText || "").replace(/\r\n/g, "\n").trim();
  if (!text) return ["(Empty document)"];
  const paragraphs = text.split(/\n{2,}/);
  const pages = [];
  let current = "";
  for (const para of paragraphs) {
    const trimmed = para.trim();
    if (!trimmed) continue;
    if (current && current.length + trimmed.length + 2 > charsPerPage) {
      pages.push(current.trim());
      current = "";
    }
    if (trimmed.length > charsPerPage) {
      let rest = trimmed;
      while (rest.length > charsPerPage) {
        let cut = rest.lastIndexOf(" ", charsPerPage);
        if (cut < charsPerPage * 0.5) cut = charsPerPage;
        pages.push(rest.slice(0, cut).trim());
        rest = rest.slice(cut).trim();
      }
      current = rest;
    } else {
      current = current ? `${current}\n\n${trimmed}` : trimmed;
    }
  }
  if (current.trim()) pages.push(current.trim());
  return pages.length ? pages : ["(Empty document)"];
}

function renderBookPageHtml({ title, pageText, pageNum, pageCount, isMarkdown }) {
  const blocks = String(pageText || "").split(/\n{2,}/).map(raw => {
    const block = raw.trim();
    if (!block) return "";
    if (isMarkdown) {
      const h1 = block.match(/^#\s+(.+)$/);
      if (h1) return `<h1>${escapeHtml(h1[1])}</h1>`;
      const h2 = block.match(/^##\s+(.+)$/);
      if (h2) return `<h2>${escapeHtml(h2[1])}</h2>`;
      const h3 = block.match(/^###\s+(.+)$/);
      if (h3) return `<h3>${escapeHtml(h3[1])}</h3>`;
      if (block.startsWith("```")) {
        const inner = block.replace(/^```[^\n]*\n?/, "").replace(/```$/, "");
        return `<pre><code>${escapeHtml(inner)}</code></pre>`;
      }
      if (block.startsWith("> ")) {
        return `<blockquote>${escapeHtml(block.replace(/^>\s?/gm, ""))}</blockquote>`;
      }
      if (/^[-*]\s+/m.test(block)) {
        const items = block.split("\n").map(l => `<li>${escapeHtml(l.replace(/^[-*]\s+/, ""))}</li>`).join("");
        return `<ul>${items}</ul>`;
      }
    }
    return `<p>${escapeHtml(block).replace(/\n/g, "<br>")}</p>`;
  }).filter(Boolean).join("\n");

  return `<!doctype html><html><head><meta charset="utf-8"><title>${escapeHtml(title)}</title><style>
* { box-sizing: border-box; }
html, body { margin: 0; padding: 0; background: #fff; color: #111; }
body {
  font-family: Georgia, "Liberation Serif", serif;
  padding: 68px 110px 88px 110px;
  font-size: 31px;
  line-height: 1.62;
  min-height: 2140px;
}
.running {
  display: flex;
  justify-content: space-between;
  font-family: "DejaVu Sans", sans-serif;
  font-size: 20px;
  letter-spacing: 0.08em;
  text-transform: uppercase;
  color: #555;
  border-bottom: 2px solid #222;
  padding-bottom: 14px;
  margin-bottom: 42px;
}
h1 { font-size: 46px; line-height: 1.2; margin: 0 0 24px 0; border-bottom: 3px solid #111; padding-bottom: 12px; }
h2 { font-size: 38px; line-height: 1.25; margin: 30px 0 16px 0; }
h3 { font-size: 33px; line-height: 1.3; margin: 24px 0 12px 0; }
p { margin: 0 0 24px 0; text-align: justify; hyphens: auto; }
blockquote { margin: 22px 0; padding: 14px 26px; border-left: 6px solid #222; background: #f4f4f4; font-style: italic; }
pre { background: #f4f4f4; border: 2px solid #333; padding: 20px; font-family: monospace; font-size: 23px; overflow-wrap: break-word; white-space: pre-wrap; }
ul { margin: 16px 0 24px 0; padding-left: 42px; }
li { margin-bottom: 10px; }
</style></head><body>
<div class="running"><span>${escapeHtml(title)}</span><span>Page ${pageNum} of ${pageCount}</span></div>
${blocks}
</body></html>`;
}

export function parseArxivId(rawInput) {
  const s = String(rawInput || "").trim();
  if (!s) return "";
  const urlMatch = s.match(/arxiv\.org\/(?:abs|pdf)\/([0-9]{4}\.[0-9]{4,5}(?:v\d+)?|[a-z-]+(?:\.[A-Z]{2})?\/[0-9]{7}(?:v\d+)?)/i);
  if (urlMatch) return urlMatch[1].replace(/\.pdf$/i, "");
  const clean = s.replace(/^arxiv:/i, "").replace(/\.pdf$/i, "").trim();
  if (/^(?:[0-9]{4}\.[0-9]{4,5}(?:v\d+)?|[a-z-]+(?:\.[A-Z]{2})?\/[0-9]{7}(?:v\d+)?)$/i.test(clean)) {
    return clean;
  }
  return "";
}

export function createReaderStore(dataDir, { livePagePngRenderer = null } = {}) {
  const statePath = path.join(dataDir, "reader-library.json");
  const cacheDir = path.join(dataDir, "reader-cache");
  const arxivDir = path.join(dataDir, "reader-arxiv");
  let state = { docs: {} };

  async function ensureDirs() {
    await fs.mkdir(cacheDir, { recursive: true });
    await fs.mkdir(arxivDir, { recursive: true });
  }

  async function init() {
    await ensureDirs();
    try {
      const raw = await fs.readFile(statePath, "utf8");
      const parsed = JSON.parse(raw);
      if (parsed && typeof parsed === "object" && parsed.docs && typeof parsed.docs === "object") {
        state = parsed;
      }
    } catch {
      state = { docs: {} };
    }
  }

  async function saveState() {
    await ensureDirs();
    const tmp = `${statePath}.tmp`;
    await fs.writeFile(tmp, JSON.stringify(state, null, 2) + "\n", "utf8");
    await fs.rename(tmp, statePath);
  }

  async function inspectFitzDoc(filePath) {
    const pyScript = `
import sys, json, fitz
doc = fitz.open(sys.argv[1])
meta = doc.metadata or {}
title = (meta.get("title") or "").strip()
print(json.dumps({"pageCount": len(doc), "title": title}))
`;
    const out = await runPython(pyScript, [filePath], 20000);
    return JSON.parse(out.trim());
  }

  async function renderFitzPage(filePath, pageNum, width) {
    const tmpPng = path.join(os.tmpdir(), `hermes-rd-${crypto.randomBytes(5).toString("hex")}.png`);
    try {
      const pyScript = `
import sys, json, fitz
doc = fitz.open(sys.argv[1])
total = max(1, len(doc))
idx = max(0, min(total - 1, int(sys.argv[2]) - 1))
page = doc[idx]
scale = float(sys.argv[4]) / max(1.0, page.rect.width)
pix = page.get_pixmap(matrix=fitz.Matrix(scale, scale), colorspace=fitz.csGRAY)
pix.save(sys.argv[3])
txt = page.get_text("text") or ""
print(json.dumps({"page": idx + 1, "pageCount": total, "text": txt[:6000]}))
`;
      const out = await runPython(pyScript, [filePath, String(pageNum), tmpPng, String(width)], 25000);
      const info = JSON.parse(out.trim());
      const buffer = await fs.readFile(tmpPng);
      return { buffer, page: info.page, pageCount: info.pageCount, pageText: info.text || "" };
    } finally {
      await fs.unlink(tmpPng).catch(() => {});
    }
  }

  async function extractFitzPageText(filePath, pageNum) {
    try {
      const pyScript = `
import sys, fitz
doc = fitz.open(sys.argv[1])
idx = max(0, min(max(1, len(doc)) - 1, int(sys.argv[2]) - 1))
print((doc[idx].get_text("text") or "")[:6000])
`;
      return (await runPython(pyScript, [filePath, String(pageNum)], 15000)).trim();
    } catch {
      return "";
    }
  }

  async function listHostFiles({ query = "", limit = 50 } = {}) {
    await ensureDirs();
    const roots = getAllowedReaderRoots(dataDir);
    const q = String(query || "").trim().toLowerCase();
    const seen = new Set();
    const hits = [];

    async function walk(dir, depth) {
      if (depth > 3 || hits.length >= 260) return;
      let entries;
      try {
        entries = await fs.readdir(dir, { withFileTypes: true });
      } catch {
        return;
      }
      for (const entry of entries) {
        if (entry.name.startsWith(".") && entry.name !== ".hermes") continue;
        const full = path.join(dir, entry.name);
        if (entry.isDirectory()) {
          if (SKIP_DIRS.has(entry.name)) continue;
          if (dir === os.homedir() && depth === 0) continue;
          await walk(full, depth + 1);
          continue;
        }
        if (!entry.isFile()) continue;
        const ext = path.extname(entry.name).toLowerCase();
        if (!READER_EXTS.has(ext)) continue;
        const key = process.platform === "win32" ? full.toLowerCase() : full;
        if (seen.has(key)) continue;
        seen.add(key);
        const folder = friendlyFolderLabel(full);
        if (q && !entry.name.toLowerCase().includes(q) && !folder.toLowerCase().includes(q)) {
          continue;
        }
        let stat;
        try {
          stat = await fs.stat(full);
        } catch {
          continue;
        }
        const docId = docIdForPath(path.resolve(full));
        const saved = state.docs[docId];
        hits.push({
          id: docId,
          name: entry.name,
          title: saved?.title || entry.name,
          folder,
          path: full,
          ext,
          format: formatFromExt(ext),
          size: stat.size,
          lastPage: saved?.lastPage || 1,
          pageCount: saved?.pageCount || 0,
          updatedAt: new Date(stat.mtimeMs).toISOString(),
          lastOpenedAt: saved?.lastOpenedAt || ""
        });
      }
    }

    for (const root of roots) {
      await walk(root, 0);
    }

    hits.sort((a, b) => {
      if (a.lastOpenedAt && !b.lastOpenedAt) return -1;
      if (!a.lastOpenedAt && b.lastOpenedAt) return 1;
      if (a.lastOpenedAt && b.lastOpenedAt && a.lastOpenedAt !== b.lastOpenedAt) {
        return b.lastOpenedAt.localeCompare(a.lastOpenedAt);
      }
      return b.updatedAt.localeCompare(a.updatedAt);
    });

    return hits.slice(0, Math.max(1, Math.min(100, limit)));
  }

  async function openDocument(rawPath, { enforceRoots = true } = {}) {
    await ensureDirs();
    const resolved = path.resolve(String(rawPath || "").trim());
    if (!resolved) {
      const err = new Error("Document path is required");
      err.status = 400;
      throw err;
    }
    if (enforceRoots) {
      const roots = getAllowedReaderRoots(dataDir);
      const allowed = roots.some(r => resolved === r || isPathInsideRoot(resolved, r));
      if (!allowed) {
        const err = new Error("Path is outside allowed Reader directories");
        err.status = 403;
        throw err;
      }
    }
    const stat = await fs.stat(resolved).catch(() => null);
    if (!stat || !stat.isFile()) {
      const err = new Error("Document file not found");
      err.status = 404;
      throw err;
    }

    const ext = path.extname(resolved).toLowerCase();
    const format = formatFromExt(ext);
    const id = docIdForPath(resolved);
    const existing = state.docs[id] || {};
    let title = existing.title || path.basename(resolved, ext);
    let pageCount = existing.pageCount || 1;
    let renderSourcePath = resolved;

    if (format === "pdf" || format === "epub") {
      try {
        const info = await inspectFitzDoc(resolved);
        pageCount = Math.max(1, Number(info.pageCount) || 1);
        if (info.title && !existing.title) title = info.title.slice(0, 96);
      } catch {
        pageCount = Math.max(1, existing.pageCount || 1);
      }
    } else if (format === "docx") {
      const pdfOut = path.join(cacheDir, `${id}.pdf`);
      try {
        const converted = await convertDocxToPdf(resolved, cacheDir);
        if (converted !== pdfOut) {
          await fs.rename(converted, pdfOut).catch(async () => {
            await fs.copyFile(converted, pdfOut);
          });
        }
        renderSourcePath = pdfOut;
        const info = await inspectFitzDoc(pdfOut);
        pageCount = Math.max(1, Number(info.pageCount) || 1);
      } catch {
        pageCount = 1;
      }
    } else if (format === "md" || format === "txt") {
      const text = await fs.readFile(resolved, "utf8");
      pageCount = paginateTextContent(text).length;
    } else {
      pageCount = 1;
    }

    const now = new Date().toISOString();
    const doc = {
      id,
      title,
      name: path.basename(resolved),
      path: resolved,
      renderSourcePath,
      folder: friendlyFolderLabel(resolved),
      format,
      pageCount,
      lastPage: Math.min(pageCount, Math.max(1, Number(existing.lastPage) || 1)),
      bookmarks: Array.isArray(existing.bookmarks) ? existing.bookmarks : [],
      lastOpenedAt: now
    };
    state.docs[id] = doc;
    await saveState();
    return doc;
  }

  function getDoc(docId) {
    if (!DOC_ID_RE.test(String(docId || ""))) return null;
    return state.docs[docId] || null;
  }

  async function renderPage(docId, pageNum = 1, width = 1860) {
    const doc = getDoc(docId);
    if (!doc) {
      const err = new Error("Reader document not found");
      err.status = 404;
      throw err;
    }
    const targetPage = Math.max(1, Math.min(doc.pageCount || 9999, Math.floor(Number(pageNum) || 1)));
    const targetW = Math.max(600, Math.min(1860, Math.floor(Number(width) || 1860)));
    const cachePng = path.join(cacheDir, `${doc.id}-p${targetPage}-w${targetW}.png`);

    let buffer = null;
    let pageCount = doc.pageCount || 1;
    try {
      const srcStat = await fs.stat(doc.path);
      const cacheStat = await fs.stat(cachePng);
      if (cacheStat.mtimeMs >= srcStat.mtimeMs) {
        buffer = await fs.readFile(cachePng);
      }
    } catch {
      buffer = null;
    }

    if (!buffer) {
      if (doc.format === "pdf" || doc.format === "epub" || doc.format === "docx") {
        const src = doc.renderSourcePath || doc.path;
        try {
          const fitzRes = await renderFitzPage(src, targetPage, targetW);
          buffer = fitzRes.buffer;
          pageCount = fitzRes.pageCount;
        } catch {
          const fallback = await renderPdfPageToPng(src, targetPage, targetW);
          buffer = fallback.buffer;
          if (fallback.pageCount) pageCount = fallback.pageCount;
        }
      } else if (doc.format === "md" || doc.format === "txt") {
        const raw = await fs.readFile(doc.path, "utf8");
        const pages = paginateTextContent(raw);
        pageCount = pages.length;
        const pIdx = Math.max(0, Math.min(pages.length - 1, targetPage - 1));
        const html = renderBookPageHtml({
          title: doc.title,
          pageText: pages[pIdx],
          pageNum: pIdx + 1,
          pageCount,
          isMarkdown: doc.format === "md"
        });
        if (!livePagePngRenderer) {
          const err = new Error("HTML page renderer unavailable");
          err.status = 500;
          throw err;
        }
        const rendered = await livePagePngRenderer.render({
          html,
          revision: `${doc.id}-p${pIdx + 1}-${Date.now()}`,
          width: targetW,
          fullPage: true
        });
        buffer = rendered.buffer;
      } else if (doc.format === "html") {
        const html = await fs.readFile(doc.path, "utf8");
        if (!livePagePngRenderer) {
          const err = new Error("HTML page renderer unavailable");
          err.status = 500;
          throw err;
        }
        const rendered = await livePagePngRenderer.render({
          html,
          revision: `${doc.id}-html-${Date.now()}`,
          width: targetW,
          fullPage: true
        });
        buffer = rendered.buffer;
        pageCount = 1;
      } else {
        buffer = await normalizeImageToPng(doc.path);
        pageCount = 1;
      }
      await fs.writeFile(cachePng, buffer).catch(() => {});
    }

    doc.pageCount = Math.max(1, pageCount);
    doc.lastPage = Math.min(doc.pageCount, targetPage);
    doc.lastOpenedAt = new Date().toISOString();
    await saveState();
    return { buffer, page: doc.lastPage, pageCount: doc.pageCount, doc };
  }

  async function extractPageText(docId, pageNum = 1) {
    const doc = getDoc(docId);
    if (!doc) return "";
    const targetPage = Math.max(1, Math.floor(Number(pageNum) || 1));
    if (doc.format === "pdf" || doc.format === "epub" || doc.format === "docx") {
      return extractFitzPageText(doc.renderSourcePath || doc.path, targetPage);
    }
    if (doc.format === "md" || doc.format === "txt") {
      const raw = await fs.readFile(doc.path, "utf8").catch(() => "");
      const pages = paginateTextContent(raw);
      return pages[Math.max(0, Math.min(pages.length - 1, targetPage - 1))] || "";
    }
    if (doc.format === "html") {
      const raw = await fs.readFile(doc.path, "utf8").catch(() => "");
      return raw.replace(/<[^>]+>/g, " ").replace(/\s+/g, " ").trim().slice(0, 5000);
    }
    return "";
  }

  async function fetchArxiv(rawInput) {
    await ensureDirs();
    const arxivId = parseArxivId(rawInput);
    if (!arxivId) {
      const err = new Error("Enter a valid arXiv ID (e.g. 2305.14314) or arxiv.org URL");
      err.status = 400;
      throw err;
    }
    const safeName = arxivId.replace(/[^a-zA-Z0-9._-]/g, "_");
    const dest = path.join(arxivDir, `arxiv-${safeName}.pdf`);
    const exists = await fs.stat(dest).then(s => s.size > 1024).catch(() => false);
    if (!exists) {
      const pdfUrl = `https://arxiv.org/pdf/${arxivId}.pdf`;
      const resp = await fetchWithTimeout(pdfUrl, {
        method: "GET",
        headers: { "user-agent": "HermesScribeOS/1.0 (Reader)" }
      }, 30000, "arXiv PDF fetch");
      if (!resp.ok) {
        const err = new Error(`arXiv download failed (HTTP ${resp.status})`);
        err.status = 502;
        throw err;
      }
      const buf = Buffer.from(await resp.arrayBuffer());
      if (buf.length < 1024 || buf.slice(0, 4).toString("ascii") !== "%PDF") {
        const err = new Error("arXiv did not return a valid PDF");
        err.status = 502;
        throw err;
      }
      await fs.writeFile(dest, buf);
    }
    return openDocument(dest, { enforceRoots: false });
  }

  function listRecent(limit = 12) {
    return Object.values(state.docs)
      .sort((a, b) => String(b.lastOpenedAt || "").localeCompare(String(a.lastOpenedAt || "")))
      .slice(0, limit);
  }

  return {
    init,
    listHostFiles,
    listRecent,
    openDocument,
    getDoc,
    renderPage,
    extractPageText,
    fetchArxiv
  };
}
