import {widgets} from './modules.js';

// Nombre de places du centre vers les bords, par demi-grille.
const shapes={order:[7,6,5,4],portrait:[5,4,3,4,3],short:[9,8,6]};
const codes={lan:'L',server:'S',web:'W'};

function widths(mode,count) {
  const shape=shapes[mode];
  if(count===30) return {
    order:[3,4,5,6,5,4,3], portrait:[3,4,3,4,3,4,3,4,2], short:[4,7,8,7,4]
  }[mode];
  if(count===32) return {
    order:[3,4,5,7,6,5,2], portrait:[3,4,3,4,5,4,3,4,2], short:[5,6,9,8,4]
  }[mode];
  // La parité alterne pour décaler chaque rangée d’une demi-case.
  if(count===31) return {
    order:[2,5,6,5,6,5,2], portrait:[3,4,3,4,3,4,3,4,3], short:[5,6,9,6,5]
  }[mode];
  const rows=[Math.min(count,shape[0])];
  let rest=count-rows[0];
  for(let i=1;rest>0;i++) {
    const limit=shape[i] ?? (shape[0]-i%2);
    const top=Math.min(limit,Math.ceil(rest/2));
    const bottom=Math.min(limit,rest-top);
    rows.unshift(top);
    if(bottom) rows.push(bottom);
    rest-=top+bottom;
  }
  return rows;
}

export function arrangeRows(mode,services,links,dials,center) {
  const groups={L:[],S:[],W:[]};
  const rank=m=>m[mode] ?? m.order ?? 1000;
  services.map((m,i)=>({m,link:links[i]}))
    .sort((a,b)=>rank(a.m)-rank(b.m)||a.m.id.localeCompare(b.m.id))
    .forEach(({m,link})=>{if(!widgets.get(m.id)?.center) groups[codes[m.access]].push(link)});
  const slots=new Map();
  let centralDial;
  for(const button of dials) {
    const widget=widgets.get(button.dataset.key);
    if(widget?.center) {
      if(!services.some(m=>m.id===button.dataset.key) && !centralDial) centralDial=button;
      continue;
    }
    if(widget?.slot && !slots.has(widget.slot)) slots.set(widget.slot,button);
    else groups.S.push(button);
  }
  const queue=[];
  // Le centre et son raccourci voisin sont insérés après répartition.
  const order='1 2 3 4 5 6 7 L L L L L 12 W W S 10 11 S S S S S S S S S S W W W W';
  for(const key of order.split(' ')) {
    const node=groups[key]?.shift() ?? slots.get(Number(key));
    if(node) queue.push(node);
    slots.delete(Number(key));
  }
  queue.push(...slots.values(),...groups.L,...groups.S,...groups.W);
  const rows=widths(mode,queue.length+Number(!!center)+Number(!!centralDial)).filter(Boolean);
  if(center || centralDial) {
    const middle=Math.floor(rows.length/2);
    const before=rows.slice(0,middle).reduce((a,b)=>a+b,0);
    const pair=centralDial && center && rows[middle]%2===0;
    queue.splice(before+Math.floor(rows[middle]/2)-(pair?1:0),0,...[centralDial,center].filter(Boolean));
  }
  return rows.map(n=>queue.splice(0,n));
}
