// Pictures for the Art screen: proofs of a sketch in several styles, and changes to one spot.
//
// The pictures come from a picture service on this network that speaks the OpenAI images API
// (Modesty's deploy/pictures). Proofs are made one after another; a newer sketch ends the round
// before it. They stay in memory until the owner opens one.
import crypto from "node:crypto";

const MAX_WORDS = 400;
const KEPT_ROUNDS = 3;
/** The shape of the drawing area on the tablet, for pictures made from words alone. */
const PAGE_SIZE = "1216x1046";

const PLACES = new Set(["the middle", "the top left", "the top", "the top right", "the left side", "the right side", "the bottom left", "the bottom", "the bottom right"]);

export const STYLES = [
  { id: "ink", label: "Ink", as: "ink drawing", look: "Fine black pen lines, cross-hatching in the shadows, deep blacks, clean white paper." },
  { id: "pencil", label: "Pencil", as: "pencil drawing", look: "Soft graphite shading from light to dark gray, visible pencil strokes, clean white paper." },
  { id: "woodcut", label: "Woodcut", as: "woodcut print", look: "Bold carved lines, strong solid blacks, white highlights cut out of the black." },
  { id: "manga", label: "Manga", as: "manga drawing", look: "Clean black outlines, gray screentone dots for the shadows, crisp and simple." }
];

/** How a new part is drawn so that it looks like the rest. "The same style" alone gives a smooth cartoon. */
const HANDS = {
  ink: "scratchy fine black pen lines of uneven weight, every shadow built from hatching and cross-hatching, bare white paper between the lines",
  pencil: "soft grainy graphite strokes, shading from light to dark gray, loose sketched edges",
  woodcut: "bold carved lines, large solid blacks, highlights cut out of the black in white",
  manga: "clean even black outlines, sparse detail, light gray dotted screentone for the shadows"
};

function problem(status, message) {
  return Object.assign(new Error(message), { status });
}

export function words(value, limit = MAX_WORDS) {
  return String(value || "").replace(/\s+/g, " ").trim().slice(0, limit);
}

/** What the picture model is told for one proof. Without a sketch the words are all it gets. */
export function proofPrompt(style, subject, sketched = true) {
  if (!sketched) return `A finished ${style.as} of ${subject}. No signature, no letters. ${style.look} Black and white only.`;
  return `Turn this rough sketch into a finished ${style.as}${subject ? ` of ${subject}` : ""}. `
    + "Keep the same composition, the same objects and the same places as in the sketch. "
    + `No signature, no letters. ${style.look} Black and white only.`;
}

/** A short title from the first words, for the strip and the gallery. */
export function titleFrom(subject) {
  const clean = words(subject, 60).replace(/^(a|an|the)\s+/i, "").replace(/[.!]+$/, "");
  return clean ? clean[0].toUpperCase() + clean.slice(1) : "Sketch";
}

/** What is known about a picture from its title in the gallery: "Cat at a window, ink". */
export function fromTitle(title) {
  const [, subject, label] = /^(.*?), *([a-z]+)$/i.exec(words(title, 120)) || [];
  const style = STYLES.find(s => s.id === label?.toLowerCase());
  return style ? { subject: /^(sketch|untitled)$/i.test(subject) ? "" : subject, hand: style.id } : { subject: "", hand: "" };
}

