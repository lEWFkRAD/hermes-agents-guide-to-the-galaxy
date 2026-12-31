// What the storyteller is told, and how its pages are checked. No state and no network in here.
//
// A story is planned once, with its secret and its endings, and then written page by page. What is
// true in it comes from the story library before every page (see story.mjs).

// Letters of other alphabets that look like ours slip in now and then.
const TWINS = { а: "a", с: "c", е: "e", о: "o", р: "p", х: "x", у: "y", і: "i", ѕ: "s", А: "A", В: "B", С: "C", Е: "E", Н: "H", К: "K", М: "M", О: "O", Р: "P", Т: "T", Х: "X" };
const text = (value, limit) => String(value ?? "").replace(/[\u0400-\u04ff]/g, letter => TWINS[letter] || "").replace(/\s+/g, " ").trim().slice(0, limit);
const pick = (list, count, random) => {
  const left = [...list];
  return Array.from({ length: Math.min(count, left.length) }, () => left.splice(Math.floor(random() * left.length), 1)[0]);
};

export const LENGTHS = { short: 8, medium: 14, long: 22 };

export const GENRES = [
  { id: "mystery", label: "Mystery", kind: "mystery", blurb: "Clues, suspects, one liar",
    voice: "A fair puzzle. The clues stand on the page where a careful reader can catch them, and the wrong suspects are likeable.",
    picture: "pen and ink illustration from an old detective novel", ink: "Fine black lines, gray wash in the shadows, one strong light." },
  { id: "ghost", label: "Ghost Story", kind: "ghost story", blurb: "Quiet, cold, close",
    voice: "Quiet dread. Ordinary rooms where one thing is wrong. The dead want something simple.",
    picture: "aquatint etching", ink: "Deep soft blacks, grainy grays, a single pale light." },
  { id: "fantasy", label: "Fantasy", kind: "fantasy story", blurb: "Old magic with a price",
    voice: "One strange rule of magic, and it costs something. Nobody is chosen and nothing was foretold. Working people, weather, food, tools.",
    picture: "woodcut print", ink: "Bold carved lines, strong solid blacks, white highlights cut out of the black." },
  { id: "sea", label: "Sea Voyage", kind: "story of the sea", blurb: "Salt, charts, a hard crew",
    voice: "Salt, rope and weather. A crew under strain and a chart that lies. Sailors who talk little and joke dryly.",
    picture: "copper engraving from an old book of voyages", ink: "Fine parallel lines, dramatic sky and water, crisp detail." },
  { id: "space", label: "Space", kind: "story in space", blurb: "Far out, few spare parts",
    voice: "Lonely, practical, exact. Machines break in believable ways. One true wonder, met by people with chores to do.",
    picture: "black and white ink illustration from a 1950s science magazine", ink: "Hard shadows, stippled skies, clean machinery." },
  { id: "western", label: "Western", kind: "western", blurb: "Dust, debts, few words",
    voice: "Dry and slow until it is not. Debts, horses, heat. People say half of what they mean.",
    picture: "scratchboard illustration", ink: "White lines scratched from black, hard sun, long shadows." },
  { id: "fairy", label: "Fairy Tale", kind: "fairy tale", blurb: "Bargains with teeth",
    voice: "Told as plainly as an old tale. Bargains are kept to the letter. Animals may speak and are not cute.",
    picture: "pen drawing from a Victorian book of fairy tales", ink: "Dense cross-hatching, gnarled trees, fine costume detail." },
  { id: "spy", label: "Spy Story", kind: "spy story", blurb: "Cover names, cold rooms",
    voice: "Cold rooms, cover names, trains. Everybody lies a little and one of them lies about everything.",
    picture: "brush and ink drawing, film noir", ink: "Heavy black shapes, hard slanting light, wet streets." }
];

/** How pictures look for stories set in one of the library's own books. */
const OWN_WORLD = { picture: "detailed pen and ink illustration", ink: "Fine lines, deep blacks, strong light and shadow, rich costume and machinery detail." };
/** A book can have its own look: {"<book id>": {"picture": "...", "ink": "..."}}. */
const WORLD_STYLES = (() => {
  try {
    return JSON.parse(process.env.DIARY_STORY_WORLD_STYLES || "{}") || {};
  } catch {
    return {};
  }
})();

export function genreOf(id) {
  return GENRES.find(genre => genre.id === id) || null;
}

export function pictureStyle(story) {
  if (story.world) return { ...OWN_WORLD, ...WORLD_STYLES[story.world.id] };
  return genreOf(story.genre) || GENRES[0];
}

