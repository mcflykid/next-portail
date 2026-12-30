import {fact,indicators,title} from '../../portal/components.js';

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
    link.setAttribute('aria-label','Seedbox');
    return;
  }
  if(!number) face.append(number=document.createElement('b'));
  function show(direction) {
    face.dataset.direction=direction;
    number.textContent=direction==='down' ? down : up;
  }
  show(down && up ? face.dataset.direction || 'down' : down ? 'down' : 'up');
  link.setAttribute('aria-label','Seedbox'+(down==null?'':' · '+down+' en réception')+
    (up==null?'':' · '+up+' en envoi'));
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
  const show=(label,value,tone)=>fact(list,{label:stale?label+' au dernier relevé':label,value,tone:stale?'unknown':tone});
  const speed=n=>measured(n)?rate(n):'—';
  show('Débits','↓ '+speed(x.speed)+' · ↑ '+speed(uploads?.speed),'neutral');
  if(down===0 && up!=null) title(list,stale?'État actuel indisponible':up?'Partage en cours':'Aucun transfert actif');
  if(measured(data.waiting)) show('En attente',format(data.waiting)+' '+plural(data.waiting,'transfert'));
  const at=data.observed?.downloads ?? data.timestamp;
  if(!stale && down>0 && x.stalled===false && measured(x.eta) && measured(at) && at+x.eta<=8640000000000) {
    show('Fin estimée des transferts actifs',new Date((at+x.eta)*1000).toLocaleTimeString('fr-FR',{
      hour:'2-digit',minute:'2-digit',timeZone:document.documentElement.dataset.zone||'Europe/Paris'
    }));
  }
  show('Torrents en partage',measured(x.sharing)?format(x.sharing):null);
  show('Espace libre du volume de téléchargement',freeSpace(x.freeBytes,format));
}
