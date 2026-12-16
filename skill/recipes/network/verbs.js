function check(items, i) {
  if (!Number.isInteger(i) || i < 0 || i >= items.length) throw Error("Choose an available item.");
}
const verbs = {
  route(s,{index}){check(s.routes,index);s.route=index;s.hop=0},
  hop(s){s.hop=(s.hop+1)%s.routes[s.route][1].length}
};
