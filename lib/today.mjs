// Today snapshot for the e-ink home and sleep screens.
//
// The device asks for this on every wake, so the read path never waits on a
// model: it returns the last saved snapshot at once and starts a refresh in
// the background when the snapshot is old or from another day.
import fs from "node:fs";
import path from "node:path";

const STALE_AFTER_MS = 3 * 60 * 60 * 1000;
const OVERNIGHT_START_HOUR = 18;

export function localDateKey(d) {
  const y = d.getFullYear();
  const m = String(d.getMonth() + 1).padStart(2, "0");
  const day = String(d.getDate()).padStart(2, "0");
  return `${y}-${m}-${day}`;
}

function longDate(d) {
  return d.toLocaleDateString("en-US", { weekday: "long", month: "long", day: "numeric" });
}

function cleanStr(value, max) {
  return String(value ?? "").replace(/\s+/g, " ").trim().slice(0, max);
}

function cleanList(value, maxItems, maxLen) {
  if (!Array.isArray(value)) return [];
  return value.map(v => cleanStr(v, maxLen)).filter(Boolean).slice(0, maxItems);
}

function cleanEvents(value, maxItems) {
  if (!Array.isArray(value)) return [];
  const out = [];
  for (const item of value) {
    if (out.length >= maxItems) break;
    if (typeof item === "string") {
      const title = cleanStr(item, 90);
      if (title) out.push({ time: "", title });
      continue;
    }
    const title = cleanStr(item?.title ?? item?.what ?? item?.summary, 90);
    if (!title) continue;
    out.push({ time: cleanStr(item?.time ?? item?.start, 12), title });
  }
  return out;
}

// Models wrap JSON in prose or code fences; take the outermost object.
export function parseAgendaJson(raw) {
  const text = String(raw || "");
  const start = text.indexOf("{");
  const end = text.lastIndexOf("}");
  if (start < 0 || end <= start) return null;
  let parsed;
  try {
    parsed = JSON.parse(text.slice(start, end + 1));
  } catch {
    return null;
  }
  if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) return null;
  return {
    summary: cleanStr(parsed.summary, 280),
    events: cleanEvents(parsed.events, 8),
    priorities: cleanList(parsed.priorities, 6, 110),
    waiting: cleanList(parsed.waiting, 5, 110),
    tomorrow: cleanEvents(parsed.tomorrow, 6)
  };
}

// Threads that moved since yesterday evening: what the agents did while the
// tablet was asleep.
export function buildOvernight(sessions, now) {
  const since = new Date(now);
  since.setDate(since.getDate() - 1);
  since.setHours(OVERNIGHT_START_HOUR, 0, 0, 0);
  const rows = [];
  for (const s of Array.isArray(sessions) ? sessions : []) {
    const at = new Date(s?.updatedAt || 0);
    if (Number.isNaN(at.getTime()) || at < since || at > now) continue;
    rows.push({
      at,
      title: cleanStr(s?.title || "Untitled thread", 70),
      messages: Array.isArray(s?.messages) ? s.messages.length : 0
    });
  }
  rows.sort((a, b) => b.at - a.at);
  return rows.slice(0, 5).map(r => ({
    title: r.title,
    time: r.at.toLocaleTimeString("en-US", { hour: "numeric", minute: "2-digit" }),
    messages: r.messages
  }));
}

function buildPrompt(now, deadlines) {
  const tomorrow = new Date(now);
  tomorrow.setDate(tomorrow.getDate() + 1);
  return [
    "[E-ink tablet Today page]",
    `Today: ${longDate(now)}. Tomorrow: ${longDate(tomorrow)}.`,
    deadlines.length ? `Upcoming deadlines: ${deadlines.map(d => `${d.what} (${d.days}d)`).join("; ")}` : "",
    "Use your tools (calendar, recent email, tasks) and return ONE JSON object:",
    '{"summary":"one or two plain sentences on what matters today",',
    ' "events":[{"time":"9:30 AM","title":"calendar event today"}],',
    ' "priorities":["up to 5 concrete things to do today"],',
    ' "waiting":["up to 4 things waiting on the owner: replies owed, approvals, decisions"],',
    ' "tomorrow":[{"time":"10:00 AM","title":"calendar event tomorrow"}]}',
    "Use empty arrays when there is nothing. Never invent events. Return ONLY the JSON."
  ].filter(Boolean).join("\n");
}

const EMPTY_AGENDA = { summary: "", events: [], priorities: [], waiting: [], tomorrow: [] };

