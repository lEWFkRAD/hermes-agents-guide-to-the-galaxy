// The games that need a player at the other end: guessing drawings and finding words on a topic.
// Everything is asked of the model on this machine.

const refuse = (status, message) => Object.assign(new Error(message), { status });

/** "A lighthouse." and "Lighthouses" are the same guess. */
export function plain(text) {
  return String(text || "").toLowerCase().replace(/[^a-z' -]/g, " ").replace(/-/g, " ").replace(/\s+/g, " ").trim()
    .replace(/^(it is|it's|this is|maybe|perhaps|is it)\s+/, "").replace(/^(a|an|the|some)\s+/, "");
}

const single = text => plain(text).split(" ").map(w => w.length > 3 && w.endsWith("s") && !/(ss|us|is)$/.test(w) ? w.slice(0, -1) : w).join(" ");

export function createGameHelper({ look, ask }) {
  /** Names what a drawing shows. The word goes to the judge alone, never to the one who guesses. */
  async function guess({ png, word, wrong = [] }) {
    const target = plain(word);
    if (!png) throw refuse(400, "There is no drawing");
    if (!target) throw refuse(400, "There is no word");
    const past = [...new Set((Array.isArray(wrong) ? wrong : []).map(plain).filter(Boolean))].slice(-14);
    const answer = await look(png, [
      "This is a pen drawing from a game of draw and guess. It is made in a hurry and may be unfinished.",
      "Name the one thing, person, animal, place or event it shows, in one to three words. Take the most likely one, and be specific where the drawing is.",
      past.length ? `These guesses were wrong, so name something else: ${past.join(", ")}.` : "",
      "Answer with the name alone."
    ].filter(Boolean).join(" "));
    if (!answer) throw refuse(503, "Modesty cannot see right now. Draw on and try again");
    const said = plain(answer).split(" ").slice(0, 4).join(" ");
    if (!said || past.map(single).includes(single(said))) return { guess: "", right: false };
    return { guess: said, right: single(said) === single(target) || await same(said, target) };
  }

  async function same(said, target) {
    try {
      const { accept } = await ask({
        system: "You are the fair judge of a drawing game. You answer with one JSON object and nothing else.",
        prompt: `The word to draw was "${target}". The guess was "${said}". Accept the guess when it names the same thing in other words, or more exactly. Refuse it when it is only something similar, only a part of it, or something more general.\n\nExamples: word "boat", guess "sailboat": accept. Word "sailboat", guess "boat": refuse. Word "couch", guess "sofa": accept. Word "castle", guess "tower": refuse.\n\nAnswer: {"accept":true} or {"accept":false}`,
        cool: true, most: 60
      });
      return accept === true;
    } catch {
      return false;
    }
  }

  /** Words for a Word Search on any topic. */
  async function words({ topic }) {
    const about = String(topic || "").replace(/\s+/g, " ").trim().slice(0, 80);
    if (!about) throw refuse(400, "Which topic?");
    for (let round = 1; ; round += 1) {
      const got = await ask({
        system: "You make word puzzles. You answer with one JSON object and nothing else.",
        prompt: `Topic: ${about}\n\nGive 26 words that belong to this topic and that a player will enjoy finding: names, things, places, actions. Each is a single word of 4 to 12 letters without spaces, hyphens, digits or accents, and no word is part of another. Also give a short title of one to three words.\n\nAnswer: {"title":"…","words":["…"]}`,
        think: true, most: 4000
      });
      const list = [...new Set((Array.isArray(got.words) ? got.words : []).map(w => String(w).normalize("NFD").replace(/[\u0300-\u036f]/g, "").trim().toUpperCase()))].filter(w => /^[A-Z]{4,12}$/.test(w));
      const title = String(got.title || about).replace(/\s+/g, " ").trim().slice(0, 28);
      if (list.length >= 12) return { title, words: list.slice(0, 26) };
      if (round === 2) throw refuse(502, "There are not enough words on that. Try a wider topic");
    }
  }

  return { guess, words };
}
