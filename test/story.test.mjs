import assert from "node:assert/strict";
import fs from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import { createNovelOs } from "../lib/novel-os.mjs";
import { GENRES, LENGTHS, PAGE_SCHEMA, PLAN_SCHEMA, RECORD_SCHEMA, faultsIn, mayEnd, misshapen, skeleton, throwDie } from "../lib/story-craft.mjs";
import { SEEDS, pickSeeds } from "../lib/story-seeds.mjs";
import { createTeller, jsonIn, storyRoute } from "../lib/story-service.mjs";
import { createStories } from "../lib/story.mjs";

const PNG = Buffer.concat([Buffer.from("89504e470d0a1a0a", "hex"), Buffer.alloc(200, 7)]);
const SECRET = "the lamp keeper is the thief";

/** A library in memory, with the few rules of the real one that the stories lean on. */
function shelfOfBooks() {
  const books = new Map([["low-harbor", { title: "Low Harbor", codex: [], threads: [], chapters: [], facts: [], status: "drafting" }]]);
  const calls = [];
  const tools = {
    list_projects: () => [...books].map(([id, b]) => ({ id, title: b.title, genre: "a tale" })),
    create_book: a => { books.set(a.project_id, { title: a.title, premise: a.premise, bible: a.bible, codex: [], threads: [], chapters: [], facts: [], status: "drafting" }); },
    get_book: a => { const b = books.get(a.project_id); return { project: { title: b.title, genre: "a tale", premise: b.premise || "" }, bible: b.bible, chapters: b.chapters, counts: {} }; },
    search_codex: a => structuredClone(books.get(a.project_id).codex),
    add_codex_entry: a => { books.get(a.project_id).codex.push({ kind: a.kind, name: a.name, summary: a.summary, facts: a.facts || {}, first_chapter: a.first_chapter }); },
    change_codex_entry: a => { const e = books.get(a.project_id).codex.find(x => x.name === a.name); (e.facts.log ||= []).push({ chapter: a.chapter, note: a.note }); if (a.status) e.facts.status = a.status; },
    plant_thread: a => { books.get(a.project_id).threads.push({ name: a.name, kind: a.kind, status: "open", notes: a.notes, last_advanced_chapter: null, target_chapter: a.target_chapter }); },
    list_threads: a => structuredClone(books.get(a.project_id).threads),
    advance_thread: a => { const t = books.get(a.project_id).threads.find(x => x.name === a.name); t.notes += `\nch ${a.chapter}: ${a.answered ? "[answered] " : ""}${a.note}`; t.last_advanced_chapter = a.chapter; if (a.answered) t.status = "resolved"; },
    write_chapter: a => { const b = books.get(a.project_id); b.chapters[a.number - 1] = { number: a.number, title: a.title, text: a.text, synopsis: "" }; },
    describe_chapter: a => { books.get(a.project_id).chapters[a.number - 1].synopsis = a.synopsis; },
    get_chapter: a => books.get(a.project_id).chapters[a.number - 1],
    recall_memory: a => books.get(a.project_id).facts,
    remember: a => { books.get(a.project_id).facts.push({ content: a.content, chapter: a.chapter }); },
    rewind_book: a => { const b = books.get(a.project_id); b.chapters.length = Math.min(b.chapters.length, a.chapter); b.facts = b.facts.filter(f => f.chapter <= a.chapter); },
    run_continuity: () => ({ findings: [] }),
    set_book_status: a => { books.get(a.project_id).status = a.status; }
  };
  return { books, calls, call: async (name, args = {}) => { calls.push([name, args]); assert.ok(tools[name], `no tool ${name}`); return tools[name](args) ?? {}; } };
}

/** An answer of the right shape with plain words in it. */
function filled(schema, word) {
  if (schema.enum) return schema.enum[0];
  if (schema.type === "string") return word;
  if (schema.type === "boolean") return false;
  if (schema.type === "number") return 1;
  if (schema.type === "array") return Array.from({ length: schema.minItems }, (_, i) => filled(schema.items, `${word} ${i + 1}`));
  return Object.fromEntries(Object.entries(schema.properties).map(([key, inner]) => [key, filled(inner, `${word} ${key}`)]));
}