// Two or three of these go into every plan. Left alone, a model tells the same story each time.
const THINGS = ["a tin of buttons", "a door key with a paper tag", "a piano with one silent key", "a ledger with a page cut out", "a jar of river sand", "a dog that belongs to nobody", "a wedding coat, never worn", "a box of glass slides", "a bell without a clapper", "a map drawn from memory", "a stopped kitchen clock", "a sack of seed potatoes", "a letter returned unopened", "a set of false teeth", "a barometer that is always right", "a child's sled", "a bucket of blue paint", "a list of nine names", "a cracked soup tureen", "a spool of copper wire", "a beehive in a coffin", "a ticket for yesterday", "a knitted glove for a six-fingered hand", "a borrowed ladder", "a photograph with one face scratched out", "a crate marked RETURN", "a wheel of cheese used as a safe", "a pair of spectacles that fit everybody", "a hand-drawn deck of cards with one too many", "a lantern that burns under water"];
const PLACES = ["a ferry landing in fog", "a salt works", "a hotel closed for the season", "a drowned village at low water", "a post office at the end of a line", "a quarry with one wall painted", "a bathhouse", "a school with a single pupil", "a rope factory", "an ice house in summer", "a court that sits at night", "a railway bridge under repair", "an orchard inside a wall", "a tower built for no reason", "a market that moves every week", "a hospital for clocks", "an inn with thirteen doors", "a dry dock", "a weather station", "a mill that grinds nothing", "a chapel used as a barn", "a tunnel with a warm wind", "a toll house nobody passes", "a theatre with the set still up"];
const TROUBLES = ["somebody has come back who should not have", "a debt is called in a day early", "everyone remembers a thing that did not happen", "the only witness is a child who is proud of lying", "two people claim the same name", "something was delivered to the wrong house", "a small theft hides a large one", "a promise made for somebody else falls due", "the person in charge has been gone for a week and nobody says so", "the water is rising and the gate is locked from outside", "an honest person has done something bad for a good reason", "a stranger knows how the day will end", "the thing they are hunting is protecting something", "someone is being paid to do nothing", "the wrong person was buried", "a message was sent a hundred years late", "the friend and the enemy want the same thing", "a rule everybody keeps turns out to have a reason"];
const TRADES = ["a ferry pilot", "a piano tuner", "a bone-setter", "a lamplighter", "a retired burglar", "a kite maker", "a night nurse", "a well digger", "a map seller who has never travelled", "a bridge painter", "a rat catcher", "a stage magician between shows", "a mountain guide with a bad knee", "a letter carrier", "a cook on her first ship", "a diver", "a bell founder", "a horse thief trying to stop", "a clock mender", "a glass eye maker", "a lighthouse relief keeper", "a bounty hunter who hates riding", "a beekeeper", "a locksmith", "a travelling dentist", "a boxer who lost yesterday", "a runaway heir", "a chimney sweep", "a radio operator", "a puppeteer", "a smuggler's bookkeeper", "a falconer"];
const NAMES = ["Ansel", "Birgit", "Caspar", "Dorothea", "Edmund", "Fenna", "Gideon", "Hettie", "Ivo", "Josefa", "Kasimir", "Lotte", "Mungo", "Nell", "Osric", "Petra", "Quill", "Rosalind", "Silas", "Tamsin", "Ulf", "Verity", "Wendell", "Yusuf", "Zelda", "Abel", "Bettina", "Cormac", "Delphine", "Ezra", "Florrie", "Gus", "Hanne", "Ignatius", "Joan", "Kit", "Leopold", "Maud", "Niko", "Odile", "Percival", "Ruth", "Stellan", "Tove", "Una", "Viktor", "Wilhelmina", "Amara", "Bao", "Chidi", "Darya", "Emeka", "Farid", "Goran", "Ines", "Jamal", "Katya", "Leila", "Mateo", "Noor", "Omar", "Priya", "Rafael", "Sanna", "Teodor", "Yara"];
const SURNAMES = ["Pell", "Quist", "Harker", "Okafor", "Brandt", "Lune", "Sorrel", "Vane", "Marsh", "Ito", "Kestrel", "Dunmore", "Abara", "Fitch", "Grell", "Holloway", "Jessop", "Kovac", "Lindqvist", "Mott", "Nakamura", "Orme", "Pascoe", "Rook", "Sands", "Tillery", "Umber", "Voss", "Wick", "Yarrow", "Zeller", "Bright", "Crane", "Dace", "Fell", "Gage"];

export function sparks(random = Math.random) {
  return {
    trade: pick(TRADES, 1, random)[0],
    thing: pick(THINGS, 1, random)[0],
    place: pick(PLACES, 1, random)[0],
    trouble: pick(TROUBLES, 1, random)[0],
    names: pick(NAMES, 9, random).map((name, i, all) => (i < 6 ? `${name} ${pick(SURNAMES, 1, random)[0]}` : all[i]))
  };
}

const STORYTELLER = `You are Modesty, and you tell adventures in which the reader decides what happens. One reader sits with the book, reads a page, and chooses. They should want to turn the page.

How you write:
- "You", present tense. Plain, exact words. Be clear before you are clever: the reader always knows where they are, who is there, what they are trying to do and what will happen if they fail.
- What can be seen, heard, smelled and touched. Real things with their names: a tin of roofing nails, not "supplies".
- People talk, and want something while they talk. They answer plainly, unless they hide something; then they avoid the subject or lie. A habit of speech or of the hands shows once in a while, not on every page.
- Something happens on every page that cannot be taken back: somebody arrives, a thing is found, a door shuts, a lie comes out. Danger is real and comes closer.
- Dry humour. Trust the reader to notice things, and never explain them.
- When something has a price or goes wrong, show it happen. Never say that it cost something or that something changed.
- At most one comparison on a page. No "not this but that". No lists of three for the sound of it. No rhetorical questions. No sentence that explains a feeling or what the page means.
- Never: held breath, pounding hearts, shivers down a spine, silence that hangs or presses, air thick with anything, something shifting, eyes that gleam, knuckles going white, whispers of the past, a hum felt in the bones, the smell of ozone.
- For the whole family: danger and death may happen, but no gore and nothing sexual.
- The story never mentions the book, the reader, pages, dice or choices.`;

// For the tone. A story gets one of another kind than its own, and may not borrow from it.
const PIECES = [
  ["sea", `The ferry is halfway across when the ferryman stops rowing.
"That's as far as I was paid for," he says. He ships the oars, takes an apple from his coat and polishes it on his sleeve. Behind him the far bank is a row of lanterns, and one of them is coming down to the water.
You offer him your watch. He holds it to his ear, nods, and drops it into a bag where others are ticking.
"Paid by whom?"
"Lady in a green hat. Said you'd be along. Said you'd offer the watch." He points the apple at the bench under you. "Said you'd want to look under there, too, but not until the lantern stopped."
The lantern stops.`],
  ["mystery", `Mrs. Abara has laid a place for you between the two suspects.
"Soup first," she says.
The brothers have not touched theirs. The older one watches your spoon. The younger one watches the older one. On the shelf behind them stand six blue cups, and a clean ring in the dust where a seventh stood.
You eat. It is very good soup.
"Somebody washed up on Tuesday," you say.
The younger brother puts both hands under the table.`],
  ["fairy", `The bear has been waiting at the crossroads since morning, and he has brought a chair.
"For you," he says. "It is a long story."
You stay on your feet. Snow has filled the ruts, and there is one line of tracks in it, yours. "How did you get here?"
"That is the story." He sits down on the chair himself. It holds. "I was a customs officer. Do you have anything to declare?"
You have the queen's left shoe inside your coat. You say no.
The bear takes out a pencil and writes that down.`]
];

