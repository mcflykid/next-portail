import {modules,widgets} from './modules.js';
import {categories} from './preferences.js';

// Nombre de places du centre vers les bords, par demi-grille.
const shapes={order:[7,6,5,4],portrait:[5,4,3,4,3],short:[9,8,6]};
const codes={lan:'L',server:'S',web:'W'};

function widths(mode,count) {
  const shape=shapes[mode];
  // Répartir deux rangées courtes plutôt que de décaler une rangée pleine
  // hors de la grille lorsqu'une seule icône dépasse sa capacité.
  if(count===shape[0]+1) return [count/2,count/2];
  if(count===30) return {
    order:[3,4,5,6,5,4,3], portrait:[3,4,3,4,3,4,3,4,2], short:[4,7,8,7,4]
  }[mode];
  // La parité alterne pour décaler chaque rangée d’une demi-case.
  if(count===31) return {
    order:[3,4,5,6,5,4,4], portrait:[3,4,3,4,3,4,3,4,3], short:[4,7,8,7,5]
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

export function arrangePages(mode,services,links,dials,center) {
  const groups={L:[],S:[],W:[]};
  const rank=m=>m[mode] ?? m.order ?? 1000;
  services.map((m,i)=>({m,link:links[i]}))
    .filter(({m})=>!m.shortcut)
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
  queue.push(...links.filter((_,i)=>services[i].shortcut));
  const pair=[centralDial,center].filter(Boolean);
  const all=categories.length?categories:[{id:'home',nom:'Accueil'}];
  const specs=new Map([...modules,...services].map(m=>[m.id,m]));
  const home=specs.get('clock')?.category ?? all[0].id;
  const pages=[];
  for(const category of all) {
    let pins=category.id===home ? pair : [];
    // Les rangs du manifeste servent à reconstruire la disposition habituelle.
    // Seuls les choix explicites de la catégorie déplacent ensuite ses icônes.
    const nodes=[],chosen=[];
    for(const node of queue) {
      const spec=specs.get(node.dataset.key);
      if((spec.category ?? all[0].id)!==category.id) continue;
      const place=spec.shortcut?spec:spec.placement;
      const position=place?.[mode] ?? place?.order;
      if(Number.isInteger(position) && position>0) chosen.push({node,position});
      else nodes.push(node);
    }
    for(const {node,position} of chosen.sort((a,b)=>a.position-b.position)) nodes.splice(position-1,0,node);
    let part=0;
    while(nodes.length || pins.length) {
      const current=nodes.splice(0,31-pins.length);
      pages.push({key:category.id+'/'+part++,name:category.nom,rows:rowsFor(mode,current,pins)});
      pins=[];
    }
  }
  return pages;
}

function rowsFor(mode,queue,pins) {
  const rows=widths(mode,queue.length+pins.length).filter(Boolean);
  if(pins.length) {
    const middle=Math.floor(rows.length/2);
    const before=rows.slice(0,middle).reduce((a,b)=>a+b,0);
    const pair=pins.length===2 && rows[middle]%2===0;
    queue.splice(before+Math.floor(rows[middle]/2)-(pair?1:0),0,...pins);
  }
  return rows.map(n=>queue.splice(0,n));
}
