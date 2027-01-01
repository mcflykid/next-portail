import {capacity} from '../../portal/components.js';
import {size,volumes,validVolume} from '../../portal/synthese.js';
export const slot=4;
export const showReading = true;

export function detailView({ x, data, list, line, compare, source, now }) {
  const native=source?.monitoring===true;
  const thresholds=native?undefined:[85,95];
  const rows=native?volumes(data,now).map(r=>[r.key,r.value,r.name,r.metric,r.tone]):storageVolumes(x);
  if(!rows.length)line('Stockage','Aucune capacité disponible');
  for(const [,v,label,metric,tone] of rows) {
    if(!v){line(label,'Mesure indisponible');continue}
    const row=capacity(list,{label,value:v.percent,thresholds,tone,stale:!!data.stale?.storage,
      used:size(v.used)+' utilisés sur '+size(v.total),free:size(v.free)+' disponibles'});
    compare(row,{metric,label:'Écarts d’espace libre · '+label,value:v.free,unit:'Gio'});
  }
}

export function storageVolumes(s) {
  const local=s?.shared===true ?
    [['Local',validVolume(s.root),'Conteneur et portail · volume commun','local_free']] :
    [['Conteneur',validVolume(s?.root),'Racine du conteneur','local_free'],
     ['Portail',validVolume(s?.home),'Données du portail','portal_free']];
  return [...local,['Hôte',validVolume(s?.data),'Volume de l’hôte','host_free']];
}
export const allowEmpty=true;
