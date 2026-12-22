import { execFile } from "node:child_process";
import crypto from "node:crypto";
import fs from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import { promisify } from "node:util";

const execFileAsync = promisify(execFile);

const BROWSER_CANDIDATES = process.platform === "win32"
  ? [
      process.env.DIARY_CHROME_PATH,
      "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe",
      "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe",
      "C:\\Program Files\\Microsoft\\Edge\\Application\\msedge.exe"
    ]
  : [
      process.env.DIARY_CHROME_PATH,
      "/usr/bin/chromium",
      "/usr/bin/chromium-browser",
      "/usr/bin/google-chrome-stable",
      "/usr/bin/google-chrome"
    ];

const WEASYPRINT_CANDIDATES = [
  path.join(os.homedir(), ".local/bin/weasyprint"),
  "/usr/local/bin/weasyprint",
  "/usr/bin/weasyprint"
];

async function findHermesToolsChrome() {
  const toolsDir = path.join(os.homedir(), ".hermes", "tools");
  try {
    const entries = await fs.readdir(toolsDir, { withFileTypes: true });
    const chromiumDirs = entries
      .filter(e => e.isDirectory() && e.name.startsWith("chromium-"))
      .map(e => e.name)
      .sort()
      .reverse();
    for (const dirName of chromiumDirs) {
      for (const rel of ["chrome-linux64/chrome", "chrome-linux/chrome", "chrome.exe"]) {
        const candidate = path.join(toolsDir, dirName, rel);
        try {
          await fs.access(candidate);
          return candidate;
        } catch {
          /* try next */
        }
      }
    }
  } catch {
    /* tools dir absent */
  }
  return "";
}

async function findExecutable(list) {
  for (const candidate of list) {
    if (!candidate) continue;
    try {
      await fs.access(candidate);
      return candidate;
    } catch {
      /* try next candidate */
    }
  }
  return "";
}

async function findBrowser() {
  const std = await findExecutable(BROWSER_CANDIDATES);
  if (std) return std;
  return findHermesToolsChrome();
}

async function findWeasyprint() {
  return findExecutable(WEASYPRINT_CANDIDATES);
}

function clampDim(value, fallback, min, max) {
  const n = Number(value);
  if (!Number.isFinite(n)) return fallback;
  return Math.max(min, Math.min(max, Math.round(n)));
}

