import crypto from "node:crypto";
import { execFile } from "node:child_process";
import fs from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import { promisify } from "node:util";

const execFileAsync = promisify(execFile);

const MAX_IMAGE_BYTES = 20 * 1024 * 1024;
const MAX_HISTORY = 200;
const ART_ID_RE = /^art-[a-z0-9_-]{4,64}$/i;

function detectImageType(buffer) {
  if (!Buffer.isBuffer(buffer) || buffer.length < 12) return null;
  // PNG: 89 50 4E 47 0D 0A 1A 0A
  if (
    buffer[0] === 0x89 && buffer[1] === 0x50 && buffer[2] === 0x4e && buffer[3] === 0x47 &&
    buffer[4] === 0x0d && buffer[5] === 0x0a && buffer[6] === 0x1a && buffer[7] === 0x0a
  ) {
    return { ext: "png", contentType: "image/png" };
  }
  // JPEG: FF D8 FF
  if (buffer[0] === 0xff && buffer[1] === 0xd8 && buffer[2] === 0xff) {
    return { ext: "jpg", contentType: "image/jpeg" };
  }
  // WebP: RIFF....WEBP
  if (
    buffer.subarray(0, 4).toString("ascii") === "RIFF" &&
    buffer.subarray(8, 12).toString("ascii") === "WEBP"
  ) {
    return { ext: "webp", contentType: "image/webp" };
  }
  return null;
}

export function decodeImageDataUrl(dataUrl) {
  if (typeof dataUrl !== "string") return null;
  const match = dataUrl.match(/^data:image\/(png|jpeg|jpg|webp);base64,([A-Za-z0-9+/=\s]+)$/i);
  if (!match) return null;
  const buffer = Buffer.from(match[2], "base64");
  if (!buffer.length || buffer.length > MAX_IMAGE_BYTES) return null;
  const detected = detectImageType(buffer);
  if (!detected) return null;
  return { buffer, ...detected };
}

