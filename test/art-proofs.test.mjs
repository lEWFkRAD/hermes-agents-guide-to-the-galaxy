import assert from "node:assert/strict";
import test from "node:test";
import { STYLES, createArtProofs, fromTitle, proofPrompt, titleFrom } from "../lib/art-proofs.mjs";
import { createPictureService } from "../lib/picture-service.mjs";

const PNG = Buffer.concat([Buffer.from("89504e470d0a1a0a", "hex"), Buffer.alloc(200, 7)]);
const answer = (picture = PNG, status = 200) => new Response(
  JSON.stringify(status === 200 ? { data: [{ b64_json: picture.toString("base64") }] } : { error: { message: "the card is too warm" } }), { status });

function setup({ look = async () => "a cat at a window.", reply = () => answer() } = {}) {
  const asked = [];
  const kept = [];
  const proofs = createArtProofs({
    look,
    store: { importArtworkDataUrl: async (url, meta) => { kept.push(meta); return { entry: { id: `art-${kept.length}`, ...meta } }; } },
    makePicture: createPictureService({
      serviceUrl: "http://pictures.test/",
      fetchImpl: async (url, { body, signal }) => {
        const sent = typeof body === "string" ? new Map(Object.entries(JSON.parse(body))) : body;
        asked.push({ url, prompt: sent.get("prompt"), seed: sent.get("seed"), mask: sent.get("mask"), size: sent.get("size"), spill: sent.get("spill") });
        return reply(asked.length, signal);
      }
    })
  });
  return { proofs, asked, kept };
}

test("a sketch gets a name and one proof per style, all from the same seed", async () => {
  const { proofs, asked } = setup();
  const { round } = proofs.start({ sketch: PNG });
  await proofs.finished(round);
  const seen = proofs.show(round);
  assert.equal(seen.title, "Cat at a window");
  assert.deepEqual(seen.proofs.map(p => p.state), ["ready", "ready", "ready", "ready"]);
  assert.equal(asked[0].url, "http://pictures.test/v1/images/edits");
  assert.ok(asked.every(a => a.prompt.includes("of a cat at a window.")));
  assert.equal(new Set(asked.map(a => a.seed)).size, 1);
  assert.deepEqual(proofs.picture(round, "manga"), PNG);
});

test("what the owner says goes before what the model sees, and the style in use comes first", async () => {
  const { proofs, asked } = setup({ look: async () => assert.fail("not needed") });
  const { round } = proofs.start({ sketch: PNG, say: "our dog  Rex", first: "woodcut" });
  await proofs.finished(round);
  assert.ok(asked[0].prompt.startsWith("Turn this rough sketch into a finished woodcut print of our dog Rex."));
  assert.equal(proofs.show(round).proofs[0].style, "woodcut");
});

test("a newer sketch ends the round before it", async () => {
  const { proofs, asked } = setup({
    reply: (n, signal) => n > 1 ? answer() : new Promise((_, no) => signal.addEventListener("abort", () => no(signal.reason)))
  });
  const old = proofs.start({ sketch: PNG, say: "one" }).round;
  await new Promise(r => setTimeout(r, 5));
  const now = proofs.start({ sketch: PNG, say: "two" }).round;
  await Promise.all([proofs.finished(old), proofs.finished(now)]);
  assert.equal(asked.filter(a => a.prompt.includes("of one.")).length, 1);
  assert.equal(proofs.show(old).message, "");
  assert.ok(proofs.show(now).proofs.every(p => p.state === "ready"));
});

test("a refusal is said in words and keeps the proofs that were ready", async () => {
  const { proofs } = setup({ reply: n => n === 1 ? answer() : answer(null, 503) });
  const { round } = proofs.start({ sketch: PNG, say: "a boat" });
  await proofs.finished(round);
  const seen = proofs.show(round);
  assert.equal(seen.message, "the card is too warm");
  assert.deepEqual(seen.proofs.map(p => p.state), ["ready", "failed", "failed", "failed"]);
  assert.throws(() => proofs.picture(round, "pencil"), { status: 404 });
  assert.throws(() => proofs.show("round-x"), { status: 404 });
});