export function createLivePagePngRenderer({ dataDir, browserPath = "" } = {}) {
  const cacheDir = path.join(dataDir, "live-render-cache");
  let resolvedBrowser = browserPath;
  let inFlight = new Map();

  async function ensureBrowser() {
    if (resolvedBrowser) return resolvedBrowser;
    resolvedBrowser = await findBrowser();
    return resolvedBrowser;
  }

  async function render({ html, revision = "", width = 1860, height = 2280, preserveDesign = false } = {}) {
    const w = clampDim(width, 1860, 400, 2600);
    const h = clampDim(height, 2280, 400, 3200);
    // Kindle Scribe is 300 PPI (1860x2480 physical px). Layout at 2x HiDPI logical CSS pixels (~930x1140)
    // and rasterize at full native physical resolution so text and lines are crisp, bold, and readable on e-ink.
    const dpr = w >= 1200 ? 2 : 1;
    const cssW = Math.max(400, Math.round(w / dpr));
    const cssH = Math.max(400, Math.round(h / dpr));
    const revHash = crypto
      .createHash("sha256")
      .update(`eink-hidpi-v4:${preserveDesign ? "raw" : "eink"}:${dpr}x:${revision}:${w}x${h}:${String(html || "")}`, "utf8")
      .digest("hex")
      .slice(0, 24);
    const cacheFile = path.join(cacheDir, `${revHash}.png`);

    try {
      const cached = await fs.readFile(cacheFile);
      if (cached.length > 32) return { buffer: cached, cached: true, width: w, height: h };
    } catch {
      /* cache miss */
    }

    if (inFlight.has(revHash)) return inFlight.get(revHash);

    const job = (async () => {
      const browser = await ensureBrowser();
      const weasy = browser ? "" : await findWeasyprint();
      if (!browser && !weasy) {
        const error = new Error("No headless Chromium/Chrome/Edge or WeasyPrint renderer found for PNG rendering");
        error.status = 503;
        throw error;
      }
      await fs.mkdir(cacheDir, { recursive: true });
      const tmpId = `${Date.now()}-${crypto.randomBytes(4).toString("hex")}`;
      const htmlPath = path.join(cacheDir, `${tmpId}.html`);
      const pngPath = path.join(cacheDir, `${tmpId}.png`);
      const pdfPath = path.join(cacheDir, `${tmpId}.pdf`);
      const ppmPrefix = path.join(cacheDir, `${tmpId}-p`);
      // For WeasyPrint (paginated PDF engine), give @page a tall virtual scroll height (3x viewport)
      // so flex/grid containers are NEVER ejected onto page 2 leaving page 1 blank, then crop exact WxH at 2x DPI.
      const pageRule = weasy ? `@page{size:${cssW}px ${cssH * 3}px;margin:0;}` : "";
      const einkStyle = preserveDesign
        ? `<style>${pageRule}html{filter:grayscale(100%) contrast(1.14);-webkit-font-smoothing:antialiased;text-rendering:geometricPrecision;}svg path,svg line,svg rect,svg circle,svg polyline{shape-rendering:geometricPrecision;}</style>`
        : `<style>${pageRule}html,body{background:#fff!important;color:#000!important;-webkit-font-smoothing:antialiased;text-rendering:geometricPrecision;}html{filter:grayscale(100%) contrast(1.22);}body{font-weight:500;}hr{border-color:#000!important;}svg path,svg line,svg rect,svg circle,svg polyline{shape-rendering:geometricPrecision;}</style>`;
      const doc = /<\/head\s*>/i.test(String(html || ""))
        ? String(html).replace(/<\/head\s*>/i, `${einkStyle}</head>`)
        : `<!doctype html><html><head><meta charset="utf-8">${einkStyle}</head><body>${String(html || "")}</body></html>`;

      await fs.writeFile(htmlPath, doc, "utf8");

      try {
        let buffer;
        if (browser) {
          const fileUrl = `file:///${htmlPath.replace(/\\/g, "/").replace(/^\/+/, "")}`;
          const args = [
            "--headless=new",
            "--disable-gpu",
            "--disable-vulkan",
            "--disable-features=Vulkan",
            "--disable-crash-reporter",
            "--disable-dev-shm-usage",
            "--no-first-run",
            "--disable-background-networking",
            "--disable-extensions",
            "--hide-scrollbars",
            "--virtual-time-budget=1200",
            `--force-device-scale-factor=${dpr}`,
            `--window-size=${cssW},${cssH}`,
            `--screenshot=${pngPath}`,
            fileUrl
          ];
          if (process.platform !== "win32") args.unshift("--no-sandbox");
          await execFileAsync(browser, args, { timeout: 25_000, windowsHide: true });
          buffer = await fs.readFile(pngPath);
        } else {
          await execFileAsync(weasy, [htmlPath, pdfPath], { timeout: 25_000 });
          const dpi = 96 * dpr;
          await execFileAsync(
            "pdftoppm",
            [
              "-png",
              "-f", "1",
              "-l", "1",
              "-singlefile",
              "-r", String(dpi),
              "-x", "0",
              "-y", "0",
              "-W", String(w),
              "-H", String(h),
              pdfPath,
              ppmPrefix
            ],
            { timeout: 20_000 }
          );
          const renderedFile = `${ppmPrefix}.png`;
          buffer = await fs.readFile(renderedFile);
          await fs.rm(renderedFile, { force: true }).catch(() => {});
        }
        if (!buffer || !buffer.length) throw new Error("HTML renderer produced an empty PNG");
        const cacheTmp = `${cacheFile}.${crypto.randomBytes(4).toString("hex")}.tmp`;
        await fs.writeFile(cacheTmp, buffer);
        await fs.rename(cacheTmp, cacheFile);
        return { buffer, cached: false, width: w, height: h };
      } finally {
        await fs.rm(htmlPath, { force: true }).catch(() => {});
        await fs.rm(pngPath, { force: true }).catch(() => {});
        await fs.rm(pdfPath, { force: true }).catch(() => {});
      }
    })();

    inFlight.set(revHash, job);
    try {
      return await job;
    } finally {
      inFlight.delete(revHash);
    }
  }

  function escapeHtml(text) {
    return String(text || "")
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;");
  }

  function decodeEntities(text) {
    return String(text || "")
      .replace(/&nbsp;/gi, " ")
      .replace(/&amp;/gi, "&")
      .replace(/&lt;/gi, "<")
      .replace(/&gt;/gi, ">")
      .replace(/&quot;/gi, "\"")
      .replace(/&#39;|&apos;/gi, "'")
      .replace(/&#(\d+);/g, (_m, n) => String.fromCharCode(Number(n) || 32));
  }

  function buildReaderHtml(rawHtml, pageUrl, explicitTitle = "") {
    const src = String(rawHtml || "");
    const titleMatch = src.match(/<title\b[^>]*>([\s\S]*?)<\/title\s*>/i);
    const parsedUrl = new URL(pageUrl);
    const pageTitle = (explicitTitle || decodeEntities((titleMatch?.[1] || "").replace(/<[^>]*>/g, "")).trim() || parsedUrl.hostname).slice(0, 160);
    const cleaned = src
      .replace(/<script\b[^>]*>[\s\S]*?<\/script\s*>/gi, " ")
      .replace(/<style\b[^>]*>[\s\S]*?<\/style\s*>/gi, " ")
      .replace(/<noscript\b[^>]*>[\s\S]*?<\/noscript\s*>/gi, " ")
      .replace(/<svg\b[^>]*>[\s\S]*?<\/svg\s*>/gi, " ")
      .replace(/<(?:nav|footer|aside|form|iframe)\b[^>]*>[\s\S]*?<\/(?:nav|footer|aside|form|iframe)\s*>/gi, " ");
    const blocks = [];
    const blockRe = /<(h1|h2|h3|p|li|blockquote|pre)\b[^>]*>([\s\S]*?)<\/\1\s*>/gi;
    let match;
    while ((match = blockRe.exec(cleaned)) !== null && blocks.length < 140) {
      const tag = match[1].toLowerCase();
      const text = decodeEntities(match[2].replace(/<[^>]*>/g, " ")).replace(/\s+/g, " ").trim();
      if (!text || text.length < 2) continue;
      if (tag === "h1" || tag === "h2" || tag === "h3") {
        blocks.push(`<${tag}>${escapeHtml(text)}</${tag}>`);
      } else if (tag === "li") {
        blocks.push(`<li>${escapeHtml(text)}</li>`);
      } else if (tag === "pre") {
        blocks.push(`<pre>${escapeHtml(text.slice(0, 1600))}</pre>`);
      } else if (tag === "blockquote") {
        blocks.push(`<blockquote>${escapeHtml(text)}</blockquote>`);
      } else {
        blocks.push(`<p>${escapeHtml(text)}</p>`);
      }
    }
    if (blocks.length === 0) {
      const plain = decodeEntities(cleaned.replace(/<[^>]*>/g, " ")).replace(/\s+/g, " ").trim().slice(0, 12000);
      blocks.push(`<p>${escapeHtml(plain || "(No readable text extracted from this page.)")}</p>`);
    }
    const bodyHtml = blocks.join("\n").replace(/(<li>[\s\S]*?<\/li>\n?)+/g, m => `<ul>${m}</ul>`);
    const displayHost = parsedUrl.hostname + (parsedUrl.pathname !== "/" ? parsedUrl.pathname : "");
    const html = `<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <title>${escapeHtml(pageTitle)}</title>
  <style>
    * { box-sizing: border-box; }
    body { margin: 0; padding: 34px 40px 48px; background: #fff; color: #000; font-family: Georgia, "Times New Roman", serif; line-height: 1.52; font-size: 20px; }
    .web-bar { border-bottom: 3px solid #000; padding-bottom: 12px; margin-bottom: 22px; }
    .web-url { font-family: ui-monospace, Menlo, monospace; font-size: 13px; color: #333; word-break: break-all; }
    h1 { font-size: 32px; line-height: 1.2; margin: 0 0 8px; }
    h2 { font-size: 24px; margin: 24px 0 8px; border-bottom: 1.5px solid #000; padding-bottom: 4px; }
    h3 { font-size: 20px; margin: 18px 0 6px; }
    p { margin: 0 0 14px; }
    ul { margin: 8px 0 16px; padding-left: 24px; }
    li { margin-bottom: 6px; }
    blockquote { border-left: 4px solid #000; margin: 14px 0; padding: 6px 16px; background: #f4f4f4; }
    pre { font-family: ui-monospace, Menlo, monospace; font-size: 14px; background: #f2f2f2; border: 1.5px solid #000; padding: 12px; white-space: pre-wrap; word-break: break-word; }
  </style>
</head>
<body>
  <header class="web-bar">
    <h1>${escapeHtml(pageTitle)}</h1>
    <div class="web-url">${escapeHtml(displayHost.slice(0, 140))}</div>
  </header>
  <article>${bodyHtml}</article>
</body>
</html>`;
    return { title: pageTitle, html, modeUsed: "reader" };
  }

  async function captureWebPage({ url, title = "", mode = "snapshot", width = 1080, height = 1440 } = {}) {
    let parsed;
    try {
      parsed = new URL(String(url || "").trim());
    } catch {
      const err = new Error("Invalid web page URL");
      err.status = 400;
      throw err;
    }
    if (parsed.protocol !== "http:" && parsed.protocol !== "https:") {
      const err = new Error("Only http:// and https:// web page URLs are supported");
      err.status = 400;
      throw err;
    }
    const cleanUrl = parsed.toString();
    const wantMode = String(mode || "snapshot").trim().toLowerCase();
    const w = clampDim(width, 1080, 640, 1440);
    const h = clampDim(height, 1440, 800, 2000);

    // Quick lightweight HTML fetch for reader mode OR to extract the real <title>
    let fetchedHtml = "";
    let fetchedTitle = "";
    try {
      const resp = await fetch(cleanUrl, {
        headers: {
          "user-agent": "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36",
          accept: "text/html,application/xhtml+xml,*/*;q=0.8"
        },
        signal: AbortSignal.timeout(12_000)
      });
      if (resp.ok) {
        const ct = (resp.headers.get("content-type") || "").toLowerCase();
        if (!ct || ct.includes("html") || ct.includes("text") || ct.includes("xml")) {
          fetchedHtml = (await resp.text()).slice(0, 400_000);
          const tm = fetchedHtml.match(/<title\b[^>]*>([\s\S]*?)<\/title\s*>/i);
          fetchedTitle = decodeEntities((tm?.[1] || "").replace(/<[^>]*>/g, "")).trim().slice(0, 160);
        }
      }
    } catch {
      /* Chromium snapshot can still succeed even if direct fetch timed out/blocked */
    }

    if (wantMode === "reader") {
      if (!fetchedHtml) {
        const err = new Error(`Could not fetch web page: ${cleanUrl}`);
        err.status = 502;
        throw err;
      }
      return buildReaderHtml(fetchedHtml, cleanUrl, title || fetchedTitle);
    }

    const browser = await ensureBrowser();
    if (!browser) {
      if (fetchedHtml) return buildReaderHtml(fetchedHtml, cleanUrl, title || fetchedTitle);
      const err = new Error("No headless Chromium renderer found and direct HTML fetch failed");
      err.status = 503;
      throw err;
    }

    await fs.mkdir(cacheDir, { recursive: true });
    const tmpId = `web-${Date.now()}-${crypto.randomBytes(4).toString("hex")}`;
    const pngPath = path.join(cacheDir, `${tmpId}.png`);
    const jpgPath = path.join(cacheDir, `${tmpId}.jpg`);
    try {
      const args = [
        "--headless=new",
        "--disable-gpu",
        "--disable-vulkan",
        "--disable-features=Vulkan",
        "--disable-crash-reporter",
        "--disable-dev-shm-usage",
        "--no-first-run",
        "--disable-extensions",
        "--hide-scrollbars",
        "--virtual-time-budget=4000",
        "--force-device-scale-factor=1",
        `--window-size=${w},${h}`,
        `--screenshot=${pngPath}`,
        cleanUrl
      ];
      if (process.platform !== "win32") args.unshift("--no-sandbox");
      await execFileAsync(browser, args, { timeout: 30_000, windowsHide: true });

      let mime = "image/png";
      let imgBuf = await fs.readFile(pngPath);
      // Convert to crisp high-contrast grayscale JPEG when ffmpeg is available (or PNG > 420KB)
      // so the embedded Live Page stays fast and safely below MAX_HTML_BYTES (750 KB).
      try {
        await execFileAsync(
          "ffmpeg",
          [
            "-y",
            "-loglevel", "error",
            "-i", pngPath,
            "-vf", "format=gray,eq=contrast=1.18,scale='min(1200,iw)':-2",
            "-q:v", "5",
            jpgPath
          ],
          { timeout: 12_000, windowsHide: true }
        );
        const jpgBuf = await fs.readFile(jpgPath);
        if (jpgBuf.length > 32 && jpgBuf.length < imgBuf.length) {
          imgBuf = jpgBuf;
          mime = "image/jpeg";
        }
      } catch {
        /* keep original PNG if ffmpeg is absent */
      }

      if (!imgBuf || imgBuf.length < 32) throw new Error("Captured web page screenshot is empty");
      if (imgBuf.length > 520_000 && fetchedHtml) {
        return buildReaderHtml(fetchedHtml, cleanUrl, title || fetchedTitle);
      }

      const pageTitle = (title || fetchedTitle || parsed.hostname).slice(0, 160);
      const displayUrl = (parsed.hostname + (parsed.pathname !== "/" ? parsed.pathname : "")).slice(0, 120);
      const dataUrl = `data:${mime};base64,${imgBuf.toString("base64")}`;
      const html = `<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <title>${escapeHtml(pageTitle)}</title>
  <style>
    * { box-sizing: border-box; }
    html, body { margin: 0; padding: 0; background: #fff; color: #000; font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif; }
    .bar { display: flex; justify-content: space-between; align-items: baseline; gap: 12px; padding: 10px 18px; border-bottom: 2px solid #000; background: #fff; }
    .bar-title { font-weight: 700; font-size: 16px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
    .bar-url { font-family: ui-monospace, Menlo, monospace; font-size: 12px; color: #333; white-space: nowrap; }
    .shot { display: block; width: 100%; height: auto; filter: grayscale(100%) contrast(1.12); }
  </style>
</head>
<body>
  <div class="bar"><span class="bar-title">${escapeHtml(pageTitle)}</span><span class="bar-url">${escapeHtml(displayUrl)}</span></div>
  <img class="shot" src="${dataUrl}" alt="${escapeHtml(pageTitle)}">
</body>
</html>`;
      return { title: pageTitle, html, modeUsed: "snapshot" };
    } catch (err) {
      if (fetchedHtml) return buildReaderHtml(fetchedHtml, cleanUrl, title || fetchedTitle);
      const wrapped = new Error(`Web page capture failed: ${err.message}`);
      wrapped.status = 502;
      throw wrapped;
    } finally {
      await fs.rm(pngPath, { force: true }).catch(() => {});
      await fs.rm(jpgPath, { force: true }).catch(() => {});
    }
  }

  return { render, captureWebPage };
}
