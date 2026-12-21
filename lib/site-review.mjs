import crypto from "node:crypto";
import { execFile } from "node:child_process";
import fs from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";

const execFileAsync = promisify(execFile);
const __dirname = path.dirname(fileURLToPath(import.meta.url));
const COMPOSITE_SCRIPT = path.resolve(__dirname, "..", "scripts", "composite_review_page.py");

const VALID_PACKET_ID = /^[A-Za-z0-9][A-Za-z0-9._-]{0,79}$/;
const MAX_STROKES_PER_PAGE = 1000;
const MAX_POINTS_PER_STROKE = 1500;

function padPage(page) {
  return String(Math.max(1, Math.floor(Number(page) || 1))).padStart(3, "0");
}

function sanitizePacketId(id) {
  const value = String(id || "").trim();
  if (!VALID_PACKET_ID.test(value)) {
    const err = new Error("Invalid site review packet id");
    err.status = 400;
    throw err;
  }
  return value;
}

function normalizeStrokes(rawStrokes) {
  if (!Array.isArray(rawStrokes)) return [];
  const normalized = [];
  for (let i = 0; i < rawStrokes.length && normalized.length < MAX_STROKES_PER_PAGE; i += 1) {
    const item = rawStrokes[i];
    if (!item || typeof item !== "object") continue;
    const rawPts = Array.isArray(item.points) ? item.points : [];
    const points = [];
    for (let j = 0; j < rawPts.length && points.length < MAX_POINTS_PER_STROKE; j += 1) {
      const pt = rawPts[j];
      if (!pt || typeof pt !== "object") continue;
      const x = Number(pt.x);
      const y = Number(pt.y);
      if (!Number.isFinite(x) || !Number.isFinite(y)) continue;
      points.push({
        x: Math.max(0, Math.min(1, Math.round(x * 10000) / 10000)),
        y: Math.max(0, Math.min(1, Math.round(y * 10000) / 10000))
      });
    }
    if (!points.length) continue;
    const rawId = typeof item.id === "string" && /^[A-Za-z0-9._:-]{1,96}$/.test(item.id)
      ? item.id
      : `s-${Date.now().toString(36)}-${normalized.length}`;
    normalized.push({
      id: rawId,
      createdAt: Number.isFinite(Number(item.createdAt)) ? Number(item.createdAt) : Date.now(),
      points
    });
  }
  return normalized;
}

async function writeFileAtomic(filePath, content) {
  await fs.mkdir(path.dirname(filePath), { recursive: true });
  const tmp = `${filePath}.${process.pid}.${crypto.randomBytes(6).toString("hex")}.tmp`;
  try {
    await fs.writeFile(tmp, content, "utf8");
    await fs.rename(tmp, filePath);
  } catch (error) {
    await fs.unlink(tmp).catch(() => {});
    throw error;
  }
}

async function copyDirectory(srcDir, dstDir) {
  await fs.mkdir(dstDir, { recursive: true });
  const entries = await fs.readdir(srcDir, { withFileTypes: true });
  for (const entry of entries) {
    const src = path.join(srcDir, entry.name);
    const dst = path.join(dstDir, entry.name);
    if (entry.isDirectory()) {
      await copyDirectory(src, dst);
    } else if (entry.isFile()) {
      await fs.copyFile(src, dst);
    }
  }
}

function buildFallbackSvg(basePngBase64, width, height, strokes) {
  const w = Math.max(1, Number(width) || 1488);
  const h = Math.max(1, Number(height) || 1984);
  const strokeW = Math.max(4, Math.round(w * 0.0042));
  const haloW = strokeW + 5;
  const paths = [];
  for (const s of strokes) {
    const pts = s.points || [];
    if (!pts.length) continue;
    if (pts.length === 1) {
      const cx = (pts[0].x * w).toFixed(1);
      const cy = (pts[0].y * h).toFixed(1);
      paths.push(`<circle cx="${cx}" cy="${cy}" r="${(haloW / 2).toFixed(1)}" fill="#ffffff" fill-opacity="0.82"/>`);
      paths.push(`<circle cx="${cx}" cy="${cy}" r="${(strokeW / 2).toFixed(1)}" fill="#c61d23"/>`);
      continue;
    }
    const d = pts.map((p, i) => `${i === 0 ? "M" : "L"}${(p.x * w).toFixed(1)} ${(p.y * h).toFixed(1)}`).join(" ");
    paths.push(`<path d="${d}" fill="none" stroke="#ffffff" stroke-opacity="0.82" stroke-width="${haloW}" stroke-linecap="round" stroke-linejoin="round"/>`);
    paths.push(`<path d="${d}" fill="none" stroke="#c61d23" stroke-width="${strokeW}" stroke-linecap="round" stroke-linejoin="round"/>`);
  }
  return [
    `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}">`,
    `<image href="data:image/png;base64,${basePngBase64}" width="${w}" height="${h}"/>`,
    ...paths,
    "</svg>",
    ""
  ].join("\n");
}

