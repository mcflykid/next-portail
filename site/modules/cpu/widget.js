import {indicators,title} from '../../portal/components.js';
export const slot=1;
export const readingSource = 'system';

export function footerView({data, stamp, footer, readingTime}) {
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

export function detailView({ x, chart, list, data }) {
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

let thermal=false,cpuTimer;
export function dialView({button, d, panel, green, orange, red, usageColor}) {
  const system=d.system;
  clearInterval(cpuTimer);
  if(!Number.isFinite(system?.temp))thermal=false;
  function show() {
    const n=thermal?system.temp:system?.cpu;
    const value=n==null?'—':Math.round(n)+(thermal?'°C':'%');
    button.querySelector('b').textContent=value;
    button.style.setProperty('--part',Math.min(100,n??0)+'%');
    const color = thermal ? (n >= 85 ? red : n >= 75 ? orange : green) : usageColor(n);
    button.style.setProperty('--hi',n==null?'#97a5b4':color);
    button.setAttribute('aria-label',(thermal?'Température CPU, ':'Charge CPU, ')+value+(button.title?', '+button.title:''));
  }
  show();
  if(Number.isFinite(system?.temp)&&!document.hidden)cpuTimer=setInterval(()=>{
    if(document.hidden||panel.open||button.matches(':focus-visible'))return;
    thermal=!thermal;
    show();
  },5000);
}
export function suspend() { clearInterval(cpuTimer) }
