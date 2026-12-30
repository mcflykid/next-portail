import {motion} from '/portal/ui.js';
import {readingDay} from '/portal/media.js';
export const showReading=true;

export const openLabel = 'Ouvrir MyElectricalData';

const kwh=wh=>wh>0 && wh<1?'< 0,001':(wh/1000).toLocaleString('fr-FR',{
  minimumFractionDigits:1,maximumFractionDigits:wh>0 && wh<100?3:1
});
const dates=new Intl.DateTimeFormat('fr-FR',{day:'numeric',month:'long',year:'numeric',timeZone:'UTC'});
const period=new Intl.DateTimeFormat('fr-FR',{day:'numeric',month:'long',timeZone:'UTC'});
const dayName=(d,options)=>d.toLocaleDateString('fr-FR',{timeZone:'UTC',...options}).replace(/^./,c=>c.toUpperCase());

// Illustration fixe. Les trois pylônes partagent la même charpente.
function landscape() {
  let truss='',city='',lights='';
  for(let i=0;i<6;i++) {
    const h=i*19+46,w=2+(h-44)*.123;
    truss+='M-'+w+' '+h+'l'+(w*2+2.34)+' 19M'+w+' '+h+'l-'+(w*2+2.34)+' 19';
  }
  for(let i=0;i<41;i++) {
    const h=7+(i*541%23),x=i*8.6,y=204-h;
    city+='M'+x+' '+y+'h'+(9+i%3)+'v'+h+'H'+x+'Z';
    if(i%3===0) lights+='M'+(x+2)+' '+(y+4)+'h1.5v1h-1.5Z';
  }
  const arms=[19,40,65].map((t,i)=>{
    const w=22+6*i;
    return 'M0 '+(t-9)+'L-'+w+' '+t+'H'+w+'Z M-'+w+' '+t+'l'+(w-4)+' 6H4L'+w+' '+t+
      ' M-'+(w-1)+' '+t+'v7 M'+(w-1)+' '+t+'v7 M0 '+t+'l-3 15L3 '+(t+1)+'L-3 '+(t+6)+'L3 '+(t+14)+'Z';
  }).join('');
  const wires=[54,73,96].map((y,i)=>{
    const x=216+i*5;
    return 'M-20 '+(y+28)+' Q53 '+(y*1.1+88)+' '+(x-37-i*10)+' '+(y+3)+'Q254 '+(y+31)+' 363 '+(y-80)+
      ' M-20 '+(y+48)+' Q83 '+(y+89)+' '+x+' '+(y+3)+'Q285 '+(y+34)+' 363 '+(y-61);
  }).join('');
  return `<svg viewBox="0 0 440 460" preserveAspectRatio="xMidYMin slice" focusable="false">
    <defs>
      <radialGradient id="energy-sunset" cx=".62" cy=".33" r=".48">
        <stop stop-color="#ffe4a3"/><stop offset=".18" stop-color="#ffbc72"/>
        <stop offset=".39" stop-color="#c58665"/><stop offset=".68" stop-color="#4f6890"/>
        <stop offset="1" stop-color="#2a4669"/>
      </radialGradient>
      <radialGradient id="energy-aura"><stop stop-color="#fffadf"/><stop offset="1" stop-color="#fffadf" stop-opacity="0"/></radialGradient>
      <linearGradient id="energy-valley" x2="0" y2="1">
        <stop stop-color="#173454"/><stop offset="1" stop-color="#0e1828"/>
      </linearGradient>
      <g id="energy-pylon" stroke="#152945" stroke-width="1.15" stroke-linejoin="round" fill="none">
        <path d="M-19 168L-6 79L-1 0L1 0L6 79L19 168M-26 168H-9M9 168H26" stroke-width="2.1"/>
        <path d="${arms}" stroke-width="1.5"/>
        <path d="${truss}M-14 145H14L0 132ZM-5 80H5M-13 139H13M-7 99H7M-10 118H10M-16 158H16"/>
        <circle cy="-1" r="1.55" fill="#ffc375" stroke="none"/>
      </g>
    </defs>
    <rect width="440" height="460" fill="url(#energy-sunset)"/>
    <g class="energy-land">
      <path fill="#fff5c3" opacity=".29" d="M26 136l116-4-10 3 48 1-111 2Z M118 110l41-2-10 1 11 1-55 1Z M211 127l61-6 4 2 76 1-102 5Z M250 96l30-6 19 2 23-5 31 4-77 5Z"/>
      <circle cx="155" cy="146" r="54" fill="url(#energy-aura)"/><circle cx="155" cy="146" r="19" fill="#fffad6"/>
      <path d="M-160 142L0 164L44 138L73 146L96 140L124 147L150 159L193 145L216 147L245 139L261 142L299 123L370 127V235H-160Z" fill="#514969" opacity=".48"/>
      <path d="M-160 172L0 156L30 147L74 166L125 159L141 171L191 157L214 159L235 150L272 160L304 141L370 142V240H-160Z" fill="#344565" opacity=".77"/>
      <use href="#energy-pylon" transform="translate(88 109) scale(.45)" opacity=".69"/>
      <use href="#energy-pylon" transform="translate(278 94) scale(.57)" opacity=".72"/>
      <path d="${wires}" fill="none" stroke="#1b3148" stroke-opacity=".86" stroke-width=".92"/>
      <use href="#energy-pylon" transform="translate(198 32) scale(.92)"/>
      <path d="${city}" fill="#15314b"/><path d="${lights}" fill="#f3bc75"/>
      <path d="M-160 193L0 202L62 196L113 188L184 197L245 193L283 182L303 186L370 171V540H-160Z" fill="url(#energy-valley)"/>
      <path d="M-160 230L40 252L174 240L220 249L370 207V540H-160Z" fill="#101d32" opacity=".45"/>
    </g>
  </svg>`;
}

