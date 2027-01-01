import {indicators,title,node} from '../../portal/components.js';
import {monitoring} from '../../portal/synthese.js';
export const slot=1;
export const allowEmpty=true;
export const readingSource = 'system';

export function headerView({heading,source}) {
  if(source?.monitoring!==true) return;
  heading.textContent='Monitoring';
  const link=node(heading,'a','open-app','Voir le détail ↗');
  link.href='/monitoring';
  link.target='_blank';
  link.rel='noopener noreferrer';
  link.setAttribute('aria-label','Voir le détail de Monitoring dans un nouvel onglet');
}

export function footerView({data, stamp, footer, readingTime,source}) {
  if(source?.monitoring)return;
  const charge=data.system.history?.at(-1)?.[0] ?? stamp;
  const thermal=data.system.temperatures?.at(-1)?.[0];
  if(thermal && thermal!==charge) {
    const readings=document.createElement('span');
    readings.className='reading-stamps';
    footer.append(readings);
    for(const [name,time] of [['Charge',charge],['Température',thermal]]) {
      const group=document.createElement('span');
      group.append(name+' · ');
      readingTime(group,time);
      readings.append(group);
    }
    return;
  }
  readingTime(footer,charge);
}

export function detailView(options) {
  if(options.source?.monitoring===true)return monitoring(options);
  const {x,chart,list,data,line}=options;
  if(!x)return line('Données indisponibles');
  const values=[
    {label:'Charge CPU',value:x.cpu,unit:'%',thresholds:[75,95]},
    {label:'Température',value:x.temp,unit:'°C',thresholds:[75,85]}
  ];
  const stale=!!data?.stale?.system;
  if(list) {
    indicators(list,values,{stale});
    title(list,'4 dernières heures',Number.isFinite(x.hours)
      ?'Serveur allumé depuis '+Math.floor(x.hours/24)+' j '+Math.floor(x.hours%24)+' h':null);
  }
  chart({...values[0],points:x.history,title:'Charge'});
  chart({...values[1],points:x.temperatures,title:'Température',thermal:true});
}