function piece(story) {
  const [, tone] = PIECES.filter(([genre]) => genre !== story.genre)[(story.seed || 0) % 2];
  return `A piece from another story, for the tone alone. Borrow no person, thing or phrase from it:\n<piece>\n${tone}\n</piece>`;
}

const string = { type: "string" };
const list = (items, least, most) => ({ type: "array", items, minItems: least, maxItems: most });
const object = properties => ({ type: "object", additionalProperties: false, required: Object.keys(properties), properties });

const filled = { type: "string", minLength: 1 };

export const IDEA_SCHEMA = object({ title: filled, premise: filled, truth: filled, danger: filled, decision: filled });

export const PLAN_SCHEMA = object({
  title: filled,
  premise: filled,
  setting: filled,
  truth: filled,
  danger: filled,
  hero: object({ name: filled, who: filled, wants: filled, talent: filled, look: filled }),
  people: list(object({ name: filled, met: { type: "string", enum: ["early", "late"] }, part: { type: "string", enum: ["antagonist", "supporting", "minor"] }, known: filled, secret: filled, wants: filled, speaks: filled, look: filled }), 3, 4),
  places: list(object({ name: filled, known: filled, secret: filled, look: filled }), 3, 4),
  things: list(object({ name: filled, known: filled, secret: filled }), 1, 2),
  questions: list(object({ question: filled, answer: filled }), 3, 3),
  clues: list(filled, 5, 6),
  turns: object({ start: filled, first_turn: filled, middle: filled, dark: filled, last: filled }),
  endings: list(object({ name: filled, how: filled }), 4, 4),
  cover: filled
});

export const PAGE_SCHEMA = object({
  title: string,
  paragraphs: list(filled, 1, 12),
  choices: list(object({ do: filled, risky: { type: "boolean" }, talent: { type: "boolean" } }), 0, 3),
  die_used: { type: "boolean" },
  ending: object({ over: { type: "boolean" }, name: string, kind: { type: "string", enum: ["none", "good", "bitter", "bad"] }, note: string })
});

export const RECORD_SCHEMA = object({
  summary: filled,
  picture: object({ shows: filled, people: list(string, 0, 3), place: string }),
  new: list(object({ kind: { type: "string", enum: ["character", "location", "item"] }, name: filled, known: string, look: string }), 0, 3),
  changes: list(object({ name: filled, status: { type: "string", enum: ["same", "alive", "hurt", "dead", "lost", "destroyed", "gone"] }, learned: string }), 0, 5),
  questions: list(object({ number: { type: "number" }, answered: { type: "boolean" }, note: string }), 0, 3),
  carrying: list(string, 0, 6),
  facts: list(string, 0, 3),
  clashes: list(string, 0, 3)
});

/** The shape of an answer, written out for the model: it is told the exact keys. */
export function skeleton(schema) {
  if (schema.enum) return JSON.stringify(schema.enum.join("|"));
  if (schema.type === "string") return '"..."';
  if (schema.type === "boolean") return "true|false";
  if (schema.type === "number") return "1";
  if (schema.type === "array") return `[${skeleton(schema.items)}, ...]`;
  return `{${Object.entries(schema.properties).map(([key, value]) => `"${key}": ${skeleton(value)}`).join(", ")}}`;
}

/** What is missing in an answer, or of the wrong kind. Lists that are too long are cut to size. */
export function misshapen(schema, value, at = "the answer") {
  if (schema.minLength && typeof value === "string" && !value.trim()) return [`${at} is empty`];
  if (schema.type === "string") return typeof value === "string" && (!schema.enum || schema.enum.includes(value)) ? [] : [`${at} must be ${schema.enum ? `one of ${schema.enum.join(", ")}` : "text"}`];
  if (schema.type === "boolean") return typeof value === "boolean" ? [] : [`${at} must be true or false`];
  if (schema.type === "number") return Number.isFinite(Number(value)) ? [] : [`${at} must be a number`];
  if (schema.type === "array") {
    if (!Array.isArray(value)) return [`${at} must be a list`];
    if (value.length > schema.maxItems) value.length = schema.maxItems;
    if (value.length < schema.minItems) return [`${at} needs at least ${schema.minItems} entries`];
    return value.flatMap((item, i) => misshapen(schema.items, item, `${at}[${i}]`));
  }
  if (!value || typeof value !== "object" || Array.isArray(value)) return [`${at} must be an object`];
  return Object.entries(schema.properties).flatMap(([key, inner]) => (key in value || inner.minItems === 0 ? misshapen(inner, (value[key] ??= inner.minItems === 0 ? [] : value[key]), at === "the answer" ? key : `${at}.${key}`) : [`${at === "the answer" ? key : `${at}.${key}`} is missing`]));
}

