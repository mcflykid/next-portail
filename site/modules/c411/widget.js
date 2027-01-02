import {fact,facts,hourMinute,indicators,title} from '../../portal/components.js';

export const openLabel='Ouvrir Seedbox';
export const readingSource='downloads';
export const related=['uploads','waiting'];
export const showReading=true;

const measured=n=>Number.isSafeInteger(n) && n>=0;
const plural=(n,label)=>label+(n>1?'s':'');

function freeSpace(bytes,format) {
  if(!measured(bytes)) return;
  for(const [unit,size] of [['Tio',2**40],['Gio',2**30],['Mio',2**20],['Kio',2**10]])
    if(bytes>=size) return format(bytes/size)+' '+unit;
  return format(bytes)+' '+plural(bytes,'octet');
}

let timer, down, up;

export function suspend() {
  clearInterval(timer);
  timer=null;
}

export function iconView({link,data}) {
  const stale=data.stale?.downloads!=null;
  down=!stale && measured(data.downloads?.count)?data.downloads.count:null;
  up=!stale && data.stale?.uploads==null && measured(data.uploads?.count)?data.uploads.count:null;
  const face=link.querySelector('.face');
  let number=face.querySelector('b');
  if(!down || !up || document.hidden) suspend();
  if(!down && !up) {
    delete face.dataset.direction;
    number?.remove();
    if(link.getAttribute('aria-label')!=='Seedbox')link.setAttribute('aria-label','Seedbox');
    return;
  }
  if(!number) face.append(number=document.createElement('b'));
  function show(direction) {
    if(face.dataset.direction!==direction)face.dataset.direction=direction;
    const value=String(direction==='down' ? down : up);
    if(number.textContent!==value)number.textContent=value;
  }
  show(down && up ? face.dataset.direction || 'down' : down ? 'down' : 'up');
  const label='Seedbox'+(down==null?'':' · '+down+' en réception')+
    (up==null?'':' · '+up+' en envoi');
  if(link.getAttribute('aria-label')!==label)link.setAttribute('aria-label',label);
  if(down && up && !timer && !document.hidden) {
    timer=setInterval(()=>show(face.dataset.direction==='down' ? 'up' : 'down'),4000);
  }
}

export function detailView({list,x,data,format,rate}) {
  const stale=data.stale?.downloads!=null;
  const uploads=data.stale?.uploads==null || data.stale.uploads===data.stale.downloads ? data.uploads : null;
  const down=measured(x.count)?x.count:null;
  const up=measured(uploads?.count)?uploads.count:null;
  indicators(list,[
    {label:plural(down,'Téléchargement'),value:down},
    {label:plural(up,'Envoi'),value:up}
  ],{stale});
  const status=(label,value,tone)=>({label:stale?label+' au dernier relevé':label,value,tone:stale?'unknown':tone});
  const speed=n=>measured(n)?rate(n):'—';
  fact(list,status('Débits','↓ '+speed(x.speed)+' · ↑ '+speed(uploads?.speed),'neutral'));
  if(down===0 && up!=null) title(list,stale?'État actuel indisponible':up?'Partage en cours':'Aucun transfert actif');
  const rows=[];
  if(measured(data.waiting)) rows.push(status('En attente',format(data.waiting)+' '+plural(data.waiting,'transfert')));
  const at=data.observed?.downloads ?? data.timestamp;
  if(!stale && down>0 && x.stalled===false && measured(x.eta) && measured(at) && at+x.eta<=8640000000000)
    rows.push(status('Fin estimée des transferts actifs',hourMinute(at+x.eta)));
  rows.push(status('Torrents en partage',measured(x.sharing)?format(x.sharing):null),
    status('Espace libre du volume de téléchargement',freeSpace(x.freeBytes,format)));
  facts(list,rows);
}
