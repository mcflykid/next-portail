import {indicators,title,node,bar} from '../../portal/components.js';
export const slot=2;
export const readingSource = 'system';

export function footerView({data, stamp, footer, readingTime}) {
  const charge=data.system.history?.at(-1)?.[0] ?? stamp;
  readingTime(footer,charge);
}

export function detailView({ x, chart, format, list, data }) {
  const metric={label:'Taux d’occupation',value:x.ram,unit:'%',thresholds:[75,90]};
  const stale=!!data?.stale?.system;
  if(list) {
    indicators(list,[metric,{label:'Mémoire utilisée',value:x.used,total:x.total,unit:'Go'}],{stale});
    title(list,'4 dernières heures');
  }
  chart({...metric,points:x.history,field:2,title:'Mémoire utilisée'});
  if(!list) return;
  const allocation=node(list,'div','allocation');
  const label='Mémoire actuelle';
  title(allocation,label);
  bar(allocation,{...metric,label,stale});
  const legend=node(allocation,'div','keys');
  const used=Number.isFinite(x.used)?format(x.used)+' Go utilisés':'Utilisation indisponible';
  const free=Number.isFinite(x.free)?format(x.free)+' Go disponibles':'Disponibilité inconnue';
  node(legend,'span','scale-label',used).dataset.tone=allocation.querySelector('progress')?.dataset.tone??'unknown';
  node(legend,'span','scale-label',free);
}