test("opening a proof twice keeps it once", async () => {
  const { proofs, kept } = setup();
  const { round } = proofs.start({ sketch: PNG });
  await proofs.finished(round);
  const [a, b] = await Promise.all([proofs.keep(round, "ink"), proofs.keep(round, "ink")]);
  assert.equal(a.id, b.id);
  assert.deepEqual(kept.map(k => k.title), ["Cat at a window, ink"]);
});

test("the painter is told which picture it is editing, whatever way the wish came in", async () => {
  const { proofs, asked } = setup({ look: async () => "A village under a full moon | woodcut | Replace the moon with a hot-air balloon: a striped balloon" });
  for (const ask of [{ mask: PNG, want: "balloon" }, { want: "balloon", whole: true }]) {
    await proofs.change({ cut: PNG, ...ask });
    const { prompt } = asked.at(-1);
    assert.ok(prompt.startsWith("This is a finished woodcut print of a village under a full moon. Edit it, do not start a new one. Replace the moon with a hot-air balloon"), prompt);
    assert.match(prompt, /It is part of the scene/);
    assert.match(prompt, /as one woodcut print: bold carved lines/);
  }
});

test("what the gallery knows about a picture goes before what the reader guesses", async () => {
  const questions = [];
  const { proofs, asked } = setup({ look: async (_, question) => { questions.push(question); return "a dock | ink | Add a boat on the water, as long as the dock is wide: a rowing boat"; } });
  await proofs.change({ cut: PNG, mask: PNG, want: "boat", title: "Old man fishing, pencil" });
  assert.match(questions[0], /^This is a part of a picture titled "Old man fishing"\./);
  assert.match(asked[0].prompt, /^This is a finished pencil drawing of a dock\..* as one pencil drawing: soft grainy graphite/);
  const deaf = setup({ look: async () => "" });
  await deaf.proofs.change({ cut: PNG, mask: PNG, want: "boat", title: "The old mill, woodcut" });
  assert.match(deaf.asked[0].prompt, /^This is a finished woodcut print of the old mill\. Edit it.* as one woodcut print: /);
  assert.deepEqual(fromTitle("Sketch, ink"), { subject: "", hand: "ink" });
  assert.deepEqual(fromTitle("Dogs, cats, manga"), { subject: "Dogs, cats", hand: "manga" });
  for (const title of ["", undefined, "A cat, asleep", "Sketch"]) assert.deepEqual(fromTitle(title), { subject: "", hand: "" });
});

test("the reader gets the owner's words and the picture with the circle on it", async () => {
  const marked = Buffer.concat([PNG, Buffer.from("circle")]);
  const questions = [];
  const { proofs } = setup({ look: async (picture, question) => { questions.push([picture, question]); return ""; } });
  await proofs.change({ cut: PNG, mask: PNG, marked, want: "hat" });
  await proofs.change({ cut: PNG, want: "hat", whole: true });
  assert.equal(questions[0][0], marked);
  assert.equal(questions[1][0], PNG);
  assert.ok(questions.every(([, q]) => q.includes('"hat"')));
});

test("a change says where it goes, and falls back to the owner's words", async () => {
  const clear = setup({ look: async () => "a village at night | ink | Replace the moon with a small hot-air balloon." });
  const order = async ask => (await clear.proofs.change({ cut: PNG, mask: PNG, want: "balloon", ...ask })).order;
  assert.equal(await order({}), "Replace the moon with a small hot-air balloon. It goes in the middle of this drawing.");
  assert.match(await order({ place: "the top left" }), /It goes in the top left of this drawing\.$/);
  assert.match(await order({ place: "my bank" }), /It goes in the middle of this drawing\.$/);
  assert.ok(clear.asked[0].mask);
  assert.equal(clear.asked[0].spill, "1", "a hat may reach past the circle");
  const gone = setup({ look: async () => "a fox | ink | Remove the tail, so that only the background is there." });
  assert.equal((await gone.proofs.change({ cut: PNG, mask: PNG, want: "no tail" })).order, "Remove the tail, so that only the background is there.");
  for (const look of [async () => "", async () => "Sorry, I cannot see a spot.", async () => "a fox | ink | Sorry, I cannot tell what is meant.", async () => "a fox | oil | Put a hat on the fox's head.",
    async () => "Replace the moon.", async () => { throw new Error("down"); }]) {
    const { proofs, asked } = setup({ look });
    assert.equal((await proofs.change({ cut: PNG, mask: PNG, want: "balloon." })).order, "Change what is in the middle of this drawing: balloon.");
    assert.ok(asked[0].prompt.startsWith("This is a finished drawing. Edit it, do not start a new one."));
  }
  await assert.rejects(clear.proofs.change({ cut: PNG, mask: PNG }), { status: 400 });
});