/** The world of one of the library's own books, as the planner gets to read it. */
export function worldNotes(book, codex) {
  const bible = Object.entries(book.bible || {}).map(([key, value]) => `${key.replace(/_/g, " ")}: ${typeof value === "string" ? value : JSON.stringify(value)}`).join("\n");
  const people = codex.map(entry => `- ${entry.kind} ${entry.name}${entry.role ? ` (${entry.role})` : ""}: ${text(entry.summary, 220)} ${text(Object.entries(entry.facts || {})
    .filter(([key, value]) => !["id", "id_in_scripts", "lines_spoken", "log", "scenes_here"].includes(key) && value)
    .map(([key, value]) => `${key}: ${typeof value === "string" ? value : JSON.stringify(value)}`).join("; "), 260)}`);
  const events = (book.chapters || []).map(chapter => text(chapter.synopsis, 160)).filter(Boolean).slice(0, 40).join(" / ");
  return [
    `"${book.project.title}", ${book.project.genre}. ${book.project.premise}`,
    bible.slice(0, 3000), "People, places and lore:", people.join("\n").slice(0, 9000),
    events && !/script file/.test(events) ? `What happens in the book: ${events.slice(0, 3000)}` : ""
  ].filter(Boolean).join("\n");
}

const setIn = (story, world) => (world
  ? `It is set in the world of this book:\n<book>\n${world}\n</book>\nKeep to that world and its voice. One or two of its people may appear, exactly as they are described there, and nothing may contradict it. The story itself is new, small and complete: a side road, not the plot of the book.`
  : `It is a ${genreOf(story.genre).kind}. ${genreOf(story.genre).voice}`);

const asked = story => [
  story.hero.name ? `The reader's hero is called ${story.hero.name}.` : "",
  story.wish ? `The reader asked for this, and it matters more than anything else here: "${story.wish}"` : ""
];

const SECRET = `A good secret:
- is one thing that one person did, or is, for a reason the reader will understand. A child could repeat it after hearing it once, and would say "oh!".
- makes everything odd in the story plain once it is known.
- puts the hero before a real decision, where both sides cost something.
A good danger has a time: it will happen tonight, at high water, when the train comes. It can be seen coming closer.
This is an adventure, so there are places to go, things to try and somebody to be afraid of. No paperwork, no wages, no property law.`;

/** One rough idea. Several are made at once, and the plan is built on the best. */
export function ideaPrompt(story, { spark, examples = [], world = "" }) {
  return [
    `Think of one idea for a story in which the reader decides what happens. ${setIn(story, world)}`,
    `Start from ${spark.thing}, and this trouble: ${spark.trouble}.${world ? "" : ` The hero may be ${spark.trade}. It may begin at ${spark.place}.`} Drop what does not fit.`,
    ...asked(story), SECRET,
    examples.length ? `Two that work well, to show the size of it. Yours is quite another story:\n${examples.map(one => `- "${one.title}": ${one.premise} The secret: ${one.truth} The danger: ${one.danger} The decision: ${one.decision}`).join("\n")}` : "",
    "- title: two to four words that belong to this story alone. Not \"The X of Y\".\n- premise: who the hero is, what they came for, and what is wrong. Two short sentences.\n- truth: the secret. Two plain sentences: who did what, and why.\n- danger: what will happen, and when, if the hero does nothing.\n- decision: what the hero has to decide in the end, and what each side costs.",
    `Answer with JSON in exactly this shape:\n${skeleton(IDEA_SCHEMA)}`
  ].filter(Boolean).join("\n\n");
}

export function planPrompt(story, { seed = null, ideas = [], names, world = "" }) {
  const base = seed
    ? `This is the heart of it. Keep its secret, its danger and its decision, and make everything around them your own:\n"${seed.title}": ${seed.premise}\nThe secret: ${seed.truth}\nThe danger: ${seed.danger}\nThe decision: ${seed.decision}`
    : `Here are ${ideas.length} rough ideas. Take the one with the clearest secret and the hardest decision, mend what does not add up, and build the story on it. Leave the others alone.\n${ideas.map((idea, i) => `${i + 1}. "${idea.title}": ${idea.premise} The secret: ${idea.truth} The danger: ${idea.danger} The decision: ${idea.decision}`).join("\n")}`;
  return [
    `Plan a story of ${story.length} pages. ${setIn(story, world)}`,
    ...asked(story),
    base,
    SECRET,
    `Keep it small. Three people besides the hero, or four; every one of them needs the secret to stay hidden, or to come out.${world ? "" : ` Take their names from this list: ${names.join(", ")}. If those do not suit the time and place, find plain ones that do.`}`,
    `What the fields are for:
- title: two to four words that belong to this story alone. Not "The X of Y".
- premise: two short sentences for the back of the book, to "you". Who the hero is, what they came for, what is wrong. Give nothing away.
- setting: when and where, and how it looks. Two sentences.
- truth: the secret, in two plain sentences: who did what, and why.
- danger: what will happen, and when, if the hero does nothing. One sentence.
- hero: name: a first name and a family name; who: their trade and why they are here today, as "you"; wants: one thing they want today; talent: one or two words for one thing that helps in risky moments, like climbing or bluffing; look: how to draw them, under 25 words.
- people: name; met: early, or late for somebody whose being there at all is part of the secret (people met late are not named or hinted at before the middle); part; known: what anybody sees at first sight, one sentence, no hint of the secret; secret: what they hide; wants: what they want from the hero; speaks: their way of talking, under 12 words; look: age, build, hair, clothes and one odd thing, under 30 words, so that an illustrator draws the same person each time.
- places: four, each with something to do in it, near enough to walk between. known and look: one sentence each. secret: what can be found there.
- things: one or two. known, and the secret that makes it matter later.
- questions: exactly three things the reader will wonder about, each a short question, with the true answer. The first is a small one and is answered early, the second past the middle; the third is the secret itself and comes last. No question gives an answer away.
- clues: six things the hero can come across, in the order they are found. Each is something to see, hear or hold that points to the truth and does not explain it: a wet coat on a dry day, not "proof that he was out". One short sentence each, no conclusions.
- turns: one sentence each. start: what is happening on page one, already in motion. first_turn. middle: what the reader believed turns out to be wrong. dark: the worst moment. last: the decision that settles it.
- endings: four quite different ways it can end, each earned by how the reader plays. name: two to five words. At least one good and one bad.
- cover: one striking image for the cover. No names, no letters.`,
    `Fill in every field. Answer with JSON in exactly this shape:\n${skeleton(PLAN_SCHEMA)}`
  ].filter(Boolean).join("\n\n");
}