const spell = number => [...String(number)].map(d => ["nil", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine"][d]).join(" ");
/** 160 words that no other page has in this order. */
const prose = number => Array.from({ length: 160 }, (_, i) => (i % 4 ? ["rope", "stone", "water"][i % 4 - 1] : `${spell(number)} ${spell(i)}`)).join(" ");

async function setup({ ask, paint = async () => PNG, read = async () => ({ kind: "text", text: "I climb the tower" }), look = async () => "a ladder", dir } = {}) {
  const dataDir = dir || await fs.mkdtemp(path.join(os.tmpdir(), "story-"));
  const library = shelfOfBooks();
  const asked = [];
  const painted = [];
  let pages = 0;
  const answers = {
    idea: () => filled(IDEA(), "an idea"),
    plan: () => ({ ...filled(PLAN_SCHEMA, "plan"), title: "The Lamp", truth: SECRET, hero: { name: "Mira Vale", who: "You mend lamps", wants: "to go home", talent: "climbing", look: "a tall person in a coat" } }),
    page: q => {
      pages += 1;
      const last = /This is the last page/i.test(q.prompt);
      return { title: `Page ${spell(pages)}`, paragraphs: [prose(pages)], choices: [{ do: `Go left ${spell(pages)}`, risky: false, talent: false }, { do: `Jump ${spell(pages)}`, risky: true, talent: true }], die_used: true, ending: { over: last, name: "Lights out", kind: "good", note: "You did it." } };
    },
    record: () => ({ ...filled(RECORD_SCHEMA, "record"), carrying: ["a lamp"], facts: ["The door is locked."] })
  };
  const IDEA = () => ({ properties: Object.fromEntries(["title", "premise", "truth", "danger", "decision"].map(k => [k, { type: "string" }])) });
  const make = () => createStories({
    dataDir, library, read, look, random: () => 0.5,
    ask: async q => { asked.push(q); return (await ask?.(q, asked.length)) ?? answers[q.name](q); },
    paint: async job => { painted.push(job); return paint(job); }
  });
  return { stories: make(), again: make, library, asked, painted, dataDir };
}

test("a story begins, and what is behind each choice is written before anybody taps", async () => {
  const { stories, library, asked, painted } = await setup();
  const { id, state } = await stories.start({ genre: "mystery", length: "short", hero: "Mira Vale" });
  assert.match(id, /^adventure-[a-z0-9]+$/);
  assert.equal(state, "planning");
  await stories.settled(id);
  const story = await stories.open(id);
  assert.equal(story.state, "open");
  assert.equal(story.scenes.length, 1);
  assert.equal(story.scenes[0].picture, "ready");
  assert.equal(story.cover, "ready");
  assert.deepEqual(await stories.open(id, story.rev), { id, rev: story.rev, same: true });
  assert.ok(library.books.get(id).codex.some(entry => entry.name === "Mira Vale" && entry.facts.hero));

  const before = asked.length;
  const next = await stories.choose(id, { page: 1, index: 0 });
  assert.equal(next.scenes.length, 2, "the page was there at once");
  assert.equal(next.scenes[0].taken.text, story.scenes[0].choices[0].text);
  await stories.settled(id);
  assert.equal(asked.slice(before).filter(q => q.name === "page").length, 2, "only the pages behind the new choices were written");
  assert.equal(library.books.get(id).chapters.length, 2);
  assert.equal(painted.length, 3);
  assert.deepEqual(await stories.picture(id, story.scenes[0].pictureId), PNG);
});

test("the tablet never hears what the plan keeps secret", async () => {
  const { stories } = await setup();
  const { id } = await stories.start({ genre: "mystery", length: "short", wish: "a lighthouse" });
  await stories.settled(id);
  const seen = JSON.stringify([await stories.open(id), await stories.journal(id), await stories.shelf()]);
  assert.ok(!seen.includes(SECRET));
  assert.ok(!seen.includes("Answer:"));
  assert.ok(!/drafts|plan people|secret/.test(seen), seen.match(/.{60}(?:drafts|plan people|secret).{40}/)?.[0]);
});

test("a story reaches an ending and stays there", async () => {
  const { stories, library } = await setup();
  const { id } = await stories.start({ genre: "sea", length: "short" });
  await stories.settled(id);
  let story = await stories.open(id);
  for (let n = 1; story.state === "open"; n += 1) {
    assert.ok(n <= LENGTHS.short, "it has to stop");
    await stories.choose(id, { page: n, index: n % 2 });
    await stories.settled(id);
    story = await stories.open(id);
  }
  assert.equal(story.state, "ended");
  assert.equal(story.scenes.length, LENGTHS.short);
  assert.equal(story.scenes.at(-1).ending.name, "Lights out");
  assert.deepEqual(story.scenes.at(-1).choices, []);
  assert.equal(library.books.get(id).status, "revising");
  await assert.rejects(stories.choose(id, { page: LENGTHS.short, index: 0 }), { status: 409 });
});

test("going back keeps the pages behind their choices and takes the library back too", async () => {
  const { stories, library, asked } = await setup();
  const { id } = await stories.start({ genre: "space", length: "short" });
  await stories.settled(id);
  for (const page of [1, 2, 3]) {
    await stories.choose(id, { page, index: 0 });
    await stories.settled(id);
  }
  const was = await stories.open(id);
  await stories.back(id, 1);
  await stories.settled(id);
  const now = await stories.open(id);
  assert.equal(now.scenes.length, 1);
  assert.equal(now.scenes[0].taken, null);
  assert.equal(library.books.get(id).chapters.length, 1);
  const before = asked.filter(q => q.name === "page").length;
  const same = await stories.choose(id, { page: 1, index: 0 });
  assert.equal(same.scenes[1].title, was.scenes[1].title);
  assert.equal(same.scenes[1].pictureId, was.scenes[1].pictureId);
  assert.equal(asked.filter(q => q.name === "page").length, before, "it was not written twice");
  await assert.rejects(stories.back(id, 9), { status: 400 });
});

test("what is drawn comes into the story and into the picture", async () => {
  const { stories, asked, painted } = await setup({ read: async () => ({ kind: "drawing", text: "" }), look: async () => "a wooden ladder." });
  const { id } = await stories.start({ genre: "fairy", length: "short" });
  await stories.settled(id);
  await stories.choose(id, { page: 1, ink: PNG });
  await stories.settled(id);
  const story = await stories.open(id);
  assert.deepEqual([story.scenes[0].taken.how, story.scenes[0].taken.text], ["drew", "a wooden ladder"]);
  assert.ok(asked.some(q => q.name === "page" && q.prompt.includes("The reader drew a wooden ladder.")));
  assert.deepEqual(painted.at(-1).sketch, PNG);
});

test("ink nobody can read is said so, and can be given up", async () => {
  const { stories } = await setup({ read: async () => ({ kind: "drawing", text: "" }), look: async () => "unclear" });
  const { id } = await stories.start({ genre: "fairy", length: "short" });
  await stories.settled(id);
  await stories.choose(id, { page: 1, ink: PNG });
  await stories.settled(id);
  const story = await stories.open(id);
  assert.equal(story.state, "trouble");
  assert.match(story.trouble, /could not make that out/);
  await stories.retry(id, true);
  await stories.settled(id);
  assert.equal((await stories.open(id)).state, "open");
});

test("when the storyteller fails, the story waits and goes on where it was, also after a restart", async () => {
  let down = false;
  const { stories, again } = await setup({ ask: async () => { if (down) throw Object.assign(new Error("The storyteller does not answer"), { status: 502 }); } });
  const { id } = await stories.start({ genre: "ghost", length: "short" });
  await stories.settled(id);
  down = true;
  await stories.choose(id, { page: 1, words: "I run away" });
  await stories.settled(id);
  assert.equal((await stories.open(id)).trouble, "The storyteller does not answer");
  down = false;
  const later = again();
  await later.retry(id);
  await later.settled(id);
  const story = await later.open(id);
  assert.equal(story.state, "open");
  assert.equal(story.scenes.length, 2);
  assert.equal(story.scenes[0].taken.text, "I run away");
});

test("an answer with holes is asked for again", async () => {
  const { stories, asked } = await setup({ ask: async (q, n) => (n === 1 ? { title: "only a title" } : null) });
  const { id } = await stories.start({ genre: "western", length: "short" });
  await stories.settled(id);
  assert.equal((await stories.open(id)).state, "open");
  assert.match(asked[1].prompt, /was not in that shape: .*missing/);
});

test("a story that is put away is moved, not deleted, and other books cannot be named", async () => {
  const { stories, library, dataDir } = await setup();
  const { id } = await stories.start({ genre: "spy", length: "short", world: "low-harbor" });
  await stories.settled(id);
  assert.equal((await stories.shelf()).stories[0].genre, "Low Harbor");
  await stories.remove(id);
  assert.equal((await stories.shelf()).stories.length, 0);
  assert.equal(library.books.get(id).status, "archived");
  assert.ok((await fs.stat(path.join(dataDir, "stories", "removed", id, "story.json"))).isFile());
  for (const bad of ["low-harbor", "../stories", "adventure-", "adventure-../x", ""]) await assert.rejects(stories.remove(bad), { status: 404 });
  const wrote = library.calls.filter(([name, args]) => args.project_id === "low-harbor" && !/^(get|list|search|recall)_/.test(name));
  assert.deepEqual(wrote, []);
});

test("seeds, dice, lengths and shapes hold together", () => {
  assert.equal(new Set(SEEDS.map(seed => seed.id)).size, SEEDS.length);
  for (const { id } of GENRES) assert.ok(pickSeeds(id, [], () => 0).seed.genre === id);
  const all = SEEDS.filter(seed => seed.genre === "sea").map(seed => seed.id);
  assert.equal(pickSeeds("sea", all, () => 0).seed, null, "after the last seed a new idea is thought up");
  const thrown = [0, 0.3, 0.6, 0.999].map(r => throwDie(false, () => r));
  assert.deepEqual([thrown[0].die, thrown.at(-1).die], [1, 20]);
  assert.equal(throwDie(true, () => 0.5).total, throwDie(false, () => 0.5).total + 3);
  for (const of of Object.values(LENGTHS)) {
    assert.ok(!mayEnd(2, of));
    assert.ok(mayEnd(of, of));
  }
  for (const schema of [PLAN_SCHEMA, PAGE_SCHEMA, RECORD_SCHEMA]) {
    assert.deepEqual(misshapen(schema, filled(schema, "x")), []);
    for (const key of Object.keys(schema.properties)) assert.ok(skeleton(schema).includes(`"${key}"`));
  }
});

test("a page is sent back for worn phrases, repeats and the hero's name", () => {
  const scenes = [{ title: "One", paragraphs: ["The wet rope lies across the deck beside the old iron winch."] }];
  const page = { title: "Two", ending: null, choices: [{}, {}], paragraphs: [`${prose(3)} Mira's heart pounds. The wet rope lies across the deck beside the old iron winch.`] };
  const faults = faultsIn(page, { scenes, hero: "Mira Vale" }).join("\n");
  assert.match(faults, /Mira is only what others call you/);
  assert.match(faults, /heart pounds/);
  assert.match(faults, /stood on an earlier page/);
  assert.deepEqual(faultsIn({ ...page, paragraphs: [prose(3)] }, { scenes, hero: "Mira Vale" }), []);
});

test("the teller reads JSON between words and waits for a busy engine", async () => {
  assert.deepEqual(jsonIn('Here it is: {"a": {"b": 1}} Enjoy!'), { a: { b: 1 } });
  assert.throws(() => jsonIn("no"), /no JSON/);
  let calls = 0;
  const ask = createTeller({
    endpoint: "http://engine.test/", model: "m", token: "t", pauseMs: 1,
    fetchImpl: async (url, { headers, body }) => {
      calls += 1;
      assert.equal(headers.authorization, "Bearer t");
      assert.equal(JSON.parse(body).reasoning_effort, "low");
      return calls < 3 ? new Response("", { status: 503 }) : new Response(JSON.stringify({ choices: [{ message: { content: '{"ok":1}' } }] }));
    }
  });
  assert.deepEqual(await ask({ system: "s", prompt: "p", think: true }), { ok: 1 });
  await assert.rejects(createTeller({ endpoint: "x", model: "m", fetchImpl: async () => new Response("", { status: 500 }) })({ prompt: "p" }), { status: 502 });
  await assert.rejects(createTeller({ endpoint: "" })({ prompt: "p" }), { status: 503 });
});

test("the routes pass on what was sent and refuse the rest", async () => {
  const seen = [];
  const stories = new Proxy({}, { get: (_, name) => async (...args) => { seen.push([name, ...args]); return name === "picture" ? PNG : { did: name }; } });
  const go = (method, at, sent = {}) => storyRoute(stories, { method, url: new URL(`http://x/api/story/${at}`), body: async () => sent, picture: url => (url === "good" ? PNG : null) });
  assert.deepEqual(await go("GET", "picture?id=a&name=cover"), { png: PNG });
  await go("GET", "get?id=a&since=4");
  await go("POST", "choose", { id: "a", page: 2, inkDataUrl: "good" });
  await go("POST", "retry", { id: "a", drop: "yes" });
  assert.deepEqual(seen, [["picture", "a", "cover"], ["open", "a", 4], ["choose", "a", { page: 2, index: undefined, words: undefined, ink: PNG }], ["retry", "a", false]]);
  await assert.rejects(go("POST", "choose", { inkDataUrl: "bad" }), { status: 400 });
  await assert.rejects(go("GET", "remove?id=a"), { status: 404 });
});

const home = process.env.DIARY_NOVEL_OS_HOME || path.join(os.homedir(), "mcp-book-writing");
const there = await fs.stat(path.join(home, ".venv", "bin", "python")).then(() => true, () => false);
test("the real library takes adventures only and can go back", { skip: !there && "Novel-OS is not on this machine" }, async t => {
  const dataDir = await fs.mkdtemp(path.join(os.tmpdir(), "novel-"));
  const library = createNovelOs({ home, dataDir });
  t.after(() => library.stop());
  const id = "adventure-abcdef123456";
  await library.call("create_book", { project_id: id, title: "The Lamp", genre: "Mystery", premise: "A lamp.", bible: {} });
  for (const [tool, args] of [["create_book", { title: "x", genre: "x", premise: "x", bible: {} }], ["write_chapter", { number: 1, title: "x", text: "x", note: "x" }], ["set_book_status", { status: "archived" }], ["rewind_book", { chapter: 0 }]]) {
    await assert.rejects(library.call(tool, { project_id: "low-harbor", ...args }), /adventure/i, tool);
  }
  await library.call("add_codex_entry", { project_id: id, kind: "character", name: "Quill", summary: "A goose.", facts: {} });
  for (const n of [1, 2]) await library.call("write_chapter", { project_id: id, number: n, title: `Page ${n}`, text: "Quill waits.", note: "Story Adventure" });
  await library.call("change_codex_entry", { project_id: id, name: "Quill", chapter: 2, status: "dead", note: "Quill fell." });
  await library.call("rewind_book", { project_id: id, chapter: 1 });
  assert.equal((await library.call("get_book", { project_id: id })).chapters.length, 1);
  assert.notEqual((await library.call("search_codex", { project_id: id }))[0].facts?.status, "dead");
});