/** A reader that finds these handwritten words on the picture, and gives this answer to the second question. */
const reader = (written, then) => async (_, question) => /handwritten words, or with NONE/.test(question) ? written : then;

test("a circle and words written with a drawing tool are a note, not part of the picture", async () => {
  const { proofs, asked } = setup({ look: reader("hat", "a cat at a window | ink | Put a hat on the cat's head, between its ears: a small felt hat") });
  await proofs.change({ cut: PNG, mask: PNG, marked: PNG, marks: true });
  assert.match(asked[0].prompt, /^This is a finished ink drawing of a cat at a window\. Edit it, do not start a new one\. Put a hat on the cat's head, between its ears: a small felt hat\./);
  assert.match(asked[0].prompt, /handwritten words are only a note: erase them/);
  const lost = setup({ look: reader("hat", "") });
  assert.match((await lost.proofs.change({ cut: PNG, mask: PNG, marked: PNG, marks: true })).order, /^Change what is in the middle of this drawing: hat\..*erase them/);
});

test("a real drawing is finished where it is", async () => {
  const { proofs, asked } = setup({ look: reader("NONE", "A pair of glasses: two round lenses with a bridge.") });
  await proofs.change({ cut: PNG, mask: PNG, marked: PNG, marks: true });
  assert.ok(asked[0].prompt.startsWith("A pen drawing of a pair of glasses was scribbled on this picture. "
    + "Replace the scribble with a pair of glasses, finished and detailed: two round lenses with a bridge."), asked[0].prompt);
  assert.doesNotMatch(asked[0].prompt, /erase/);
  for (const then of ["", "Sorry, I cannot tell.", "unclear: a scribble"]) {
    const lost = setup({ look: reader("none", then) });
    assert.match((await lost.proofs.change({ cut: PNG, mask: PNG, marked: PNG, marks: true })).order, /pen marks into finished parts/);
  }
  assert.match((await proofs.change({ cut: PNG, mask: PNG, marks: true })).order, /pen marks into finished parts/);
});

test("words alone are enough for proofs, nothing at all is not", async () => {
  const { proofs, asked } = setup({ look: async () => assert.fail("there is no sketch to look at") });
  const { round } = proofs.start({ say: "a lighthouse in a storm" });
  await proofs.finished(round);
  assert.equal(asked[0].url, "http://pictures.test/v1/images/generations");
  assert.ok(asked[0].prompt.startsWith("A finished ink drawing of a lighthouse in a storm."));
  assert.equal(asked[0].size, "1216x1046");
  assert.ok(proofs.show(round).proofs.every(p => p.state === "ready"));
  assert.throws(() => proofs.start({ say: "  " }), { status: 400 });
});

test("a wish without a circle changes the whole picture", async () => {
  const { proofs, asked } = setup({ look: async () => "" });
  const done = await proofs.change({ cut: PNG, want: "make it night.", whole: true });
  assert.equal(done.order, "Change this in the drawing: make it night.");
  assert.equal(asked[0].mask, null);
  assert.equal(asked[0].spill, null);
  assert.match(asked[0].prompt, /Keep the composition/);
  await assert.rejects(proofs.change({ cut: PNG, want: "a hat" }), { status: 400 });
});

test("prompts and titles stay in plain words", () => {
  assert.ok(STYLES.every(s => proofPrompt(s, "").includes("No signature")));
  assert.equal(titleFrom("the old mill."), "Old mill");
  assert.equal(titleFrom(""), "Sketch");
});