export function planSystem() {
  return `${STORYTELLER}\n\nRight now you only plan. A good plan is small and strange and fits together.`;
}

const part = (n, of) => n / of;

/** What this page has to do in the story. */
export function beat(n, of, plan) {
  const turns = plan.turns;
  const first = Math.max(2, Math.round(of * 0.25)), middle = Math.max(3, Math.round(of * 0.5)), dark = Math.max(4, Math.round(of * 0.75));
  if (n === 1) return `This is the first page. ${turns.start} Begin in the middle of it, no waking up, no weather report. By the end of the page the reader knows, from what is done and said, who they are, why they are here, what is odd, and what will happen when: ${plan.danger}`;
  if (n >= of) return "This is the last page. End the story now, with the ending the reader has earned by what they did. Answer what is still open, and stop on a clear picture, not on a lesson.";
  if (n === of - 1) return `The last test, one page before the end: ${turns.last} The choices decide how it ends.`;
  if (n === first) return `The first turn comes on this page: ${turns.first_turn}`;
  if (n === middle) return `The middle. What the reader believed turns out to be wrong: ${turns.middle}`;
  if (n === dark) return `The dark moment: ${turns.dark}`;
  if (part(n, of) < 0.25) return "Still early. Let the reader meet people and find the first real clue.";
  if (part(n, of) < 0.5) return "The trouble grows. Somebody acts against the hero, or helps for a reason of their own.";
  if (part(n, of) < 0.75) return "What the hero did earlier comes back, for good or ill. Pieces begin to fit.";
  return "Everything draws together. No new people, no new mysteries.";
}

export const mayEnd = (n, of) => n >= of - 1 || (n >= 5 && part(n, of) >= 0.75);

const ROLLS = [
  [2, "terrible", "it goes as wrong as it can, in a way nobody expected"],
  [7, "goes wrong", "it fails, and things are worse than before"],
  [13, "at a cost", "it works, but it costs something: time, trust, a thing, a wound"],
  [19, "works", "it works well"],
  [99, "splendid", "it works better than anybody hoped, and brings something extra"]
];

/** Throws the die for something that can go wrong. */
export function throwDie(talent, random = Math.random) {
  const die = 1 + Math.floor(random() * 20);
  const bonus = talent ? 3 : 0;
  const total = die + bonus;
  const [, word, means] = die === 20 ? ROLLS[4] : die === 1 ? ROLLS[0] : ROLLS.find(([most]) => total <= most);
  return { die, bonus, total, word, means };
}

/** From which page on somebody's secret may come out: small ones first, the antagonist's last. */
function secretsOpen(story) {
  const order = [...story.plan.people].sort((a, b) => (a.part === "antagonist") - (b.part === "antagonist") || (a.part !== "minor") - (b.part !== "minor"));
  const steps = [0.35, 0.5, 0.65, 0.85];
  const open = new Map(order.map((person, i) => [person.name, Math.round(story.length * (person.part === "antagonist" ? 0.7 : steps[i]))]));
  for (const thing of [...story.plan.places, ...story.plan.things]) open.set(thing.name, Math.round(story.length * 0.3));
  return open;
}

/** The clues for this page: each comes up once, spread from the second page to the last test. */
export function cluesFor(n, of, clues) {
  const span = Math.max(1, of - 4);
  return clues.filter((_, i) => 2 + Math.round((i * span) / Math.max(1, clues.length - 1)) === n);
}

function entryLine(entry, n, open) {
  const facts = entry.facts || {};
  const log = (facts.log || []).map(step => step.note).filter(Boolean);
  const hides = !facts.secret ? "" : n >= (open.get(entry.name) || 1) ? ` Hidden until now: ${facts.secret}` : entry.kind === "character" ? " Hides something; you do not know what yet." : "";
  return `- ${entry.name}${facts.status ? ` [${facts.status}]` : ""}: ${entry.summary}${facts.desire ? ` Wants: ${facts.desire}` : ""}${facts.speaks ? ` Speaks: ${facts.speaks}` : ""}${hides}`
    + `${log.length ? ` So far: ${log.slice(-4).join(" ")}` : ""}`;
}

const heroLine = ({ hero }) => `Hero (the reader, "you"): ${hero.name}. ${hero.who} Wants: ${hero.wants} Talent: ${hero.talent}.`;

export function pageSystem(story) {
  const { plan } = story;
  const genre = genreOf(story.genre);
  return [
    STORYTELLER,
    piece(story),
    `THE STORY: "${plan.title}". ${plan.premise} ${story.world ? `Set in the world of "${story.world.title}", in its voice.` : genre.voice}`,
    `Setting: ${plan.setting}`,
    heroLine(plan),
    `The danger: ${plan.danger}`,
    story.wish && `The reader asked for: "${story.wish}"`,
    "The reader's decisions count. Where they leave the plan, follow them and bend the plan."
  ].filter(Boolean).join("\n\n");
}

/** What the reader did, in the words the storyteller gets. */
export function actionLine(taken) {
  if (!taken) return "";
  const die = taken.roll ? ` The die says ${taken.roll.total}: ${taken.roll.means}. Tell it so.` : "";
  if (taken.how === "drew") return `The reader drew ${taken.text}. It is now in the story: the hero finds it, makes it, meets it or does it, whatever fits best, and it matters on this page.${die}`;
  if (taken.how === "wrote") {
    return `The reader wrote what the hero does: "${taken.text}". Take it seriously and let it happen as far as the world allows. If it cannot be done, show why in the story.`
      + `${taken.roll ? ` If it could fail, the die decides: ${taken.roll.total}, ${taken.roll.means}. Then set die_used to true. If it cannot fail, ignore the die.` : ""}`;
  }
  return `The hero decides: "${taken.text}".${die}`;
}

