import assert from "node:assert/strict";
import fs from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import { buildOvernight, createTodayStore, localDateKey, parseAgendaJson } from "../lib/today.mjs";

const tmpDir = () => fs.mkdtemp(path.join(os.tmpdir(), "today-test-"));

test("parseAgendaJson takes JSON out of prose and bounds every field", () => {
  const raw = 'Sure! ```json\n{"summary":"  Close   the books. ","events":[{"time":"9:30 AM","title":"Partner call"},"Lunch"],'
    + '"priorities":["a","b","c","d","e","f","g"],"waiting":[42],"tomorrow":[{"start":"10 AM","what":"Review"}],"extra":1}\n```';
  const agenda = parseAgendaJson(raw);
  assert.equal(agenda.summary, "Close the books.");
  assert.deepEqual(agenda.events, [{ time: "9:30 AM", title: "Partner call" }, { time: "", title: "Lunch" }]);
  assert.equal(agenda.priorities.length, 6);
  assert.deepEqual(agenda.waiting, ["42"]);
  assert.deepEqual(agenda.tomorrow, [{ time: "10 AM", title: "Review" }]);
  assert.equal(parseAgendaJson("no json here"), null);
  assert.equal(parseAgendaJson("{broken"), null);
  assert.equal(parseAgendaJson("[1,2]"), null);
});

test("buildOvernight keeps threads since yesterday evening, newest first", () => {
  const now = new Date(2026, 11, 25, 7, 0, 0);
  const at = (d, h) => new Date(2026, 11, d, h, 0, 0).toISOString();
  const rows = buildOvernight([
    { title: "Old", updatedAt: at(24, 12), messages: [1] },
    { title: "Evening", updatedAt: at(24, 19), messages: [1, 2] },
    { title: "Dawn", updatedAt: at(25, 5), messages: [1, 2, 3] },
    { title: "Future", updatedAt: at(25, 9), messages: [] },
    { title: "Bad date", updatedAt: "nope" }
  ], now);
  assert.deepEqual(rows.map(r => r.title), ["Dawn", "Evening"]);
  assert.equal(rows[0].messages, 3);
});

test("snapshot answers at once, refreshes in the background, and survives a model failure", async () => {
  const dataDir = await tmpDir();
  let clock = new Date(2026, 11, 25, 6, 0, 0);
  let calls = 0;
  let reply = '{"summary":"Quiet day.","events":[{"time":"2 PM","title":"Dentist"}],"priorities":["Ship"],"waiting":[],"tomorrow":[]}';
  const make = () => createTodayStore({
    dataDir,
    fetchWeather: async () => [{ name: "Today", temp: "54F", short: "Sunny" }],
    askAgent: async ({ agentHost }) => {
      calls += 1;
      assert.equal(agentHost, "modesty");
      if (reply === null) throw new Error("model down");
      return reply;
    },
    now: () => clock
  });
  const store = make();

  const first = store.snapshot();
  assert.equal(first.stale, true);
  assert.deepEqual(first.events, []);
  assert.equal(first.dateLabel, "Friday, December 25");
  assert.equal(first.tomorrowLabel, "Saturday, December 26");

  assert.equal(store.refreshIfStale({ agentHost: "modesty" }), true);
  assert.equal(store.refreshIfStale(), false, "a refresh already running is not started twice");
  const done = await store.refresh();
  assert.equal(calls, 1);
  assert.equal(done.stale, false);
  assert.equal(done.agentOk, true);
  assert.equal(done.summary, "Quiet day.");
  assert.deepEqual(done.weather, [{ name: "Today", temp: "54F", short: "Sunny" }]);
  assert.equal(store.refreshIfStale(), false);

  // Four hours on, the model is down: the last good agenda for today stays.
  clock = new Date(2026, 11, 25, 10, 0, 0);
  reply = null;
  assert.equal(store.isStale(), true);
  const kept = await store.refresh();
  assert.equal(kept.summary, "Quiet day.");
  assert.equal(kept.events.length, 1);

  // The saved file is read back by a new process.
  assert.equal(make().snapshot().summary, "Quiet day.");

  // The next morning nothing of yesterday is shown as today.
  clock = new Date(2026, 11, 26, 6, 0, 0);
  const next = store.snapshot();
  assert.equal(next.date, localDateKey(clock));
  assert.equal(next.summary, "");
  assert.deepEqual(next.events, []);
  assert.equal(next.stale, true);
  await fs.rm(dataDir, { recursive: true, force: true });
});
