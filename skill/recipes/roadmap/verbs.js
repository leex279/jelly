function check(items, i) {
  if (!Number.isInteger(i) || i < 0 || i >= items.length) throw Error("Choose an available item.");
}
const verbs = {
  phase(s,{index}){check(s.phases,index);s.phase=index},
  toggle(s,{index}){const tasks=s.phases[s.phase][2];check(tasks,index);tasks[index][1]=!tasks[index][1]}
};