async function runCompositePython(spec, pageMeta) {
  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), "hermes-review-comp-"));
  const specPath = path.join(tmpDir, "spec.json");
  try {
    await fs.writeFile(specPath, JSON.stringify(spec), "utf8");
    const candidates = [
      process.env.DIARY_PYTHON_BIN || "",
      process.platform === "win32" ? "python" : "python3",
      "python3",
      "python"
    ].filter(Boolean);

    for (const py of candidates) {
      try {
        const { stdout } = await execFileAsync(py, [COMPOSITE_SCRIPT, specPath], {
          timeout: 30_000,
          maxBuffer: 8 * 1024 * 1024
        });
        return { ...(JSON.parse(stdout || "{}")), mode: "pillow" };
      } catch {
        /* try next Python candidate or fall back cleanly */
      }
    }

    // Pure-Node zero-dependency fallback when Pillow is not installed (e.g. minimal headless CI)
    const baseBuf = await fs.readFile(spec.baseImage);
    await fs.mkdir(path.dirname(spec.redlineOut), { recursive: true });
    await fs.copyFile(spec.baseImage, spec.redlineOut);
    await fs.copyFile(spec.baseImage, spec.inkCropOut);
    const svgOut = spec.redlineOut.replace(/\.png$/i, ".svg");
    const svg = buildFallbackSvg(baseBuf.toString("base64"), pageMeta?.width, pageMeta?.height, spec.strokes || []);
    await fs.writeFile(svgOut, svg, "utf8");
    return {
      ok: true,
      mode: "svg-fallback",
      strokeCount: (spec.strokes || []).length,
      redlineOut: spec.redlineOut,
      redlineSvgOut: svgOut,
      inkCropOut: spec.inkCropOut
    };
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true }).catch(() => {});
  }
}

function buildEditsMarkdown({ packet, returnId, submittedAt, note, items, outputDir }) {
  const lines = [
    `# Kindle Scribe Site Markup — ${packet.title}`,
    "",
    `- **Packet ID:** \`${packet.id}\``,
    `- **Return ID:** \`${returnId}\``,
    `- **Site URL:** ${packet.siteUrl || "n/a"}`,
    `- **Source Dir:** \`${packet.sourceDir || "n/a"}\``,
    `- **Submitted At:** ${submittedAt}`,
    `- **Marked Sheets:** ${items.length} of ${packet.pageCount}`,
    `- **Bundle Directory:** \`${outputDir}\``
  ];
  if (note) {
    lines.push("", "## Overall Note", "", note);
  }
  lines.push("", "## Marked Sheets (In Page Order)");
  for (const item of items) {
    const sheetLabel = item.sheetTotal > 1
      ? `${item.route} (Sheet ${item.sheetIndex} of ${item.sheetTotal})`
      : item.route;
    lines.push(
      "",
      `### Page ${item.page} — \`${sheetLabel}\``,
      `- **Title:** ${item.title || item.route}`,
      `- **URL:** ${item.url || "n/a"}`,
      `- **Source File:** ${item.sourceFile ? `\`${item.sourceFile}\`` : "(cover / unmapped)"}`,
      `- **Ink Strokes:** ${item.strokeCount}`,
      `- **Redline Image:** \`${item.redlineFile}\``,
      `- **Isolated Ink Crop:** \`${item.inkCropFile}\``
    );
    if (item.ocrText) {
      lines.push("", "**Handwritten / Visual Edit Reading:**", "", "```text", item.ocrText, "```");
    } else {
      lines.push("", "**Handwritten / Visual Edit Reading:** *(inspect redline image directly)*");
    }
  }
  lines.push("");
  return lines.join("\n");
}

