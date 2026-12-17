function check(items, i) {
  if (!Number.isInteger(i) || i < 0 || i >= items.length) throw Error("Choose an available item.");
}
// Each learner starts from the same untouched example.
function progress(state, by) {
  state.learners ??= {};
  return state.learners["by:" + by] ??= { step: state.step, choice: state.choice };
}
const verbs = {
  choose(state, {index}, {by}) {
    const s = progress(state, by);
    check(state.steps[s.step].choices, index);
    s.choice=index;
  },
  next(state, _args, {by}) {
    const s = progress(state, by);
    if (s.choice!==state.steps[s.step].answer) throw Error("Try the question first.");
    s.step=(s.step+1)%state.steps.length;
    s.choice=null;
  }
};
