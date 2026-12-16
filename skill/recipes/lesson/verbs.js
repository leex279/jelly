function check(items, i) {
  if (!Number.isInteger(i) || i < 0 || i >= items.length) throw Error("Choose an available item.");
}
const verbs = {
  choose(s,{index}){check(s.steps[s.step].choices,index);s.choice=index},
  next(s){if(s.choice!==s.steps[s.step].answer)throw Error("Try the question first.");s.step=(s.step+1)%s.steps.length;s.choice=null}
};
