export const openLabel='Ouvrir Dockhand';
export const showReading=true;
export const allowEmpty=true;

function updates(data) {
  const count=data.docker_updates;
  return Number.isSafeInteger(count) && count>=0 && data.stale?.docker_updates==null
    ? count : null;
}

function label(count) {
  if(count==null) return 'Mises à jour indisponibles';
  if(!count) return 'Aucune mise à jour signalée';
  return count+(count===1?' mise à jour':' mises à jour');
}

export function iconView({link,data}) {
  const count=updates(data);
  const face=link.querySelector('.face');
  const number=face.querySelector('b');
  if(count>0) {
    if(!number) face.insertAdjacentHTML('beforeend',
      '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.3" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M22 4v6h-6M2 20v-6h6M3 9a9.5 9.5 0 0 1 16-4l3 5M21 15a9.5 9.5 0 0 1-16 4l-3-5"/></svg><b></b>');
    face.querySelector('b').textContent=count;
    face.style.color=count>=5?'#ff9292':'#ffab60';
  } else if(number) {
    number.remove();
    face.querySelector('svg').remove();
    face.style.removeProperty('color');
  }
  link.setAttribute('aria-label','Dockhand · '+label(count));
}

export const readingSource='maintenance';
export const secondarySources=['docker_updates'];

export function detailView({x,data,highlight}) {
  const {total,running,unhealthy}=x ?? {};
  const known=[total,running,unhealthy].every(Number.isSafeInteger) &&
    total>0 && running<=total && unhealthy>=0 && unhealthy<=running;
  const healthy=known?running-unhealthy:null;
  function metric(text,info,part,issues,critical,warning) {
    const color=issues==null ? '#bac5d2'
      : issues===0 ? '#74e3c2' : issues>=critical ? '#ff9292' : warning;
    highlight(text,info,part).style.setProperty('--hi',color);
  }
  const stale=data.stale?.maintenance!=null;
  metric(known?healthy+' sur '+total+' opérationnels':'État indisponible',
    stale?'Relais Docker · Relevé ancien':'Relais Docker',
    known?100*healthy/total:null,known && !stale?total-healthy:null,3,'#ffda65');
  // Le cumul Dockhand couvre plusieurs environnements, sans total de même périmètre.
  const count=updates(data);
  const stamp=data.observed?.docker_updates;
  const info=data.stale?.docker_updates!=null?'Relevé ancien':
    Number.isFinite(stamp)?new Date(stamp*1000).toLocaleTimeString('fr-FR',{
      hour:'2-digit',minute:'2-digit',timeZone:document.documentElement.dataset.zone||'Europe/Paris'
    }):'';
  metric(label(count),info?'Dockhand · '+info:'Dockhand',null,count,5,'#ffab60');
}
