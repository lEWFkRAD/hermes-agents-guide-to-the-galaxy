// Review desk: every page an agent publishes to the tablet is kept here until
// the owner has looked at it and answered, so nothing an agent builds is lost
// when the next page replaces it on screen.
import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";

const MAX_ITEMS = 40;
const MAX_VERSIONS = 5;
const VERDICTS = new Set(["approved", "changes", "replied"]);
const STATES = new Set(["new", "seen", "answered"]);

function cleanStr(value, max) {
  return String(value ?? "").replace(/\s+/g, " ").trim().slice(0, max);
}

function cleanOrigin(origin) {
  if (!origin || typeof origin !== "object") return null;
  const out = {};
  for (const key of ["source", "sessionId", "sessionTitle"]) {
    const v = cleanStr(origin[key], 160);
    if (v) out[key] = v;
  }
  return Object.keys(out).length ? out : null;
}

// A thread that republishes the same page updates one item instead of piling up.
function itemKey(title, origin) {
  const thread = origin?.sessionId || origin?.source || "";
  return crypto.createHash("sha256").update(`${thread}\n${title.toLowerCase()}`).digest("hex").slice(0, 16);
}

export function createReviewDesk({ dataDir, now = () => new Date() } = {}) {
  const indexFile = path.join(dataDir, "review-desk.json");
  const htmlDir = path.join(dataDir, "review-desk");
  let items = [];
  try {
    const saved = JSON.parse(fs.readFileSync(indexFile, "utf8"));
    if (Array.isArray(saved?.items)) {
      items = saved.items.filter(it => it && /^[a-f0-9]{16}$/.test(it.id) && STATES.has(it.state));
    }
  } catch {
    /* first run */
  }

  const htmlFile = (id, n) => path.join(htmlDir, `${id}.v${n}.html`);
  // Desks written before versions were kept have one file per item.
  const legacyHtmlFile = id => path.join(htmlDir, `${id}.html`);
  const versionsOf = it => (Array.isArray(it.versions) && it.versions.length ? it.versions : [{ n: it.version, at: it.updatedAt }]);

  function readHtml(it, n) {
    for (const file of [htmlFile(it.id, n), legacyHtmlFile(it.id)]) {
      try {
        return fs.readFileSync(file, "utf8");
      } catch {
        /* try the next */
      }
    }
    return null;
  }

  function removeFiles(it) {
    for (const v of versionsOf(it)) fs.rmSync(htmlFile(it.id, v.n), { force: true });
    fs.rmSync(legacyHtmlFile(it.id), { force: true });
  }

  function persist() {
    fs.mkdirSync(dataDir, { recursive: true });
    const tmp = `${indexFile}.${process.pid}.tmp`;
    fs.writeFileSync(tmp, JSON.stringify({ items }, null, 2));
    fs.renameSync(tmp, indexFile);
  }

  function publicItem(it) {
    const at = new Date(it.updatedAt);
    return {
      id: it.id,
      title: it.title,
      source: it.origin?.source || "",
      sessionTitle: it.origin?.sessionTitle || "",
      state: it.state,
      version: it.version,
      versionCount: versionsOf(it).length,
      verdict: it.verdict || "",
      updatedAt: it.updatedAt,
      time: Number.isNaN(at.getTime()) ? "" : at.toLocaleTimeString("en-US", { hour: "numeric", minute: "2-digit" })
    };
  }

  function list(currentRevision = "") {
    const sorted = [...items].sort((a, b) => String(b.updatedAt).localeCompare(String(a.updatedAt)));
    const current = currentRevision ? items.find(it => it.revision === currentRevision) : null;
    return {
      items: sorted.map(publicItem),
      currentId: current ? current.id : "",
      unread: items.filter(it => it.state === "new").length,
      open: items.filter(it => it.state !== "answered").length
    };
  }

  // Called when an agent publishes a page. Returns the desk item.
  function record({ title, html, origin, revision } = {}) {
    const cleanTitle = cleanStr(title, 120) || "Untitled page";
    const body = String(html || "");
    if (!body.trim()) return null;
    const cleanedOrigin = cleanOrigin(origin);
    const id = itemKey(cleanTitle, cleanedOrigin);
    const stamp = now().toISOString();
    let item = items.find(it => it.id === id);
    if (item) {
      // Keep the legacy single file readable as the version it was.
      if (!Array.isArray(item.versions)) {
        const old = readHtml(item, item.version);
        item.versions = [{ n: item.version, at: item.updatedAt }];
        fs.mkdirSync(htmlDir, { recursive: true });
        if (old !== null) fs.writeFileSync(htmlFile(id, item.version), old, "utf8");
        fs.rmSync(legacyHtmlFile(id), { force: true });
      }
      item.version += 1;
      item.state = "new";
      item.verdict = "";
      item.updatedAt = stamp;
      item.revision = cleanStr(revision, 160);
      item.origin = cleanedOrigin;
    } else {
      item = {
        id, title: cleanTitle, origin: cleanedOrigin, state: "new", version: 1, versions: [],
        createdAt: stamp, updatedAt: stamp, revision: cleanStr(revision, 160)
      };
      items.push(item);
    }
    fs.mkdirSync(htmlDir, { recursive: true });
    fs.writeFileSync(htmlFile(id, item.version), body, "utf8");
    item.versions.push({ n: item.version, at: stamp });
    while (item.versions.length > MAX_VERSIONS) {
      fs.rmSync(htmlFile(id, item.versions.shift().n), { force: true });
    }
    // Drop the oldest, answered ones first.
    while (items.length > MAX_ITEMS) {
      const byAge = [...items].sort((a, b) => String(a.updatedAt).localeCompare(String(b.updatedAt)));
      const victim = byAge.find(it => it.state === "answered") || byAge[0];
      items = items.filter(it => it !== victim);
      removeFiles(victim);
    }
    persist();
    return publicItem(item);
  }

  // The newest version unless an older kept one is asked for.
  function get(id, version) {
    const item = items.find(it => it.id === String(id || ""));
    if (!item) return null;
    const wanted = Number(version);
    const viewing = versionsOf(item).some(v => v.n === wanted) ? wanted : item.version;
    const html = readHtml(item, viewing);
    if (html === null) return null;
    return { ...publicItem(item), origin: item.origin, html, viewing, versions: versionsOf(item).map(v => v.n) };
  }

  function setState(id, state, extra = {}) {
    const item = items.find(it => it.id === String(id || ""));
    if (!item) return null;
    // Looking at an answered page again does not reopen it.
    if (!(state === "seen" && item.state === "answered")) item.state = state;
    Object.assign(item, extra);
    persist();
    return publicItem(item);
  }

  const markSeen = (id, revision) => setState(id, "seen", revision ? { revision: cleanStr(revision, 160) } : {});

  // The owner sent ink back on the page with this revision.
  function markAnswered(revision) {
    const rev = cleanStr(revision, 160);
    if (!rev) return null;
    const item = items.find(it => it.revision === rev && it.state !== "answered");
    if (!item) return null;
    return setState(item.id, "answered", { answeredAt: now().toISOString(), verdict: item.verdict || "replied" });
  }

  // The owner's decision on a page; it closes the page.
  function setVerdict(id, verdict) {
    if (!VERDICTS.has(verdict)) return null;
    return setState(id, "answered", { answeredAt: now().toISOString(), verdict });
  }

  function dismiss(id) {
    const item = items.find(it => it.id === String(id || ""));
    if (!item) return false;
    items = items.filter(it => it !== item);
    removeFiles(item);
    persist();
    return true;
  }

  return { list, record, get, markSeen, markAnswered, setVerdict, dismiss };
}
