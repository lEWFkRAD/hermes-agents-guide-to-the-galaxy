import crypto from "node:crypto";
import fs from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import { execFile } from "node:child_process";
import { promisify } from "node:util";

const execFileAsync = promisify(execFile);

const IMG_EXTS = new Set([".jpg", ".jpeg", ".png", ".webp", ".bmp", ".gif"]);
const ARCHIVE_EXTS = new Set([".cbz", ".zip"]);

async function runPython(script, args = [], timeout = 25000) {
  const py = process.platform === "win32" ? "python" : "python3";
  const { stdout } = await execFileAsync(py, ["-c", script, ...args], {
    timeout,
    maxBuffer: 16 * 1024 * 1024
  });
  return stdout;
}

function slugId(prefix, key) {
  const h = crypto.createHash("sha256").update(String(key)).digest("hex").slice(0, 12);
  return `${prefix}-${h}`;
}

function naturalCompare(a, b) {
  return String(a).localeCompare(String(b), undefined, { numeric: true, sensitivity: "base" });
}

/**
 * Parses a chapter folder or CBZ filename into { series, chapterNum, chapterLabel }.
 * Handles patterns like:
 *   "Berserk - ch004" -> { series: "Berserk", chapterNum: 4, chapterLabel: "Ch. 4" }
 *   "Hunter x Hunter - ch123.5" -> { series: "Hunter x Hunter", chapterNum: 123.5, chapterLabel: "Ch. 123.5" }
 *   "Trigun - vol02" -> { series: "Trigun", chapterNum: 2, chapterLabel: "Vol. 2" }
 *   "ch0.01 The Black Swordsman" -> { series: "Extras & One-Shots", chapterNum: 0.01, chapterLabel: "ch0.01 The Black Swordsman" }
 */
export function parseMangaEntryName(rawName) {
  const clean = String(rawName || "")
    .replace(/\.(cbz|cbr|zip|pdf|epub)$/i, "")
    .trim();

  // Primary pattern: "<Series> - ch<num>[optional suffix]" or "<Series> - vol<num>"
  const dashMatch = clean.match(/^(.+?)\s+-\s+(ch|chapter|vol|volume|c|v)\s*0*([0-9]+(?:\.[0-9]+)?)(.*)$/i);
  if (dashMatch) {
    const series = dashMatch[1].trim();
    const unitRaw = dashMatch[2].toLowerCase();
    const numStr = dashMatch[3];
    const num = Number(numStr);
    const suffix = (dashMatch[4] || "").trim();
    const unit = unitRaw.startsWith("v") ? "Vol." : "Ch.";
    const formattedNum = Number.isFinite(num) ? String(num) : numStr;
    const chapterLabel = suffix ? `${unit} ${formattedNum} ${suffix}`.trim() : `${unit} ${formattedNum}`;
    return { series, chapterNum: Number.isFinite(num) ? num : 0, chapterLabel };
  }

  // Leading chapter name without series prefix (e.g. "ch0.01 The Black Swordsman")
  const leadingCh = clean.match(/^(ch|chapter)\s*0*([0-9]+(?:\.[0-9]+)?)\b(.*)$/i);
  if (leadingCh) {
    const num = Number(leadingCh[2]);
    return {
      series: "One-Shots & Extras",
      chapterNum: Number.isFinite(num) ? num : 0,
      chapterLabel: clean
    };
  }

  // Fallback pattern: "<Series> ch<num>" without dash
  const spaceMatch = clean.match(/^(.+?)\s+(ch|chapter|vol|volume)\s*0*([0-9]+(?:\.[0-9]+)?)(.*)$/i);
  if (spaceMatch) {
    const series = spaceMatch[1].trim();
    const unit = spaceMatch[2].toLowerCase().startsWith("v") ? "Vol." : "Ch.";
    const num = Number(spaceMatch[3]);
    const suffix = (spaceMatch[4] || "").trim();
    const formattedNum = Number.isFinite(num) ? String(num) : spaceMatch[3];
    return {
      series,
      chapterNum: Number.isFinite(num) ? num : 0,
      chapterLabel: suffix ? `${unit} ${formattedNum} ${suffix}`.trim() : `${unit} ${formattedNum}`
    };
  }

  return {
    series: clean || "Manga",
    chapterNum: 0,
    chapterLabel: clean || "Chapter 1"
  };
}

