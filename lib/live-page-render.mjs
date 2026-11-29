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
  return findExecutable(BROWSER_CANDIDATES);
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

  async function render({ html, revision = "", width = 1860, height = 2280 } = {}) {
    const w = clampDim(width, 1860, 400, 2600);
    const h = clampDim(height, 2280, 400, 3200);
    const revHash = crypto
      .createHash("sha256")
      .update(`${revision}:${w}x${h}:${String(html || "")}`, "utf8")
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
      const pageRule = weasy ? `@page{size:${w}px ${h}px;margin:0;}` : "";
      const einkStyle = `<style>${pageRule}html,body{background:#fff!important;color:#000!important;}html{filter:grayscale(100%) contrast(1.06);}</style>`;
      const doc = String(html || "").includes("</head>")
        ? String(html).replace("</head>", `${einkStyle}</head>`)
        : `<!doctype html><html><head><meta charset="utf-8">${einkStyle}</head><body>${String(html || "")}</body></html>`;

      await fs.writeFile(htmlPath, doc, "utf8");

      try {
        let buffer;
        if (browser) {
          const fileUrl = `file:///${htmlPath.replace(/\\/g, "/").replace(/^\/+/, "")}`;
          const args = [
            "--headless=new",
            "--disable-gpu",
            "--disable-extensions",
            "--hide-scrollbars",
            "--run-all-compositor-stages-before-draw",
            `--window-size=${w},${h}`,
            `--screenshot=${pngPath}`,
            fileUrl
          ];
          if (process.platform !== "win32") args.unshift("--no-sandbox");
          await execFileAsync(browser, args, { timeout: 25_000, windowsHide: true });
          buffer = await fs.readFile(pngPath);
        } else {
          await execFileAsync(weasy, [htmlPath, pdfPath], { timeout: 25_000 });
          await execFileAsync(
            "pdftoppm",
            ["-png", "-f", "1", "-l", "1", "-singlefile", "-scale-to-x", String(w), "-scale-to-y", "-1", pdfPath, ppmPrefix],
            { timeout: 20_000 }
          );
          const renderedFile = `${ppmPrefix}.png`;
          buffer = await fs.readFile(renderedFile);
          await fs.rm(renderedFile, { force: true }).catch(() => {});
        }
        if (!buffer || !buffer.length) throw new Error("HTML renderer produced an empty PNG");
        await fs.writeFile(cacheFile, buffer);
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

  return { render };
}
