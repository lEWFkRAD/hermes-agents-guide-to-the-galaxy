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