const KINDS = [["character", "People"], ["location", "Places"], ["item", "Things"]];

export function pagePrompt(story, { n, taken, codex, threads, facts, book, notes, last }) {
  const { plan, length } = story;
  const open = secretsOpen(story);
  const middle = Math.max(3, Math.round(length * 0.5));
  const used = usedUp(story.scenes);
  const places = story.scenes.slice(-2).map(scene => scene.picture.place);
  const canon = KINDS.map(([kind, label]) => {
    const rows = codex.filter(entry => entry.kind === kind && !entry.facts?.hero && !(entry.facts?.met === "late" && n < middle && !entry.facts.log?.length));
    return rows.length ? `${label}:\n${rows.map(entry => entryLine(entry, n, open)).join("\n")}` : "";
  });
  const carrying = story.scenes.at(-1)?.carrying || [];
  const early = threads.filter(t => t.status === "open" && n < (t.target_chapter || 0) - 1);
  const due = threads.filter(t => t.status === "open" && n >= (t.target_chapter || 0) - 1);
  const clues = cluesFor(n, length, plan.clues);
  return [
    `WHAT THE LIBRARY SAYS. It is true and may not be contradicted.\n\n${canon.filter(Boolean).join("\n\n")}`,
    facts.length ? `Small facts:\n${facts.map(fact => `- ${fact}`).join("\n")}` : "",
    book.chapters.length ? `THE STORY SO FAR\n${book.chapters.filter(c => c.number < n).map(c => `${c.number}. ${c.synopsis}`).join("\n")}` : "",
    ...last.map(chapter => `PAGE ${chapter.number} IN FULL, "${chapter.title}"\n${chapter.text}`),
    carrying.length ? `The hero carries: ${carrying.join(", ")}.` : "",
    notes.length ? `THE CONTINUITY CHECK SAYS\n${notes.map(note => `- ${note}`).join("\n")}` : "",
    n >= middle ? `THE TRUTH, for you alone: ${plan.truth}${n >= length - 2 ? `\nEndings it can reach: ${plan.endings.map(ending => `${ending.name} (${ending.how})`).join("; ")}` : ""}` : "",
    [
      `NOW WRITE PAGE ${n} OF ABOUT ${length}. ${beat(n, length, plan)}`,
      actionLine(taken),
      clues.length ? `Somewhere on this page the hero comes across this: ${clues.join(" And: ")} Show it in passing and do not explain it.` : "",
      due.length && n > 1 ? `The time has come to answer: ${due.map(t => `"${t.name}" (${t.notes.split("\n")[0].replace(/^Answer: /, "")})`).join("; ")}` : "",
      places.length === 2 && places[0] && places[0] === places[1] && n < length ? `The last two pages were at ${places[0]}. This one takes the hero somewhere else, or somebody new bursts in.` : "",
      used.length ? `Used up, not once more: ${used.map(phrase => `"${phrase}"`).join(", ")}. The same goes for the gestures they describe.` : "",
      early.length ? `Nobody knows, says or guesses the answer yet to: ${early.map(t => `"${t.name}"`).join("; ")} If it comes up, people avoid it or lie.` : ""
    ].filter(Boolean).join("\n"),
    [
      "What the fields are for:",
      "- title: one to four words for this page, a new one.",
      `- paragraphs: ${n === 1 || n >= length || n === middle ? "220 to 280" : "160 to 220"} words in all, in short paragraphs.${taken ? " Start with what comes of the decision, without repeating it." : ""} The hero is "you", never a name, except when somebody says it.`,
      `- choices: ${mayEnd(n, length) ? "none if the story ends here, otherwise " : ""}two or three things the hero can do now, up to twelve words, starting with a verb: "Follow the lantern along the bank", "Cut the rope and let the boat drift", "Ask her whose watches they are". They lead on to different things, and one of them leads away from here. At least one is bold. Never waiting, thinking it over or looking again. risky: it could go wrong. talent: the hero's talent (${plan.hero.talent}) would help.`,
      "- die_used: true if a die decided something on this page.",
      mayEnd(n, length)
        ? `- ending: over ${n >= length ? "must be true" : "is true only if what the hero did really ends the story"}; name: the ending in two to five words; kind; note: one or two sentences from you, Modesty, to the reader about how they played it: dry, warm, about something they really did, without praise.`
        : "- ending: over is false, name and note are empty, kind is none. The story is not over yet."
    ].join("\n"),
    `Answer with JSON in exactly this shape:\n${skeleton(PAGE_SCHEMA)}`
  ].filter(Boolean).join("\n\n");
}

export const recordSystem = () => "You keep the records of a story that is written page by page, so that nothing in it is forgotten or contradicted, and you tell the illustrator what to draw. You are exact and brief. You write down only what the page says.";

