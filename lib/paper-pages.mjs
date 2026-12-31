// The handwritten pages of the tablet: a second copy of each one, with older versions, and what is
// written on them, so the tablet can search its own pages.
//
// The tablet sends a page when it changed. Nothing here is ever deleted because of the tablet: a page
// that was cleared or damaged there still has its older versions in `paper-pages/older`.
import crypto from "node:crypto";
import fs from "node:fs/promises";
import path from "node:path";
import { inkBounds, inkPicture } from "./ink-picture.mjs";

const PAGE_ID = /^page-\d{1,6}$/;
const MAX_STROKES = 60_000;
const KEPT_VERSIONS = 12;
/** A version is kept when the one before it is this much older, or when writing disappeared. */
const VERSION_EVERY_MS = 30 * 60_000;
const READ_AFTER_MS = 6_000;
const READ_AGAIN_MS = 5 * 60_000;
/** Lines on the tablet are 84 apart. A wider gap, or an answer in between, starts a new piece. */
const PIECE_GAP = 170;
const PIECE_HEIGHT = 1_300;

function problem(status, message) {
  return Object.assign(new Error(message), { status });
}

const isPoint = p => Array.isArray(p) && p.length >= 2 && p.length <= 4 && p.every(Number.isFinite);

function checkedPage(id, page) {
  if (!PAGE_ID.test(String(id || ""))) throw problem(400, "That is not a page name");
  if (!page || typeof page !== "object" || page.id !== id) throw problem(400, "The page does not match its name");
  const { strokes, replies } = page;
  if (!Array.isArray(strokes) || strokes.length > MAX_STROKES || !strokes.every(s => Array.isArray(s?.points) && s.points.every(isPoint))) {
    throw problem(400, "The writing on this page cannot be read");
  }
  if (replies !== undefined && !Array.isArray(replies)) throw problem(400, "The answers on this page cannot be read");
  return page;
}

/** Splits the writing of a page into pieces that are read one by one, from top to bottom. */
export function inkPieces(page) {
  const marks = page.strokes
    .filter(s => s.points.length)
    .map(stroke => ({ stroke, ...inkBounds([stroke]) }))
    .filter(m => m.right - m.left > 6 || m.bottom - m.top > 6)
    .sort((a, b) => a.top - b.top);
  const answers = (page.replies || []).filter(r => String(r?.text || "").trim()).map(r => Number(r.start_y) || 0);
  const pieces = [];
  let piece = null;
  for (const mark of marks) {
    const parted = piece && answers.some(y => y >= piece.middle && y <= mark.top + 20 && y > piece.top);
    if (!piece || parted || mark.top - piece.bottom > PIECE_GAP || mark.bottom - piece.top > PIECE_HEIGHT) {
      piece = { top: mark.top, bottom: mark.bottom, middle: mark.top, strokes: [] };
      pieces.push(piece);
    }
    piece.strokes.push(mark.stroke);
    piece.bottom = Math.max(piece.bottom, mark.bottom);
    piece.middle = mark.top;
  }
  return pieces.map(({ top, strokes }) => ({ top, strokes, key: pieceKey(strokes, top) }));
}

/** The same for the same writing, also after it moved up or down on the page. */
function pieceKey(strokes, top) {
  const hash = crypto.createHash("sha256");
  for (const { points } of strokes) hash.update(`${points.map(([x, y]) => `${x},${y - top}`).join(";")}|`);
  return hash.digest("hex").slice(0, 24);
}

