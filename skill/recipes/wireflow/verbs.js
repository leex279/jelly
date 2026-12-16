function check(items, i) {
  if (!Number.isInteger(i) || i < 0 || i >= items.length) throw Error("Choose an available item.");
}
const verbs = {
  follow(s,{index}){const links=s.screens[s.now][2];check(links,index);const to=links[index][1];check(s.screens,to);s.history.push(s.now);s.now=to},
  back(s){if(s.history.length)s.now=s.history.pop()},
  restart(s){s.now=0;s.history=[]}
};
