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
  masthead = "The Morning Hermes",
  editionLabel = "Late Executive Edition",
  dateLabel = "",
  leadStory = null,
  sections = [],
  priorities = [],
  editorialNote = ""
} = {}) {
  const todayStr = dateLabel || new Date().toLocaleDateString("en-US", {
    weekday: "long",
    year: "numeric",
    month: "long",
    day: "numeric"
  });
  const volNum = Math.max(1, Math.floor((Date.now() - Date.UTC(2026, 0, 1)) / 86400000));

  // Build NYT-style lead story (either explicit leadStory or promoted from first section)
  let lead = leadStory;
  let bodySections = [...sections];
  if (!lead && bodySections.length > 0) {
    const first = bodySections[0];
    const items = first.items || [];
    const firstHeadline = typeof items[0] === "string" ? items[0] : (items[0]?.headline || first.title);
    const firstSource = typeof items[0] === "object" && items[0]?.source ? items[0].source : (first.byline || "Hermes Wire Desk");
    const restSummaries = items.slice(1).map(it => (typeof it === "string" ? it : `${it.headline}${it.source ? ` (${it.source})` : ""}`));
    lead = {
      kicker: first.title,
      headline: firstHeadline,
      deck: editorialNote || "Curated executive intelligence, live desk dispatches, and firm priorities compiled for ink annotation.",
      byline: `By ${firstSource}`,
      paragraphs: restSummaries.length
        ? [
            `Dispatches from the ${first.title} desk lead today's edition. ${restSummaries[0]}.`,
            restSummaries.slice(1).join(" · ") || "Circle any passage or write in the margin to direct Hermes to investigate, verify, or draft a follow-up."
          ]
        : [
            "Tap Refresh to compile today's full NYT-style front page with live curated stories and firm dispatches, or write directly on this broadsheet to direct Hermes."
          ]
    };
    bodySections = bodySections.slice(1);
  }

  const leadHtml = lead
    ? `<section class="lead-story">
        ${lead.kicker ? `<div class="kicker">${escapeHtml(lead.kicker)}</div>` : ""}
        <h2 class="lead-headline">${escapeHtml(lead.headline)}</h2>
        ${lead.deck ? `<p class="lead-deck">${escapeHtml(lead.deck)}</p>` : ""}
        <div class="byline">${escapeHtml(lead.byline || "By THE HERMES DESK")}</div>
        <div class="lead-cols">
          ${(lead.paragraphs || []).map((p, idx) => {
            const s = String(p || "");
            if (idx === 0 && s.length > 1) {
              return `<p><span class="dc">${escapeHtml(s[0])}</span>${escapeHtml(s.slice(1))}</p>`;
            }
            return `<p>${escapeHtml(s)}</p>`;
          }).join("")}
        </div>
      </section>`
    : "";

  const sectionHtml = bodySections.map(sec => {
    const items = (sec.items || []);
    const articleBody = items.length
      ? items.map((it, idx) => {
          const text = typeof it === "string" ? it : it.headline;
          const summary = typeof it === "object" && it.summary ? it.summary : "";
          const src = typeof it === "object" && it.source ? it.source : "";
          if (idx === 0 && summary) {
            return `<h3 class="art-head">${escapeHtml(text)}</h3>
                    <div class="byline">${escapeHtml(src || sec.byline || "Wire Desk")}</div>
                    <p class="art-body">${escapeHtml(summary)}</p>`;
          }
          return `<div class="wire-item"><strong>${escapeHtml(text)}</strong>${summary ? ` — ${escapeHtml(summary)}` : ""}${src ? ` <span class="src">(${escapeHtml(src)})</span>` : ""}</div>`;
        }).join("")
      : `<p class="art-body"><em>Desk quiet — tap Refresh or Ask AI to pull today's dispatches.</em></p>`;
    return `<article class="col-art"><div class="sec-kicker">${escapeHtml(sec.title)}</div>${articleBody}</article>`;
  }).join("");

  const prioItems = (priorities && priorities.length
    ? priorities
    : ["Review active firm & client engagements", "Verify pending deliverables & filings", "Follow up on marked Morning Brief items"]
  ).map(p => `<li><span class="chk">&#9744;</span> ${escapeHtml(p)}</li>`).join("");

  return `<!doctype html><html lang="en"><head><meta charset="utf-8"><title>${escapeHtml(masthead)}</title><style>
* { box-sizing: border-box; }
body { margin: 0; padding: 26px 34px 28px; background: #fff; color: #111; font-family: Georgia, "Times New Roman", "Liberation Serif", serif; }
.masthead-wrap { display: flex; align-items: center; justify-content: space-between; gap: 16px; border-top: 3px solid #111; padding: 10px 0 8px; }
.ear { width: 175px; border: 1.5px solid #111; padding: 6px 8px; text-align: center; font-size: 11px; line-height: 1.3; font-style: italic; }
.masthead-title { flex: 1; text-align: center; }
.masthead-title h1 { margin: 0; font-size: 52px; font-weight: 700; letter-spacing: 2px; line-height: 1.02; font-family: "Times New Roman", Georgia, serif; }
.dateline { display: flex; justify-content: space-between; align-items: center; border-top: 1.5px solid #111; border-bottom: 4px double #111; padding: 6px 2px; margin-bottom: 16px; font-size: 11.5px; letter-spacing: 1px; text-transform: uppercase; font-family: Georgia, serif; }
.front-grid { display: flex; gap: 22px; align-items: flex-start; }
.main-well { flex: 2.3; border-right: 1px solid #333; padding-right: 22px; }
.side-rail { flex: 1; }
.kicker, .sec-kicker { font-family: "Helvetica Neue", Arial, sans-serif; font-size: 10.5px; font-weight: 700; letter-spacing: 1.8px; text-transform: uppercase; color: #222; border-top: 2px solid #111; padding-top: 5px; margin-bottom: 4px; }
.lead-story { border-bottom: 2px solid #111; padding-bottom: 14px; margin-bottom: 16px; }
.lead-headline { margin: 2px 0 8px; font-size: 34px; line-height: 1.08; font-weight: 700; letter-spacing: -0.4px; }
.lead-deck { margin: 0 0 8px; font-size: 16px; line-height: 1.32; font-style: italic; color: #222; }
.byline { font-family: "Helvetica Neue", Arial, sans-serif; font-size: 10.5px; font-weight: 700; letter-spacing: 1px; text-transform: uppercase; color: #444; margin-bottom: 9px; }
.lead-cols { column-count: 2; column-gap: 20px; column-rule: 1.5px solid #555; }
.lead-cols p, .art-body { margin: 0 0 9px; font-size: 15px; line-height: 1.44; text-align: justify; color: #000; }
.dc { font-size: 34px; line-height: 0.9; font-weight: 700; padding-right: 3px; font-family: "Times New Roman", Georgia, serif; }
.sub-cols { column-count: 2; column-gap: 20px; column-rule: 1.5px solid #444; }
.col-art { break-inside: avoid; margin-bottom: 16px; }
.art-head { margin: 2px 0 4px; font-size: 20px; line-height: 1.18; font-weight: 700; color: #000; }
.wire-item { font-size: 14.5px; line-height: 1.38; margin-bottom: 8px; padding-bottom: 6px; border-bottom: 1.5px dotted #555; }
.src { font-size: 12px; color: #222; font-style: italic; }
.brief-box { border: 2.5px solid #000; padding: 12px 14px; margin-bottom: 16px; background: #f2f2f2; }
.brief-box h3 { margin: 0 0 8px; font-family: "Helvetica Neue", Arial, sans-serif; font-size: 13px; letter-spacing: 1.6px; text-transform: uppercase; border-bottom: 2px solid #000; padding-bottom: 5px; }
.brief-box ul { list-style: none; margin: 0; padding: 0; }
.brief-box li { font-size: 14.5px; line-height: 1.4; margin-bottom: 7px; }
.chk { font-size: 16px; margin-right: 4px; }
.margin-notes { border-top: 2.5px solid #000; padding-top: 8px; }
.margin-notes h4 { margin: 0 0 8px; font-family: "Helvetica Neue", Arial, sans-serif; font-size: 12px; letter-spacing: 1.5px; text-transform: uppercase; }
.rule-line { height: 28px; border-bottom: 1.5px solid #555; }
</style></head><body>
<div class="masthead-wrap">
  <div class="ear">&ldquo;All the Briefs<br>That&rsquo;s Fit to Ink&rdquo;</div>
  <div class="masthead-title"><h1>${escapeHtml(masthead)}</h1></div>
  <div class="ear">${escapeHtml(editionLabel)}<br>Bearden &amp; Onyx Desk</div>
</div>
<div class="dateline">
  <span>VOL. I . . . No. ${volNum}</span>
  <span>${escapeHtml(todayStr)}</span>
  <span>INK-INTERACTIVE EDITION</span>
</div>
<div class="front-grid">
  <div class="main-well">
    ${leadHtml}
    <div class="sub-cols">${sectionHtml}</div>
  </div>
  <aside class="side-rail">
    <div class="brief-box">
      <h3>Executive Priorities</h3>
      <ul>${prioItems}</ul>
    </div>
    <div class="margin-notes">
      <h4>Margin Notes &amp; Directives</h4>
      <div class="rule-line"></div>
      <div class="rule-line"></div>
      <div class="rule-line"></div>
      <div class="rule-line"></div>
      <div class="rule-line"></div>
    </div>
  </aside>
</div>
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
