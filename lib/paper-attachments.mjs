import crypto from "node:crypto";
import fs from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import { execFile } from "node:child_process";
import { promisify } from "node:util";
import { decodeImageDataUrl, extractMediaPaths } from "./art-studio.mjs";
import { extractHtmlFromReply } from "./builder-pages.mjs";
import {
  convertDocxToPdf,
  detectArtifactFormat,
  inspectPdfInfo,
  normalizeImageToPng,
  renderPdfPageToPng,
  renderSpreadsheetPreviewHtml
} from "./artifact-renderer.mjs";
import { renderLivingDocument, sanitizeLivingHtml } from "./live-page.mjs";
import { fetchWithTimeout } from "./outbound.mjs";

const execFileAsync = promisify(execFile);

const MAX_ATTACHMENT_BYTES = 30 * 1024 * 1024;
const MAX_STORED_ATTACHMENTS = 80;
const ATTACH_ID_RE = /^att-[a-z0-9_-]{4,64}$/i;
const ATTACHABLE_EXTS = new Set([
  ".pdf",
  ".png",
  ".jpg",
  ".jpeg",
  ".webp",
  ".bmp",
  ".gif",
  ".docx",
  ".xlsx",
  ".xlsm",
  ".csv",
  ".html",
  ".htm"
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
  "System Volume Information"
]);

export function readPngDimensions(buffer) {
  if (!Buffer.isBuffer(buffer) || buffer.length < 24) {
    return { width: 1200, height: 900 };
  }
  const isPng =
    buffer[0] === 0x89 && buffer[1] === 0x50 && buffer[2] === 0x4e && buffer[3] === 0x47 &&
    buffer[4] === 0x0d && buffer[5] === 0x0a && buffer[6] === 0x1a && buffer[7] === 0x0a;
  if (!isPng) return { width: 1200, height: 900 };
  const width = buffer.readUInt32BE(16);
  const height = buffer.readUInt32BE(20);
  if (!width || !height || width > 20000 || height > 20000) {
    return { width: 1200, height: 900 };
  }
  return { width, height };
}

function getAllowedPaperRoots(dataDir) {
  const home = os.homedir();
  const candidates = [
    path.join(home, "Documents"),
    path.join(home, "Desktop"),
    path.join(home, "Downloads"),
    path.join(home, "Pictures"),
    path.join(home, "OneDrive"),
    path.join(home, "OneDrive", "Documents"),
    path.join(home, "OneDrive", "Desktop"),
    path.join(home, "hermes-agent"),
    path.join(home, "hermes-galaxy"),
    path.join(home, ".hermes"),
    home,
    os.tmpdir(),
    dataDir
  ];
  const extra = String(process.env.DIARY_PAPER_DIRS || process.env.DIARY_SHEETS_DIRS || "")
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
  if (clean === ".docx" || clean === ".doc") return "docx";
  if (clean === ".xlsx" || clean === ".xlsm" || clean === ".xls" || clean === ".csv") return "xlsx";
  if (clean === ".html" || clean === ".htm") return "html";
  if ([".png", ".jpg", ".jpeg", ".webp", ".bmp", ".gif"].includes(clean)) return "image";
  return detectArtifactFormat(`file${clean}`);
}

/**
 * Extracts image, PDF, DOCX, XLSX, CSV, HTML, and inline HTML/SVG attachment references
 * from a Hermes reply. Strips explicit `MEDIA: ...` lines, inline base64 blobs, and raw
 * HTML/SVG code blocks from `cleanText` so Paper displays crisp visuals instead of raw code.
 */
