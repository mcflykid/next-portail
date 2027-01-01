import {capacity} from '../../portal/components.js';
export const slot=4;
export const showReading = true;

export function detailView({ x, data, list, line, compare }) {
  const size=n=>n.toLocaleString('fr-FR',{maximumFractionDigits:1})+' Gio';
  const thresholds=[85,95];
  for(const [,v,label,metric] of storageVolumes(x)) {
    if(!v){line(label,'Mesure indisponible');continue}
    const row=capacity(list,{label,value:v.percent,thresholds,stale:!!data.stale?.storage,
      used:size(v.used)+' utilisés sur '+size(v.total),free:size(v.free)+' disponibles'});
    compare(row,{metric,label:'Écarts d’espace libre · '+label,value:v.free,unit:'Gio'});
  }
}

export function storageVolumes(s) {
  // Les trois capacités locales sont arrondies séparément au centième de Gio.
  const volume=v=>v && [v.total,v.used,v.free,v.percent].every(Number.isFinite) &&
    v.total>0 && v.used>=0 && v.free>=0 && v.used<=v.total && v.free<=v.total &&
    v.used+v.free<=v.total+.02 && v.percent>=0 && v.percent<=100 ? v : null;
  const local=s?.shared===true ?
    [['Local',volume(s.root),'Conteneur et portail · volume commun','local_free']] :
    [['Conteneur',volume(s?.root),'Racine du conteneur','local_free'],
     ['Portail',volume(s?.home),'Données du portail','portal_free']];
  return [...local,['Hôte',volume(s?.data),'Volume de l’hôte suivi par Beszel','host_free']];
}
export const allowEmpty=true;
