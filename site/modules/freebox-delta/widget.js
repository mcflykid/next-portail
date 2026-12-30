import {fact,indicators,title} from '../../portal/components.js';

export const openLabel='Ouvrir Freebox';
export const readingSource='freebox';
export const showReading=true;

// /connection/ fournit rate en octets/s et bandwidth en bits/s (SI).
export function megabits(value,unit) {
  if(!Number.isSafeInteger(value) || value<0) return null;
  const n=value*(unit==='B/s'?8:1)/1e6;
  return n.toLocaleString('fr-FR',{maximumFractionDigits:6});
}

export function missedCalls(value) {
  return Number.isSafeInteger(value) && value>=0?value.toLocaleString('fr-FR'):'Indisponible';
}

function duration(seconds) {
  if(!Number.isSafeInteger(seconds) || seconds<0) return null;
  const days=Math.floor(seconds/86400),hours=Math.floor(seconds/3600)%24;
  if(days) return days+' j '+hours+' h';
  const minutes=Math.floor(seconds/60)%60;
  if(hours) return hours+' h '+minutes+' min';
  return minutes?minutes+' min':seconds+' s';
}

export function detailView({list,x,data}) {
  const stamp=data?.stale?.freebox;
  const stale=Number.isFinite(stamp);
  const detail=stale?'État relevé à '+new Date(stamp*1000).toLocaleTimeString('fr-FR',{
    timeZone:document.documentElement.dataset.zone||'Europe/Paris',hour:'2-digit',minute:'2-digit'
  }):null;
  fact(list,{label:'Freebox allumée depuis',value:duration(x.uptime),detail,field:'uptime'});
  function pair(label,down,up,unit) {
    title(list,label);
    indicators(list,[['Descendant',down],['Montant',up]].map(([label,key])=>({
      label,value:megabits(x[key],unit),unit:'Mbit/s',field:key,tone:'neutral'
    })),{variant:'rate',stale});
  }
  pair(stale?'Débits au dernier relevé':'Débits actuels','down','up','B/s');
  pair('Capacités maximales Ethernet','bandwidth_down','bandwidth_up','bit/s');
  const missed=stale||data?.offline?null:x.missed;
  fact(list,{label:'Appels manqués non consultés',value:missedCalls(missed),field:'missed',
    tone:missed==null?'unknown':'neutral'});
}