export function createSiteReviewStore(dataDir) {
  const rootDir = path.join(dataDir, "site-reviews");
  let writeQueue = Promise.resolve();

  function enqueue(fn) {
    const run = writeQueue.then(fn);
    writeQueue = run.catch(() => {});
    return run;
  }

  function packetRoot(packetId) {
    const safeId = sanitizePacketId(packetId);
    const resolved = path.resolve(rootDir, safeId);
    const rel = path.relative(rootDir, resolved);
    if (rel === ".." || rel.startsWith(".." + path.sep) || path.isAbsolute(rel)) {
      const err = new Error("Invalid site review packet path");
      err.status = 400;
      throw err;
    }
    return resolved;
  }

  async function readManifest(packetId) {
    const dir = packetRoot(packetId);
    try {
      const raw = await fs.readFile(path.join(dir, "manifest.json"), "utf8");
      const parsed = JSON.parse(raw);
      if (!parsed || typeof parsed !== "object" || !Array.isArray(parsed.pages)) {
        const err = new Error("Corrupted review packet manifest");
        err.status = 500;
        throw err;
      }
      return parsed;
    } catch (error) {
      if (error && error.code === "ENOENT") {
        const err = new Error("Site review packet not found");
        err.status = 404;
        throw err;
      }
      throw error;
    }
  }

  async function readPageInk(packetId, page) {
    const dir = packetRoot(packetId);
    const pageNum = Math.max(1, Math.floor(Number(page) || 1));
    const inkPath = path.join(dir, "ink", `page-${padPage(pageNum)}.json`);
    try {
      const raw = await fs.readFile(inkPath, "utf8");
      const parsed = JSON.parse(raw);
      return {
        page: pageNum,
        strokes: normalizeStrokes(parsed.strokes),
        updatedAt: parsed.updatedAt || null
      };
    } catch (error) {
      if (error && error.code === "ENOENT") {
        return { page: pageNum, strokes: [], updatedAt: null };
      }
      throw error;
    }
  }

  async function readMarkedSummary(packetId, pageCount) {
    const dir = packetRoot(packetId);
    const inkDir = path.join(dir, "ink");
    const counts = {};
    let markedPages = 0;
    try {
      const files = await fs.readdir(inkDir);
      for (const name of files) {
        const match = /^page-(\d+)\.json$/.exec(name);
        if (!match) continue;
        const pageNum = Number(match[1]);
        if (pageNum < 1 || (pageCount && pageNum > pageCount)) continue;
        try {
          const parsed = JSON.parse(await fs.readFile(path.join(inkDir, name), "utf8"));
          const n = Array.isArray(parsed.strokes) ? parsed.strokes.length : 0;
          if (n > 0) {
            counts[pageNum] = n;
            markedPages += 1;
          }
        } catch {
          /* ignore unreadable ink file */
        }
      }
    } catch {
      /* ink dir may not exist yet */
    }
    return { counts, markedPages };
  }

  async function listReturns(packetId) {
    const dir = packetRoot(packetId);
    const returnsDir = path.join(dir, "returns");
    const items = [];
    try {
      const entries = await fs.readdir(returnsDir, { withFileTypes: true });
      for (const entry of entries) {
        if (!entry.isDirectory() || entry.name === "latest") continue;
        try {
          const raw = await fs.readFile(path.join(returnsDir, entry.name, "edits.json"), "utf8");
          const parsed = JSON.parse(raw);
          items.push({
            returnId: parsed.returnId || entry.name,
            submittedAt: parsed.submittedAt || "",
            markedCount: Array.isArray(parsed.items) ? parsed.items.length : 0,
            note: parsed.note || "",
            outputDir: parsed.outputDir || path.join(returnsDir, entry.name),
            callbackOutputDir: parsed.callbackOutputDir || ""
          });
        } catch {
          /* skip incomplete return dirs */
        }
      }
    } catch {
      /* returns dir may not exist yet */
    }
    items.sort((a, b) => String(b.submittedAt).localeCompare(String(a.submittedAt)));
    return items;
  }

  return {
    get writeQueue() {
      return writeQueue;
    },

    async init() {
      await fs.mkdir(rootDir, { recursive: true });
    },

    async listPackets() {
      await fs.mkdir(rootDir, { recursive: true });
      const entries = await fs.readdir(rootDir, { withFileTypes: true });
      const packets = [];
      for (const entry of entries) {
        if (!entry.isDirectory() || !VALID_PACKET_ID.test(entry.name)) continue;
        try {
          const manifest = await readManifest(entry.name);
          const { markedPages } = await readMarkedSummary(entry.name, manifest.pageCount);
          const returns = await listReturns(entry.name);
          packets.push({
            id: manifest.id || entry.name,
            revision: manifest.revision || "",
            title: manifest.title || entry.name,
            siteUrl: manifest.siteUrl || "",
            capturedAt: manifest.capturedAt || "",
            routeCount: Number(manifest.routeCount) || 0,
            pageCount: Number(manifest.pageCount) || manifest.pages.length,
            markedPages,
            hasPdf: Boolean(manifest.pdfFile),
            latestReturnAt: returns[0]?.submittedAt || null,
            returnCount: returns.length
          });
        } catch {
          /* skip non-packet dirs */
        }
      }
      packets.sort((a, b) => String(b.capturedAt).localeCompare(String(a.capturedAt)));
      return packets;
    },

    async getPacket(packetId) {
      const manifest = await readManifest(packetId);
      const { counts, markedPages } = await readMarkedSummary(packetId, manifest.pages.length);
      const returns = await listReturns(packetId);
      const pages = manifest.pages.map(p => ({
        ...p,
        strokeCount: counts[p.page] || 0
      }));
      return {
        ...manifest,
        pageCount: pages.length,
        markedPages,
        pages,
        returns
      };
    },

    async publishFromDirectory({ packetDir, packetId = "", callbackDir = "", clearExistingInk = false }) {
      const srcDir = path.resolve(String(packetDir || "").trim());
      if (!srcDir) {
        const err = new Error("packetDir is required");
        err.status = 400;
        throw err;
      }
      let manifest;
      try {
        manifest = JSON.parse(await fs.readFile(path.join(srcDir, "manifest.json"), "utf8"));
      } catch (error) {
        const err = new Error(`Cannot read manifest.json in ${srcDir}: ${error.message}`);
        err.status = 400;
        throw err;
      }
      if (!Array.isArray(manifest.pages) || !manifest.pages.length) {
        const err = new Error("Manifest has no pages");
        err.status = 400;
        throw err;
      }
      const id = sanitizePacketId(packetId || manifest.id);
      const dstDir = packetRoot(id);

      return enqueue(async () => {
        await fs.mkdir(path.join(dstDir, "pages"), { recursive: true });
        await fs.mkdir(path.join(dstDir, "ink"), { recursive: true });
        await fs.mkdir(path.join(dstDir, "returns"), { recursive: true });

        for (const pageMeta of manifest.pages) {
          const relImg = String(pageMeta.imageFile || "").replace(/\\/g, "/");
          const baseName = path.basename(relImg);
          if (!/^sheet-\d+\.png$/i.test(baseName)) {
            const err = new Error(`Invalid sheet filename in manifest: ${relImg}`);
            err.status = 400;
            throw err;
          }
          const srcImg = path.join(srcDir, "pages", baseName);
          const dstImg = path.join(dstDir, "pages", baseName);
          await fs.copyFile(srcImg, dstImg);
          pageMeta.imageFile = `pages/${baseName}`;
        }

        let pdfFile = "";
        if (manifest.pdfFile) {
          const basePdf = path.basename(String(manifest.pdfFile));
          if (/^[A-Za-z0-9._-]+\.pdf$/i.test(basePdf)) {
            const srcPdf = path.join(srcDir, basePdf);
            try {
              await fs.copyFile(srcPdf, path.join(dstDir, basePdf));
              pdfFile = basePdf;
            } catch {
              /* optional PDF missing */
            }
          }
        }

        if (clearExistingInk) {
          const inkFiles = await fs.readdir(path.join(dstDir, "ink")).catch(() => []);
          for (const f of inkFiles) {
            await fs.unlink(path.join(dstDir, "ink", f)).catch(() => {});
          }
        }

        const storedManifest = {
          ...manifest,
          id,
          pdfFile,
          callbackDir: callbackDir ? path.resolve(String(callbackDir)) : (manifest.callbackDir || ""),
          publishedAt: new Date().toISOString(),
          pageCount: manifest.pages.length
        };
        await writeFileAtomic(path.join(dstDir, "manifest.json"), JSON.stringify(storedManifest, null, 2) + "\n");
        return storedManifest;
      });
    },

    async readPageImage(packetId, page) {
      const manifest = await readManifest(packetId);
      const pageNum = Math.max(1, Math.floor(Number(page) || 1));
      const meta = manifest.pages.find(p => Number(p.page) === pageNum);
      if (!meta) return null;
      const dir = packetRoot(packetId);
      const imgPath = path.join(dir, "pages", path.basename(meta.imageFile));
      try {
        const buffer = await fs.readFile(imgPath);
        const revision = `${manifest.revision || manifest.id}-p${pageNum}`;
        return { buffer, contentType: "image/png", revision, meta, imgPath };
      } catch {
        return null;
      }
    },

    async readPacketPdf(packetId) {
      const manifest = await readManifest(packetId);
      if (!manifest.pdfFile) return null;
      const dir = packetRoot(packetId);
      const pdfName = path.basename(manifest.pdfFile);
      const pdfPath = path.join(dir, pdfName);
      try {
        const buffer = await fs.readFile(pdfPath);
        return { buffer, filename: pdfName, pdfPath };
      } catch {
        return null;
      }
    },

    async getPageInk(packetId, page) {
      const manifest = await readManifest(packetId);
      const pageNum = Math.max(1, Math.floor(Number(page) || 1));
      if (pageNum < 1 || pageNum > manifest.pages.length) {
        const err = new Error("Page out of range");
        err.status = 404;
        throw err;
      }
      return readPageInk(packetId, pageNum);
    },

    async savePageInk(packetId, page, rawStrokes) {
      const manifest = await readManifest(packetId);
      const pageNum = Math.max(1, Math.floor(Number(page) || 1));
      if (pageNum < 1 || pageNum > manifest.pages.length) {
        const err = new Error("Page out of range");
        err.status = 404;
        throw err;
      }
      const strokes = normalizeStrokes(rawStrokes);
      const updatedAt = new Date().toISOString();
      const dir = packetRoot(packetId);
      const inkPath = path.join(dir, "ink", `page-${padPage(pageNum)}.json`);

      return enqueue(async () => {
        if (!strokes.length) {
          await fs.unlink(inkPath).catch(err => {
            if (err && err.code !== "ENOENT") throw err;
          });
        } else {
          await writeFileAtomic(inkPath, JSON.stringify({ page: pageNum, updatedAt, strokes }, null, 2) + "\n");
        }
        const { markedPages } = await readMarkedSummary(packetId, manifest.pages.length);
        return {
          page: pageNum,
          strokeCount: strokes.length,
          strokes,
          updatedAt,
          markedPages
        };
      });
    },

    async submitEdits(packetId, { note = "", transcribePage = null } = {}) {
      const manifest = await readManifest(packetId);
      const dir = packetRoot(packetId);
      const cleanNote = String(note || "").trim().slice(0, 4000);

      const marked = [];
      for (const pageMeta of manifest.pages) {
        const ink = await readPageInk(packetId, pageMeta.page);
        if (ink.strokes.length > 0) {
          marked.push({ pageMeta, ink });
        }
      }
      if (!marked.length && !cleanNote) {
        const err = new Error("No marked-up pages or notes to send back yet");
        err.status = 400;
        throw err;
      }

      const now = new Date();
      const stamp = now.toISOString().replace(/[-:]/g, "").replace(/\.\d+Z$/, "Z");
      const returnId = `return-${stamp}`;
      const returnDir = path.join(dir, "returns", returnId);
      const annotatedDir = path.join(returnDir, "annotated");
      await fs.mkdir(annotatedDir, { recursive: true });

      const items = [];
      for (const entry of marked) {
        const { pageMeta, ink } = entry;
        const pTag = padPage(pageMeta.page);
        const baseImage = path.join(dir, "pages", path.basename(pageMeta.imageFile));
        const redlineName = `sheet-${pTag}-redline.png`;
        const inkCropName = `sheet-${pTag}-ink.png`;
        const redlinePath = path.join(annotatedDir, redlineName);
        const inkCropPath = path.join(annotatedDir, inkCropName);

        await runCompositePython({
          baseImage,
          strokes: ink.strokes,
          redlineOut: redlinePath,
          inkCropOut: inkCropPath
        }, pageMeta);

        let ocrText = "";
        let ocrError = "";
        if (typeof transcribePage === "function") {
          try {
            ocrText = String(await transcribePage({
              redlinePath,
              inkCropPath,
              pageMeta,
              packet: manifest
            }) || "").trim();
          } catch (error) {
            ocrError = error.message || "OCR unavailable";
          }
        }

        items.push({
          page: pageMeta.page,
          kind: pageMeta.kind || "route",
          route: pageMeta.route,
          title: pageMeta.title,
          url: pageMeta.url,
          sourceFile: pageMeta.sourceFile || "",
          sheetIndex: pageMeta.sheetIndex || 1,
          sheetTotal: pageMeta.sheetTotal || 1,
          strokeCount: ink.strokes.length,
          redlineFile: `annotated/${redlineName}`,
          inkCropFile: `annotated/${inkCropName}`,
          redlineAbsPath: redlinePath,
          inkCropAbsPath: inkCropPath,
          ocrText,
          ocrError
        });
      }

      const submittedAt = now.toISOString();
      let callbackOutputDir = "";
      const summary = {
        version: 1,
        returnId,
        packetId: manifest.id,
        title: manifest.title,
        siteUrl: manifest.siteUrl,
        sourceDir: manifest.sourceDir || "",
        submittedAt,
        note: cleanNote,
        markedCount: items.length,
        pageCount: manifest.pages.length,
        outputDir: returnDir,
        callbackOutputDir: "",
        items
      };

      const md = buildEditsMarkdown({
        packet: manifest,
        returnId,
        submittedAt,
        note: cleanNote,
        items,
        outputDir: returnDir
      });

      await writeFileAtomic(path.join(returnDir, "edits.json"), JSON.stringify(summary, null, 2) + "\n");
      await writeFileAtomic(path.join(returnDir, "EDITS.md"), md);

      const latestDir = path.join(dir, "returns", "latest");
      await fs.rm(latestDir, { recursive: true, force: true }).catch(() => {});
      await copyDirectory(returnDir, latestDir);

      if (manifest.callbackDir && path.isAbsolute(manifest.callbackDir)) {
        try {
          const cbReturnsRoot = path.join(manifest.callbackDir, "returns");
          const cbReturnDir = path.join(cbReturnsRoot, returnId);
          const cbLatestDir = path.join(cbReturnsRoot, "latest");
          await copyDirectory(returnDir, cbReturnDir);
          callbackOutputDir = cbReturnDir;
          summary.callbackOutputDir = cbReturnDir;
          const cbMd = buildEditsMarkdown({
            packet: manifest,
            returnId,
            submittedAt,
            note: cleanNote,
            items,
            outputDir: cbReturnDir
          });
          await writeFileAtomic(path.join(cbReturnDir, "edits.json"), JSON.stringify(summary, null, 2) + "\n");
          await writeFileAtomic(path.join(cbReturnDir, "EDITS.md"), cbMd);
          await fs.rm(cbLatestDir, { recursive: true, force: true }).catch(() => {});
          await copyDirectory(cbReturnDir, cbLatestDir);
          await writeFileAtomic(path.join(returnDir, "edits.json"), JSON.stringify(summary, null, 2) + "\n");
        } catch {
          /* keep primary dataDir return even if callback mirror fails */
        }
      }

      return summary;
    },

    listReturns
  };
}
