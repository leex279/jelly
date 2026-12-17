// Each learner starts from the same untouched example.
function progress(state, by) {
  state.learners ??= {};
  return state.learners["by:" + by] ??= { queue: [...state.queue], revealed: state.revealed };
}
const verbs = {
  flip(state, _args, {by}) {
    const s = progress(state, by);
    if (s.queue.length) s.revealed=!s.revealed;
  },
  rate(state, {index}, {by}) {
    const s = progress(state, by);
    if (!s.revealed||![0,1].includes(index)) throw Error("Reveal the answer first.");
    const card=s.queue.shift();
    if (!index) s.queue.push(card);
    s.revealed=false;
  },
  reset(state, _args, {by}) {
    const s = progress(state, by);
    s.queue=state.cards.map((_,i)=>i);
    s.revealed=false;
  }
};