/** After a page is written: what it changed, what to draw, and whether it clashes with what is known. */
export function recordPrompt(story, page, { n, codex, threads, last }) {
  const { plan } = story;
  return [
    `THE STORY: "${plan.title}". Setting: ${plan.setting} The hero, "you", is ${plan.hero.name}. The truth, not known to the hero until it is said on a page: ${plan.truth}`,
    ...KINDS.map(([kind, label]) => {
      const rows = codex.filter(entry => entry.kind === kind && !entry.facts?.hero);
      return rows.length ? `${label}:\n${rows.map(e => `- ${e.name}${e.facts?.status ? ` [${e.facts.status}]` : ""}: ${e.summary} ${(e.facts?.log || []).map(step => step.note).filter(Boolean).slice(-3).join(" ")}`).join("\n")}` : "";
    }),
    `Questions:\n${threads.map((t, i) => `${i + 1}. ${t.name} [${t.status === "open" ? "open" : "answered"}] ${t.notes.split("\n")[0]}`).join("\n")}`,
    story.scenes.length ? `The hero carried: ${(story.scenes.at(-1).carrying || []).join(", ") || "nothing"}.` : "",
    last.length ? `The page before:\n${last.at(-1).text}` : "",
    `PAGE ${n}, "${page.title}":\n${page.paragraphs.join("\n")}`,
    `Fill in:
- summary: one sentence with names, past tense: what happened on page ${n}.
- picture: the one moment of page ${n} worth drawing. shows: a full description for an illustrator who has not read the story, 30 to 60 words: who does what, where, whether it is day or night (at night the windows are black), from which side the light comes. Say what people look like; do not use their names. The hero is seen from behind, from afar, or not at all. people: who of the people above is in it, by exact name. place: the place above where it happens, by exact name, or empty.
- new: people, places and things with a name or a part to play that appear for the first time and are not in the lists above. known: one sentence. look: how to draw them. Usually none.
- changes: who or what in the lists above this page told something new about, or changed. status: same unless this page hurt or killed a person, or a thing was lost or destroyed for good; leaving the room is no change. learned: one sentence, only what was seen or heard on this page. Call the hero "you", never by name.
- questions: only the questions this page brought something new for, by number; leave out all others. answered is true only if the page itself tells the answer. note: the new thing, one sentence that calls the hero "you", never by name.
- carrying: everything the hero carries at the end of the page, up to six things.
- facts: small things that must stay true from now on, like a promise, a wound, a locked door, the time of day. Up to three.
- clashes: where the page contradicts the lists above or the page before: a dead person walks, a lost thing is back, somebody is in two places. Usually none.`,
    `Answer with JSON in exactly this shape:\n${skeleton(RECORD_SCHEMA)}`
  ].filter(Boolean).join("\n\n");
}

