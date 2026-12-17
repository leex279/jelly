function cut(state, args) {
  const v = state.versions.find(v => v.src === args.src);
  if (!v) throw new Error("Diese Version ist nicht mehr verfügbar.");
  return v;
}

const verbs = {
  addVersion(state, {src, title}, {by, at_ms}) {
    if (typeof src !== "string" || !/^\/media\/[a-f0-9]{64}\.(mp4|webm|mov)$/.test(src))
      throw new Error("Ungültige Videoadresse.");
    if (state.versions.some(v => v.src === src)) return;
    state.versions.push({src, title: String(title || "Video").slice(0, 255), by, at_ms, notes: [], verdict: null});
  },
  feedback(state, args, {by, at_ms}) {
    const v = cut(state, args);
    const {seconds, kind} = args;
    const text = String(args.text || "").trim();
    if (!Number.isFinite(seconds) || seconds < 0 || !["good","change","question"].includes(kind))
      throw new Error("Ungültiges Feedback.");
    if ((!text && kind !== "good") || text.length > 2000)
      throw new Error("Schreib kurz, worum es geht.");
    v.notes.push({seconds, kind, text, by, at_ms});
    if (kind === "change") v.verdict = {status:"changes", by, at_ms};
  },
  resolve(state, {src, index, resolved}, {by, at_ms}) {
    const v = cut(state, {src});
    const note = Number.isInteger(index) && v.notes[index];
    if (!note || note.kind === "good" || typeof resolved !== "boolean")
      throw Error("Wähle eine Frage oder einen Änderungswunsch.");
    if (!!note.resolution !== resolved)
      note.resolution = resolved ? {by, at_ms} : null;
  },
  decide(state, args, {by, at_ms}) {
    const v = cut(state, args);
    if (!["approved","changes","pending"].includes(args.status)) throw new Error("Ungültiger Status.");
    v.verdict = {status:args.status, by, at_ms};
  }
};
