export const openLabel='Ouvrir Dockhand';
export const showReading=true;
export const allowEmpty=true;

function updates(data) {
  return Number.isInteger(data.docker_updates) && !data.stale?.docker_updates
    ? data.docker_updates : null;
}

function label(count) {
  if(count==null) return 'Mises à jour indisponibles';
  if(!count) return 'Tout est à jour';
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
  const total=x?.total;
  const count=updates(data);
  const healthy=x?.running-(x?.unhealthy ?? 0);
  const known=Number.isInteger(total) && total>0 && Number.isInteger(healthy) && healthy>=0 && healthy<=total;
  const ready=known && count!=null && count>=0 && count<=total;
  function metric(text,part,issues,critical,warning) {
    const color=part==null || data.stale?.maintenance ? '#bac5d2'
      : issues===0 ? '#74e3c2' : issues>=critical ? '#ff9292' : warning;
    highlight(text,null,part).style.setProperty('--hi',color);
  }
  metric(known?healthy+' sur '+total+' opérationnels':'État indisponible',
    known?100*healthy/total:null,total-healthy,3,'#ffda65');
  metric(ready?count+' sur '+total+' à mettre à jour':'Mises à jour indisponibles',
    ready?100*count/total:null,count,5,'#ffab60');
}