export function createArtProofs({ makePicture, store, look = async () => "", log = () => {} }) {
  const rounds = new Map();

  function get(id) {
    const round = rounds.get(String(id || ""));
    if (!round) throw problem(404, "These proofs are gone. Draw a little more to get new ones");
    return round;
  }

  function show(round) {
    return {
      round: round.id,
      title: titleFrom(round.subject),
      subject: round.subject,
      said: round.said,
      done: round.done,
      message: round.message,
      proofs: round.proofs.map(p => ({ style: p.id, label: p.label, state: p.state }))
    };
  }

  function stop(round) {
    round.over = true;
    round.abort.abort();
  }

  async function paint(round) {
    try {
      if (!round.subject) {
        const seen = await look(round.sketch, "Name what this rough sketch shows, as a picture title in plain words. "
          + "Two to eight words, no quotes, no style words. Example: a cat at a window at night").catch(() => "");
        // A model that has nothing to say must not end up in the picture.
        round.subject = /^(i |sorry|unclear|unknown|nothing)/i.test(seen) ? "" : words(seen, 90).replace(/^["']|["'.]+$/g, "");
      }
      for (const proof of round.proofs) {
        if (round.over) return;
        proof.state = "painting";
        const started = Date.now();
        const fields = { prompt: proofPrompt(proof, round.subject, Boolean(round.sketch)), look: "eink", seed: round.seed };
        if (!round.sketch) fields.size = PAGE_SIZE;
        proof.picture = await makePicture(fields, round.sketch, null, round.abort.signal);
        proof.state = "ready";
        log({ kind: "art-proof", style: proof.id, ms: Date.now() - started });
      }
    } catch (error) {
      if (round.over) return;
      round.message = error.message;
      for (const proof of round.proofs) if (proof.state !== "ready") proof.state = "failed";
      log({ kind: "art-proof-error", error: error.message });
    } finally {
      round.done = true;
    }
  }

  /** Starts proofs of a sketch, or of words alone. `first` is the style the owner opened last. */
  function start({ sketch = null, say = "", first = "" }) {
    if (!sketch?.length && !words(say)) throw problem(400, "Draw something, or say what it should be");
    for (const round of rounds.values()) stop(round);
    while (rounds.size >= KEPT_ROUNDS) rounds.delete(rounds.keys().next().value);
    const said = words(say);
    const round = {
      id: `round-${crypto.randomBytes(5).toString("hex")}`,
      sketch,
      said,
      subject: said,
      seed: crypto.randomInt(1 << 30),
      proofs: STYLES.map(style => ({ ...style, state: "waiting", picture: null })),
      message: "",
      done: false,
      over: false,
      abort: new AbortController()
    };
    round.proofs.sort((a, b) => Number(b.id === first) - Number(a.id === first));
    rounds.set(round.id, round);
    round.finished = paint(round);
    return show(round);
  }

  function picture(id, style) {
    const proof = get(id).proofs.find(p => p.id === style);
    if (!proof?.picture) throw problem(404, "This proof is not ready");
    return proof.picture;
  }

  /** Puts a proof into the gallery. A second tap on the same proof does not add it twice. */
  async function keep(id, style) {
    const round = get(id);
    const proof = round.proofs.find(p => p.id === style);
    if (!proof?.picture) throw problem(404, "This proof is not ready");
    proof.kept ||= store.importArtworkDataUrl(`data:image/png;base64,${proof.picture.toString("base64")}`, {
      title: `${titleFrom(round.subject)}, ${proof.label.toLowerCase()}`,
      prompt: round.subject
    }).catch(error => {
      proof.kept = null;
      throw error;
    });
    return (await proof.kept).entry;
  }

  async function ask(picture, question, limit) {
    return words(await look(picture, question, { maxTokens: 180 }).catch(error => {
      log({ kind: "art-look-error", error: error.message });
      return "";
    }), limit).replace(/^["']|["']$/g, "");
  }

  const small = text => text.replace(/^(An?|The|Two|Three|Some)\b/, first => first.toLowerCase());

  /** A wish in words as an instruction that fits this picture. Nothing when the answer is of no use. */
  async function readWish(picture, { wish, circled, known }) {
    const noted = (known.subject ? `This is ${circled ? "a part of " : ""}a picture titled "${known.subject}". ` : "") + (circled ? `The circle marks a spot in this picture. The owner wrote what should change there: "${wish}".`
      : `The owner wrote what should change in this picture: "${wish}".`);
    const said = await ask(picture, `${noted} The note is often a single word, and it is always about this picture. `
      + "Answer in one line with three parts and | between them. First what the picture shows, in three to ten words, without the pen marks. "
      + "Second how it is drawn, one word: ink (pen lines and hatching), pencil (soft gray strokes), woodcut (carved, large solid blacks) or manga (clean outlines, flat light grays). "
      + "Third one instruction for a picture editor: name who or what in the picture it is about, and how the new thing is part of the scene: what it sits on, stands in, holds, wears or replaces, "
      + "and its natural size next to something in the picture. Then a colon and at most fourteen words on how it looks. "
      + "People and animals are shown whole, with their body, doing something that fits the scene. The circle shows only the place, not the shape or the size. "
      + "Call the new thing by its plain full name, the one nobody can mistake for something else. "
      + "If the note can mean two things, take the one that fits this picture. A note about a person or an animal changes that one, it does not add another. "
      + "Examples: a full moon over a village | woodcut | Replace the moon with a hot-air balloon, as large as the moon was: a striped balloon with a small basket below. ; "
      + "a girl reading in a chair | pencil | Put stereo headphones on the girl's head, over her hair: two round ear cups and a band over the top. ; "
      + "a rowing boat on a lake | ink | Add a sailor sitting in the boat, holding the oars, half as tall as the boat is long: a man in a striped shirt and a cap. ; "
      + "a fox in the snow | ink | Remove the fox's tail, so that only the snow is there. "
      + "Do not mention the circle, the pen or the note.", 560);
    const [, shows, hand, order] = /^([^|]{4,120}?)[.]? *\| *(ink|pencil|woodcut|manga)\b[^|]{0,40}\| *([A-Z][^|]{8,}?)[ ;.]*$/.exec(said) || [];
    if (!order || /\b(sorry|cannot|unclear|circled?)\b/i.test(said)) return null;
    return { shows: small(shows), hand: known.hand || hand, order: `${order}.` };
  }

  /** What was drawn into the picture, as an instruction to finish it. */
  async function readDrawing(picture, wish) {
    const said = await ask(picture, "On this faded picture somebody made a rough drawing with a black pen"
      + `${wish ? ` and wrote: "${wish}"` : ""}. What is the black pen drawing meant to be? Answer with its plain name, then a colon and at most `
      + "twelve words on how it usually looks. Examples: a sun: a round disc with pointed rays all around. | "
      + "a pair of glasses: two round lenses in a dark frame with a bridge between them. | two birds: small birds with spread wings. "
      + "Only that line.", 280);
    // The name is what makes it draw the thing instead of keeping the scribble.
    const [, name, looks] = /^([^:|]{3,60}): *([^|]{4,200})$/.exec(said) || [];
    if (!name || /sorry|cannot|nothing|unclear/i.test(said)) return null;
    return { order: `A pen drawing of ${small(name)} was scribbled on this picture. Replace the scribble with ${small(name)}, finished and detailed: ${looks.replace(/[.]+$/, "")}.`
      + (wish ? ` The owner wants: ${wish.replace(/[.]+$/, "")}.` : "") };
  }

  /** Changes the see-through part of `mask` in a cut-out of the picture. Returns the cut-out. */
  async function change({ cut, mask = null, marked = null, want = "", marks = false, whole = false, place = "", title = "" }) {
    if (!cut?.length || !(mask?.length || whole)) throw problem(400, "The spot is missing");
    const wish = words(want);
    if (!wish && !marks) throw problem(400, "Say what should change");
    const spot = PLACES.has(place) ? place : "the middle";
    // A circle and words written with a drawing tool are a note too, and must not stay in the picture.
    let note = "";
    if (marks && marked) {
      const read = await ask(marked, "Somebody used a black pen on this faded picture. Did they write words with it? "
        + "Answer with exactly the handwritten words, or with NONE if they only drew something.", 200);
      if (/\p{L}{2}/u.test(read) && !/^none\b/i.test(read)) note = read.replace(/[.]+$/, "");
    }
    const plain = [wish.replace(/[.]+$/, ""), note].filter(Boolean).join(", ");
    const drawn = marks && !note;
    const known = fromTitle(title);
    const seen = drawn ? marked && await readDrawing(marked, wish) : await readWish(marked || cut, { wish: plain, circled: !whole, known });
    // The painter knows nothing but these words and the picture. Unless it is told that the picture is
    // there to be edited, it paints the wish on top of it.
    const hand = seen?.hand || known.hand;
    const style = STYLES.find(x => x.id === hand)?.as || "drawing";
    const about = `This is a finished ${style}${seen?.shows || known.subject ? ` of ${seen?.shows || small(known.subject)}` : ""}. Edit it, do not start a new one.`;
    let order = seen?.order;
    if (!order) {
      order = drawn ? `Somebody drew on this picture by hand with a pen${plain ? ` and wants: ${plain}` : ""}. Turn the rough pen marks into finished parts of the picture.`
        : whole ? `Change this in the drawing: ${plain}.` : `Change what is in ${spot} of this drawing: ${plain}.`;
    } else if (!whole && !marks && !/^(remove|erase|delete|take)\b/i.test(order)) {
      // Without this the new thing is drawn wherever it looks best.
      order += ` It goes in ${spot} of this drawing.`;
    }
    if (note) order += " The black pen circle and the handwritten words are only a note: erase them and restore the drawing behind them.";
    const fits = "It is part of the scene: natural size and angle, touching what it belongs to, hiding nothing else.";
    const same = "in the same black and white drawing style, with the same lines and shading. Keep everything else exactly the same.";
    const touch = hand ? `The same artist drew it with the same tool, as one ${style}: ${HANDS[hand]}.` : "Same black and white drawing style, with the same lines and shading.";
    // A drawing already shows where it goes and how large it is. Told more, the painter keeps its rough lines.
    const prompt = drawn ? `${order} Draw it complete and in its natural size, ${same}`
      : `${about} ${order} ${fits} ${touch} ${whole ? "Keep the composition and everything that was not mentioned." : "Keep everything else exactly the same."}`;
    const started = Date.now();
    const fields = { prompt, look: "eink" };
    // Glasses drawn from a circle around the eyes still need their other half.
    if (!whole) fields.spill = 1;
    const result = await makePicture(fields, cut, whole ? null : mask);
    log({ kind: "art-change", marks, note: Boolean(note), whole, understood: Boolean(seen), ms: Date.now() - started });
    return { picture: result, order };
  }

  return { start, show: id => show(get(id)), stop: id => stop(get(id)), picture, keep, change, finished: id => get(id).finished };
}
