import {motion} from '/portal/ui.js';
export const showReading=true;

export const openLabel = 'Ouvrir MyElectricalData';

const kwh=wh=>(wh/1000).toLocaleString('fr-FR',{minimumFractionDigits:1,maximumFractionDigits:1});
const dates=new Intl.DateTimeFormat('fr-FR',{day:'numeric',month:'long',year:'numeric',timeZone:'UTC'});
const dayName=(d,options)=>d.toLocaleDateString('fr-FR',{timeZone:'UTC',...options}).replace(/^./,c=>c.toUpperCase());

export function detailView({x,list,content,element,line,compare}) {
  const {end,days,previous}=x;
  const endTime=typeof end==='string'?Date.parse(end):NaN;
  if(!Array.isArray(days) || days.length!==7 || days.some(v=>!Number.isFinite(v) || v<0) ||
     !Number.isFinite(endTime) || new Date(endTime).toISOString().slice(0,10)!==end)
    return line('Semaine incomplète');
  const prior=content.querySelector('.energy-card');
  const focused=prior?.querySelector('button:focus');
  const week=days.map((_,i)=>new Date(endTime+(i-6)*86400000));
  const sum=days.reduce((a,b)=>a+b,0),mean=sum/7,peak=Math.max(1,...days);
  function add(parent,tag,style,text) {
    const node=element(parent,tag,text);
    node.className='energy-'+style;
    return node;
  }
  const card=add(list,'div','card');
  if(prior) card.classList.add('refreshed');
  add(card,'div','dates','Du '+dates.formatRange(week[0],week[6]).replace(/\s*–\s*/,' au '));
  const value=add(card,'div','value');
  const total=add(value,'strong','total',kwh(sum));
  add(value,'span','unit','kWh');
  if(Number.isFinite(previous) && previous>=0) {
    const diff=sum-previous;
    if(previous>0) {
      const change=add(value,'span','change',(diff>0?'↗ ':diff<0?'↘ ':'')+Math.round(Math.abs(diff)/previous*100)+' %');
      if(diff>0) change.classList.add('energy-up');
    }
    add(card,'div','sub',diff?kwh(Math.abs(diff))+' kWh de '+(diff>0?'plus':'moins')+' que les 7 jours précédents':'Même consommation que les 7 jours précédents');
  }
  const plot=add(card,'div','plot');
  const legend=add(card,'div','legend');
  const levels={low:'Faible',mid:'Moyenne',high:'Élevée'};
  for(const [key,text] of Object.entries(levels)) add(legend,'span',key,text);
  legend.title='Faible sous 90 % de la moyenne, élevée au-dessus de 110 %';
  const group=add(list,'div','group');
  function metric(path) {
    const box=add(group,'div','metric');
    const icon=add(box,'div','icon');
    icon.innerHTML='<svg aria-hidden="true" viewBox="0 0 24 24"><path d="'+path+'"/></svg>';
    return element(box,'div');
  }
  const selected=metric('M3 5h18v16H3zM7 3v4m10-4v4M3 10h18m-13 5h2');
  const label=element(selected,'span'),amount=element(selected,'strong');
  const average=metric('M4 20V10m5 10V4m5 16v-7m5 7V7M3 11h18');
  element(average,'span','Moyenne par jour');
  element(average,'strong',kwh(mean)+' kWh');
  compare(list,{metric:'energy',label:'Consommation du',value:days[6],day:end,unit:'kWh',factor:1/1000});
  let active;
  function select(index,focus=false) {
    const cell=plot.children[index];
    if(!cell) return;
    if(cell!==active) {
      if(active) {active.setAttribute('aria-pressed','false');active.tabIndex=-1}
      active=cell;
      cell.setAttribute('aria-pressed','true');
      cell.tabIndex=0;
      label.textContent=dayName(week[index],{weekday:'long',day:'numeric',month:'short'});
      amount.textContent=kwh(days[index])+' kWh';
    }
    if(focus) cell.focus({preventScroll:true});
  }
  days.forEach((v,i)=>{
    const level=v<mean*.9?'low':v>mean*1.1?'high':'mid';
    const bar=add(plot,'button','bar');
    bar.classList.add('energy-'+level);
    bar.dataset.day=week[i].toISOString();
    bar.setAttribute('aria-label',dates.format(week[i])+' · '+kwh(v)+' kWh · '+levels[level]);
    bar.setAttribute('aria-pressed','false');
    bar.tabIndex=-1;
    bar.style.setProperty('--height','max(2px,calc(var(--h) * '+v/peak+'))');
    bar.style.setProperty('--delay',i*25+'ms');
    element(bar,'i');
    element(bar,'b',kwh(v));
    element(bar,'span',dayName(week[i],{weekday:'short'}));
    bar.onclick=bar.onfocus=()=>select(i);
    bar.onpointerenter=e=>{if(e.pointerType==='mouse'&&!plot.contains(document.activeElement))select(i)};
    bar.onkeydown=e=>{
      const next={ArrowLeft:i-1,ArrowRight:i+1,Home:0,End:6}[e.key];
      if(next!==undefined){e.preventDefault();select(next,true)}
    };
  });
  const last=prior?.querySelector('[aria-pressed=true]')?.dataset.day;
  const index=week.findIndex(d=>d.toISOString()===last);
  select(index<0?6:index);
  if(focused) queueMicrotask(()=>active.focus({preventScroll:true}));
  if(!prior && motion.matches) {
    const start=performance.now();
    function count(t) {
      if(!total.isConnected) return;
      const progress=Math.min(1,Math.max(0,(t-start)/430));
      total.textContent=kwh(sum*(1-(1-progress)**3));
      if(progress<1) requestAnimationFrame(count);
    }
    requestAnimationFrame(count);
  }
}
