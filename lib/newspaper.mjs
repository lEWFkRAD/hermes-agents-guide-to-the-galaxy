import crypto from "node:crypto";
import { execFile } from "node:child_process";
import fsSync from "node:fs";
import fs from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";

const execFileAsync = promisify(execFile);
const LIB_DIR = path.dirname(fileURLToPath(import.meta.url));
let cachedMastheadDataUri = null;

export function getBlackletterMastheadDataUri(hermesHome = "") {
  if (cachedMastheadDataUri !== null) return cachedMastheadDataUri;
  const candidates = [
    path.resolve(LIB_DIR, "..", "assets", "masthead.png"),
    hermesHome ? path.join(hermesHome, "scripts", "assets", "masthead.png") : ""
  ].filter(Boolean);
  for (const p of candidates) {
    try {
      const buf = fsSync.readFileSync(p);
      if (buf && buf.length > 64) {
        cachedMastheadDataUri = `data:image/png;base64,${buf.toString("base64")}`;
        return cachedMastheadDataUri;
      }
    } catch {
      /* try next candidate */
    }
  }
  cachedMastheadDataUri = "";
  return "";
}

export function injectBlackletterMasthead(html, hermesHome = "") {
  const src = String(html || "");
  if (!src || src.includes("mastimg")) return src;
  const uri = getBlackletterMastheadDataUri(hermesHome);
  if (!uri) return src;
  const imgTag = `<img class="mastimg" alt="The Hermes Morning Edition" src="${uri}" style="display:block;width:100%;max-width:620px;height:auto;margin:0 auto;">`;
  return src.replace(
    /<h1(\b[^>]*)>[\s\S]*?(?:Morning\s+Hermes|Hermes\s+Morning\s+Edition|Morning\s+Newspaper)[\s\S]*?<\/h1>/i,
    `<h1$1>${imgTag}</h1>`
  );
}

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
  masthead = "The Hermes Morning Edition",
  editionLabel = "All the local news that fits in VRAM",
  dateLabel = "",
  leadStory = null,
  sections = [],
  priorities = [],
  editorialNote = "",
  hermesHome = ""
} = {}) {
  const todayStr = dateLabel || new Date().toLocaleDateString("en-US", {
    weekday: "long",
    year: "numeric",
    month: "long",
    day: "numeric"
  });
  const volNum = Math.max(1, Math.floor((Date.now() - Date.UTC(2026, 0, 1)) / 86400000));
  const mastheadUri = getBlackletterMastheadDataUri(hermesHome);
  const mastheadInner = mastheadUri
    ? `<h1><img class="mastimg" alt="${escapeHtml(masthead)}" src="${mastheadUri}"></h1>`
    : `<h1>${escapeHtml(masthead)}</h1>`;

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
html, body { margin: 0; background: #fff; color: #000; }
body { font-family: Georgia, "Times New Roman", "Liberation Serif", serif; font-size: 16px; line-height: 1.4; }
.paper { max-width: 930px; margin: 0 auto; padding: 22px 28px 30px; }
.nameplate { display: table; width: 100%; border-bottom: 1.5px solid #000; padding-bottom: 8px; }
.nameplate > div { display: table-cell; vertical-align: middle; }
.ear { width: 146px; border: 1.5px solid #000; padding: 6px 8px; font: 11px/1.3 Arial, sans-serif; letter-spacing: .08em; text-align: center; text-transform: uppercase; }
.ear b { font-size: 14px; letter-spacing: .02em; }
.title { text-align: center; padding: 0 12px; }
.title h1 { margin: 0; font-family: "Old English Text MT", "Times New Roman", Georgia, serif; font-weight: 400; font-size: 46px; line-height: 1.05; }
.mastimg { display: block; width: 100%; max-width: 580px; height: auto; margin: 0 auto; }
.title .motto { font: italic 13px Georgia, serif; margin-top: 4px; color: #111; }
.edition { border-bottom: 4px double #000; padding: 5px 0; font: 700 11px Arial, sans-serif; letter-spacing: .12em; text-transform: uppercase; display: table; width: 100%; margin-bottom: 12px; }
.edition span { display: table-cell; }
.edition span:nth-child(2) { text-align: center; }
.edition span:nth-child(3) { text-align: right; }
.lead-story { border-bottom: 2px solid #000; padding: 4px 0 14px; margin-bottom: 14px; }
.kicker, .sec-kicker { font: 700 11.5px Arial, sans-serif; letter-spacing: .16em; text-transform: uppercase; color: #000; border-top: 2px solid #000; border-bottom: 1.5px solid #000; padding: 3px 0; margin-bottom: 7px; }
.lead-story .kicker { border: 0; text-align: center; margin-bottom: 3px; }
.lead-headline { margin: 2px 0 6px; font-size: 34px; line-height: 1.06; font-weight: 700; letter-spacing: -0.01em; text-align: center; }
.lead-deck { margin: 0 auto 8px; max-width: 760px; font-size: 16.5px; line-height: 1.32; font-style: italic; text-align: center; color: #111; }
.byline { font: 700 10.5px Arial, sans-serif; letter-spacing: .12em; text-transform: uppercase; color: #222; margin-bottom: 8px; }
.lead-story .byline { text-align: center; }
.front-grid { display: table; width: 100%; table-layout: fixed; }
.main-well { display: table-cell; width: 67%; vertical-align: top; padding-right: 20px; border-right: 1.5px solid #000; }
.side-rail { display: table-cell; width: 33%; vertical-align: top; padding-left: 18px; }
.lead-cols { column-count: 2; column-gap: 18px; column-rule: 1px solid #000; }
.lead-cols p, .art-body { margin: 0 0 8px; font-size: 15px; line-height: 1.42; text-align: justify; color: #000; }
.dc { font-size: 34px; line-height: 0.9; font-weight: 700; padding-right: 3px; font-family: "Times New Roman", Georgia, serif; }
.sub-cols { column-count: 2; column-gap: 18px; column-rule: 1px solid #000; }
.col-art { break-inside: avoid; margin-bottom: 14px; }
.art-head { margin: 2px 0 4px; font-size: 18px; line-height: 1.16; font-weight: 700; color: #000; }
.wire-item { font-size: 14.5px; line-height: 1.36; margin-bottom: 8px; padding-bottom: 7px; border-bottom: 1px dotted #000; }
.src { font-size: 11.5px; color: #222; font-style: italic; }
.box { border: 2px solid #000; margin-bottom: 14px; }
.box > .hd { background: #000; color: #fff; font: 700 12px Arial, sans-serif; letter-spacing: .16em; text-transform: uppercase; padding: 5px 9px; }
.box > .bd { padding: 8px 10px 10px; }
.box ul { list-style: none; margin: 0; padding: 0; }
.box li { font: 13.5px/1.38 Arial, sans-serif; margin-bottom: 7px; padding-bottom: 6px; border-bottom: 1px dotted #000; }
.box li:last-child { border-bottom: 0; margin-bottom: 0; padding-bottom: 0; }
.chk { font-size: 15px; margin-right: 4px; }
.rule-line { height: 28px; border-bottom: 1.5px solid #444; }
.footer { border-top: 4px double #000; margin-top: 16px; padding-top: 6px; text-align: center; font: 700 11px Arial, sans-serif; letter-spacing: .1em; text-transform: uppercase; }
</style></head><body><main class="paper">
<header class="nameplate">
  <div class="ear">HERMES OS<br><b>INK EDITION</b></div>
  <div class="title">${mastheadInner}<div class="motto">${escapeHtml(editionLabel)}</div></div>
  <div class="ear">SYSTEMS<br><b>ALL CLEAR</b></div>
</header>
<div class="edition">
  <span>Vol. I &middot; No. ${volNum}</span>
  <span>${escapeHtml(todayStr)}</span>
  <span>Price: 0 tokens</span>
</div>
${leadHtml}
<div class="front-grid">
  <div class="main-well">
    <div class="sub-cols">${sectionHtml}</div>
  </div>
  <aside class="side-rail">
    <div class="box">
      <div class="hd">Executive Priorities</div>
      <div class="bd"><ul>${prioItems}</ul></div>
    </div>
    <div class="box">
      <div class="hd">Margin Notes &amp; Ink</div>
      <div class="bd">
        <div class="rule-line"></div>
        <div class="rule-line"></div>
        <div class="rule-line"></div>
        <div class="rule-line"></div>
        <div class="rule-line"></div>
      </div>
    </div>
  </aside>
</div>
<footer class="footer">The Hermes Morning Edition &middot; Circle any story or write in the margins to direct Hermes</footer>
</main></body></html>`;
}

export async function fetchLocalWeather({
  lat = process.env.DIARY_WEATHER_LAT || "",
  lon = process.env.DIARY_WEATHER_LON || ""
} = {}) {
  const latStr = String(lat).trim();
  const lonStr = String(lon).trim();
  if (!/^-?\d+(?:\.\d+)?$/.test(latStr) || !/^-?\d+(?:\.\d+)?$/.test(lonStr)) {
    return [];
  }
  const ctl = new AbortController();
  const timer = setTimeout(() => ctl.abort(), 7000);
  try {
    const hdr = { "user-agent": "hermes-executive-agenda (local)" };
    const ptsRes = await fetch(`https://api.weather.gov/points/${latStr},${lonStr}`, { headers: hdr, signal: ctl.signal });
    if (!ptsRes.ok) return [];
    const pts = await ptsRes.json();
    const fcUrl = pts?.properties?.forecast;
    if (!fcUrl) return [];
    const fcRes = await fetch(fcUrl, { headers: hdr, signal: ctl.signal });
    if (!fcRes.ok) return [];
    const fc = await fcRes.json();
    return (fc?.properties?.periods || []).slice(0, 3).map(p => ({
      name: String(p.name || ""),
      temp: `${p.temperature ?? ""}°${p.temperatureUnit || "F"}`,
      short: String(p.shortForecast || "")
    }));
  } catch {
    return [];
  } finally {
    clearTimeout(timer);
  }
}

export async function loadUpcomingDeadlines(hermesHome = "") {
  const candidates = [
    hermesHome ? path.join(hermesHome, "scripts", "assets", "deadlines.json") : "",
    path.join(os.homedir(), "AppData", "Local", "hermes", "scripts", "assets", "deadlines.json"),
    path.join(os.homedir(), ".hermes", "scripts", "assets", "deadlines.json")
  ].filter(Boolean);
  const today = new Date();
  today.setHours(0, 0, 0, 0);
  for (const p of candidates) {
    try {
      const parsed = JSON.parse(await fs.readFile(p, "utf8"));
      const rows = [];
      for (const d of parsed?.deadlines || []) {
        const dt = new Date(`${d.date}T00:00:00`);
        if (Number.isNaN(dt.getTime())) continue;
        const days = Math.round((dt.getTime() - today.getTime()) / 86400000);
        if (days >= 0) {
          rows.push({ days, date: d.date, what: String(d.what || "") });
        }
      }
      if (rows.length > 0) return rows.sort((a, b) => a.days - b.days).slice(0, 5);
    } catch {
      /* try next */
    }
  }
  return [];
}

export function renderExecutiveDailyAgendaHtml({
  dateLabel = "",
  weather = [],
  deadlines = [],
  priorities = [],
  focusBlocks = [],
  briefSummary = ""
} = {}) {
  const todayStr = dateLabel || new Date().toLocaleDateString("en-US", {
    weekday: "long",
    year: "numeric",
    month: "long",
    day: "numeric"
  });
  const cityLabel = String(process.env.DIARY_WEATHER_CITY || "Local Forecast").trim();
  const weatherHtml = weather.length
    ? weather.map(w => `<div class="w-pill"><b>${escapeHtml(w.name)}</b> <span>${escapeHtml(w.temp)}</span> · ${escapeHtml(w.short)}</div>`).join("")
    : `<div class="w-pill"><b>${escapeHtml(cityLabel)}</b> · Set DIARY_WEATHER_LAT/LON and tap Refresh</div>`;
  const prioList = (priorities.length ? priorities : [
    "Review urgent client & firm emails / approvals",
    "Verify key filings & upcoming tax deadlines",
    "Check active workpapers & partner follow-ups",
    "Review team blockers & daily delegations"
  ]).map(p => `<li class="task"><span class="box">&#9744;</span><span class="txt">${escapeHtml(p)}</span></li>`).join("");
  const deadlineRows = deadlines.length
    ? deadlines.map(d => `<tr><td class="dl-what">${escapeHtml(d.what)}<br><small>${escapeHtml(d.date)}</small></td><td class="dl-days">${d.days === 0 ? "TODAY" : `${d.days}d`}</td></tr>`).join("")
    : `<tr><td class="dl-what">No upcoming deadlines loaded</td><td class="dl-days">—</td></tr>`;
  const focusHtml = (focusBlocks.length ? focusBlocks : [
    { label: "MORNING FOCUS (8:00 – 12:00)", lines: 4 },
    { label: "AFTERNOON & FOLLOW-UPS (1:00 – 5:00)", lines: 4 }
  ]).map(blk => `<div class="card"><div class="card-hd">${escapeHtml(blk.label)}</div><div class="card-bd">${
    Array.isArray(blk.items) && blk.items.length
      ? `<ul>${blk.items.map(it => `<li>&#9744; ${escapeHtml(it)}</li>`).join("")}</ul>`
      : Array.from({ length: blk.lines || 4 }, () => `<div class="rule"></div>`).join("")
  }</div></div>`).join("");

  return `<!doctype html><html lang="en"><head><meta charset="utf-8"><title>Executive Daily Agenda - ${escapeHtml(todayStr)}</title><style>
* { box-sizing: border-box; }
html, body { margin: 0; background: #fff; color: #000; }
body { font-family: "Helvetica Neue", Arial, sans-serif; font-size: 16px; line-height: 1.4; }
.sheet { max-width: 930px; margin: 0 auto; padding: 24px 28px 28px; }
.banner { background: #000; color: #fff; padding: 18px 22px; display: table; width: 100%; border-radius: 4px; }
.banner > div { display: table-cell; vertical-align: middle; }
.banner h1 { margin: 0; font-size: 32px; letter-spacing: 2.2px; text-transform: uppercase; font-weight: 800; }
.banner .sub { font-size: 14px; letter-spacing: 1px; margin-top: 4px; color: #eee; }
.banner .right { text-align: right; font-size: 13px; font-weight: 700; letter-spacing: 1px; text-transform: uppercase; }
.weather-bar { display: table; width: 100%; border: 2px solid #000; border-top: 0; background: #f2f2f2; margin-bottom: 16px; }
.w-pill { display: table-cell; padding: 8px 12px; font-size: 13.5px; border-right: 1.5px solid #000; }
.w-pill:last-child { border-right: 0; }
.w-pill span { font-weight: 800; font-size: 15px; }
.summary { border-left: 4px solid #000; padding: 8px 14px; background: #f6f6f6; margin-bottom: 16px; font-family: Georgia, serif; font-size: 15.5px; }
.cols { display: table; width: 100%; table-layout: fixed; margin-bottom: 16px; }
.col-l { display: table-cell; width: 60%; vertical-align: top; padding-right: 16px; }
.col-r { display: table-cell; width: 40%; vertical-align: top; }
.card { border: 2.5px solid #000; margin-bottom: 14px; }
.card-hd { background: #000; color: #fff; font-size: 12.5px; font-weight: 800; letter-spacing: 1.8px; text-transform: uppercase; padding: 6px 12px; }
.card-bd { padding: 10px 14px; }
ul.tasks { list-style: none; margin: 0; padding: 0; }
li.task { display: table; width: 100%; padding: 8px 0; border-bottom: 1.5px dotted #444; font-size: 16px; font-weight: 600; }
li.task:last-child { border-bottom: 0; }
li.task .box { display: table-cell; width: 28px; font-size: 20px; vertical-align: top; }
li.task .txt { display: table-cell; vertical-align: middle; }
table.dl { width: 100%; border-collapse: collapse; font-size: 14px; }
table.dl td { padding: 7px 4px; border-bottom: 1.5px dotted #444; vertical-align: top; }
table.dl tr:last-child td { border-bottom: 0; }
.dl-what { font-weight: 600; }
.dl-what small { font-weight: 400; color: #333; font-size: 12px; }
.dl-days { text-align: right; font-weight: 800; white-space: nowrap; font-size: 15px; }
.focus-grid { display: table; width: 100%; table-layout: fixed; }
.focus-grid > .card { display: table-cell; width: 49%; vertical-align: top; }
.rule { height: 34px; border-bottom: 1.5px solid #555; }
.notes-hd { font-size: 13px; font-weight: 800; letter-spacing: 1.8px; text-transform: uppercase; border-bottom: 2.5px solid #000; padding-bottom: 4px; margin: 14px 0 4px; }
</style></head><body><main class="sheet">
<header class="banner">
  <div><h1>Executive Daily Agenda</h1><div class="sub">${escapeHtml(todayStr)}</div></div>
  <div class="right">CHECK OFF WITH PEN<br>TAP APPLY FOR AI ACTIONS</div>
</header>
<div class="weather-bar">${weatherHtml}</div>
${briefSummary ? `<div class="summary">${escapeHtml(briefSummary)}</div>` : ""}
<div class="cols">
  <div class="col-l">
    <div class="card">
      <div class="card-hd">Today&rsquo;s Priority Actions</div>
      <div class="card-bd"><ul class="tasks">${prioList}</ul></div>
    </div>
  </div>
  <div class="col-r">
    <div class="card">
      <div class="card-hd">Upcoming Firm Deadlines</div>
      <div class="card-bd"><table class="dl">${deadlineRows}</table></div>
    </div>
  </div>
</div>
<div class="cols">
  <div class="col-l">${focusHtml.split('</div></div>')[0]}</div></div></div>
  <div class="col-r">${focusHtml.split('</div></div>')[1] || ""}</div></div></div>
</div>
<div class="notes-hd">Quick Delegations &amp; Margin Notes (Circle &amp; Tap Apply)</div>
<div class="rule"></div>
<div class="rule"></div>
<div class="rule"></div>
<div class="rule"></div>
</main></body></html>`;
}

export function createNewspaperStore(dataDir, { hermesHome = "" } = {}) {
  const resolvedHermesHome = hermesHome
    || process.env.HERMES_HOME
    || (process.platform === "win32"
      ? path.join(os.homedir(), "AppData", "Local", "hermes")
      : path.join(os.homedir(), ".hermes"));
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
    // Check if an existing morning_paper.py edition already exists on disk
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
    // 1. Prefer a pre-rendered blackletter "The Hermes Morning Edition" if present on disk
    if (resolvedHermesHome) {
      const liveSource = path.join(resolvedHermesHome, "notebook", "data", "live-page-source.html");
      try {
        const html = await fs.readFile(liveSource, "utf8");
        if (html.includes("The Hermes Morning Edition") && html.includes("mastimg")) {
          const titleMatch = html.match(/<title>([^<]+)<\/title>/i);
          return {
            title: titleMatch ? titleMatch[1].trim() : "The Hermes Morning Edition",
            html,
            path: liveSource,
            source: "hermes-morning-edition"
          };
        }
      } catch {
        /* ignore missing live-page-source */
      }
    }
    // 2. Fallback: older morning_paper.py HTML output on Desktop/morning-paper
    const candidates = [
      path.join(os.homedir(), "Desktop", "morning-paper"),
      resolvedHermesHome ? path.join(resolvedHermesHome, "morning-paper") : ""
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
            return { title: `The Hermes Morning Edition (${datePart})`, html: injectBlackletterMasthead(html, resolvedHermesHome), path: full, source: "morning_paper.py" };
          }
        }
      } catch {
        /* ignore missing folder */
      }
    }
    return null;
  }

  async function runHermesMorningEditionScript() {
    if (!resolvedHermesHome) return null;
    const candidates = [
      path.join(resolvedHermesHome, "scripts", "publish_morning_report_to_kindle.py"),
      path.join(resolvedHermesHome, "scripts", "kindle-morning-check.py")
    ];
    let scriptPath = "";
    for (const c of candidates) {
      try {
        await fs.access(c);
        scriptPath = c;
        break;
      } catch {
        /* try next */
      }
    }
    if (!scriptPath) return null;
    const pyCode = [
      "import importlib.util, sys",
      "sys.stdout.reconfigure(encoding='utf-8')",
      "spec = importlib.util.spec_from_file_location('kme', sys.argv[1])",
      "mod = importlib.util.module_from_spec(spec)",
      "spec.loader.exec_module(mod)",
      "print(mod.build_page(mod.newest_report()))"
    ].join("; ");
    const pyBins = process.platform === "win32"
      ? ["python", path.join(resolvedHermesHome, "hermes-agent", "venv", "Scripts", "python.exe"), "py"]
      : ["python3", "python"];
    for (const py of pyBins) {
      try {
        const { stdout } = await execFileAsync(py, ["-c", pyCode, scriptPath], {
          timeout: 90000,
          maxBuffer: 16 * 1024 * 1024,
          windowsHide: true
        });
        const rendered = String(stdout || "").trim();
        if (rendered.includes("<html") && rendered.includes("Hermes Morning Edition")) {
          const titleMatch = rendered.match(/<title>([^<]+)<\/title>/i);
          return {
            title: titleMatch ? titleMatch[1].trim() : "The Hermes Morning Edition",
            html: rendered,
            source: "hermes-morning-edition"
          };
        }
      } catch {
        /* try next python binary */
      }
    }
    return null;
  }

  async function runExistingMorningPaperScript() {
    // 1. Primary: configured blackletter "The Hermes Morning Edition" generator if installed
    const blackletter = await runHermesMorningEditionScript();
    if (blackletter) return blackletter;

    // 2. Fallback: morning_paper.py if present
    if (!resolvedHermesHome) return null;
    const scriptPath = path.join(resolvedHermesHome, "scripts", "morning_paper.py");
    try {
      await fs.access(scriptPath);
    } catch {
      return null;
    }
    const py = process.platform === "win32"
      ? path.join(resolvedHermesHome, "hermes-agent", "venv", "Scripts", "python.exe")
      : "python3";
    try {
      await execFileAsync(py, [scriptPath], { timeout: 60000 });
    } catch {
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
    // 1. If a local blackletter Hermes Morning Edition script is installed, run it first
    if (useLocalScript) {
      const fromScript = await runExistingMorningPaperScript();
      if (fromScript && fromScript.html) {
        return saveEditionHtml({
          title: fromScript.title,
          html: fromScript.html,
          source: fromScript.source || "hermes-morning-edition"
        });
      }
    }
    // 2. Otherwise compile a live curated broadsheet with the exact same Gothic Blackletter masthead & printed style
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
      masthead: "The Hermes Morning Edition",
      editionLabel: "All the local news that fits in VRAM",
      sections,
      hermesHome: resolvedHermesHome
    });
    return saveEditionHtml({
      title: `The Hermes Morning Edition (${new Date().toISOString().slice(0, 10)})`,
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
