const verbs = {
  flip(s){if(s.queue.length)s.revealed=!s.revealed},
  rate(s,{index}){if(!s.revealed||![0,1].includes(index))throw Error("Reveal the answer first.");const card=s.queue.shift();if(!index)s.queue.push(card);s.revealed=false},
  reset(s){s.queue=s.cards.map((_,i)=>i);s.revealed=false}
};