export function detailView({x,data,list,content,element,line,compare}) {
  const {end,days,previous}=x;
  const prior=content.querySelector('.energy-card');
  const focused=prior?.querySelector('button:focus');
  const endTime=typeof end==='string'?Date.parse(end):NaN;
  // Une date de repli borne la dernière journée complète de la fiche.
  // Les écarts exigent toujours leur observation propre dans data.observed.
  const collectedAt=data?.observed?.myelectricaldata ?? data?.stale?.myelectricaldata ??
    data?.status?.myelectricaldata?.lastSuccess;
  const collected=readingDay(collectedAt);
  const sum=Array.isArray(days) && days.length===7 && days.every(v=>Number.isSafeInteger(v) && v>=0)
    ?days.reduce((a,b)=>a+b,0):NaN;
  if(!Number.isSafeInteger(sum) ||
     (collectedAt!=null && (!collected || collectedAt>data.timestamp || end>=collected)) ||
     !Number.isFinite(endTime) || new Date(endTime).toISOString().slice(0,10)!==end) {
    if(focused) content.focus({preventScroll:true});
    return line('Semaine incomplète');
  }
  const mean=sum/7,peak=Math.max(1,...days);
  const week=days.map((_,i)=>new Date(endTime+(i-6)*86400000));
  function add(parent,tag,style,text) {
    const node=element(parent,tag,text);
    node.className='energy-'+style;
    return node;
  }
  const card=add(list,'div','card');
  if(prior) card.classList.add('refreshed');
  const sky=add(card,'div','sky');
  sky.setAttribute('aria-hidden','true');
  const scene=prior?.querySelector('.energy-sky svg');
  if(scene) sky.append(scene);
  else sky.innerHTML=landscape();
  const overview=add(card,'div','overview');
  const value=add(overview,'div','value');
  const total=add(value,'strong','total',kwh(sum));
  add(value,'span','unit','kWh');
  const year=new Date(data?.timestamp*1000).getUTCFullYear();
  const current=week[0].getUTCFullYear()===year && week[6].getUTCFullYear()===year;
  const range=(current?period:dates).formatRange(week[0],week[6]).replace(/\s*–\s*/,' au ');
  add(overview,'div','dates','Du '+range);
  if(Number.isSafeInteger(previous) && previous>=0) {
    const difference=add(overview,'div','difference');
    const diff=sum-previous,wh=Math.abs(diff);
    if(previous>0) {
      const ratio=wh/previous*100;
      const percent=ratio>0 && ratio<1?'< 1':ratio>999?'> 999':Math.round(ratio);
      const change=add(difference,'span','change',(diff>0?'↗ ':diff<0?'↘ ':'')+percent+' %');
      if(diff>0) change.classList.add('energy-up');
    }
    const variation=wh<1000?wh+' Wh':kwh(wh)+' kWh';
    const sub=add(difference,'span','sub',diff?variation+' de '+(diff>0?'plus':'moins'):'Même consommation');
    add(sub,'span','period',' que les 7 jours précédents');
  }
  const group=add(card,'div','group');
  const selected=add(group,'div','metric');
  const label=element(selected,'span'),amount=element(selected,'strong');
  const average=add(group,'div','metric');
  element(average,'span','Moyenne par jour');
  element(average,'strong',kwh(mean)+' kWh');
  const plot=add(card,'div','plot');
  const legend=add(card,'div','legend');
  const levels={low:'Faible',mid:'Moyenne',high:'Élevée'};
  for(const [key,text] of Object.entries(levels)) add(legend,'span',key,text);
  legend.title='Faible sous 90 % de la moyenne, élevée au-dessus de 110 %';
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
    const reading=kwh(v);
    const bar=add(plot,'button','bar');
    bar.classList.add('energy-'+level);
    bar.dataset.day=week[i].toISOString();
    bar.setAttribute('aria-label',dates.format(week[i])+' · '+reading+' kWh · '+levels[level]);
    bar.setAttribute('aria-pressed','false');
    bar.tabIndex=-1;
    bar.style.setProperty('--height','max(2px,calc(var(--h) * '+v/peak+'))');
    bar.style.setProperty('--delay',i*25+'ms');
    element(bar,'i');
    const number=element(bar,'b',reading);
    if(reading.length>=5) number.className='energy-wide';
    element(bar,'span',dayName(week[i],{weekday:'short'}));
    bar.onclick=bar.onfocus=()=>select(i);
    bar.onpointerenter=e=>{if(e.pointerType==='mouse'&&!plot.contains(document.activeElement))select(i)};
    bar.onkeydown=e=>{
      const next={ArrowLeft:i-1,ArrowUp:i-1,ArrowRight:i+1,ArrowDown:i+1,Home:0,End:6}[e.key];
      if(next!==undefined){e.preventDefault();select(next,true)}
    };
  });
  const last=prior?.querySelector('[aria-pressed=true]')?.dataset.day;
  const index=week.findIndex(d=>d.toISOString()===last);
  select(index<0?6:index);
  if(focused) queueMicrotask(()=>active.focus({preventScroll:true}));
  if(!prior && motion.matches && sum>=100) {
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
