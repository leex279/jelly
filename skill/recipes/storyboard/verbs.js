function check(items, i) {
  if (!Number.isInteger(i) || i < 0 || i >= items.length) throw Error("Choose an available item.");
}
const verbs = {
  select(s,{index}){check(s.scenes,index);s.scene=index},
  ready(s){const i=s.scene;s.ready=s.ready.includes(i)?s.ready.filter(n=>n!==i):[...s.ready,i]}
};
