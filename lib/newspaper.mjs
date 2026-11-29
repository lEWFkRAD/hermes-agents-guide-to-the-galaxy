import crypto from "node:crypto";
import { execFile } from "node:child_process";
import fs from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import { promisify } from "node:util";

const execFileAsync = promisify(execFile);

const DEFAULT_TOPICS = [
  "Artificial Intelligence & Local LLMs",
  "Tax, Accounting & CPA Firm Operations",
  "Markets & Economy",
  "E-Ink & Personal Computing"
];

function escapeHtml(text) {
  return String(text || "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

function sha256(text) {
  return "sha256:" + crypto.createHash("sha256").update(String(text || ""), "utf8").digest("hex");
}

async function writeAtomic(filePath, data) {
  const tmp = `${filePath}.${crypto.randomBytes(4).toString("hex")}.tmp`;
  await fs.writeFile(tmp, data, "utf8");
  await fs.rename(tmp, filePath);
}

function decodeXmlEntities(str) {
  return String(str || "")
    .replace(/<!\[CDATA\[([\s\S]*?)\]\]>/g, "$1")
    .replace(/&amp;/g, "&")
    .replace(/&lt;/g, "<")
    .replace(/&gt;/g, ">")
    .replace(/&quot;/g, "\"")
    .replace(/&#39;/g, "'")
    .replace(/<[^>]+>/g, "")
    .replace(/\s+/g, " ")
    .trim();
}

async function fetchRssHeadlines(topic, limit = 4) {
  const query = encodeURIComponent(topic);
  const url = `https://news.google.com/rss/search?q=${query}&hl=en-US&gl=US&ceid=US:en`;
  const ctl = new AbortController();
  const timer = setTimeout(() => ctl.abort(), 8000);
  try {
    const res = await fetch(url, {
      headers: { "user-agent": "HermesMorningPaper/2.0" },
      signal: ctl.signal
    });
    if (!res.ok) return [];
    const xml = await res.text();
    const items = [];
    const itemMatches = xml.matchAll(/<item\b[^>]*>([\s\S]*?)<\/item>/gi);
    for (const m of itemMatches) {
      const block = m[1];
      const titleMatch = block.match(/<title[^>]*>([\s\S]*?)<\/title>/i);
      const sourceMatch = block.match(/<source[^>]*>([\s\S]*?)<\/source>/i);
      const pubMatch = block.match(/<pubDate[^>]*>([\s\S]*?)<\/pubDate>/i);
      if (titleMatch && titleMatch[1]) {
        const headline = decodeXmlEntities(titleMatch[1]);
        const source = sourceMatch ? decodeXmlEntities(sourceMatch[1]) : "";
        const pubDate = pubMatch ? decodeXmlEntities(pubMatch[1]) : "";
        if (headline) items.push({ headline, source, pubDate });
      }
      if (items.length >= limit) break;
    }
    return items;
  } catch {
    return [];
  } finally {
    clearTimeout(timer);
  }
}

export function renderBroadsheetHtml({
  masthead = "THE MORNING HERMES",
  editionLabel = "Curated Executive Edition",
  dateLabel = "",
  sections = [],
  editorialNote = ""
} = {}) {
  const todayStr = dateLabel || new Date().toLocaleDateString("en-US", {
    weekday: "long",
    year: "numeric",
    month: "long",
    day: "numeric"
  });
  const sectionHtml = sections.map(sec => {
    const items = (sec.items || []).length
      ? sec.items.map(it => {
          const text = typeof it === "string" ? it : it.headline;
          const src = typeof it === "object" && it.source ? ` <span class="src">— ${escapeHtml(it.source)}</span>` : "";
          return `<li>${escapeHtml(text)}${src}</li>`;
        }).join("")
      : "<li><em>Desk quiet — tap Refresh or Ask AI to curate stories.</em></li>";
    return `<article><h2>${escapeHtml(sec.title)}</h2><div class="byline">${escapeHtml(sec.byline || "curated wire")}</div><ul>${items}</ul></article>`;
  }).join("");

  const noteHtml = editorialNote
    ? `<section class="ed-note"><strong>Hermes Desk Note:</strong> ${escapeHtml(editorialNote)}</section>`
    : "";

  return `<!doctype html><html lang="en"><head><meta charset="utf-8"><title>${escapeHtml(masthead)}</title><style>
* { box-sizing: border-box; }
body { margin: 0; padding: 34px 40px; background: #fff; color: #111; font-family: Georgia, "Times New Roman", serif; }
.masthead { text-align: center; border-top: 3px solid #111; border-bottom: 5px double #111; padding: 14px 0 12px; margin-bottom: 10px; }
.masthead h1 { margin: 0; font-size: 46px; letter-spacing: 5px; font-variant: small-caps; line-height: 1.05; }
.dateline { display: flex; justify-content: space-between; font-size: 13px; text-transform: uppercase; letter-spacing: 1px; border-bottom: 1px solid #111; padding-bottom: 8px; margin-bottom: 18px; }
.ed-note { border: 2px solid #111; padding: 10px 14px; margin-bottom: 18px; font-size: 15px; line-height: 1.4; background: #f4f4f4; }
.cols { column-count: 2; column-gap: 30px; column-rule: 1px solid #444; }
article { break-inside: avoid; margin-bottom: 20px; }
h2 { font-size: 15px; text-transform: uppercase; letter-spacing: 2px; border-bottom: 2px solid #111; margin: 0 0 6px; padding-bottom: 3px; }
.byline { font-size: 12px; color: #444; font-style: italic; margin-bottom: 6px; }
ul { margin: 4px 0 6px 18px; padding: 0; }
li { font-size: 15px; line-height: 1.42; margin-bottom: 7px; }
.src { font-size: 12px; color: #444; font-style: italic; }
.margin-box { margin-top: 22px; border-top: 2px solid #111; padding-top: 10px; font-size: 13px; color: #333; }
</style></head><body>
<div class="masthead"><h1>${escapeHtml(masthead)}</h1></div>
<div class="dateline"><span>${escapeHtml(editionLabel)}</span><span>${escapeHtml(todayStr)}</span><span>Ink-Interactive</span></div>
${noteHtml}
<div class="cols">${sectionHtml}</div>
<div class="margin-box"><em>Circle any headline or write in the margin, then tap Apply to have Hermes dive deeper or edit this edition.</em></div>
</body></html>`;
}

export function createNewspaperStore(dataDir, { hermesHome = "" } = {}) {
  const dir = path.join(dataDir, "newspaper");
  const stateFile = path.join(dir, "state.json");
  const currentHtmlFile = path.join(dir, "current.html");
  let state = {
    topics: [...DEFAULT_TOPICS],
    activeEdition: null,
    editions: []
  };
  let ready = false;

  async function init() {
    await fs.mkdir(dir, { recursive: true });
    try {
      const parsed = JSON.parse(await fs.readFile(stateFile, "utf8"));
      if (parsed && typeof parsed === "object") {
        state = {
          topics: Array.isArray(parsed.topics) && parsed.topics.length ? parsed.topics : [...DEFAULT_TOPICS],
          activeEdition: parsed.activeEdition || null,
          editions: Array.isArray(parsed.editions) ? parsed.editions : []
        };
      }
    } catch {
      /* start fresh */
    }
    // Check if an existing morning_paper.py edition already exists on disk (e.g., Shatner Desktop/morning-paper)
    if (!state.activeEdition) {
      const imported = await tryLoadMorningPaperFromDisk();
      if (imported) {
        await saveEditionHtml({
          title: imported.title,
          html: imported.html,
          source: "morning_paper.py"
        });
      } else {
        const starterHtml = renderBroadsheetHtml({
          sections: state.topics.map(t => ({
            title: t,
            byline: "curated beat",
            items: ["Tap Refresh to pull today's curated stories or tap Prompt to direct Hermes."]
          }))
        });
        await saveEditionHtml({
          title: "The Morning Hermes",
          html: starterHtml,
          source: "starter"
        });
      }
    }
    ready = true;
    return snapshot();
  }

  async function ensureReady() {
    if (!ready) await init();
  }

  async function persist() {
    await writeAtomic(stateFile, JSON.stringify(state, null, 2));
  }

  function snapshot() {
    return {
      topics: [...state.topics],
      edition: state.activeEdition ? { ...state.activeEdition } : null,
      editions: state.editions.map(e => ({ ...e }))
    };
  }

  async function tryLoadMorningPaperFromDisk() {
    const candidates = [
      path.join(os.homedir(), "Desktop", "morning-paper"),
      hermesHome ? path.join(hermesHome, "morning-paper") : ""
    ].filter(Boolean);
    for (const folder of candidates) {
      try {
        const files = (await fs.readdir(folder))
          .filter(f => f.startsWith("paper-") && f.endsWith(".html"))
          .sort()
          .reverse();
        if (files.length > 0) {
          const full = path.join(folder, files[0]);
          const html = await fs.readFile(full, "utf8");
          if (html.trim()) {
            const datePart = files[0].replace(/^paper-/, "").replace(/\.html$/, "");
            return { title: `The Morning Newspaper (${datePart})`, html, path: full };
          }
        }
      } catch {
        /* ignore missing folder */
      }
    }
    return null;
  }

  async function runExistingMorningPaperScript() {
    if (!hermesHome) return null;
    const scriptPath = path.join(hermesHome, "scripts", "morning_paper.py");
    try {
      await fs.access(scriptPath);
    } catch {
      return null;
    }
    const py = process.platform === "win32"
      ? path.join(hermesHome, "hermes-agent", "venv", "Scripts", "python.exe")
      : "python3";
    try {
      await execFileAsync(py, [scriptPath], { timeout: 60000 });
    } catch {
      /* fallback to python on PATH if venv python wasn't there */
      try {
        await execFileAsync(process.platform === "win32" ? "python" : "python3", [scriptPath], { timeout: 60000 });
      } catch {
        return null;
      }
    }
    return tryLoadMorningPaperFromDisk();
  }

  async function saveEditionHtml({ title = "The Morning Hermes", html = "", source = "curated", sessionId = "" } = {}) {
    const content = String(html || "").trim();
    if (!content) throw new Error("Empty newspaper HTML");
    const now = new Date().toISOString();
    const id = state.activeEdition?.date === now.slice(0, 10)
      ? state.activeEdition.id
      : `ed-${now.slice(0, 10)}-${crypto.randomBytes(2).toString("hex")}`;
    const edPath = path.join(dir, `${id}.html`);
    await writeAtomic(edPath, content);
    await writeAtomic(currentHtmlFile, content);

    const entry = {
      id,
      date: now.slice(0, 10),
      title: String(title || "The Morning Hermes").slice(0, 80),
      source,
      revision: sha256(content),
      sessionId: sessionId || state.activeEdition?.sessionId || `news-${id}`,
      updatedAt: now
    };
    state.activeEdition = entry;
    state.editions = [entry, ...state.editions.filter(e => e.id !== id)].slice(0, 14);
    await persist();
    return { edition: entry, html: content, ...snapshot() };
  }

  async function getCurrentHtml() {
    await ensureReady();
    try {
      return await fs.readFile(currentHtmlFile, "utf8");
    } catch {
      return renderBroadsheetHtml({ sections: [] });
    }
  }

  async function setTopics(topics) {
    await ensureReady();
    const cleaned = (Array.isArray(topics) ? topics : String(topics || "").split(/[,\n]+/))
      .map(s => String(s || "").trim())
      .filter(Boolean)
      .slice(0, 12);
    if (cleaned.length > 0) {
      state.topics = cleaned;
      await persist();
    }
    return snapshot();
  }

  async function refreshEdition({ useLocalScript = true } = {}) {
    await ensureReady();
    // 1. If Jeff's existing morning_paper.py is installed (e.g. on Shatner), run it first!
    if (useLocalScript) {
      const fromScript = await runExistingMorningPaperScript();
      if (fromScript && fromScript.html) {
        return saveEditionHtml({
          title: fromScript.title,
          html: fromScript.html,
          source: "morning_paper.py"
        });
      }
    }
    // 2. Otherwise compile a live curated broadsheet from the user's configured topics via RSS
    const sections = [];
    for (const topic of state.topics) {
      const headlines = await fetchRssHeadlines(topic, 4);
      sections.push({
        title: topic,
        byline: "curated wire desk",
        items: headlines
      });
    }
    const html = renderBroadsheetHtml({
      masthead: "THE MORNING HERMES",
      editionLabel: "Curated Executive Broadsheet",
      sections
    });
    return saveEditionHtml({
      title: `The Morning Hermes (${new Date().toISOString().slice(0, 10)})`,
      html,
      source: "curated-rss"
    });
  }

  async function setSessionId(sessionId) {
    await ensureReady();
    if (state.activeEdition) {
      state.activeEdition.sessionId = String(sessionId || "");
      await persist();
    }
    return snapshot();
  }

  return {
    init,
    snapshot,
    getCurrentHtml,
    saveEditionHtml,
    setTopics,
    refreshEdition,
    setSessionId
  };
}
