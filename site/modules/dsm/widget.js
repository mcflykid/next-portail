import {capacity,duration,fact,indicators,legend,percentage} from '../../portal/components.js';

export const openLabel='Ouvrir DSM';
export const showReading=true;

const load=[75,90],usage=[85,95];

export function detailView({list,x,format,data,compare}) {
  const stale=data.stale?.dsm!=null;
  indicators(list,[
    {label:'Processeur',value:x.cpu,unit:'%',thresholds:load},
    {label:'Mémoire',value:x.ram,unit:'%',thresholds:load}
  ],{stale});
  const uptime=duration(x.uptime,{showSeconds:true});
  fact(list,{
    label:stale?'Dernier état connu':uptime?'NAS en ligne':'Durée de fonctionnement',
    value:stale?'Connexion à confirmer':uptime?'Depuis '+uptime:null,
    tone:stale||!uptime?'unknown':'good'
  });
  const {free,total}=x.volume ?? {};
  const percent=Number.isFinite(free) && free>=0?percentage(total-free,total):null;
  if(percent!=null) {
    const size=n=>n>=1e12?format(n/1e12)+' To':n>=1e9?format(n/1e9)+' Go':format(n/1e6)+' Mo';
    const volume=capacity(list,{label:'Occupation du volume',value:percent,
      used:'Espace libre',free:size(free)+' sur '+size(total),thresholds:usage,stale});
    legend(list,usage);
    compare(volume,{metric:'nas_free',label:'Écarts d’espace libre',value:free,unit:'Go',factor:1e-9});
  } else fact(list,{label:'Volume',value:'Indisponible',tone:'unknown'});
  fact(list,{label:'Temps de réponse DSM',value:x.latency+' ms'});
}
