export const openLabel='Ouvrir Freebox Delta';
export const readingSource='freebox';
export const showReading=true;

export function detailView({list,x,data,element,line,format,compare}) {
  const stale=Number.isFinite(data?.stale?.freebox);
  const card=element(list,'article');
  card.className='overview';
  const head=element(card,'div');
  const history=Array.isArray(x.history)?x.history:[];
  const sampleAt=history.at(-1)?.[0] ?? data?.stale?.freebox;
  const sampled=Number.isFinite(sampleAt)?new Date(sampleAt*1000).toLocaleTimeString('fr-FR',{timeZone:(document.documentElement.dataset.zone||'Europe/Paris'),hour:'2-digit',minute:'2-digit'}):'heure inconnue';
  const status=element(head,'b',stale?'État relevé à '+sampled:x.online?(x.fiber?'Fibre connectée':'Internet connecté'):'Connexion interrompue');
  if(!stale&&!x.online) status.style.color='#ff9292';
  element(head,'span',stale?'Débits au dernier relevé':'Débits réseau');
  const {down,up}=x;
  function speed(bytes) {
    const n=bytes*8/1e6;
    return n>0 && n<.01?n.toLocaleString('fr-FR',{maximumFractionDigits:6}):format(n);
  }
  const rates=element(card,'div');
  rates.className='rates';
  for(const [arrow,value] of [['↓',down],['↑',up]]) {
    const known=Number.isFinite(value) && value>=0;
    const b=element(rates,'b',arrow+' '+(known?speed(value):'—'));
    if(known) element(b,'small',' Mbit/s');
  }
  const svg=document.createElementNS('http://www.w3.org/2000/svg','svg');
  svg.setAttribute('viewBox','0 0 450 60');
  svg.setAttribute('preserveAspectRatio','none');
  svg.setAttribute('aria-hidden','true');
  const peak=Math.max(1,...history.flatMap(p=>p.slice(1)));
  const last=history.at(-1)?.[0] ?? sampleAt;
  for(const i of [1,2]) {
    const path=document.createElementNS(svg.namespaceURI,'polyline');
    path.setAttribute('points',history.map(p=>[450-(last-p[0])/2,55-p[i]*50/peak].join(',')).join(' '));
    path.setAttribute('stroke',i===1?'#73e8bf':'#8ebeff');
    svg.append(path);
  }
  card.append(svg);
  const scale=element(card,'div');
  element(scale,'small','−15 min');
  element(scale,'small',history.length<2?'Premier relevé':stale?'Dernier relevé à '+sampled:'Maintenant');
  compare?.(card,{metric:'down',label:'Écarts en réception',value:down,unit:'Mbit/s',factor:8/1e6});
  compare?.(card,{metric:'up',label:'Écarts en émission',value:up,unit:'Mbit/s',factor:8/1e6});
  line(stale?'Appareils au dernier relevé':'Appareils connectés',x.devices==null?'Indisponible':String(x.devices));
  line(stale?'Température au dernier relevé':'Température maximale',x.temperature==null?'Indisponible':x.temperature+' °C');
  if(x.uptime!=null) line(stale?'Durée de fonctionnement au dernier relevé':'Freebox allumée depuis',Math.floor(x.uptime/86400)+' j '+Math.floor(x.uptime/3600)%24+' h');
}