function getMangaRoots() {
  const home = os.homedir();
  const envDir = String(process.env.DIARY_MANGA_DIR || "").trim();
  const candidates = envDir
    ? [envDir]
    : [
      path.join(home, "manga", "library"),
      path.join(home, "manga")
    ];
  return candidates.map(p => path.resolve(p));
}

function getCoversDir() {
  const home = os.homedir();
  const envDir = String(process.env.DIARY_MANGA_COVERS_DIR || "").trim();
  return path.resolve(envDir || path.join(home, "manga", "covers"));
}

export function createMangaStore(dataDir, { mangaDir = "", coversDir = "" } = {}) {
  const progressPath = path.join(dataDir, "manga-progress.json");
  const cacheDir = path.join(dataDir, "manga-cache");

  let progress = { series: {}, chapters: {} };
  let indexCache = null; // { builtAt, seriesMap, chapterMap }

  async function ensureDirs() {
    await fs.mkdir(cacheDir, { recursive: true });
  }

  async function init() {
    await ensureDirs();
    try {
      const raw = await fs.readFile(progressPath, "utf8");
      const parsed = JSON.parse(raw);
      if (parsed && typeof parsed === "object") {
        progress = {
          series: parsed.series && typeof parsed.series === "object" ? parsed.series : {},
          chapters: parsed.chapters && typeof parsed.chapters === "object" ? parsed.chapters : {}
        };
      }
    } catch {
      progress = { series: {}, chapters: {} };
    }
  }

  async function saveProgress() {
    await ensureDirs();
    const tmp = `${progressPath}.tmp`;
    await fs.writeFile(tmp, JSON.stringify(progress, null, 2) + "\n", "utf8");
    await fs.rename(tmp, progressPath);
  }

  async function resolveLibraryRoot() {
    if (mangaDir) {
      const stat = await fs.stat(mangaDir).catch(() => null);
      if (stat && stat.isDirectory()) return path.resolve(mangaDir);
    }
    for (const root of getMangaRoots()) {
      const stat = await fs.stat(root).catch(() => null);
      if (stat && stat.isDirectory()) return root;
    }
    return null;
  }

  async function resolveCoversMap() {
    const dir = coversDir ? path.resolve(coversDir) : getCoversDir();
    const map = new Map();
    const entries = await fs.readdir(dir, { withFileTypes: true }).catch(() => []);
    for (const e of entries) {
      if (!e.isFile()) continue;
      const ext = path.extname(e.name).toLowerCase();
      if (!IMG_EXTS.has(ext)) continue;
      const base = path.basename(e.name, ext).trim().toLowerCase();
      map.set(base, path.join(dir, e.name));
    }
    return map;
  }

  async function buildIndex(force = false) {
    if (!force && indexCache && Date.now() - indexCache.builtAt < 30_000) {
      return indexCache;
    }
    const root = await resolveLibraryRoot();
    const coversMap = await resolveCoversMap();
    const seriesMap = new Map();
    const chapterMap = new Map();

    if (root) {
      const entries = await fs.readdir(root, { withFileTypes: true }).catch(() => []);
      // Dedup chapters by normalized (seriesLower + "::" + chapterKey):
      // prefer extracted directory over .cbz for instant 0ms reads!
      const dedup = new Map();

      async function registerChapter({ series, chapterNum, chapterLabel, sourcePath, kind }) {
        const cleanSeries = String(series || "").trim();
        if (!cleanSeries || cleanSeries.startsWith("_")) return;
        const key = `${cleanSeries.toLowerCase()}::${chapterNum}::${chapterLabel.toLowerCase()}`;
        const existing = dedup.get(key);
        if (existing && existing.kind === "dir" && kind !== "dir") {
          return;
        }
        dedup.set(key, {
          series: cleanSeries,
          chapterNum,
          chapterLabel,
          sourcePath,
          kind
        });
      }

      for (const entry of entries) {
        if (entry.name.startsWith(".") || entry.name === "_extra" || entry.name === "__pycache__") continue;
        const full = path.join(root, entry.name);

        if (entry.isDirectory()) {
          // Check if this directory directly contains images (chapter folder)
          // OR contains subdirectories/cbz files (nested Series/Chapter folder!)
          const sub = await fs.readdir(full, { withFileTypes: true }).catch(() => []);
          const hasImages = sub.some(s => s.isFile() && IMG_EXTS.has(path.extname(s.name).toLowerCase()));
          if (hasImages) {
            const parsed = parseMangaEntryName(entry.name);
            await registerChapter({
              series: parsed.series,
              chapterNum: parsed.chapterNum,
              chapterLabel: parsed.chapterLabel,
              sourcePath: full,
              kind: "dir"
            });
          } else {
            // Nested structure: <root>/<Series>/<Chapter dir or cbz>
            for (const child of sub) {
              if (child.name.startsWith(".")) continue;
              const childFull = path.join(full, child.name);
              if (child.isDirectory()) {
                const parsed = parseMangaEntryName(`${entry.name} - ${child.name}`);
                await registerChapter({
                  series: entry.name.trim(),
                  chapterNum: parsed.chapterNum,
                  chapterLabel: parsed.chapterLabel,
                  sourcePath: childFull,
                  kind: "dir"
                });
              } else if (child.isFile() && ARCHIVE_EXTS.has(path.extname(child.name).toLowerCase())) {
                const parsed = parseMangaEntryName(`${entry.name} - ${child.name}`);
                await registerChapter({
                  series: entry.name.trim(),
                  chapterNum: parsed.chapterNum,
                  chapterLabel: parsed.chapterLabel,
                  sourcePath: childFull,
                  kind: "cbz"
                });
              }
            }
          }
        } else if (entry.isFile()) {
          const ext = path.extname(entry.name).toLowerCase();
          if (ARCHIVE_EXTS.has(ext)) {
            const parsed = parseMangaEntryName(entry.name);
            await registerChapter({
              series: parsed.series,
              chapterNum: parsed.chapterNum,
              chapterLabel: parsed.chapterLabel,
              sourcePath: full,
              kind: "cbz"
            });
          }
        }
      }

      for (const ch of dedup.values()) {
        const sId = slugId("ms", ch.series.toLowerCase());
        const cId = slugId("mc", `${ch.series.toLowerCase()}::${ch.chapterNum}::${ch.chapterLabel}`);
        let sObj = seriesMap.get(sId);
        if (!sObj) {
          const coverPath = coversMap.get(ch.series.toLowerCase()) || "";
          sObj = {
            id: sId,
            title: ch.series,
            coverPath,
            chapters: []
          };
          seriesMap.set(sId, sObj);
        }
        const chapterEntry = {
          id: cId,
          seriesId: sId,
          seriesTitle: ch.series,
          num: ch.chapterNum,
          label: ch.chapterLabel,
          sourcePath: ch.sourcePath,
          kind: ch.kind,
          pageFiles: null // lazy-loaded when chapter is opened
        };
        sObj.chapters.push(chapterEntry);
        chapterMap.set(cId, chapterEntry);
      }

      for (const sObj of seriesMap.values()) {
        sObj.chapters.sort((a, b) => {
          if (a.num !== b.num) return a.num - b.num;
          return naturalCompare(a.label, b.label);
        });
      }
    }

    indexCache = { builtAt: Date.now(), seriesMap, chapterMap };
    return indexCache;
  }

  async function listChapterPages(ch) {
    if (Array.isArray(ch.pageFiles) && ch.pageFiles.length > 0) {
      return ch.pageFiles;
    }
    if (ch.kind === "dir") {
      const entries = await fs.readdir(ch.sourcePath, { withFileTypes: true }).catch(() => []);
      const imgs = entries
        .filter(e => e.isFile() && IMG_EXTS.has(path.extname(e.name).toLowerCase()))
        .map(e => e.name)
        .sort(naturalCompare);
      ch.pageFiles = imgs;
      return imgs;
    }
    if (ch.kind === "cbz") {
      const pyScript = `
import sys, json, zipfile, os
exts = {".jpg",".jpeg",".png",".webp",".bmp",".gif"}
with zipfile.ZipFile(sys.argv[1], "r") as zf:
    names = [n for n in zf.namelist() if not n.endswith("/") and os.path.splitext(n)[1].lower() in exts and not os.path.basename(n).startswith(".")]
print(json.dumps(names))
`;
      const out = await runPython(pyScript, [ch.sourcePath], 15000);
      const list = JSON.parse(out.trim()).sort(naturalCompare);
      ch.pageFiles = list;
      return list;
    }
    return [];
  }

  async function listSeries({ query = "", sort = "alpha" } = {}) {
    const { seriesMap } = await buildIndex(false);
    const q = String(query || "").trim().toLowerCase();
    const out = [];
    for (const s of seriesMap.values()) {
      if (q && !s.title.toLowerCase().includes(q)) continue;
      const sProg = progress.series[s.id] || {};
      let readCount = 0;
      for (const ch of s.chapters) {
        if (progress.chapters[ch.id]?.completed) readCount += 1;
      }
      const lastCh = s.chapters.find(c => c.id === sProg.lastChapterId) || s.chapters[0] || null;
      out.push({
        id: s.id,
        title: s.title,
        chapterCount: s.chapters.length,
        readCount,
        hasCover: Boolean(s.coverPath || s.chapters.length > 0),
        lastChapterId: lastCh?.id || "",
        lastChapterLabel: sProg.lastChapterLabel || (lastCh?.label || ""),
        lastPage: Number(sProg.lastPage) || 1,
        lastReadAt: String(sProg.lastReadAt || ""),
        started: Boolean(sProg.lastReadAt)
      });
    }

    if (sort === "recent") {
      out.sort((a, b) => {
        if (a.lastReadAt && !b.lastReadAt) return -1;
        if (!a.lastReadAt && b.lastReadAt) return 1;
        if (a.lastReadAt && b.lastReadAt && a.lastReadAt !== b.lastReadAt) {
          return b.lastReadAt.localeCompare(a.lastReadAt);
        }
        return naturalCompare(a.title, b.title);
      });
    } else {
      out.sort((a, b) => naturalCompare(a.title, b.title));
    }
    return out;
  }

  async function getSeriesDetail(seriesId, { page = 1, limit = 24 } = {}) {
    const { seriesMap } = await buildIndex(false);
    const s = seriesMap.get(seriesId);
    if (!s) {
      const err = new Error("Manga series not found");
      err.status = 404;
      throw err;
    }
    const perPage = Math.max(6, Math.min(100, Math.floor(Number(limit) || 24)));
    const totalChapters = s.chapters.length;
    const totalPages = Math.max(1, Math.ceil(totalChapters / perPage));
    const curPage = Math.max(1, Math.min(totalPages, Math.floor(Number(page) || 1)));
    const start = (curPage - 1) * perPage;
    const slice = s.chapters.slice(start, start + perPage).map(ch => {
      const cp = progress.chapters[ch.id] || {};
      return {
        id: ch.id,
        seriesId: ch.seriesId,
        num: ch.num,
        label: ch.label,
        kind: ch.kind,
        pageCount: Number(cp.pageCount) || 0,
        lastPage: Number(cp.lastPage) || 1,
        completed: Boolean(cp.completed)
      };
    });

    const sProg = progress.series[s.id] || {};
    let readCount = 0;
    for (const ch of s.chapters) {
      if (progress.chapters[ch.id]?.completed) readCount += 1;
    }
    const resumeCh = s.chapters.find(c => c.id === sProg.lastChapterId) || s.chapters[0] || null;

    return {
      series: {
        id: s.id,
        title: s.title,
        chapterCount: totalChapters,
        readCount,
        lastChapterId: resumeCh?.id || "",
        lastChapterLabel: sProg.lastChapterLabel || (resumeCh?.label || ""),
        lastPage: Number(sProg.lastPage) || 1,
        started: Boolean(sProg.lastReadAt)
      },
      page: curPage,
      totalPages,
      chapters: slice
    };
  }

  async function findChapterByNumber(seriesId, chapterQuery) {
    const { seriesMap } = await buildIndex(false);
    const s = seriesMap.get(seriesId);
    if (!s || s.chapters.length === 0) {
      const err = new Error("Manga series not found");
      err.status = 404;
      throw err;
    }
    const targetNum = Number(String(chapterQuery || "").replace(/[^0-9.]/g, ""));
    if (!Number.isFinite(targetNum)) {
      return s.chapters[0];
    }
    let best = s.chapters[0];
    let bestDiff = Math.abs(best.num - targetNum);
    for (const ch of s.chapters) {
      const d = Math.abs(ch.num - targetNum);
      if (d < bestDiff) {
        best = ch;
        bestDiff = d;
      }
    }
    return best;
  }

  async function renderCoverPng(seriesId, width = 420) {
    await ensureDirs();
    const { seriesMap } = await buildIndex(false);
    const s = seriesMap.get(seriesId);
    if (!s) {
      const err = new Error("Series not found");
      err.status = 404;
      throw err;
    }
    const targetW = Math.max(180, Math.min(800, Math.floor(Number(width) || 420)));
    const cacheFile = path.join(cacheDir, `cover-${s.id}-w${targetW}.png`);
    const cached = await fs.readFile(cacheFile).catch(() => null);
    if (cached && cached.length > 200) {
      return cached;
    }

    let srcPath = s.coverPath;
    let cbzEntry = "";
    if (!srcPath && s.chapters.length > 0) {
      const first = s.chapters[0];
      const pages = await listChapterPages(first);
      if (pages.length > 0) {
        if (first.kind === "dir") {
          srcPath = path.join(first.sourcePath, pages[0]);
        } else {
          srcPath = first.sourcePath;
          cbzEntry = pages[0];
        }
      }
    }
    if (!srcPath) {
      const err = new Error("No cover available");
      err.status = 404;
      throw err;
    }

    const tmpOut = path.join(os.tmpdir(), `hermes-mcover-${crypto.randomBytes(4).toString("hex")}.png`);
    try {
      const pyScript = `
import sys, io, zipfile
from PIL import Image, ImageOps
src, entry, out_path, tw = sys.argv[1], sys.argv[2], sys.argv[3], int(sys.argv[4])
if entry:
    with zipfile.ZipFile(src, "r") as zf:
        data = zf.read(entry)
    im = Image.open(io.BytesIO(data))
else:
    im = Image.open(src)
im = ImageOps.exif_transpose(im).convert("L")
im = ImageOps.autocontrast(im, cutoff=1)
th = int(round(tw * 1.42))
im = ImageOps.fit(im, (tw, th), method=Image.Resampling.LANCZOS)
im.save(out_path, "PNG", optimize=True)
`;
      await runPython(pyScript, [srcPath, cbzEntry, tmpOut, String(targetW)], 20000);
      const buf = await fs.readFile(tmpOut);
      await fs.writeFile(cacheFile, buf).catch(() => {});
      return buf;
    } finally {
      await fs.unlink(tmpOut).catch(() => {});
    }
  }

  async function renderChapterPage(chapterId, pageNum = 1, maxWidth = 1860, maxHeight = 2480) {
    await ensureDirs();
    const { seriesMap, chapterMap } = await buildIndex(false);
    const ch = chapterMap.get(chapterId);
    if (!ch) {
      const err = new Error("Chapter not found");
      err.status = 404;
      throw err;
    }
    const pages = await listChapterPages(ch);
    if (pages.length === 0) {
      const err = new Error("Chapter has no image pages");
      err.status = 404;
      throw err;
    }
    const pageCount = pages.length;
    const clampedPage = Math.max(1, Math.min(pageCount, Math.floor(Number(pageNum) || 1)));
    const pageName = pages[clampedPage - 1];
    const tw = Math.max(600, Math.min(1860, Math.floor(Number(maxWidth) || 1860)));
    const th = Math.max(800, Math.min(2480, Math.floor(Number(maxHeight) || 2480)));

    const cacheFile = path.join(cacheDir, `pg-${ch.id}-p${clampedPage}-${tw}x${th}.png`);
    let buffer = await fs.readFile(cacheFile).catch(() => null);

    if (!buffer || buffer.length < 200) {
      const tmpOut = path.join(os.tmpdir(), `hermes-mpage-${crypto.randomBytes(4).toString("hex")}.png`);
      try {
        const src = ch.kind === "dir" ? path.join(ch.sourcePath, pageName) : ch.sourcePath;
        const entry = ch.kind === "cbz" ? pageName : "";
        const pyScript = `
import sys, io, zipfile
from PIL import Image, ImageOps
src, entry, out_path, tw, th = sys.argv[1], sys.argv[2], sys.argv[3], int(sys.argv[4]), int(sys.argv[5])
if entry:
    with zipfile.ZipFile(src, "r") as zf:
        data = zf.read(entry)
    im = Image.open(io.BytesIO(data))
else:
    im = Image.open(src)
im = ImageOps.exif_transpose(im).convert("L")
im = ImageOps.autocontrast(im, cutoff=0.5)
im.thumbnail((tw, th), Image.Resampling.LANCZOS)
im.save(out_path, "PNG", optimize=True)
`;
        await runPython(pyScript, [src, entry, tmpOut, String(tw), String(th)], 25000);
        buffer = await fs.readFile(tmpOut);
        await fs.writeFile(cacheFile, buffer).catch(() => {});
      } finally {
        await fs.unlink(tmpOut).catch(() => {});
      }
    }

    // Find prev/next chapters within the same series
    const sObj = seriesMap.get(ch.seriesId);
    const chIdx = sObj ? sObj.chapters.findIndex(c => c.id === ch.id) : -1;
    const prevChapter = chIdx > 0 ? sObj.chapters[chIdx - 1] : null;
    const nextChapter = (sObj && chIdx >= 0 && chIdx + 1 < sObj.chapters.length) ? sObj.chapters[chIdx + 1] : null;

    // Persist reading progress
    const now = new Date().toISOString();
    const prevChProg = progress.chapters[ch.id] || {};
    progress.chapters[ch.id] = {
      lastPage: clampedPage,
      pageCount,
      completed: Boolean(prevChProg.completed || clampedPage >= pageCount),
      updatedAt: now
    };
    progress.series[ch.seriesId] = {
      lastChapterId: ch.id,
      lastChapterLabel: ch.label,
      lastPage: clampedPage,
      lastReadAt: now
    };
    await saveProgress().catch(() => {});

    return {
      buffer,
      chapter: ch,
      page: clampedPage,
      pageCount,
      prevChapterId: prevChapter?.id || "",
      prevChapterLabel: prevChapter?.label || "",
      nextChapterId: nextChapter?.id || "",
      nextChapterLabel: nextChapter?.label || ""
    };
  }

  return {
    init,
    listSeries,
    getSeriesDetail,
    findChapterByNumber,
    renderCoverPng,
    renderChapterPage
  };
}
