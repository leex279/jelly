function check(items, i) {
  if (!Number.isInteger(i) || i < 0 || i >= items.length) throw Error("Choose an available item.");
}
const verbs = {
  prioritize(s,{index}){check(s.presets,index);s.focus=index}
};
