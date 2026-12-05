// The jelly page is a jelly too. `show` is a message, not state: every open
// jelly page puts that jelly up full size when an agent calls it (`jelly show`),
// and closes it with no name. Which jelly a tab has open is in its own URL. `seen` remembers which version of each jelly the person has looked
// at, so the page can mark what is new or changed.
const verbs = {
  show() {},
  seen(state, { name, version }) {
    if (!name) throw new Error("seen needs a jelly name");
    state.seen ||= {};
    state.seen[name] = Math.max(state.seen[name] || 0, version || 0);
  },
};
