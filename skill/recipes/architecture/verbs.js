function check(items, i) {
  if (!Number.isInteger(i) || i < 0 || i >= items.length) throw Error("Choose an available item.");
}
const verbs = {
  inspect(s,{index}){check(s.stages,index);s.at=index},
  advance(s){s.at=(s.at+1)%s.stages.length}
};
