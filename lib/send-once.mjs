// A note that was sent twice is answered once.
//
// The tablet keeps a note until it has the answer. When the connection breaks after the note arrived
// but before the answer got back, it sends the note again under the same name. The second one gets
// the answer of the first instead of making the agent do the work twice.
const NAME = /^[A-Za-z0-9][A-Za-z0-9._:-]{7,119}$/;
const KEPT = 200;

export function createSendOnce() {
  const notes = new Map();

  /**
   * Returns null for a note without a name. `earlier` is the answer of the same note sent before, or
   * a promise of it; it is null when that one failed, and the note may then be sent again.
   */
  function claim(name) {
    if (!NAME.test(String(name || ""))) return null;
    const before = notes.get(name);
    if (before) return { earlier: before.answer };
    let settle;
    const note = { answer: new Promise(resolve => { settle = resolve; }), done: false };
    notes.set(name, note);
    for (const [old, { done }] of notes) {
      if (notes.size <= KEPT) break;
      if (done) notes.delete(old);
    }
    return {
      earlier: undefined,
      finish(answer) {
        note.done = true;
        settle(answer);
      },
      /** Ends a note that got no answer. Does nothing after `finish`. */
      release() {
        if (note.done) return;
        notes.delete(name);
        settle(null);
      }
    };
  }

  return { claim };
}