// Phrases that give a machine away. A page with one of them is written again.
const WORN = [
  /\bbreath(?:s)? (?:you|he|she|they) (?:did ?n[o']t|had ?n[o']t)/i, /\bheart (?:pounds|hammers|races|skips)/i, /\bshivers? (?:down|up|runs)/i,
  /\bsilence (?:hangs|presses|stretches|settles|falls)/i, /\bair (?:is|feels|grows) (?:thick|heavy)/i, /\bsomething (?:shifts|in (?:his|her|their|your) (?:eyes|voice) (?:shifts|changes))/i,
  /\bozone\b/i, /\bcosts? (?:you )?something\b/i, /\bkind at the wrong\b/i, /\btestament to\b/i, /\btapestry\b/i, /\bknuckles (?:are |go |turn |going )?white/i, /\bcan(?:no|')t help but\b/i, /\bwhispers? of\b/i,
  /\bnot (?:a|an|the|just|only) [^.,;]{2,40}(?:,|;| but|—) (?:but|it's|it is)\b/i, /\byour (?:breath|stomach) (?:catches|hitches|drops)/i, /\ba voice like\b/i
];

export function wornPhrases(paragraphs) {
  const all = paragraphs.join(" ");
  return WORN.map(rule => all.match(rule)?.[0]).filter(Boolean);
}

const words = value => (String(value).toLowerCase().match(/[a-z0-9']+/g) || []);

/** Runs of words that stood on an earlier page already. */
export function repeats(paragraphs, earlier, run = 7) {
  const seen = new Set();
  for (const page of earlier) {
    const all = words(page.paragraphs.join(" "));
    for (let i = 0; i + run <= all.length; i += 1) seen.add(all.slice(i, i + run).join(" "));
  }
  const now = words(paragraphs.join(" "));
  const found = [];
  for (let i = 0; i + run <= now.length; i += 1) {
    const phrase = now.slice(i, i + run).join(" ");
    if (seen.has(phrase)) { found.push(phrase); i += run - 1; }
  }
  return found;
}

const SMALL = new Set("a an and as at be but by do does down for from has have he her him his i in into is it its me my no not of off on one or out over she so that the their them then there they this to two up was we what when who why with you your says say said looks look".split(" "));

/** Turns of phrase that two pages or more have had already: a storyteller's habits. */
export function usedUp(scenes, most = 10) {
  const pages = new Map();
  for (const scene of scenes) {
    const mine = new Set();
    for (const sentence of scene.paragraphs.join(" ").split(/[.!?"“”]+/)) {
      const all = words(sentence);
      for (let i = 0; i + 4 <= all.length; i += 1) {
        const run = all.slice(i, i + 4);
        if (run.filter(word => !SMALL.has(word)).length >= 2) mine.add(run.join(" "));
      }
    }
    for (const run of mine) pages.set(run, (pages.get(run) || 0) + 1);
  }
  const found = [];
  for (const [run, times] of [...pages].sort((a, b) => b[1] - a[1])) {
    if (times < 2 || found.length >= most) break;
    if (!found.some(other => other.split(" ").filter(word => run.includes(word)).length >= 3)) found.push(run);
  }
  return found;
}

export function namesIn(entry) {
  const names = [entry.name, ...(entry.aliases || [])];
  if (entry.kind === "character" && entry.name.includes(" ")) names.push(entry.name.split(" ")[0]);
  return names.filter(name => name && name.length >= 3);
}

export function mentions(entry, prose) {
  const any = namesIn(entry).map(name => name.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")).join("|");
  return Boolean(any) && new RegExp(`(?<!\\w)(?:${any})(?!\\w)`, "i").test(prose);
}

/** Puts a raw page in order: lengths, doubles, stars. Throws when there is nothing to show. */
export function tidyPage(raw, { n, length }) {
  const paragraphs = (raw.paragraphs || []).flatMap(p => String(p || "").split(/\n+/)).map(p => text(p, 1400).replace(/[*_[\]{}]+/g, "")).filter(Boolean);
  if (!paragraphs.length) throw new Error("The page came back empty");
  const over = n >= length || Boolean(raw.ending?.over && mayEnd(n, length));
  const seen = new Set();
  const choices = over ? [] : (raw.choices || []).map(choice => ({ text: text(choice.do, 110).replace(/[.;]+$/, ""), risky: choice.risky, talent: choice.risky && choice.talent }))
    .filter(choice => choice.text && !seen.has(choice.text.toLowerCase()) && seen.add(choice.text.toLowerCase())).slice(0, 3);
  return {
    title: text(raw.title, 48).replace(/[.]+$/, "") || `Page ${n}`,
    paragraphs,
    choices,
    dieUsed: Boolean(raw.die_used),
    ending: over ? { name: text(raw.ending?.name, 60) || "The end", kind: ["good", "bitter", "bad"].includes(raw.ending?.kind) ? raw.ending.kind : "bitter", note: text(raw.ending?.note, 320) } : null
  };
}

/** Puts a record in order and ties it to the entries of the library by their exact names. */
export function tidyRecord(raw, { codex, threads }) {
  const find = name => {
    const wanted = text(name, 80).toLowerCase();
    return codex.find(entry => entry.name.toLowerCase() === wanted) || codex.find(entry => namesIn(entry).some(alias => alias.toLowerCase() === wanted));
  };
  return {
    summary: text(raw.summary, 320),
    picture: { shows: text(raw.picture.shows, 700), people: raw.picture.people.map(name => find(name)).filter(entry => entry && !entry.facts?.hero && entry.facts?.status !== "dead").map(entry => entry.name).slice(0, 3), place: find(raw.picture.place)?.name || "" },
    new: raw.new.map(entry => ({ kind: entry.kind, name: text(entry.name, 60), known: text(entry.known, 240), look: text(entry.look, 240) })).filter(entry => entry.name && !/^you\b/i.test(entry.name) && !find(entry.name)),
    changes: raw.changes.map(change => ({ name: find(change.name)?.name, status: change.status === "same" ? "" : change.status, learned: text(change.learned, 240) })).map(change => (["lost", "destroyed", "gone"].includes(change.status) && find(change.name)?.kind !== "item" ? { ...change, status: "" } : change))
      .filter(change => change.name && (change.status || change.learned)),
    questions: raw.questions.map(q => ({ name: threads[Number(q.number) - 1]?.name, answered: q.answered, note: text(q.note, 240) })).filter(q => q.name && q.note && (q.answered || !/\b(?:nothing|not (?:yet )?(?:know|learn|say|see|hear|answer)|no answer|does not prove)\b/i.test(q.note))),
    carrying: raw.carrying.map(thing => text(thing, 48)).filter(thing => thing && !/^nothing/i.test(thing)),
    facts: raw.facts.map(fact => text(fact, 200)).filter(Boolean),
    clashes: raw.clashes.map(clash => text(clash, 240)).filter(clash => clash && !/^(none|no )/i.test(clash))
  };
}

/** What is wrong with a page, in words the storyteller can act on. */
export function faultsIn(page, { scenes, hero = "" }) {
  const faults = [];
  const told = page.paragraphs.join("\n").replace(/["“][^"“”\n]*["”]/g, "");
  const name = hero.split(" ")[0];
  if (name.length > 2 && new RegExp(`\\b${name}\\b`).test(told)) faults.push(`The hero is "you". ${name} is only what others call you.`);
  const slip = page.paragraphs.join(" ").match(/\b(?!Mc|Mac|O')[A-Z]?[a-z]+[A-Z][a-z]+\b/);
  if (slip) faults.push(`"${slip[0]}" is a slip of the pen.`);
  const borrowed = repeats(page.paragraphs, PIECES.map(([, tone]) => ({ paragraphs: [tone] })), 5);
  if (borrowed.length) faults.push(`"${borrowed[0]}" is borrowed from the piece about the tone. Use your own.`);
  const count = words(page.paragraphs.join(" ")).length;
  if (count < 110) faults.push(`It has only ${count} words. Write more of what happens.`);
  if (count > 340) faults.push(`It has ${count} words, which does not fit. Stay under 290.`);
  for (const phrase of wornPhrases(page.paragraphs)) faults.push(`"${phrase}" is a worn phrase. Say what is really there, or leave it out.`);
  const again = repeats(page.paragraphs, scenes);
  if (again.length) faults.push(`This stood on an earlier page already: "${again[0]}". Do not repeat yourself.`);
  if (!page.ending && page.choices.length < 2) faults.push("Two or three different choices are needed.");
  if (scenes.some(scene => scene.title.toLowerCase() === page.title.toLowerCase())) faults.push(`An earlier page is called "${page.title}" already.`);
  if (!page.ending && /what (?:do|will) you do\??$/i.test(page.paragraphs.at(-1))) faults.push('Do not end with "What do you do?".');
  return faults;
}

/** What the picture model is told. It knows no names, so everybody is described. */
export function picturePrompt(story, page, codex, sketched = false) {
  const style = pictureStyle(story);
  const looks = page.picture.people.map(name => codex.find(entry => entry.name === name)?.facts?.look).filter(Boolean);
  const place = codex.find(entry => entry.name === page.picture.place)?.facts?.look;
  return [
    sketched ? `Turn this rough sketch into a finished ${style.picture}. Keep the drawn thing and its shape.` : `A ${style.picture}.`,
    page.picture.shows,
    looks.length ? `The people: ${looks.map(look => look.replace(/[.\s]+$/, "")).join(". ")}.` : "",
    place ? `The place: ${place}` : "",
    `${style.ink} Black and white only. No letters, no signature, no border.`
  ].filter(Boolean).join(" ");
}

export function coverPrompt(story) {
  const style = pictureStyle(story);
  return `A ${style.picture} for a book cover, tall format. ${story.plan.cover} ${style.ink} Black and white only. No letters, no title, no signature, no border.`;
}

export { text };