export function createPaperPages({ dataDir, read, log = () => {}, now = () => Date.now(), readAfterMs = READ_AFTER_MS }) {
  const dir = path.join(dataDir, "paper-pages");
  const olderDir = path.join(dir, "older");
  const indexFile = path.join(dir, "index.json");
  const pageFile = id => path.join(dir, `${id}.json`);
  let index = null;
  let turn = Promise.resolve();
  let timer = null;
  let reading = null;
  const waiting = new Map();

  /** One change at a time, so two saves never mix. */
  function alone(work) {
    const result = turn.then(work);
    turn = result.catch(() => {});
    return result;
  }

  async function writeWhole(file, text) {
    const tmp = `${file}.${process.pid}.tmp`;
    const handle = await fs.open(tmp, "w", 0o600);
    try {
      await handle.writeFile(text);
      await handle.sync();
    } finally {
      await handle.close();
    }
    await fs.rename(tmp, file);
  }

  async function load() {
    if (index) return index;
    await fs.mkdir(olderDir, { recursive: true, mode: 0o700 });
    let saved = null;
    try {
      saved = JSON.parse(await fs.readFile(indexFile, "utf8"));
    } catch (error) {
      if (error.code !== "ENOENT") log({ kind: "paper-pages", problem: "the list was damaged and is made again" });
    }
    index = saved?.pages && typeof saved.pages === "object" ? saved.pages : {};
    // A page file without an entry still counts: it is read again and sent again.
    for (const name of await fs.readdir(dir)) {
      const id = name.replace(/\.json$/, "");
      if (PAGE_ID.test(id) && !index[id]) index[id] = { rev: "", savedAt: 0, versionAt: 0, strokes: 0, pieces: [], read: false };
    }
    for (const [id, entry] of Object.entries(index)) if (!entry.read) later(id, readAfterMs);
    return index;
  }

  const saveIndex = () => writeWhole(indexFile, JSON.stringify({ pages: index }));

  async function keepVersion(id, entry, page) {
    const fewer = page.strokes.length < entry.strokes;
    if (!entry.rev || (!fewer && now() - entry.versionAt < VERSION_EVERY_MS)) return;
    const own = path.join(olderDir, id);
    await fs.mkdir(own, { recursive: true, mode: 0o700 });
    await fs.copyFile(pageFile(id), path.join(own, `${String(now()).padStart(15, "0")}.json`));
    entry.versionAt = now();
    const kept = (await fs.readdir(own)).filter(n => n.endsWith(".json")).sort();
    for (const name of kept.slice(0, -KEPT_VERSIONS)) await fs.rm(path.join(own, name));
  }

  function put(id, { rev, page } = {}) {
    const checked = checkedPage(id, page);
    const name = String(rev || "").slice(0, 80);
    if (!name) throw problem(400, "The page has no revision");
    return alone(async () => {
      await load();
      const entry = index[id] || { rev: "", savedAt: 0, versionAt: now(), strokes: 0, pieces: [], read: false };
      if (entry.rev === name) return { id, rev: name, same: true };
      await keepVersion(id, entry, checked);
      await writeWhole(pageFile(id), JSON.stringify(checked));
      index[id] = { ...entry, rev: name, savedAt: now(), strokes: checked.strokes.length, read: false };
      await saveIndex();
      later(id, readAfterMs);
      return { id, rev: name };
    });
  }

  function list() {
    return alone(async () => {
      await load();
      return Object.entries(index).map(([id, e]) => ({
        id, rev: e.rev, read: e.read,
        text: e.pieces.filter(p => p.text).map(p => ({ y: p.top, text: p.text }))
      }));
    });
  }

  function later(id, wait) {
    waiting.set(id, now() + wait);
    wake();
  }

  function wake() {
    if (reading || !waiting.size || !read) return;
    clearTimeout(timer);
    timer = setTimeout(() => {
      reading = readDue().catch(error => log({ kind: "paper-pages", problem: error.message })).finally(() => {
        reading = null;
        wake();
      });
    }, Math.max(0, Math.min(...waiting.values()) - now()));
    timer.unref?.();
  }

  async function readDue() {
    for (const [id, at] of [...waiting]) {
      if (at > now()) continue;
      waiting.delete(id);
      const done = await readPage(id).catch(error => {
        log({ kind: "paper-pages", page: id, problem: error.message });
        return false;
      });
      // The reader is busy or off. Every page waits, or a hundred pages would all knock in turn.
      if (!done) {
        waiting.set(id, now() + READ_AGAIN_MS);
        for (const other of waiting.keys()) waiting.set(other, Math.max(waiting.get(other), now() + READ_AGAIN_MS));
        return;
      }
    }
  }

  async function readPage(id) {
    const { rev, known, page } = await alone(async () => ({
      rev: index[id]?.rev,
      known: new Map((index[id]?.pieces || []).map(p => [p.key, p.text])),
      page: checkedPage(id, JSON.parse(await fs.readFile(pageFile(id), "utf8")))
    }));
    const pieces = [];
    for (const { key, top, strokes } of inkPieces(page)) {
      let text = known.get(key);
      if (text === undefined) {
        const answer = await read(inkPicture(strokes));
        if (!answer) return false;
        text = String(answer.text || "").replace(/[ \t]+/g, " ").trim().slice(0, 4_000);
      }
      pieces.push({ key, top, text });
    }
    return alone(async () => {
      // Written on again meanwhile: keep what is known, the newer page is already waiting.
      index[id] = { ...index[id], pieces, read: index[id].rev === rev };
      await saveIndex();
      return true;
    });
  }

  return {
    put,
    list,
    /** For tests: waits until nothing is due any more. */
    async settled() {
      await alone(load);
      while (reading || [...waiting.values()].some(at => at <= now())) {
        await reading;
        await new Promise(done => setTimeout(done, 2));
      }
    }
  };
}
