import assert from "node:assert/strict";
import test from "node:test";
import { createGameHelper, plain } from "../lib/games-play.mjs";

const png = Buffer.from("89504e470d0a1a0a", "hex");

test("the one who guesses never gets to know the word", async () => {
  const seen = [];
  const helper = createGameHelper({ look: async (_, question) => { seen.push(question); return "A tower."; }, ask: async ({ prompt }) => { seen.push(prompt); return { accept: false }; } });
  assert.deepEqual(await helper.guess({ png, word: "LIGHTHOUSE", wrong: ["candle", "Rocket"] }), { guess: "tower", right: false });
  assert.equal(seen.length, 2);
  assert.ok(!/lighthouse/i.test(seen[0]) && /candle, rocket/.test(seen[0]));
  assert.ok(/"lighthouse"/.test(seen[1]) && /"tower"/.test(seen[1]));
});

test("the same word counts without a judge, another name with one", async () => {
  let judged = 0;
  const helper = answer => createGameHelper({ look: async () => answer, ask: async () => { judged += 1; return { accept: true }; } });
  assert.deepEqual(await helper("The Palm Trees").guess({ png, word: "PALM TREE" }), { guess: "palm trees", right: true });
  assert.equal(judged, 0);
  assert.equal((await helper("sofa").guess({ png, word: "couch" })).right, true);
  assert.equal(judged, 1);
});

test("a wrong guess is not made twice, and a silent judge says no", async () => {
  const helper = createGameHelper({ look: async () => "a rocket", ask: async () => { throw new Error("away"); } });
  assert.deepEqual(await helper.guess({ png, word: "candle", wrong: ["Rockets"] }), { guess: "", right: false });
  assert.deepEqual(await helper.guess({ png, word: "candle" }), { guess: "rocket", right: false });
  await assert.rejects(helper.guess({ png: null, word: "candle" }), { status: 400 });
  await assert.rejects(createGameHelper({ look: async () => "", ask: async () => ({}) }).guess({ png, word: "x" }), { status: 503 });
  assert.equal(plain("It's an Ice-Cream cone!"), "ice cream cone");
});

test("words on a topic are clean, and too few are asked for again", async () => {
  const good = ["Trowel", "café", "ice cream", "TROWEL", "abc", ..."basil thyme onion garlic carrot pepper squash turnip radish celery".split(" ")];
  let round = 0;
  const helper = createGameHelper({ look: async () => "", ask: async () => (round += 1) === 1 ? { words: ["one"] } : { title: "Garden", words: [...good] } });
  const got = await helper.words({ topic: " my  garden " });
  assert.equal(round, 2);
  assert.deepEqual([got.title, got.words.length, got.words.slice(0, 2)], ["Garden", 12, ["TROWEL", "CAFE"]]);
  await assert.rejects(helper.words({ topic: "  " }), { status: 400 });
  await assert.rejects(createGameHelper({ look: async () => "", ask: async () => ({}) }).words({ topic: "x" }), { status: 502 });
});
