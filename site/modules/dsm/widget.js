export const openLabel='Ouvrir DSM';
export const showReading=true;

function volumeState(data) {
  const {free,total}=data.dsm?.volume ?? {};
  const used=Number.isFinite(total) && total>0 && Number.isFinite(free) && free>=0 && free<=total
    ? 100*(total-free)/total : null;
  const color=used==null || data.stale?.dsm?'#bac5d2':used>=95?'#ff9292':used>=85?'#ffab60':'#73e8bf';
  return {used,color};
}

export function detailView({list,x,element,line,format,data,compare}) {
  const card=element(list,'article');
  card.className='overview';
  const head=element(card,'div');
  const stale=Boolean(data.stale?.dsm);
  if(stale) card.style.setProperty('--status','#ffca73');
  element(head,'b',stale?'Dernier état connu':'NAS en ligne');
  element(head,'span',stale?'Connexion à confirmer':'Depuis '+Math.floor(x.uptime/86400)+' j '+Math.floor(x.uptime/3600)%24+' h');
  const rings=element(card,'div');
  rings.className='rings';
  for(const [name,value,color] of [['Processeur',x.cpu,'#73e8bf'],['Mémoire',x.ram,'#8ebeff']]) {
    const ring=element(rings,'span');
    const dial=element(ring,'strong',value+' %');
    dial.style.setProperty('--value',value+'%');
    dial.style.setProperty('--color',value>=90?'#ff9292':value>=75?'#ffca73':color);
    element(ring,'small',name);
  }
  const {used,color}=volumeState(data);
  if(used!=null) {
    const {free,total}=x.volume;
    const size=n=>n>=1e12?format(n/1e12)+' To':n>=1e9?format(n/1e9)+' Go':format(n/1e6)+' Mo';
    const volume=element(list,'article');
    volume.className='dsm-volume';
    volume.style.setProperty('--usage',color);
    const label=element(volume,'span');
    element(label,'b','Espace libre');
    element(label,'span',size(free)+' sur '+size(total));
    const bar=element(volume,'progress');
    bar.max=100;
    bar.value=used;
    bar.setAttribute('aria-label','Occupation du volume');
    element(volume,'small',format(used)+' % occupés');
    compare(volume,{metric:'nas_free',label:'Écarts d’espace libre',value:free,unit:'Go',factor:1e-9});
  } else line('Volume','Indisponible');
  line('Temps de réponse DSM',x.latency+' ms');
}
