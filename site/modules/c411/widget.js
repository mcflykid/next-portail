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

export function detailView({list,x,data,element,line,format,rate}) {
  const card=element(list,'article');
  card.className='overview';
  const head=element(card,'div');
  const stale=Number.isFinite(data.stale?.downloads);
  const uploads=data.uploads || [];
  const count=(n,label)=>n+' '+label+(n>1?'s':'');
  element(head,'b',count(x.length,'téléchargement'));
  element(head,'span',count(uploads.length,'envoi'));
  const speed=rate;
  const down=x.reduce((s,f)=>s+f.speed,0), up=uploads.reduce((s,f)=>s+f.speed,0);
  const rates=element(card,'div');
  rates.className='rates';
  if(stale) element(rates,'small','Débits au dernier relevé');
  for(const [arrow,value] of [['↓',down],['↑',up]]) {
    const [number,unit]=speed(value).split(' ');
    const b=element(rates,'b',arrow+' '+number);
    element(b,'small',' '+unit);
  }
  for(const [i,f] of x.entries()) {
    const row=element(card,'div');
    const eta=stale?'Dernier relevé':f.stalled?'En attente de sources':f.eta==null?'Durée inconnue':Math.ceil(f.eta/60)+' min restantes';
    const name='Transfert '+String(i+1).padStart(2,'0');
    element(row,'span',name+' · '+eta);
    element(row,'strong',f.percent==null?'—':f.percent+' %');
    if(f.percent!=null) {
      const meter=element(card,'progress');
      meter.max=100;
      meter.value=f.percent;
      meter.setAttribute('aria-label',name);
    }
  }
  if(x.length && x.every(f=>Number.isFinite(f.left))) {
    const left=x.reduce((s,f)=>s+f.left,0);
    line('Données restantes',left>=1e9?format(left/1e9)+' Go':format(left/1e6)+' Mo');
  }
  if(!x.length) line(stale?'État actuel indisponible':uploads.length?'Partage en cours':'Aucun transfert actif');
  if(data.waiting!=null) line('En attente',count(data.waiting,'transfert'));
  if(x.length && !data.stale?.downloads && x.every(f=>!f.stalled && f.eta!=null)) {
    const finish=data.observed?.downloads ?? data.timestamp;
    line('Fin estimée des transferts actifs',new Date((finish+Math.max(...x.map(f=>f.eta)))*1000)
      .toLocaleTimeString('fr-FR',{hour:'2-digit',minute:'2-digit',timeZone:(document.documentElement.dataset.zone||'Europe/Paris')}));
  }
}
