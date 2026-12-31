// Story Adventure: picture stories in which the reader decides what happens.
//
// What is true in a story lives in the story library (Novel-OS, through its MCP server): the bible,
// the people, places and things, the open questions, small facts, and every page as a chapter. Each
// new page is written from there, and the library's continuity check has a word in the next one.
//
// While the reader reads, the page behind every choice is written already, so a tap turns the page
// at once. What the reader writes or draws is answered when it comes.
//
// A story keeps its pages in stories/<id>/story.json too, so that it can be read without the library.
import crypto from "node:crypto";
import fs from "node:fs/promises";
import path from "node:path";
import {
  GENRES, IDEA_SCHEMA, LENGTHS, PAGE_SCHEMA, PLAN_SCHEMA, coverPrompt, faultsIn, genreOf, ideaPrompt, mentions, misshapen, pagePrompt, pageSystem, picturePrompt,
  planPrompt, planSystem, RECORD_SCHEMA, recordPrompt, recordSystem, sparks, text, throwDie, tidyPage, tidyRecord, worldNotes
} from "./story-craft.mjs";
import { pickSeeds } from "./story-seeds.mjs";

const ID = /^adventure-[a-z0-9]{6,24}$/;
const PAGE_PICTURE = "1680x760";
const COVER_PICTURE = "1000x1340";
const PICTURE_TRIES = 3;
/** So many rough ideas are thought up at once; the plan is built on the best of them. */
const IDEAS = 4;
/** How often a page is written again when the check finds something. */
const REWRITES = 1;
/** The shell gets the next page in the same answer when it is there this soon. */
const PATIENCE_MS = 700;

function problem(status, message) {
  return Object.assign(new Error(message), { status });
}

const wait = ms => new Promise(done => { setTimeout(done, ms); });

/**
 * `library` calls the MCP server. `ask` puts a question to the language model and gives back JSON of
 * the wanted shape. `paint` makes a picture, `read` tells writing from drawing and reads it, `look`
 * says in a few words what a drawing shows.
 */
