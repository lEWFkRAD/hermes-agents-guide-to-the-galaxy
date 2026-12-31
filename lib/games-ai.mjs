export function buildGameGeneratePrompt(kind, theme = "") {
  const cleanTheme = String(theme || "").trim();
  const themeLine = cleanTheme ? `Theme inspiration: ${cleanTheme}.` : "Choose a clever, witty general-knowledge theme.";

  if (kind === "connections") {
    return [
      "Create one original NYT Connections-style word puzzle.",
      themeLine,
      "Return ONLY a single ```json ... ``` block with this exact schema:",
      '```json\n{"title":"Short Title","groups":[{"name":"WHAT THESE 4 SHARE","level":1,"words":["W1","W2","W3","W4"]},{"name":"WHAT THESE 4 SHARE","level":2,"words":["W5","W6","W7","W8"]},{"name":"WHAT THESE 4 SHARE","level":3,"words":["W9","W10","W11","W12"]},{"name":"WHAT THESE 4 SHARE","level":4,"words":["W13","W14","W15","W16"]}]}\n```',
      "Rules: Exactly 4 groups, exactly 4 unique uppercase words per group (16 unique words total), each word <= 12 chars, no overlap between groups, levels 1 (easiest) through 4 (trickiest). Each name says in 1 to 4 words what its four words have in common, for example DOG BREEDS or ___ BUTTER."
    ].join("\n\n");
  }

  if (kind === "crossword") {
    return [
      "Create one valid, completely filled 5x5 Mini Crossword puzzle (using # for black squares if needed, or full 5x5 letters).",
      themeLine,
      "Every contiguous 2+ letter horizontal and vertical run MUST be a real common English word.",
      "Return ONLY a single ```json ... ``` block with this exact schema:",
      '```json\n{"title":"Mini Title","grid":["CRANE","A#O#A","RIVER","O#E#T","LEASH"],"across":[{"num":1,"clue":"..."}],"down":[{"num":1,"clue":"..."}]}\n```',
      "Rules: grid has exactly 5 strings of length 5 containing only A-Z and #. Provide matching clue numbers for every Across and Down word."
    ].join("\n\n");
  }

  return [
    "Give one clever 1-sentence non-spoiling Wordle hint.",
    themeLine
  ].join("\n");
}

function extractJsonBlock(rawText) {
  const text = String(rawText || "");
  const fenced = text.match(/```json\s*\r?\n([\s\S]*?)```/i);
  if (fenced && fenced[1]) return JSON.parse(fenced[1].trim());
  const firstBrace = text.indexOf("{");
  const lastBrace = text.lastIndexOf("}");
  if (firstBrace >= 0 && lastBrace > firstBrace) {
    return JSON.parse(text.slice(firstBrace, lastBrace + 1));
  }
  throw new Error("No JSON puzzle block in model response");
}

export function parseGeneratedConnections(rawText) {
  const obj = extractJsonBlock(rawText);
  if (!obj || !Array.isArray(obj.groups) || obj.groups.length !== 4) {
    throw new Error("Connections puzzle must have exactly 4 groups");
  }
  const seen = new Set();
  const groups = obj.groups.map((g, idx) => {
    const name = String(g?.name || "").trim().toUpperCase().slice(0, 36);
    // The name is the answer the player gets to see: a number or our own example says nothing.
    if (!name || /^(CATEGORY|GROUP)\s*\d*$/.test(name) || name === "WHAT THESE 4 SHARE") {
      throw new Error(`Group ${idx + 1} has no real name`);
    }
    const level = Math.max(1, Math.min(4, Math.floor(Number(g?.level) || (idx + 1))));
    const rawWords = Array.isArray(g?.words) ? g.words : [];
    const words = rawWords
      .map(w => String(w || "").trim().toUpperCase().replace(/\s+/g, " ").slice(0, 14))
      .filter(Boolean);
    if (words.length !== 4) {
      throw new Error(`Group ${idx + 1} must have 4 words`);
    }
    for (const w of words) {
      if (seen.has(w)) throw new Error(`Duplicate word in puzzle: ${w}`);
      seen.add(w);
    }
    return { name, level, words };
  });
  return {
    title: String(obj.title || "Hermes Connections").trim().slice(0, 48),
    groups
  };
}

export function parseGeneratedCrossword(rawText) {
  const obj = extractJsonBlock(rawText);
  if (!obj || !Array.isArray(obj.grid) || obj.grid.length !== 5) {
    throw new Error("Mini Crossword must have a 5x5 grid");
  }
  const grid = obj.grid.map(row => {
    const clean = String(row || "").trim().toUpperCase().replace(/[^A-Z#]/g, "");
    if (clean.length !== 5) throw new Error("Each Mini Crossword row must be 5 characters");
    return clean;
  });
  const normClues = list => (Array.isArray(list) ? list : [])
    .map(c => ({
      num: Math.max(1, Math.floor(Number(c?.num) || 1)),
      clue: String(c?.clue || "").trim().slice(0, 88)
    }))
    .filter(c => c.clue);

  const across = normClues(obj.across);
  const down = normClues(obj.down);
  if (!across.length || !down.length) {
    throw new Error("Mini Crossword must include Across and Down clues");
  }
  return {
    title: String(obj.title || "Hermes Mini").trim().slice(0, 48),
    grid,
    across,
    down
  };
}
