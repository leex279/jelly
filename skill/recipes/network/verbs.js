function check(items, i) {
  if (!Number.isInteger(i) || i < 0 || i >= items.length) throw Error("Choose an available item.");
}
// Each learner starts from the same untouched example.
function progress(state, by) {
  state.learners ??= {};
  return state.learners["by:" + by] ??= { route: state.route, hop: state.hop };
}
const verbs = {
  route(state, {index}, {by}) {
    const s = progress(state, by);
    check(state.routes, index);
    s.route=index;
    s.hop=0;
  },
  hop(state, _args, {by}) {
    const s = progress(state, by);
    s.hop=(s.hop+1)%state.routes[s.route][1].length;
  }
};