export function createStories({ dataDir, library, ask, paint, read, look, log = () => {}, random = Math.random }) {
  const root = path.join(dataDir, "stories");
  const loaded = new Map();
  /** What is going on for each story right now, besides pictures and pages written ahead. */
  const jobs = new Map();
  const drafts = new Map();
  const filing = new Map();
  const leading = new Map();
  let canvas = [];
  let painting = null;

  // ---- keeping -------------------------------------------------------------------------------

  const folder = id => {
    if (!ID.test(String(id || ""))) throw problem(404, "There is no such story");
    return path.join(root, id);
  };

  async function load(id) {
    const at = folder(id);
    if (!loaded.has(id)) {
      const opening = fs.readFile(path.join(at, "story.json"), "utf8").then(JSON.parse);
      loaded.set(id, opening);
      opening.catch(() => loaded.delete(id));
    }
    try {
      return await loaded.get(id);
    } catch {
      throw problem(404, "There is no such story");
    }
  }

  async function keep(story) {
    story.rev += 1;
    const file = path.join(folder(story.id), "story.json");
    const body = JSON.stringify(story);
    story.saving = (story.saving || Promise.resolve()).catch(() => {}).then(async () => {
      const temp = `${file}.${crypto.randomBytes(3).toString("hex")}.tmp`;
      await fs.writeFile(temp, body);
      await fs.rename(temp, file);
    });
    Object.defineProperty(story, "saving", { enumerable: false, writable: true });
    await story.saving;
  }

  /** Runs one job at a time for a story and writes down when it fails. */
  function work(story, name, job) {
    if (jobs.has(story.id)) return jobs.get(story.id);
    const run = (async () => {
      const started = Date.now();
      try {
        await job();
        log({ kind: `story-${name}`, id: story.id, page: story.scenes.length, ms: Date.now() - started });
      } catch (error) {
        story.trouble = error.status ? error.message : "The storyteller lost the thread";
        log({ kind: "story-error", id: story.id, step: name, error: String(error.message).slice(0, 240) });
        await keep(story);
      } finally {
        jobs.delete(story.id);
      }
    })();
    jobs.set(story.id, run);
    return run;
  }

  // ---- the library ---------------------------------------------------------------------------

  const codexOf = story => library.call("search_codex", { project_id: story.id });

  async function openBook(story) {
    const { plan } = story;
    const id = story.id;
    await library.call("create_book", {
      project_id: id, title: plan.title, genre: story.world ? `${story.world.title}: a side story` : genreOf(story.genre).label, premise: plan.premise,
      bible: { setting: plan.setting, truth: plan.truth, turns: plan.turns, endings: plan.endings, voice: "second person, present tense", length_in_pages: story.length, reader_asked_for: story.wish, set_in: story.world?.id || "" }
    });
    const entry = (kind, name, summary, facts, role = "") => library.call("add_codex_entry", { project_id: id, kind, name, summary, facts: { ...facts, ...(role && { part: role }) } });
    await entry("character", plan.hero.name, plan.hero.who, { desire: plan.hero.wants, talent: plan.hero.talent, look: plan.hero.look, hero: true }, "protagonist");
    for (const p of plan.people) await entry("character", p.name, p.known, { secret: p.secret, desire: p.wants, speaks: p.speaks, look: p.look, met: p.met }, p.part);
    for (const p of plan.places) await entry("location", p.name, p.known, { secret: p.secret, look: p.look });
    for (const t of plan.things) await entry("item", t.name, t.known, { secret: t.secret });
    const due = [0.35, 0.7, 1];
    for (const [i, q] of plan.questions.entries()) {
      await library.call("plant_thread", { project_id: id, name: q.question, kind: i === 2 ? "main" : "mystery", planted_chapter: 1, target_chapter: Math.max(2, Math.round(story.length * due[i])), notes: `Answer: ${q.answer}` });
    }
  }

  /** Brings the library up to the page the reader is on. Whatever was half written before goes first. */
  function file(story) {
    const next = (filing.get(story.id) || Promise.resolve()).catch(() => {}).then(async () => {
      while (story.filed < story.scenes.length) {
        const scene = story.scenes[story.filed];
        if (!scene.recorded) await record(story, scene);
        const before = story.scenes[story.filed - 1];
        const id = story.id, n = scene.n;
        await library.call("rewind_book", { project_id: id, chapter: n - 1 });
        const did = before?.taken ? `*${before.taken.how === "drew" ? `The reader drew ${before.taken.text}` : before.taken.text}.*\n\n` : "";
        await library.call("write_chapter", { project_id: id, number: n, title: scene.title, text: did + scene.paragraphs.join("\n\n"), note: "Story Adventure" });
        await library.call("describe_chapter", {
          project_id: id, number: n, synopsis: scene.summary, act: Math.min(3, 1 + Math.floor((3 * (n - 1)) / story.length)), pov: story.plan.hero.name,
          beats: scene.choices.map(choice => choice.text)
        });
        for (const e of scene.new) await library.call("add_codex_entry", { project_id: id, kind: e.kind, name: e.name, summary: e.known, facts: e.look ? { look: e.look } : {}, first_chapter: n });
        for (const c of scene.changes) await library.call("change_codex_entry", { project_id: id, name: c.name, chapter: n, status: c.status, note: c.learned });
        const threads = await library.call("list_threads", { project_id: id });
        for (const q of scene.questions) {
          const thread = threads.find(t => t.name === q.name);
          if (thread && thread.status === "open") await library.call("advance_thread", { project_id: id, name: thread.name, chapter: n, note: q.note, answered: q.answered });
        }
        for (const fact of scene.facts) await library.call("remember", { project_id: id, content: fact, chapter: n });
        const check = await library.call("run_continuity", { project_id: id, chapter: n });
        scene.notes = check.findings.filter(f => f.severity !== "info" && !(f.kind === "never_appeared" && n < story.length / 2)).map(f => text(f.message, 240)).slice(0, 4).concat(scene.clashes);
        if (scene.ending) await library.call("set_book_status", { project_id: id, status: "revising" });
        story.filed = n;
      }
    });
    filing.set(story.id, next);
    return next;
  }

  /** Everything the storyteller has to know for the page after this one. */
  async function gather(story, words) {
    await file(story);
    const id = story.id;
    const n = story.scenes.length;
    const [book, codex, threads, facts] = await Promise.all([
      library.call("get_book", { project_id: id }), codexOf(story), library.call("list_threads", { project_id: id }),
      library.call("recall_memory", { project_id: id, query: words, limit: 12 })
    ]);
    // What was laid down on the last pages counts even when no word of it was said again.
    const recent = story.scenes.slice(-3).flatMap(scene => scene.facts);
    const last = await Promise.all([n - 1, n].filter(k => k > 0).map(number => library.call("get_chapter", { project_id: id, number })));
    return { n: n + 1, book, codex, threads, last, facts: [...new Set([...facts.map(fact => fact.content), ...recent])].slice(0, 14), notes: story.scenes.at(-1)?.notes || [] };
  }

  // ---- writing -------------------------------------------------------------------------------

  async function write(story, taken, known, wrong = null) {
    const { n } = known;
    const system = pageSystem(story);
    const prompt = pagePrompt(story, { ...known, taken });
    let best = wrong;
    for (let round = 0; round <= REWRITES; round += 1) {
      const again = best ? `\n\nYour last draft was this:\n${JSON.stringify({ title: best.page.title, paragraphs: best.page.paragraphs })}\n\nWrite the page again and put this right:\n${best.faults.map(fault => `- ${fault}`).join("\n")}` : "";
      const page = tidyPage(await answer({ name: "page", system, prompt: prompt + again, schema: PAGE_SCHEMA, think: true }), { n, length: story.length });
      const faults = faultsIn(page, { scenes: story.scenes, hero: story.plan.hero.name });
      if (!best || best === wrong || faults.length < best.faults.length) best = { page, faults };
      if (!faults.length) break;
      log({ kind: "story-again", id: story.id, page: n, faults: faults.map(fault => fault.slice(0, 90)) });
    }
    return best.page;
  }

  /** Has the page gone through for the library and the illustrator. */
  async function study(story, page, known) {
    return tidyRecord(await answer({ name: "record", system: recordSystem(), prompt: recordPrompt(story, page, known), schema: RECORD_SCHEMA, cool: true }), known);
  }

  /** The same for a page that is on the screen already. */
  async function record(story, scene) {
    const id = story.id;
    const [codex, threads] = await Promise.all([codexOf(story), library.call("list_threads", { project_id: id })]);
    const before = story.scenes[scene.n - 2];
    const made = await study({ ...story, scenes: story.scenes.slice(0, scene.n - 1) }, scene, { n: scene.n, codex, threads, last: before ? [{ text: before.paragraphs.join("\n") }] : [] });
    take(scene, made);
    await keep(story);
    queuePicture(story, scene);
  }

  function take(scene, { picture, ...rest }) {
    Object.assign(scene, rest, { recorded: true });
    Object.assign(scene.picture, picture);
  }

  /** One question to the model, asked again when the answer has holes. */
  async function answer({ rounds = 3, ...question }) {
    let missing = [];
    for (let round = 0; round < rounds; round += 1) {
      const again = missing.length ? `\n\nYour last answer was not in that shape: ${missing.slice(0, 6).join("; ")}. Give the whole answer again.` : "";
      let made = null;
      try {
        made = await ask({ ...question, prompt: question.prompt + again });
      } catch (error) {
        if (round === rounds - 1 || error.status) throw error;
        missing = ["it could not be read as JSON"];
        continue;
      }
      missing = misshapen(question.schema, made);
      if (!missing.length) return made;
      log({ kind: "story-misshapen", name: question.name, missing: missing.slice(0, 6) });
    }
    throw new Error(`The ${question.name} kept coming back with holes: ${missing.slice(0, 3).join("; ")}`);
  }

  const draftKey = (story, n, index) => `${story.id}:${n}:${index}`;

  /** Writes the page behind one choice, once. The die is thrown here and shown when it is chosen. */
  function draft(story, index, known) {
    const scene = story.scenes.at(-1);
    const key = draftKey(story, scene.n, index);
    if (scene.drafts?.[index]) return Promise.resolve(scene.drafts[index]);
    if (!drafts.has(key)) {
      const choice = scene.choices[index];
      const taken = { how: "chose", index, text: choice.text, roll: story.dice && choice.risky ? throwDie(choice.talent, random) : null };
      const run = (async () => {
        const facts = known || await gather(story, choice.text);
        let page = await write(story, taken, facts);
        let notes = await study(story, page, facts);
        if (notes.clashes.length) {
          log({ kind: "story-clash", id: story.id, page: facts.n, clashes: notes.clashes });
          page = await write(story, taken, facts, { page, faults: notes.clashes });
          notes = await study(story, page, facts);
        }
        const made = { taken, page, notes };
        (scene.drafts ||= {})[index] = made;
        await keep(story);
        return made;
      })();
      drafts.set(key, run);
      run.finally(() => drafts.delete(key)).catch(() => {});
    }
    return drafts.get(key);
  }

  /** Writes the pages behind all choices while the reader reads. */
  function ahead(story) {
    const scene = story.scenes.at(-1);
    if (!scene || scene.taken || scene.ending || story.trouble) return;
    if (scene.choices.every((_, i) => scene.drafts?.[i] || drafts.has(draftKey(story, scene.n, i)))) return;
    const run = writeAhead(story, scene).finally(() => { if (leading.get(story.id) === run) leading.delete(story.id); });
    leading.set(story.id, run);
  }

  async function writeAhead(story, scene) {
    try {
      const known = await gather(story, scene.choices.map(choice => choice.text).join(" "));
      const started = Date.now();
      await Promise.all(scene.choices.map((_, i) => draft(story, i, known)));
      log({ kind: "story-ahead", id: story.id, page: scene.n + 1, ms: Date.now() - started });
    } catch (error) {
      log({ kind: "story-ahead-error", id: story.id, error: String(error.message).slice(0, 200) });
    }
  }

  async function turn(story, taken, { page, notes, picture }) {
    const before = story.scenes.at(-1);
    if (before) before.taken = page.dieUsed || taken.how === "chose" ? taken : { ...taken, roll: null };
    const scene = {
      n: story.scenes.length + 1, ...page, summary: "", carrying: before?.carrying || [], recorded: false, taken: null, drafts: {},
      picture: picture || { file: `p-${crypto.randomBytes(5).toString("hex")}.png`, state: "waiting", tries: 0, sketch: taken?.sketch || "" }
    };
    if (notes) take(scene, { ...notes, picture: picture || notes.picture });
    story.scenes.push(scene);
    story.pending = null;
    if (page.ending && !story.endings.some(e => e.name.toLowerCase() === page.ending.name.toLowerCase())) story.endings.push({ name: page.ending.name, kind: page.ending.kind });
    await keep(story);
    if (notes) queuePicture(story, scene);
  }

  /** Goes on with what the reader did. */
  async function goOn(story) {
    const { pending } = story;
    let made = null;
    if (pending.how === "chose") made = await draft(story, pending.index);
    if (pending.how === "ink") {
      const png = await fs.readFile(path.join(folder(story.id), pending.sketch));
      const seen = await read(png);
      if (seen.kind === "drawing" || !text(seen.text)) {
        const shown = text(await look(png, "Name what this drawing shows, in plain words, starting with a or an. Two to ten words. Say only what is there. For example: a ladder against a wall"), 120);
        if (!shown || /^(i |sorry|unclear|unknown|nothing)/i.test(shown)) throw problem(422, "I could not make that out. Try again, a little larger");
        Object.assign(pending, { how: "drew", text: shown.replace(/[.\s]+$/, "") });
      } else {
        Object.assign(pending, { how: "wrote", text: text(seen.text, 300).replace(/[.\s]+$/, ""), sketch: "" });
      }
      await keep(story);
    }
    if (!made) {
      if (story.dice && pending.how === "wrote" && !pending.roll) pending.roll = throwDie(false, random);
      made = { taken: pending, page: await write(story, pending, await gather(story, pending.text)) };
    }
    await turn(story, made.taken, structuredClone({ page: made.page, notes: made.notes, picture: made.picture }));
    await file(story);
    await keep(story);
    ahead(story);
  }

  /** The seeds that were used already, for any story that is still around. */
  async function told() {
    const names = (await fs.readdir(root).catch(() => [])).filter(name => ID.test(name));
    return (await Promise.all(names.map(name => load(name).then(story => story.seedling, () => "")))).filter(Boolean);
  }

  async function begin(story) {
    if (!story.plan) {
      let world = "";
      if (story.world) {
        const [book, codex] = await Promise.all([library.call("get_book", { project_id: story.world.id }), library.call("search_codex", { project_id: story.world.id })]);
        world = worldNotes(book, codex);
      }
      if (story.wishInk && !story.wish) {
        const png = await fs.readFile(path.join(folder(story.id), story.wishInk));
        const seen = await read(png);
        story.wish = seen.kind !== "drawing" && text(seen.text) ? text(seen.text, 400) : `a story in which this matters: ${text(await look(png, "Name what this drawing shows, in plain words, two to ten words"), 160)}`;
      }
      story.step = "secret";
      await keep(story);
      const system = planSystem();
      const { seed, examples } = pickSeeds(story.world ? "" : story.genre, await told(), random);
      // What the reader asked for, or a world of their own, needs an idea of its own.
      const ready = story.wish || world ? null : seed;
      let ideas = [];
      if (!ready) {
        const tried = await Promise.allSettled(Array.from({ length: IDEAS }, () => answer({ name: "idea", system, prompt: ideaPrompt(story, { spark: sparks(random), examples, world }), schema: IDEA_SCHEMA, rounds: 1 })));
        ideas = tried.filter(one => one.status === "fulfilled").map(one => one.value);
        if (!ideas.length) throw tried[0].reason;
      }
      const plan = await answer({ name: "plan", system, prompt: planPrompt(story, { seed: ready, ideas, names: sparks(random).names, world }), schema: PLAN_SCHEMA, think: true });
      if (ready) {
        Object.assign(plan, { title: ready.title, premise: ready.premise, truth: ready.truth });
        story.seedling = ready.id;
      }
      if (story.hero.name || /^(you|the)\b/i.test(plan.hero.name)) plan.hero.name = story.hero.name || sparks(random).names[0];
      story.plan = plan;
      story.title = text(plan.title, 60);
      story.step = "book";
      await keep(story);
    }
    if (!story.shelved) {
      await openBook(story);
      story.shelved = true;
      story.cover = { file: "cover.png", state: "waiting", tries: 0 };
      story.step = "page";
      await keep(story);
      queuePicture(story, null);
    }
    if (!story.scenes.length) await turn(story, null, { page: await write(story, null, await gather(story, story.plan.premise)) });
    await file(story);
    story.step = "";
    await keep(story);
    ahead(story);
  }

  // ---- pictures ------------------------------------------------------------------------------

  const pictureOf = (story, scene) => (scene ? scene.picture : story.cover);

  /** The newest wish is painted first: that is the page somebody is looking at. */
  function queuePicture(story, scene) {
    const picture = pictureOf(story, scene);
    if (!picture || (scene && !scene.recorded) || picture.state === "ready" || picture.tries >= PICTURE_TRIES || canvas.some(job => job.picture === picture)) return;
    picture.state = "waiting";
    canvas.push({ story, scene, picture });
    painting ||= paintAll().finally(() => { painting = null; });
  }

  async function paintAll() {
    while (canvas.length) {
      const { story, scene, picture } = canvas.pop();
      const at = folder(story.id);
      try {
        picture.state = "painting";
        picture.tries += 1;
        await keep(story);
        const sketch = picture.sketch ? await fs.readFile(path.join(at, picture.sketch)) : null;
        const prompt = scene ? picturePrompt(story, scene, await codexOf(story), Boolean(sketch)) : coverPrompt(story);
        const png = await paint({ prompt, size: scene ? PAGE_PICTURE : COVER_PICTURE, seed: story.seed + (scene?.n || 0) + 100 * picture.tries, sketch });
        await fs.writeFile(path.join(at, picture.file), png);
        picture.state = "ready";
      } catch (error) {
        picture.state = "failed";
        log({ kind: "story-picture-error", id: story.id, page: scene?.n || 0, error: String(error.message).slice(0, 200) });
      }
      await keep(story);
    }
  }

  // ---- what the tablet asks for --------------------------------------------------------------

  /** A story as the reader may see it. The plan, the secrets and the pages ahead stay here. */
  function show(story, since = -1) {
    if (since === story.rev) return { id: story.id, rev: story.rev, same: true };
    const roll = r => (r ? { die: r.die, bonus: r.bonus, total: r.total, word: r.word } : null);
    const taken = t => (t ? { how: t.how, index: t.index ?? -1, text: t.text || "", roll: roll(t.roll) } : null);
    return {
      id: story.id,
      rev: story.rev,
      title: story.title,
      genre: story.world ? story.world.title : genreOf(story.genre).label,
      premise: story.plan?.premise || "",
      hero: story.plan ? { name: story.plan.hero.name, who: story.plan.hero.who, talent: story.plan.hero.talent } : null,
      length: story.length,
      dice: story.dice,
      state: story.trouble ? "trouble" : story.pending ? "writing" : story.scenes.length ? (story.scenes.at(-1).ending ? "ended" : "open") : "planning",
      step: story.step || "",
      trouble: story.trouble || "",
      cover: story.cover?.state || "none",
      pending: taken(story.pending),
      endings: story.endings,
      endingsInAll: Math.max(4, story.endings.length),
      scenes: story.scenes.map(scene => ({
        n: scene.n, title: scene.title, paragraphs: scene.paragraphs, picture: scene.picture.state, pictureId: scene.picture.file.replace(".png", ""),
        choices: scene.choices.map(choice => ({ text: choice.text, risky: story.dice && choice.risky, talent: story.dice && choice.talent })),
        carrying: scene.carrying, taken: taken(scene.taken), ending: scene.ending
      }))
    };
  }

  /** Picks up what was going on when the bridge stopped, and paints what is missing. */
  function wake(story) {
    if (story.trouble || jobs.has(story.id)) return;
    if (!story.scenes.length || story.step) work(story, "begin", () => begin(story));
    else if (story.pending) work(story, "page", () => goOn(story));
    else ahead(story);
    if (story.cover) queuePicture(story, null);
    const scene = story.scenes.at(-1);
    if (scene) queuePicture(story, scene);
  }

  async function shelf() {
    const names = (await fs.readdir(root).catch(() => [])).filter(name => ID.test(name));
    const stories = (await Promise.all(names.map(name => load(name).catch(() => null)))).filter(Boolean);
    let worlds = [];
    let libraryOk = true;
    try {
      worlds = (await library.call("list_projects")).filter(book => !book.id.startsWith("adventure-")).map(book => ({ id: book.id, title: book.title, genre: book.genre }));
    } catch {
      libraryOk = false;
    }
    return {
      library: libraryOk,
      genres: GENRES.map(({ id, label, blurb }) => ({ id, label, blurb })),
      worlds,
      stories: stories.sort((a, b) => b.touched - a.touched).map(story => ({
        id: story.id, title: story.title, genre: show(story).genre, page: story.scenes.length, length: story.length, state: show(story).state,
        cover: story.cover?.state || "none", ending: story.scenes.at(-1)?.ending?.name || "", endings: story.endings.length
      }))
    };
  }

  async function start({ genre = "", world = "", length = "medium", hero = "", wish = "", ink = null, dice = true }) {
    let place = null;
    if (world) {
      const book = (await library.call("list_projects")).find(row => row.id === world && !row.id.startsWith("adventure-"));
      if (!book) throw problem(404, "That book is not in the library");
      place = { id: book.id, title: book.title };
    }
    const story = {
      id: `adventure-${crypto.randomBytes(6).toString("hex")}`, rev: 0, made: Date.now(), touched: Date.now(), title: "", world: place,
      genre: genreOf(genre)?.id || GENRES[Math.floor(random() * GENRES.length)].id, length: LENGTHS[length] || LENGTHS.medium, dice: Boolean(dice),
      hero: { name: text(hero, 40) }, wish: text(wish, 400), wishInk: ink?.length ? "wish.png" : "", seed: crypto.randomInt(1 << 29),
      plan: null, shelved: false, filed: 0, step: "world", pending: null, trouble: "", cover: null, scenes: [], endings: []
    };
    await fs.mkdir(folder(story.id), { recursive: true });
    if (ink?.length) await fs.writeFile(path.join(folder(story.id), "wish.png"), ink);
    await keep(story);
    loaded.set(story.id, Promise.resolve(story));
    work(story, "begin", () => begin(story));
    return show(story);
  }

  async function open(id, since) {
    const story = await load(id);
    wake(story);
    return show(story, since);
  }

  /** The reader decides: a choice by its number, or something written or drawn. */
  async function choose(id, { page, index = -1, words = "", ink = null }) {
    const story = await load(id);
    const scene = story.scenes.at(-1);
    if (story.pending || !scene || scene.n !== Number(page) || scene.ending || scene.taken) throw problem(409, "The story has gone on already");
    if (ink?.length) {
      const sketch = `ink-${crypto.randomBytes(5).toString("hex")}.png`;
      await fs.writeFile(path.join(folder(id), sketch), ink);
      story.pending = { how: "ink", text: "", sketch, roll: null };
    } else if (text(words)) {
      story.pending = { how: "wrote", text: text(words, 300).replace(/[.\s]+$/, ""), roll: null };
    } else {
      const choice = scene.choices[Number(index)];
      if (!choice) throw problem(400, "There is no such choice");
      story.pending = { how: "chose", index: Number(index), text: choice.text, roll: scene.drafts?.[index]?.taken.roll || null };
    }
    story.touched = Date.now();
    story.trouble = "";
    const was = story.rev;
    await keep(story);
    const job = work(story, "page", () => goOn(story));
    // A page that was written ahead is there in no time: give it back right away.
    await Promise.race([job, wait(PATIENCE_MS), (async () => { while (story.pending && !story.trouble && story.rev >= was) await wait(20); })()]);
    return show(story);
  }

  /** After trouble: once more. What was written or drawn can be given up with `drop`. */
  async function retry(id, drop = false) {
    const story = await load(id);
    if (jobs.has(id)) return show(story);
    story.trouble = "";
    if (drop) story.pending = null;
    await keep(story);
    wake(story);
    return show(story);
  }

  /** Back to an earlier page, to decide differently. Pages written before are kept behind their choice. */
  async function back(id, page) {
    const story = await load(id);
    if (jobs.has(id)) throw problem(409, "One moment, the next page is being written");
    const n = Number(page);
    if (!(n >= 1 && n <= story.scenes.length)) throw problem(400, "There is no such page");
    for (let k = story.scenes.length - 1; k >= n; k -= 1) {
      // The page that goes takes its place again behind the choice that led to it.
      const { taken } = story.scenes[k - 1];
      const gone = story.scenes[k];
      const kept = story.scenes[k - 1].drafts?.[taken?.index];
      if (taken?.how === "chose" && kept) kept.picture = gone.picture;
    }
    story.scenes = story.scenes.slice(0, n);
    story.scenes[n - 1].taken = null;
    story.pending = null;
    story.trouble = "";
    story.touched = Date.now();
    await (filing.get(id) || Promise.resolve()).catch(() => {});
    if (story.filed > n) {
      await library.call("rewind_book", { project_id: id, chapter: n });
      story.filed = n;
    }
    await keep(story);
    wake(story);
    return show(story);
  }

  /** What the hero knows by now, from the library. Nothing the reader has not met yet, and no secrets. */
  async function journal(id) {
    const story = await load(id);
    if (!story.scenes.length) return { people: [], places: [], things: [], questions: [], soFar: [], carrying: [] };
    await file(story);
    const [codex, threads, book] = await Promise.all([codexOf(story), library.call("list_threads", { project_id: id }), library.call("get_book", { project_id: id })]);
    const prose = story.scenes.map(scene => `${scene.title} ${scene.paragraphs.join(" ")}`).join(" ");
    const row = entry => ({ name: entry.name, known: entry.summary, status: entry.facts?.status || "", learned: (entry.facts?.log || []).map(step => step.note).filter(Boolean) });
    const of = kind => codex.filter(entry => entry.kind === kind && !entry.facts?.hero && mentions(entry, prose)).map(row);
    return {
      people: of("character"), places: of("location"), things: of("item"),
      questions: threads.filter(t => t.last_advanced_chapter).map(t => ({
        question: t.name, answered: t.status === "resolved",
        notes: t.notes.split("\n").map(l => l.match(/^ch \d+: (?:\[answered\] )?(.+)$/)?.[1]).filter(Boolean)
      })),
      soFar: book.chapters.map(c => ({ n: c.number, title: c.title, text: c.synopsis })),
      carrying: story.scenes.at(-1).carrying
    };
  }

  async function picture(id, name) {
    const story = await load(id);
    const known = name === "cover" ? story.cover : story.scenes.map(scene => scene.picture).find(p => p.file === `${name}.png`);
    if (known?.state !== "ready") throw problem(404, "This picture is not there yet");
    return fs.readFile(path.join(folder(id), known.file));
  }

  /** Takes a story off the shelf. It is moved aside, not deleted, and marked so in the library. */
  async function remove(id) {
    const story = await load(id);
    await jobs.get(id);
    canvas = canvas.filter(job => job.story !== story);
    await painting;
    if (story.shelved) await library.call("set_book_status", { project_id: id, status: "archived" });
    await fs.mkdir(path.join(root, "removed"), { recursive: true });
    await fs.rename(folder(id), path.join(root, "removed", id));
    loaded.delete(id);
    return { id };
  }

  /** For tests: waits until nothing is going on any more. */
  async function settled(id) {
    for (;;) {
      const busy = [jobs.get(id), leading.get(id), painting].filter(Boolean);
      if (!busy.length) return;
      await Promise.allSettled(busy);
    }
  }

  return { shelf, start, open, choose, retry, back, journal, picture, remove, settled };
}
