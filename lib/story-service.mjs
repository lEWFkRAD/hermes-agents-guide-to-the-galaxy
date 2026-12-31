// The Story Adventure screen's side of the bridge: who tells, who paints, and the routes.
// Everything happens on this machine: the language model, the pictures and the story library.

import path from "node:path";
import { createNovelOs } from "./novel-os.mjs";
import { createStories } from "./story.mjs";

const wait = ms => new Promise(done => { setTimeout(done, ms); });

function problem(status, message) {
  return Object.assign(new Error(message), { status });
}

/** The JSON in an answer, also when words stand around it. */
export function jsonIn(answer) {
  const from = answer.indexOf("{");
  if (from < 0) throw new Error("There is no JSON in the answer");
  return JSON.parse(answer.slice(from, answer.lastIndexOf("}") + 1));
}

/** Puts questions to the model on this machine. A busy engine is asked again a moment later. */
export function createTeller({ endpoint, model, token = "", fetchImpl = fetch, timeoutMs = 120_000, pauseMs = 1500 }) {
  return async function ask({ system, prompt, think = false, cool = false, most = 9000 }) {
    if (!endpoint) throw problem(503, "No local model is set up to tell stories");
    const body = JSON.stringify({
      model, temperature: cool ? 0.2 : 0.9, max_tokens: most, reasoning_effort: think ? "low" : "none",
      messages: [{ role: "system", content: system }, { role: "user", content: prompt }]
    });
    for (let round = 1; ; round += 1) {
      let response;
      try {
        response = await fetchImpl(endpoint, {
          method: "POST", signal: AbortSignal.timeout(timeoutMs), body,
          headers: { "content-type": "application/json", ...(token ? { authorization: `Bearer ${token}` } : {}) }
        });
      } catch (error) {
        throw problem(502, error?.name === "TimeoutError" ? "The storyteller took too long" : "The storyteller does not answer");
      }
      if (response.ok) return jsonIn(String((await response.json()).choices?.[0]?.message?.content || ""));
      if (round === 3 || ![429, 503].includes(response.status)) throw problem(502, `The storyteller refused (${response.status})`);
      await wait(pauseMs * round);
    }
  };
}

export function createStoryService({ dataDir, novelHome, novelData = "", teller, makePicture, read, look, log = () => {} }) {
  const library = createNovelOs({ home: novelHome, dataDir: novelData, log });
  const stories = createStories({
    dataDir, library, log, look,
    ask: createTeller(teller),
    paint: ({ prompt, size, seed, sketch }) => makePicture({ prompt, size, seed, look: "eink" }, sketch),
    read: async png => {
      const seen = await read(`data:image/png;base64,${png.toString("base64")}`);
      if (!seen) throw problem(503, "The handwriting could not be read just now. Try again");
      return seen;
    }
  });
  return { ...stories, stop: () => library.stop() };
}

/** Answers `/api/story/…`. `body()` gives the sent JSON, `picture(dataUrl)` the bytes of an image. */
export async function storyRoute(stories, { method, url, body, picture }) {
  const asked = name => url.searchParams.get(name) || "";
  const sent = method === "POST" ? await body() : {};
  const ink = () => {
    if (!sent.inkDataUrl) return null;
    const png = picture(sent.inkDataUrl);
    if (!png) throw problem(400, "That is not a picture");
    return png;
  };
  switch (`${method} ${path.posix.normalize(url.pathname).replace("/api/story/", "")}`) {
    case "GET shelf": return { json: await stories.shelf() };
    case "GET get": return { json: await stories.open(asked("id"), asked("since") ? Number(asked("since")) : -1) };
    case "GET journal": return { json: await stories.journal(asked("id")) };
    case "GET picture": return { png: await stories.picture(asked("id"), asked("name")) };
    case "POST new": return { json: await stories.start({ genre: sent.genre, world: sent.world, length: sent.length, hero: sent.hero, wish: sent.wish, dice: sent.dice !== false, ink: ink() }) };
    case "POST choose": return { json: await stories.choose(sent.id, { page: sent.page, index: sent.index, words: sent.words, ink: ink() }) };
    case "POST back": return { json: await stories.back(sent.id, sent.page) };
    case "POST retry": return { json: await stories.retry(sent.id, sent.drop === true) };
    case "POST remove": return { json: await stories.remove(sent.id) };
    default: throw problem(404, "Unknown Story route");
  }
}