export function extractMediaPaths(replyText) {
  if (typeof replyText !== "string" || !replyText) {
    return { paths: [], dataUrls: [], urls: [], cleanText: "" };
  }
  const paths = [];
  const dataUrls = [];
  const urls = [];

  // 1. Extract inline Markdown or raw data:image/...;base64,... blobs first so they never bloat text/sessions
  let stripped = replyText.replace(
    /!\[[^\]]*\]\(\s*(data:image\/(?:png|jpeg|jpg|webp);base64,[A-Za-z0-9+/=\s]+)\s*\)/gi,
    (_, dataUrl) => {
      dataUrls.push(dataUrl.replace(/\s+/g, ""));
      return "";
    }
  );
  stripped = stripped.replace(
    /(data:image\/(?:png|jpeg|jpg|webp);base64,[A-Za-z0-9+/=]{64,})/gi,
    (_, dataUrl) => {
      dataUrls.push(dataUrl.replace(/\s+/g, ""));
      return "";
    }
  );

  // 2. Extract Markdown image links ![...](url_or_path)
  stripped = stripped.replace(/!\[[^\]]*\]\(\s*([^)\s]+)\s*\)/g, (full, target) => {
    const clean = target.replace(/^["'<]|["'>]$/g, "").trim();
    if (/^https?:\/\//i.test(clean)) {
      urls.push(clean);
      return "";
    }
    if (/^file:\/\//i.test(clean)) {
      paths.push(decodeURIComponent(clean.replace(/^file:\/\/\/?/i, process.platform === "win32" ? "" : "/")));
      return "";
    }
    if (/\.(?:png|jpe?g|webp)$/i.test(clean)) {
      paths.push(clean);
      return "";
    }
    return full;
  });

  // 3. Extract MEDIA:<path> lines and bare local image file paths
  const keptLines = [];
  for (const line of stripped.split(/\r?\n/)) {
    const mediaMatch = line.match(/^\s*(?:[-*]\s*)?`?MEDIA:\s*(.+?)`?\s*$/);
    if (mediaMatch) {
      const candidate = mediaMatch[1].replace(/^["'`]|["'`]$/g, "").trim();
      if (candidate) {
        if (/^https?:\/\//i.test(candidate)) urls.push(candidate);
        else paths.push(candidate);
      }
      continue;
    }
    // Check for bare local paths like /home/.../img.png or C:\...\img.png inside line
    for (const m of line.matchAll(/(?:^|[\s(`"'])((?:\/[^\s`"'()]+|[A-Za-z]:\\[^\s`"'()]+)\.(?:png|jpe?g|webp))/gi)) {
      if (m[1] && !paths.includes(m[1])) paths.push(m[1]);
    }
    keptLines.push(line);
  }
  const cleanText = keptLines.join("\n").replace(/\n{3,}/g, "\n\n").trim();
  return { paths, dataUrls, urls, cleanText };
}

async function convertWebpToPng(buffer) {
  const tmpIn = path.join(os.tmpdir(), `art-in-${crypto.randomBytes(4).toString("hex")}.webp`);
  const tmpOut = path.join(os.tmpdir(), `art-out-${crypto.randomBytes(4).toString("hex")}.png`);
  const py = process.platform === "win32" ? "python" : "python3";
  try {
    await fs.writeFile(tmpIn, buffer);
    await execFileAsync(
      py,
      ["-c", "import sys; from PIL import Image; Image.open(sys.argv[1]).convert('RGB').save(sys.argv[2], 'PNG')", tmpIn, tmpOut],
      { timeout: 15000 }
    );
    return await fs.readFile(tmpOut);
  } catch {
    return buffer;
  } finally {
    await fs.rm(tmpIn, { force: true }).catch(() => {});
    await fs.rm(tmpOut, { force: true }).catch(() => {});
  }
}

function defaultState() {
  return {
    version: 1,
    currentId: "",
    history: []
  };
}

function sanitizeTitle(value, fallback = "Untitled artwork") {
  const cleaned = String(value || "").replace(/\s+/g, " ").trim().slice(0, 80);
  return cleaned || fallback;
}

function sanitizePrompt(value) {
  return String(value || "").trim().slice(0, 2000);
}

function publicArtworkMeta(entry) {
  if (!entry) return null;
  return {
    id: entry.id,
    title: entry.title,
    prompt: entry.prompt || "",
    revision: entry.revision,
    contentType: entry.contentType || "image/png",
    ext: entry.ext || "png",
    bytes: entry.bytes || 0,
    createdAt: entry.createdAt,
    sessionId: entry.sessionId || "",
    hasImage: true
  };
}

export function createArtStudioStore({ dataDir }) {
  const artDir = path.join(dataDir, "art");
  const inputsDir = path.join(artDir, "inputs");
  const outputsDir = path.join(artDir, "outputs");
  const stateFile = path.join(artDir, "state.json");
  let state = defaultState();

  async function persist() {
    await fs.mkdir(artDir, { recursive: true });
    const tmp = `${stateFile}.${process.pid}.${Date.now()}.tmp`;
    await fs.writeFile(tmp, JSON.stringify(state, null, 2), "utf8");
    await fs.rename(tmp, stateFile);
  }

  async function init() {
    await fs.mkdir(inputsDir, { recursive: true });
    await fs.mkdir(outputsDir, { recursive: true });
    try {
      const raw = await fs.readFile(stateFile, "utf8");
      const parsed = JSON.parse(raw);
      if (parsed && typeof parsed === "object" && Array.isArray(parsed.history)) {
        state = {
          version: 1,
          currentId: typeof parsed.currentId === "string" ? parsed.currentId : "",
          history: parsed.history.filter(item => item && typeof item.id === "string" && typeof item.fileName === "string")
        };
      }
    } catch (error) {
      if (error?.code !== "ENOENT") {
        state = defaultState();
      }
    }
  }

  function findEntry(id) {
    if (!id || !ART_ID_RE.test(id)) return null;
    return state.history.find(item => item.id === id) || null;
  }

  function currentEntry() {
    if (!state.currentId) return null;
    return findEntry(state.currentId);
  }

  function snapshot() {
    const current = currentEntry();
    return {
      artwork: publicArtworkMeta(current),
      history: state.history.map(publicArtworkMeta)
    };
  }

  function currentFilePath() {
    const current = currentEntry();
    return current ? path.join(outputsDir, current.fileName) : "";
  }

  async function saveInputImage(dataUrl, prefix = "sketch") {
    const decoded = decodeImageDataUrl(dataUrl);
    if (!decoded) {
      const error = new Error("Invalid image data URL");
      error.status = 400;
      throw error;
    }
    await fs.mkdir(inputsDir, { recursive: true });
    const stamp = new Date().toISOString().replace(/[:.]/g, "-");
    const rand = crypto.randomBytes(4).toString("hex");
    const fileName = `${prefix}-${stamp}-${rand}.${decoded.ext}`;
    const fullPath = path.join(inputsDir, fileName);
    await fs.writeFile(fullPath, decoded.buffer);
    return { fileName, fullPath, bytes: decoded.buffer.length, contentType: decoded.contentType };
  }

  async function commitArtworkBuffer(rawBuffer, { title = "", prompt = "", sessionId = "" } = {}) {
    if (!Buffer.isBuffer(rawBuffer) || !rawBuffer.length || rawBuffer.length > MAX_IMAGE_BYTES) {
      const error = new Error("Artwork image is empty or exceeds size limit");
      error.status = 400;
      throw error;
    }
    let buffer = rawBuffer;
    let detected = detectImageType(buffer);
    if (!detected) {
      const error = new Error("Artwork must be a valid PNG, JPEG, or WebP image");
      error.status = 400;
      throw error;
    }
    // Auto-convert WebP to PNG so Kindle Scribe native shell (PNG/JPEG decoders) always renders it!
    if (detected.ext === "webp") {
      const converted = await convertWebpToPng(buffer);
      const convType = detectImageType(converted);
      if (convType) {
        buffer = converted;
        detected = convType;
      }
    }
    await fs.mkdir(outputsDir, { recursive: true });
    const digest = crypto.createHash("sha256").update(buffer).digest("hex");
    const id = `art-${Date.now().toString(36)}-${crypto.randomBytes(3).toString("hex")}`;
    const fileName = `${id}.${detected.ext}`;
    const fullPath = path.join(outputsDir, fileName);
    await fs.writeFile(fullPath, buffer);

    const entry = {
      id,
      fileName,
      title: sanitizeTitle(title || prompt, `Artwork ${state.history.length + 1}`),
      prompt: sanitizePrompt(prompt),
      revision: `sha256:${digest}`,
      contentType: detected.contentType,
      ext: detected.ext,
      bytes: buffer.length,
      createdAt: new Date().toISOString(),
      sessionId: typeof sessionId === "string" ? sessionId : ""
    };

    state.history.unshift(entry);
    if (state.history.length > MAX_HISTORY) {
      state.history = state.history.slice(0, MAX_HISTORY);
    }
    state.currentId = entry.id;
    await persist();
    return { entry: publicArtworkMeta(entry), fullPath };
  }

  async function importArtworkFile(filePath, metadata = {}) {
    if (typeof filePath !== "string" || !filePath.trim()) {
      const error = new Error("Artwork file path is required");
      error.status = 400;
      throw error;
    }
    const resolved = path.resolve(filePath.trim());
    const stat = await fs.stat(resolved);
    if (!stat.isFile() || stat.size === 0 || stat.size > MAX_IMAGE_BYTES) {
      const error = new Error("Artwork file is missing, empty, or too large");
      error.status = 400;
      throw error;
    }
    const buffer = await fs.readFile(resolved);
    return commitArtworkBuffer(buffer, metadata);
  }

  async function importArtworkDataUrl(dataUrl, metadata = {}) {
    const decoded = decodeImageDataUrl(dataUrl);
    if (!decoded) {
      const error = new Error("Invalid artwork imageDataUrl");
      error.status = 400;
      throw error;
    }
    return commitArtworkBuffer(decoded.buffer, metadata);
  }

  async function importArtworkUrl(imageUrl, metadata = {}) {
    if (typeof imageUrl !== "string" || !/^https?:\/\//i.test(imageUrl.trim())) {
      const error = new Error("Invalid artwork URL");
      error.status = 400;
      throw error;
    }
    const ctl = new AbortController();
    const timer = setTimeout(() => ctl.abort(), 20_000);
    try {
      const res = await fetch(imageUrl.trim(), { signal: ctl.signal });
      if (!res.ok) throw new Error(`Artwork URL returned HTTP ${res.status}`);
      const arr = await res.arrayBuffer();
      return commitArtworkBuffer(Buffer.from(arr), metadata);
    } finally {
      clearTimeout(timer);
    }
  }

  async function selectArtwork(id) {
    const entry = findEntry(id);
    if (!entry) {
      const error = new Error("Artwork not found");
      error.status = 404;
      throw error;
    }
    state.currentId = entry.id;
    await persist();
    return publicArtworkMeta(entry);
  }

  async function resetCanvas() {
    state.currentId = "";
    await persist();
    return snapshot();
  }

  async function readArtworkImage(id = "") {
    const entry = id ? findEntry(id) : currentEntry();
    if (!entry) return null;
    const fullPath = path.join(outputsDir, entry.fileName);
    try {
      const buffer = await fs.readFile(fullPath);
      return {
        buffer,
        contentType: entry.contentType || "image/png",
        revision: entry.revision,
        meta: publicArtworkMeta(entry)
      };
    } catch {
      return null;
    }
  }

  return {
    init,
    snapshot,
    currentEntry,
    currentFilePath,
    saveInputImage,
    importArtworkFile,
    importArtworkDataUrl,
    importArtworkUrl,
    selectArtwork,
    resetCanvas,
    readArtworkImage
  };
}
