function check(items, i) {
  if (!Number.isInteger(i) || i < 0 || i >= items.length) throw Error("Choose an available item.");
}
const verbs = {
  layout(s,{index}){check([0,1],index);s.layout=index},
  device(s){s.phone=!s.phone},
  open(s,{index}){check(s.items,index);s.selected=index},
  back(s){s.selected=null}
};