export function createTodayStore({
  dataDir,
  fetchWeather = async () => [],
  loadDeadlines = async () => [],
  askAgent = async () => "",
  listSessions = () => [],
  listReviews = () => ({ items: [], unread: 0 }),
  now = () => new Date()
} = {}) {
  const file = path.join(dataDir, "today.json");
  let state = { date: "", generatedAt: "", agentOk: false, agentNote: "", weather: [], deadlines: [], ...EMPTY_AGENDA };
  try {
    const saved = JSON.parse(fs.readFileSync(file, "utf8"));
    if (saved && typeof saved === "object") state = { ...state, ...saved };
  } catch {
    /* first run */
  }
  let inflight = null;
  let lastAgentHost = "";

  function isStale() {
    const t = now();
    if (state.date !== localDateKey(t)) return true;
    const age = t.getTime() - new Date(state.generatedAt || 0).getTime();
    return !(age >= 0 && age < STALE_AFTER_MS);
  }

  function snapshot() {
    const t = now();
    const sameDay = state.date === localDateKey(t);
    const tomorrow = new Date(t);
    tomorrow.setDate(tomorrow.getDate() + 1);
    // Yesterday's agenda must not be shown as today's.
    const agenda = sameDay ? state : EMPTY_AGENDA;
    return {
      ok: true,
      date: localDateKey(t),
      dateLabel: longDate(t),
      tomorrowLabel: longDate(tomorrow),
      generatedAt: sameDay ? state.generatedAt : "",
      stale: isStale(),
      refreshing: Boolean(inflight),
      agentOk: sameDay && Boolean(state.agentOk),
      agentNote: sameDay ? String(state.agentNote || "") : "",
      weather: sameDay ? state.weather : [],
      deadlines: sameDay ? state.deadlines : [],
      summary: agenda.summary,
      events: agenda.events,
      priorities: agenda.priorities,
      waiting: agenda.waiting,
      tomorrow: agenda.tomorrow,
      overnight: buildOvernight(listSessions(), t),
      // Pages agents built that still wait for the owner, newest first.
      reviews: (listReviews().items || []).filter(r => r.state !== "answered").slice(0, 6),
      reviewUnread: Number(listReviews().unread) || 0
    };
  }

  async function runRefresh(agentHost) {
    const t = now();
    const [weather, deadlines] = await Promise.all([
      fetchWeather().catch(() => []),
      loadDeadlines().catch(() => [])
    ]);
    let agenda = null;
    let agentNote = "";
    try {
      const reply = await askAgent({ prompt: buildPrompt(t, deadlines), agentHost, dateKey: localDateKey(t) });
      agenda = parseAgendaJson(reply);
      if (!agenda) agentNote = `reply was not JSON: ${cleanStr(reply, 160) || "(empty)"}`;
    } catch (error) {
      agentNote = `agent call failed: ${cleanStr(error?.message, 160)}`;
    }
    const sameDay = state.date === localDateKey(t);
    // A failed model call keeps today's last good agenda instead of blanking the page.
    const kept = sameDay ? {
      summary: state.summary, events: state.events, priorities: state.priorities,
      waiting: state.waiting, tomorrow: state.tomorrow
    } : EMPTY_AGENDA;
    state = {
      date: localDateKey(t),
      generatedAt: t.toISOString(),
      agentOk: Boolean(agenda) || (sameDay && Boolean(state.agentOk)),
      agentNote,
      weather: Array.isArray(weather) ? weather.slice(0, 3).map(w => ({
        name: cleanStr(w?.name, 24), temp: cleanStr(w?.temp, 12), short: cleanStr(w?.short, 40)
      })) : [],
      deadlines: Array.isArray(deadlines) ? deadlines.slice(0, 4).map(d => ({
        what: cleanStr(d?.what, 80), days: Number(d?.days) || 0
      })) : [],
      ...(agenda || kept)
    };
    try {
      fs.mkdirSync(dataDir, { recursive: true });
      const tmp = `${file}.${process.pid}.tmp`;
      fs.writeFileSync(tmp, JSON.stringify(state, null, 2));
      fs.renameSync(tmp, file);
    } catch {
      /* the in-memory snapshot still serves */
    }
    return snapshot();
  }

  function refresh({ agentHost = "" } = {}) {
    if (agentHost) lastAgentHost = agentHost;
    if (!inflight) {
      inflight = runRefresh(lastAgentHost).finally(() => {
        inflight = null;
      });
    }
    return inflight;
  }

  function refreshIfStale({ agentHost = "" } = {}) {
    if (agentHost) lastAgentHost = agentHost;
    if (!isStale() || inflight) return false;
    refresh().catch(() => {});
    return true;
  }

  return { snapshot, refresh, refreshIfStale, isStale };
}
