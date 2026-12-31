import assert from "node:assert/strict";
import test from "node:test";
import { STYLES, createArtProofs, proofPrompt, titleFrom } from "../lib/art-proofs.mjs";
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

test("a change names what is in the spot, and falls back to the owner's words", async () => {
  const clear = setup({ look: async () => "Replace the moon with a small hot-air balloon." });
  const done = await clear.proofs.change({ cut: PNG, mask: PNG, want: "balloon" });
  assert.equal(done.order, "Replace the moon with a small hot-air balloon. It goes in the middle of this drawing.");
  assert.match((await clear.proofs.change({ cut: PNG, mask: PNG, want: "balloon", place: "the top left" })).order, /It goes in the top left of this drawing\.$/);
  assert.match((await clear.proofs.change({ cut: PNG, mask: PNG, want: "balloon", place: "my bank" })).order, /It goes in the middle of this drawing\.$/);
  const gone = setup({ look: async () => "Remove the tail, so that only the background is there." });
  assert.equal((await gone.proofs.change({ cut: PNG, mask: PNG, want: "no tail" })).order, "Remove the tail, so that only the background is there.");
  assert.ok(clear.asked[0].mask);
  assert.equal(clear.asked[0].spill, "1", "a hat may reach past the circle");
  for (const look of [async () => "", async () => "Sorry, I cannot see a spot.", async () => { throw new Error("down"); }]) {
    const { proofs } = setup({ look });
    assert.equal((await proofs.change({ cut: PNG, mask: PNG, want: "balloon." })).order, "In the middle of this drawing: balloon.");
  }
  await assert.rejects(clear.proofs.change({ cut: PNG, mask: PNG }), { status: 400 });
  assert.match((await clear.proofs.change({ cut: PNG, mask: PNG, marks: true })).order, /pen marks into finished parts/);
  const drawn = async said => (await setup({ look: async () => said }).proofs.change({ cut: PNG, mask: PNG, marked: PNG, marks: true })).order;
  assert.equal(await drawn("A sun: a round disc with pointed rays."), "A pen drawing of a sun was scribbled on this picture. "
    + "Replace the scribble with a sun, finished and detailed: a round disc with pointed rays.");
  assert.match(await drawn("Sorry: I cannot tell what this is."), /pen marks into finished parts/);
  assert.match(await drawn(""), /pen marks into finished parts/);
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
  const { proofs, asked } = setup({ look: async () => assert.fail("there is no spot to look at") });
  const done = await proofs.change({ cut: PNG, want: "make it night.", whole: true });
  assert.equal(done.order, "Change this drawing: make it night.");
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