export function extractPaperAttachmentRefs(replyText) {
  if (typeof replyText !== "string" || !replyText) {
    return { paths: [], dataUrls: [], urls: [], htmlDocs: [], cleanText: "" };
  }
  const base = extractMediaPaths(replyText);
  const paths = base.paths.map(p => (p.startsWith("~/") ? path.join(os.homedir(), p.slice(2)) : p));
  const dataUrls = [...base.dataUrls];
  const urls = [...base.urls];
  const htmlDocs = [];
  let workingText = base.cleanText;

  // 1. Extract inline HTML documents (```html ... ``` or raw <!DOCTYPE html>/<html>...</html>)
  const htmlHit = extractHtmlFromReply(workingText);
  if (htmlHit.html) {
    const titleMatch = htmlHit.html.match(/<title\b[^>]*>([\s\S]*?)<\/title>/i);
    const title = (titleMatch?.[1] || "Inline Visual").replace(/<[^>]*>/g, "").trim().slice(0, 90) || "Inline Visual";
    htmlDocs.push({ html: htmlHit.html, title });
    workingText = htmlHit.cleanReply;
  }

  // 2. Extract fenced or raw inline <svg>...</svg> diagrams (if not already captured inside an HTML doc)
  if (htmlDocs.length === 0) {
    workingText = workingText.replace(/```(?:svg|xml)\s*\r?\n([\s\S]*?<svg[\s\S]*?<\/svg>[\s\S]*?)```/gi, (_, inner) => {
      const svg = inner.trim();
      const wrapped = `<!doctype html><html><head><meta charset="utf-8"><title>Diagram</title><style>body{margin:24px;background:#fff;color:#111;display:flex;justify-content:center;align-items:flex-start}svg{max-width:100%;height:auto}</style></head><body>${svg}</body></html>`;
      htmlDocs.push({ html: wrapped, title: "Diagram" });
      return "";
    });
    if (htmlDocs.length === 0) {
      workingText = workingText.replace(/(<svg\b[\s\S]*?<\/svg>)/gi, (_, svg) => {
        const wrapped = `<!doctype html><html><head><meta charset="utf-8"><title>Diagram</title><style>body{margin:24px;background:#fff;color:#111;display:flex;justify-content:center;align-items:flex-start}svg{max-width:100%;height:auto}</style></head><body>${svg}</body></html>`;
        htmlDocs.push({ html: wrapped, title: "Diagram" });
        return "";
      });
    }
    workingText = workingText.replace(/\n{3,}/g, "\n\n").trim();
  }

  const docExtRe = /\.(?:pdf|docx|xlsx|xlsm|csv|html?|png|jpe?g|webp|bmp|gif)$/i;
  const addPath = candidate => {
    let clean = String(candidate || "").replace(/^["'`<]|["'`>]$/g, "").trim();
    if (!clean) return;
    if (clean.startsWith("~/")) clean = path.join(os.homedir(), clean.slice(2));
    if (/^file:\/\//i.test(clean)) {
      const decoded = decodeURIComponent(clean.replace(/^file:\/\/\/?/i, process.platform === "win32" ? "" : "/"));
      if (docExtRe.test(decoded) && !paths.includes(decoded)) paths.push(decoded);
      return;
    }
    if (docExtRe.test(clean) && !paths.includes(clean)) paths.push(clean);
  };

  // Markdown links [Label](path_or_file_url) pointing at PDF/DOCX/XLSX/HTML/images
  for (const m of workingText.matchAll(/\[[^\]]+\]\(\s*([^)\s]+)\s*\)/g)) {
    const target = m[1];
    if (/^https?:\/\//i.test(target) && /\.(?:pdf|png|jpe?g|webp)$/i.test(target)) {
      if (!urls.includes(target)) urls.push(target);
    } else {
      addPath(target);
    }
  }

  // Bare local paths to PDFs, DOCX, XLSX, CSV, HTML, or images in prose
  const barePathRe = /(?:^|[\s(`"'*_\[])((?:~\/[^\s`"'()<>*]+|\/[^\s`"'()<>*]+|[A-Za-z]:\\[^\s`"'()<>*]+)\.(?:pdf|docx|xlsx|xlsm|csv|html?|png|jpe?g|webp|bmp|gif))/gi;
  for (const m of workingText.matchAll(barePathRe)) {
    addPath(m[1]);
  }

  // Bare filenames mentioned in prose, backticks, or bold (**hermes-agent-post.html**, `report.pdf`)
  const bareNames = [];
  const bareNameRe = /(?:^|[\s`"'(\[*_:])([A-Za-z0-9][A-Za-z0-9._-]{1,120}\.(?:html?|pdf|docx|xlsx|xlsm|csv|png|jpe?g|webp))/gi;
  for (const m of workingText.matchAll(bareNameRe)) {
    const name = String(m[1] || "").trim();
    if (!name || name.includes("/") || name.includes("\\")) continue;
    // Skip obvious domain names or already-captured full paths
    if (/^(?:www|http|https)\./i.test(name)) continue;
    if (paths.some(p => path.basename(p).toLowerCase() === name.toLowerCase())) continue;
    if (!bareNames.includes(name)) bareNames.push(name);
  }

  return {
    paths,
    bareNames,
    dataUrls,
    urls,
    htmlDocs,
    cleanText: workingText.trim()
  };
}

async function countPdfPagesFallback(pdfPath) {
  try {
    const info = await inspectPdfInfo(pdfPath);
    if (info && info.pageCount > 0) return info.pageCount;
  } catch {
    /* fallback to pdfinfo */
  }
  try {
    const { stdout } = await execFileAsync("pdfinfo", [pdfPath], { timeout: 8000 });
    const m = stdout.match(/^Pages:\s*(\d+)/m);
    if (m) return Math.max(1, Number(m[1]) || 1);
  } catch {
    /* default 1 */
  }
  return 1;
}

async function renderSpreadsheetFallbackHtml(filePath, title) {
  try {
    return await renderSpreadsheetPreviewHtml(filePath, title);
  } catch {
    // Zero-dependency stdlib Python zipfile fallback when openpyxl is unavailable
    const py = process.platform === "win32" ? "python" : "python3";
    const pyScript = `
import sys, json, zipfile
import xml.etree.ElementTree as ET
fp = sys.argv[1]
rows = []
with zipfile.ZipFile(fp, 'r') as zf:
    shared = []
    if 'xl/sharedStrings.xml' in zf.namelist():
        root = ET.fromstring(zf.read('xl/sharedStrings.xml'))
        for si in root.iter():
            if si.tag.endswith('}si') or si.tag == 'si':
                shared.append(''.join(t.text or '' for t in si.iter() if t.tag.endswith('}t') or t.tag == 't'))
    sheet_files = sorted(n for n in zf.namelist() if n.startswith('xl/worksheets/sheet') and n.endswith('.xml'))
    if sheet_files:
        root = ET.fromstring(zf.read(sheet_files[0]))
        for row in root.iter():
            if not (row.tag.endswith('}row') or row.tag == 'row'):
                continue
            vals = []
            for c in row:
                if not (c.tag.endswith('}c') or c.tag == 'c'):
                    continue
                t = c.attrib.get('t', '')
                v_el = next((ch for ch in c if ch.tag.endswith('}v') or ch.tag == 'v'), None)
                val = v_el.text if v_el is not None and v_el.text is not None else ''
                if t == 's' and val.isdigit() and int(val) < len(shared):
                    val = shared[int(val)]
                vals.append(val)
            if any(x != '' for x in vals):
                rows.append(vals[:12])
            if len(rows) >= 50:
                break
print(json.dumps(rows))
`;
    const { stdout } = await execFileAsync(py, ["-c", pyScript, filePath], { timeout: 15000 });
    const rows = JSON.parse(stdout.trim() || "[]");
    const esc = s => String(s || "").replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
    const body = rows.map((row, idx) => {
      const tag = idx === 0 ? "th" : "td";
      return `<tr>${row.map(c => `<${tag}>${esc(c)}</${tag}>`).join("")}</tr>`;
    }).join("");
    return `<!doctype html><html><head><meta charset="utf-8"><style>
body{font-family:Georgia,serif;margin:28px;color:#111;background:#fff}
h1{font-size:26px;border-bottom:3px solid #111;padding-bottom:8px}
table{width:100%;border-collapse:collapse;font-size:15px}
th,td{border:1px solid #222;padding:7px 9px;text-align:left}
th{background:#eee;font-weight:700}
</style></head><body><h1>${esc(title)}</h1><table>${body}</table></body></html>`;
  }
}

export function createPaperAttachmentsStore(dataDir, { livePagePngRenderer = null } = {}) {
  const baseDir = path.join(dataDir, "paper-attachments");
  const indexFile = path.join(baseDir, "index.json");
  let loaded = false;
  let items = [];

  async function ensureReady() {
    if (loaded) return;
    await fs.mkdir(baseDir, { recursive: true });
    try {
      const raw = JSON.parse(await fs.readFile(indexFile, "utf8"));
      if (Array.isArray(raw)) items = raw;
    } catch {
      items = [];
    }
    loaded = true;
  }

  async function saveIndex() {
    await fs.mkdir(baseDir, { recursive: true });
    if (items.length > MAX_STORED_ATTACHMENTS) {
      const dropped = items.slice(MAX_STORED_ATTACHMENTS);
      items = items.slice(0, MAX_STORED_ATTACHMENTS);
      for (const old of dropped) {
        if (old?.id && ATTACH_ID_RE.test(old.id)) {
          await fs.rm(path.join(baseDir, old.id), { recursive: true, force: true }).catch(() => {});
        }
      }
    }
    const tmp = `${indexFile}.${process.pid}.${crypto.randomBytes(4).toString("hex")}.tmp`;
    await fs.writeFile(tmp, JSON.stringify(items, null, 2), "utf8");
    await fs.rename(tmp, indexFile);
  }

  function newId() {
    return `att-${Date.now().toString(36)}-${crypto.randomBytes(3).toString("hex")}`;
  }

  function itemDir(id) {
    if (!ATTACH_ID_RE.test(String(id || ""))) {
      throw Object.assign(new Error("Invalid attachment id"), { status: 400 });
    }
    return path.join(baseDir, id);
  }

  async function renderAttachmentPage(entry, page = 1, width = 1400) {
    const dir = itemDir(entry.id);
    const pageNum = Math.max(1, Math.min(Math.max(1, entry.pageCount || 1), Math.floor(Number(page) || 1)));
    const targetW = Math.max(480, Math.min(1860, Math.floor(Number(width) || 1400)));
    const cacheFile = path.join(dir, `render-p${pageNum}-w${targetW}.png`);
    try {
      const cached = await fs.readFile(cacheFile);
      if (cached.length > 24) {
        const dims = readPngDimensions(cached);
        return { buffer: cached, page: pageNum, pageCount: entry.pageCount || 1, ...dims };
      }
    } catch {
      /* render fresh */
    }

    let pngBuf = null;
    let updatedPageCount = entry.pageCount || 1;
    if (entry.format === "image") {
      pngBuf = await normalizeImageToPng(entry.storedPath);
    } else if (entry.format === "pdf") {
      const r = await renderPdfPageToPng(entry.storedPath, pageNum, targetW);
      pngBuf = r.buffer;
      if (r.pageCount && r.pageCount > 0) updatedPageCount = r.pageCount;
    } else if (entry.format === "docx") {
      const pdfPath = entry.convertedPdfPath || await convertDocxToPdf(entry.storedPath, dir);
      entry.convertedPdfPath = pdfPath;
      updatedPageCount = await countPdfPagesFallback(pdfPath);
      const safePage = Math.max(1, Math.min(updatedPageCount, pageNum));
      const r = await renderPdfPageToPng(pdfPath, safePage, targetW);
      pngBuf = r.buffer;
      if (r.pageCount && r.pageCount > 0) updatedPageCount = r.pageCount;
    } else if (entry.format === "xlsx") {
      if (!livePagePngRenderer) {
        throw Object.assign(new Error("Spreadsheet renderer unavailable"), { status: 500 });
      }
      const html = await renderSpreadsheetFallbackHtml(entry.storedPath, entry.title);
      const rendered = await livePagePngRenderer.render({
        html: renderLivingDocument(html, "light"),
        revision: `${entry.id}:xlsx`,
        width: targetW,
        height: Math.round(targetW * 1.15)
      });
      pngBuf = rendered.buffer;
    } else if (entry.format === "html") {
      if (!livePagePngRenderer) {
        throw Object.assign(new Error("HTML renderer unavailable"), { status: 500 });
      }
      const rawHtml = await fs.readFile(entry.storedPath, "utf8");
      const safeHtml = sanitizeLivingHtml(rawHtml);
      // Preserve the HTML page's real CSS layout & dark/light card design while stripping
      // scripts/forms/external URLs before headless Chromium renders it to grayscale PNG.
      const rendered = await livePagePngRenderer.render({
        html: safeHtml,
        revision: `${entry.id}:html-v3`,
        width: targetW,
        height: Math.round(targetW * 1.15),
        preserveDesign: true
      });
      pngBuf = rendered.buffer;
    }

    if (!pngBuf || pngBuf.length < 24) {
      throw Object.assign(new Error("Unable to render attachment preview"), { status: 500 });
    }
    const cacheTmp = `${cacheFile}.${crypto.randomBytes(4).toString("hex")}.tmp`;
    await fs.writeFile(cacheTmp, pngBuf);
    await fs.rename(cacheTmp, cacheFile);
    if (updatedPageCount !== entry.pageCount) {
      entry.pageCount = updatedPageCount;
      await saveIndex();
    }
    const dims = readPngDimensions(pngBuf);
    return { buffer: pngBuf, page: pageNum, pageCount: entry.pageCount || 1, ...dims };
  }

  function toPublicMeta(entry, dims = null) {
    return {
      id: entry.id,
      title: entry.title,
      format: entry.format,
      page: 1,
      pageCount: entry.pageCount || 1,
      width: dims?.width || entry.width || 1200,
      height: dims?.height || entry.height || 900,
      renderUrl: `/api/paper/attachment/${encodeURIComponent(entry.id)}/render?page=1`
    };
  }

  async function importFromPath(filePath, { enforceRoots = true, title = "" } = {}) {
    await ensureReady();
    const raw = String(filePath || "").trim();
    if (!raw) throw Object.assign(new Error("filePath is required"), { status: 400 });
    const resolved = await fs.realpath(path.resolve(raw)).catch(() => path.resolve(raw));
    if (enforceRoots) {
      const roots = await Promise.all(
        getAllowedPaperRoots(dataDir).map(r => fs.realpath(r).catch(() => r))
      );
      if (!roots.some(r => isPathInsideRoot(resolved, r))) {
        throw Object.assign(new Error("File is outside allowed document folders"), { status: 403 });
      }
    }
    const ext = path.extname(resolved).toLowerCase();
    if (!ATTACHABLE_EXTS.has(ext)) {
      throw Object.assign(new Error(`Unsupported attachment type: ${ext || "(none)"}`), { status: 400 });
    }
    const st = await fs.stat(resolved);
    if (!st.isFile()) throw Object.assign(new Error("Path is not a file"), { status: 400 });
    if (st.size <= 0 || st.size > MAX_ATTACHMENT_BYTES) {
      throw Object.assign(new Error("Attachment exceeds size limit (30 MB)"), { status: 413 });
    }

    const id = newId();
    const dir = itemDir(id);
    await fs.mkdir(dir, { recursive: true });
    const storedPath = path.join(dir, `source${ext}`);
    await fs.copyFile(resolved, storedPath);

    const format = formatFromExt(ext);
    let pageCount = 1;
    let convertedPdfPath = "";
    if (format === "pdf") {
      pageCount = await countPdfPagesFallback(storedPath);
    } else if (format === "docx") {
      convertedPdfPath = await convertDocxToPdf(storedPath, dir);
      pageCount = await countPdfPagesFallback(convertedPdfPath);
    }

    const entry = {
      id,
      title: String(title || path.basename(resolved)).slice(0, 120),
      format,
      pageCount,
      storedPath,
      convertedPdfPath,
      sourcePath: resolved,
      createdAt: new Date().toISOString()
    };
    const rendered = await renderAttachmentPage(entry, 1, 1400);
    entry.width = rendered.width;
    entry.height = rendered.height;
    entry.pageCount = rendered.pageCount;
    items.unshift(entry);
    await saveIndex();
    return toPublicMeta(entry, rendered);
  }

  async function importFromDataUrl(dataUrl, { title = "Inline Image" } = {}) {
    await ensureReady();
    const decoded = decodeImageDataUrl(dataUrl);
    if (!decoded) throw Object.assign(new Error("Invalid image data URL"), { status: 400 });
    const id = newId();
    const dir = itemDir(id);
    await fs.mkdir(dir, { recursive: true });
    const storedPath = path.join(dir, `source.${decoded.ext}`);
    await fs.writeFile(storedPath, decoded.buffer);
    const entry = {
      id,
      title: String(title || "Inline Image").slice(0, 120),
      format: "image",
      pageCount: 1,
      storedPath,
      createdAt: new Date().toISOString()
    };
    const rendered = await renderAttachmentPage(entry, 1, 1400);
    entry.width = rendered.width;
    entry.height = rendered.height;
    items.unshift(entry);
    await saveIndex();
    return toPublicMeta(entry, rendered);
  }

  async function importFromUrl(urlStr, { title = "" } = {}) {
    await ensureReady();
    let parsed;
    try {
      parsed = new URL(urlStr);
    } catch {
      throw Object.assign(new Error("Invalid URL"), { status: 400 });
    }
    if (parsed.protocol !== "http:" && parsed.protocol !== "https:") {
      throw Object.assign(new Error("Only http(s) URLs are supported"), { status: 400 });
    }
    const resp = await fetchWithTimeout(parsed.toString(), { method: "GET" }, 15000);
    if (!resp.ok) throw Object.assign(new Error(`Download failed (${resp.status})`), { status: 502 });
    const ab = await resp.arrayBuffer();
    const buf = Buffer.from(ab);
    if (!buf.length || buf.length > MAX_ATTACHMENT_BYTES) {
      throw Object.assign(new Error("Downloaded attachment too large"), { status: 413 });
    }
    const ct = String(resp.headers.get("content-type") || "").toLowerCase();
    let ext = path.extname(parsed.pathname || "").toLowerCase();
    if (!ATTACHABLE_EXTS.has(ext)) {
      if (ct.includes("pdf")) ext = ".pdf";
      else if (ct.includes("jpeg") || ct.includes("jpg")) ext = ".jpg";
      else if (ct.includes("webp")) ext = ".webp";
      else if (ct.includes("png")) ext = ".png";
      else throw Object.assign(new Error("Unsupported remote content-type"), { status: 400 });
    }
    const id = newId();
    const dir = itemDir(id);
    await fs.mkdir(dir, { recursive: true });
    const storedPath = path.join(dir, `source${ext}`);
    await fs.writeFile(storedPath, buf);
    const format = formatFromExt(ext);
    const pageCount = format === "pdf" ? await countPdfPagesFallback(storedPath) : 1;
    const baseName = path.basename(parsed.pathname || "") || `attachment${ext}`;
    const entry = {
      id,
      title: String(title || baseName).slice(0, 120),
      format,
      pageCount,
      storedPath,
      createdAt: new Date().toISOString()
    };
    const rendered = await renderAttachmentPage(entry, 1, 1400);
    entry.width = rendered.width;
    entry.height = rendered.height;
    entry.pageCount = rendered.pageCount;
    items.unshift(entry);
    await saveIndex();
    return toPublicMeta(entry, rendered);
  }

  async function importFromHtml(htmlContent, { title = "Inline Visual" } = {}) {
    await ensureReady();
    const raw = String(htmlContent || "").trim();
    if (!raw) throw Object.assign(new Error("HTML content is empty"), { status: 400 });
    const id = newId();
    const dir = itemDir(id);
    await fs.mkdir(dir, { recursive: true });
    const storedPath = path.join(dir, "source.html");
    await fs.writeFile(storedPath, raw, "utf8");
    const entry = {
      id,
      title: String(title || "Inline Visual").slice(0, 120),
      format: "html",
      pageCount: 1,
      storedPath,
      createdAt: new Date().toISOString()
    };
    const rendered = await renderAttachmentPage(entry, 1, 1400);
    entry.width = rendered.width;
    entry.height = rendered.height;
    items.unshift(entry);
    await saveIndex();
    return toPublicMeta(entry, rendered);
  }

  async function renderById(id, page = 1, width = 1400) {
    await ensureReady();
    const entry = items.find(it => it.id === id);
    if (!entry) throw Object.assign(new Error("Attachment not found"), { status: 404 });
    return renderAttachmentPage(entry, page, width);
  }

  async function extractAndImportFromReply(replyText, { maxItems = 3 } = {}) {
    const refs = extractPaperAttachmentRefs(replyText);
    const imported = [];
    for (const doc of refs.htmlDocs) {
      if (imported.length >= maxItems) break;
      try {
        imported.push(await importFromHtml(doc.html, { title: doc.title }));
      } catch {
        /* skip if headless HTML renderer is unavailable */
      }
    }
    for (const dataUrl of refs.dataUrls) {
      if (imported.length >= maxItems) break;
      try {
        imported.push(await importFromDataUrl(dataUrl, { title: `Image ${imported.length + 1}` }));
      } catch {
        /* skip invalid inline image */
      }
    }
    for (const p of refs.paths) {
      if (imported.length >= maxItems) break;
      try {
        imported.push(await importFromPath(p, { enforceRoots: true }));
      } catch {
        /* skip non-existent or unreadable path mentioned in prose */
      }
    }
    if (Array.isArray(refs.bareNames) && refs.bareNames.length > 0 && imported.length < maxItems) {
      const home = os.homedir();
      const searchDirs = [
        home,
        path.join(home, "Desktop"),
        path.join(home, "Documents"),
        path.join(home, "Downloads"),
        path.join(home, "Pictures")
      ];
      for (const name of refs.bareNames) {
        if (imported.length >= maxItems) break;
        let bestPath = "";
        let bestMtime = 0;
        for (const dir of searchDirs) {
          const candidate = path.join(dir, name);
          try {
            const st = await fs.stat(candidate);
            if (st.isFile() && st.mtimeMs >= bestMtime) {
              bestMtime = st.mtimeMs;
              bestPath = candidate;
            }
          } catch {
            /* not in this dir */
          }
        }
        if (bestPath) {
          try {
            imported.push(await importFromPath(bestPath, { enforceRoots: true }));
          } catch {
            /* skip unreadable */
          }
        }
      }
    }
    for (const u of refs.urls) {
      if (imported.length >= maxItems) break;
      try {
        imported.push(await importFromUrl(u));
      } catch {
        /* skip unreachable URL */
      }
    }
    return {
      attachments: imported,
      cleanText: refs.cleanText
    };
  }

  async function listHostFiles({ query = "", limit = 40 } = {}) {
    const home = os.homedir();
    const roots = [
      path.join(home, "Documents"),
      path.join(home, "Desktop"),
      path.join(home, "Downloads"),
      path.join(home, "Pictures"),
      path.join(home, "OneDrive", "Documents"),
      path.join(home, "OneDrive", "Desktop"),
      path.join(home, "hermes-agent"),
      path.join(home, ".hermes"),
      home
    ];
    const q = String(query || "").trim().toLowerCase();
    const found = [];
    const seen = new Set();

    async function walk(dir, depth, maxDepth) {
      if (depth > maxDepth || found.length >= 260) return;
      let entries;
      try {
        entries = await fs.readdir(dir, { withFileTypes: true });
      } catch {
        return;
      }
      for (const ent of entries) {
        const name = ent.name;
        if (!name || name.startsWith(".") && name !== ".hermes") continue;
        if (name.startsWith("~$")) continue;
        const full = path.join(dir, name);
        if (ent.isDirectory()) {
          if (SKIP_DIRS.has(name)) continue;
          if (depth < maxDepth) await walk(full, depth + 1, maxDepth);
        } else if (ent.isFile()) {
          const ext = path.extname(name).toLowerCase();
          if (!ATTACHABLE_EXTS.has(ext) || ext === ".html" || ext === ".htm") continue;
          const key = process.platform === "win32" ? full.toLowerCase() : full;
          if (seen.has(key)) continue;
          seen.add(key);
          if (q && !name.toLowerCase().includes(q) && !full.toLowerCase().includes(q)) continue;
          try {
            const st = await fs.stat(full);
            if (st.size <= 0 || st.size > MAX_ATTACHMENT_BYTES) continue;
            found.push({
              name,
              format: formatFromExt(ext),
              ext: ext.slice(1),
              folder: friendlyFolderLabel(full),
              path: full,
              size: st.size,
              updatedAt: st.mtime.toISOString()
            });
          } catch {
            /* skip unreadable */
          }
        }
      }
    }

    for (const root of roots) {
      const maxDepth = root === home ? 0 : 2;
      await walk(root, 0, maxDepth);
    }
    found.sort((a, b) => (b.updatedAt || "").localeCompare(a.updatedAt || ""));
    return found.slice(0, Math.max(1, Math.min(80, Number(limit) || 40)));
  }

  return {
    importFromPath,
    importFromDataUrl,
    importFromUrl,
    importFromHtml,
    renderById,
    extractAndImportFromReply,
    listHostFiles
  };
}
