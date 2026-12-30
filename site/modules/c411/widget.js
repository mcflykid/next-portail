import {bar,fact,indicators,node,title} from '../../portal/components.js';

export const openLabel='Ouvrir Seedbox';
export const readingSource='downloads';
export const related=['uploads','waiting','speeds'];
export const showReading=true;

let timer, down, up;

export function suspend() {
  clearInterval(timer);
  timer=null;
}

export function iconView({link,data}) {
  down=data.stale?.downloads ? 0 : data.downloads?.length || 0;
  up=data.stale?.downloads || data.stale?.uploads ? 0 : data.uploads?.length || 0;
  const face=link.querySelector('.face');
  let number=face.querySelector('b');
  if(!down || !up || document.hidden) suspend();
  if(!down && !up) {
    delete face.dataset.direction;
    number?.remove();
    link.setAttribute('aria-label','Seedbox');
    return;
  }
  if(!number) face.append(number=document.createElement('b'));
  function show(direction) {
    face.dataset.direction=direction;
    number.textContent=direction==='down' ? down : up;
  }
  show(down && up ? face.dataset.direction || 'down' : down ? 'down' : 'up');
  link.setAttribute('aria-label',`Seedbox · ${down} en réception · ${up} en envoi`);
  if(down && up && !timer && !document.hidden) {
    timer=setInterval(()=>show(face.dataset.direction==='down' ? 'up' : 'down'),4000);
  }
}

export function detailView({list,x,data,format,rate}) {
  const stale=data.stale?.downloads!=null;
  const uploads=data.uploads || [];
  const plural=(n,label)=>label+(n>1?'s':'');
  indicators(list,[
    {label:plural(x.length,'Téléchargement'),value:x.length},
    {label:plural(uploads.length,'Envoi'),value:uploads.length}
  ],{stale});
  const speed=files=>rate(files.reduce((sum,f)=>sum+f.speed,0));
  fact(list,{label:stale?'Débits au dernier relevé':'Débits',
    value:'↓ '+speed(x)+' · ↑ '+speed(uploads),tone:stale?'unknown':'neutral'});
  for(const [i,f] of x.entries()) {
    // Conserver l'état, le pourcentage et la barre sur la même page.
    const row=node(list,'article','task');
    const eta=stale?'Dernier relevé':f.stalled?'En attente de sources':f.eta==null?'Durée inconnue':Math.ceil(f.eta/60)+' min restantes';
    const name='Transfert '+String(i+1).padStart(2,'0');
    const head=node(row,'div','keys');
    node(head,'b','',name+' · '+eta);
    node(head,'span','',f.percent==null?'—':f.percent+' %');
    bar(row,{label:name,value:f.percent,stale});
  }
  if(x.length && x.every(f=>Number.isFinite(f.left))) {
    const left=x.reduce((s,f)=>s+f.left,0);
    fact(list,{label:'Données restantes',value:left>=1e9?format(left/1e9)+' Go':format(left/1e6)+' Mo'});
  }
  if(!x.length) title(list,stale?'État actuel indisponible':uploads.length?'Partage en cours':'Aucun transfert actif');
  if(data.waiting!=null) fact(list,{label:'En attente',value:data.waiting+' '+plural(data.waiting,'transfert')});
  if(x.length && !stale && x.every(f=>!f.stalled && f.eta!=null)) {
    const finish=data.observed?.downloads ?? data.timestamp;
    const value=new Date((finish+Math.max(...x.map(f=>f.eta)))*1000)
      .toLocaleTimeString('fr-FR',{hour:'2-digit',minute:'2-digit',timeZone:document.documentElement.dataset.zone||'Europe/Paris'});
    fact(list,{label:'Fin estimée des transferts actifs',value});
  }
}
