// Les contours du cœur restent indépendants des illustrations de la ruche.
import {current,day} from './complications.js';
import {arrayStatus,gauges,rotation,volumes} from './synthese.js';

const ink='#f6f7fb',soft='#d4d8de';
const escapeText=value=>String(value).replaceAll('&','&amp;').replaceAll('<','&lt;').replaceAll('>','&gt;');
const paths={
  raid:'M3 4h18v6H3zM3 14h18v6H3zM6 7h1m-1 10h1m5-10h6m-6 10h6',
  storage:'M3 6a9 3 0 1 0 18 0a9 3 0 1 0-18 0v12a9 3 0 0 0 18 0V6M3 12a9 3 0 0 0 18 0',
  cpu:'M1 12h6l3-9 4 18 3-9h6'
};
const known=new WeakMap();
export function paint(button,title,description,render){
  const bubble=button?.firstElementChild;
  const outline=bubble?.querySelector('path.orbit-edge')?.getAttribute('d');
  if(!outline || !/^[a-z0-9., +\-]+$/i.test(outline))return;
  const label=title+' · '+description;
  const svg=render(outline);
  let frame=known.get(button);
  if(!frame){
    const art=document.createElement('span');
    art.className='dial-art';
    art.setAttribute('aria-hidden','true');
    bubble.prepend(art);
    frame={art};
    known.set(button,frame);
    button.dataset.illustrated='true';
    bubble.querySelector('.caption').textContent=title;
  }
  if(frame.svg!==svg){
    // Les seuls champs variables sont des nombres validés et du texte échappé.
    frame.art.innerHTML=svg;
    frame.svg=svg;
  }
  if(!document.body.hasAttribute('data-placement') && button.getAttribute('aria-label')!==label)
    button.setAttribute('aria-label',label);
}

function face(id,body,critical,cellOutline){
  const [top,bottom,glow,land]=critical?['#a33d4b','#481625','#ffa86f','#390e25']:{
raid:['#288d87','#103e4b','#95efc7','#0a3542'],
storage:['#5279ab','#273464','#9be2fe','#182349'],
cpu:['#765bad','#32295b','#ffc8eb','#2b1d50']}[id];
  const hills={
  raid:'M0 75Q19 63 42 85T110 63V127H0Z',
  storage:'M0 77L23 61 46 84 78 54 110 75V127H0Z',
  cpu:'M0 56Q24 47 39 74T110 65V127H0Z'}[id];
  return `<svg viewBox="0 0 110 127" aria-hidden="true"><defs>
<linearGradient id="finish${id}" x2=".24" y2="1"><stop stop-color="${top}"/><stop offset="1" stop-color="${bottom}"/></linearGradient>
<radialGradient id="halo${id}"><stop stop-color="${glow}" stop-opacity=".36"/><stop offset="1" stop-color="${glow}" stop-opacity="0"/></radialGradient>
<clipPath id="mask${id}"><path transform="translate(55 63.5) scale(1.025)" d="${cellOutline}"/></clipPath></defs>
<g clip-path="url(#mask${id})"><rect width="110" height="127" fill="url(#finish${id})"/>
<circle cx="20" cy="27" r="44" fill="url(#halo${id})"/>
<path d="${hills}" fill="${land}" opacity=".49"/>
<path d="M0 82Q25 103 64 84T110 79V127H0Z" fill="${land}" opacity=".48"/>
<path d="M0 90Q54 111 110 75V127H0Z" fill="${glow}" opacity=".09"/></g>
<path transform="translate(55 63.5) scale(1.025)" d="${cellOutline}" fill="none" stroke="#ffffff59"/>
<g fill="#fff" font-family="system-ui" text-anchor="middle" font-weight="600">${body}</g></svg>`;
}
function line(y,t,s=11,c=ink){return `<text x="55" y="${y}" font-size="${s}" fill="${c}">${escapeText(t)}</text>`}

let index=0,cycle;
export function metric(button,id,data,clock){
  const now=clock.now();
  let title,description,critical,body;
  const accent=()=>critical?'#ffddbe':'#fff';
  const icon=y=>`<path transform="translate(45 ${y}) scale(.83)" d="${paths[id]}" stroke="${accent()}" fill="none" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.8"/>`;
  if(id==='cpu'){
    const {cpu,ram,temp}=gauges(data,now);
    critical=[cpu,ram,temp].some(g=>g.tone==='critical');
    title='Monitoring';
    description='CPU '+cpu.text+' · RAM '+ram.text+' · Température CPU '+temp.text;
    body=icon(23)+line(59,'CPU  '+cpu.text,14.5,accent())+line(77,'RAM  '+ram.text,14.5,accent())+line(93,temp.text,11,soft);
  } else if(id==='raid'){
    const {text,count,bad}=arrayStatus(data,now);
    title='RAID';
    description=text+' · '+count;
    critical=bad;
    body=icon(30)+line(72,text,text==='Dégradé'?17:Math.min(21,135/text.length),critical?accent():ink)+line(88,count,count.length>15?9:10.5,soft);
  } else if(id==='storage'){
    const rows=volumes(data,now);
    const pool=rotation(rows);
    if(!cycle || cycle.button!==button){
      if(cycle)clearInterval(cycle.timer);
      cycle={button};
    }
    cycle.data=data;
    const reduced=matchMedia('(prefers-reduced-motion: reduce)').matches || document.documentElement.dataset.motion==='off';
    if(pool.length<2 || reduced){
      clearInterval(cycle.timer);
      cycle.timer=null;
      index=0;
    } else if(!cycle.timer) {
      cycle.timer=setInterval(()=>{
        if(!button.isConnected){clearInterval(cycle.timer);cycle=null;return;}
        if(document.hidden || document.body.hasAttribute('data-placement') ||
           document.querySelector('dialog[open]') || button.matches(':hover,:focus'))return;
        index++;
        metric(button,id,cycle.data,clock);
      },6000);
    }
    const row=pool.length?pool[index%pool.length]:null;
    const name=row?.name??'',free=row?.free??'Indisponible';
    const value=row?.value?Math.round(row.value.percent)+' %':'—';
    title='Stockage';
    description=[name,value,free].filter(Boolean).join(' · ');
    critical=row?.tone==='critical';
    body=icon(23)+line(55,name,Math.min(11.5,133/Math.max(1,name.length)))+line(77,value,20,critical?accent():ink)+line(92,free,10.2,soft);
  } else return;
  paint(button,title,description,outline=>face(id,body,critical,outline));
}

const range=new Intl.DateTimeFormat('fr-FR',{timeZone:'UTC',day:'numeric',month:'short'});
export function energyWeek(data,now,zone){
  const missing={value:'—',date:'Indisponible',days:[]};
  const {end,days}=data.myelectricaldata||{};
  if(!current(data,'myelectricaldata',now) || !Array.isArray(days) || days.length!==7 ||
     !days.some(Number.isSafeInteger) || !days.every(d=>d===null || (Number.isSafeInteger(d)&&d>=0)))return missing;
  const today=day(Math.floor(now/1000),zone);
  if(!today || typeof end!=='string')return missing;
  const last=Date.parse(today+'T00:00:00Z')-86400000;
  const yesterday=new Date(last).toISOString().slice(0,10);
  if(end!==yesterday){
    // Entre minuit local et la prochaine lecture, les six derniers jours du
    // relevé encore frais appartiennent toujours à la semaine affichée.
    if(day(data.observed.myelectricaldata,zone)!==yesterday ||
       end!==new Date(last-86400000).toISOString().slice(0,10))return {...missing,date:'Ancien'};
    const overlap=days.slice(1).concat(null);
    return overlap.some(Number.isSafeInteger)?{...missing,date:'Incomplet',days:overlap}:missing;
  }
  if(days.includes(null))return {...missing,date:'Incomplet',days};
  const sum=days.reduce((a,b)=>a+b,0);
  if(!Number.isSafeInteger(sum))return missing;
  const value=sum>0 && sum<100?'< 0,1':(sum/1000).toFixed(1).replace('.',',');
  const first=last-6*86400000;
  const date=range.formatRange(first,last).replaceAll(/\s+/gu,' ');
  // Entre deux mois, garder la période complète pour le lecteur d’écran.
  const start=new Date(first).toISOString().slice(0,10);
  const short=iso=>iso.slice(8)+'/'+iso.slice(5,7);
  const period=start.slice(0,7)===end.slice(0,7)?date:short(start)+'–'+short(end);
  return {value,days,date,period};
}

export function energy(button,data,now,zone){
  const {value,date,period=date,days}=energyWeek(data,now,zone);
  const max=Math.max(1,...days);
  let chart='',points=[];
  function flush(){
    if(!points.length)return;
    const first=points[0][0],last=points.at(-1)[0],line=points.join(' ');
    if(points.length>1)chart+=`<polygon points="${first},74 ${line} ${last},74" fill="#e9a324" opacity=".17"/><polyline points="${line}" stroke="#a16b05" stroke-width="1.75" stroke-linejoin="round" fill="none"/>`;
    if(points.length===1 || last===95.2)chart+=`<circle cx="${last}" cy="${points.at(-1)[1]}" r="2.6" fill="#bd7900" stroke="#fff"/>`;
    points=[];
  }
  days.forEach((v,i)=>{if(v===null)flush();else points.push([61+i*5.7,74-v/max*23])});
  flush();
  paint(button,'MyElectricalData',`7 jours · ${value} kWh · ${date}`,cellOutline=>`<svg viewBox="0 0 110 127" aria-hidden="true">
<defs><linearGradient id="energyWeek" x1=".2" y1="0" x2=".8" y2="1"><stop stop-color="#faf7ff"/><stop offset=".54" stop-color="#eee9ff"/><stop offset="1" stop-color="#c5b9e3"/></linearGradient></defs>
<path transform="translate(55 63.5) scale(1.025)" d="${cellOutline}" fill="url(#energyWeek)" stroke="#fffcff"/>
<path transform="translate(0 10)" d="M56 12l-8 12h6l-1 7 9-12h-7z" fill="#68529d"/>
<g fill="#302741" text-anchor="middle" font-family="system-ui" font-weight="650">

<text x="34" y="66" font-size="${Math.min(21,87/value.length)}" letter-spacing="-1">${escapeText(value)}</text>
<text x="34" y="77" font-size="9">kWh</text>${chart}
<text x="55" y="91" font-size="10.5">7 jours</text>
<text x="55" y="102" font-size="8.6">${escapeText(period)}</text>
</g></svg>`);
}

const skyStyles=[
  ['weather','Météo','#579ccc','#173755'],['sun','Soleil','#392e53','#bd602c'],
  ['moon','Lune','#394269','#121628'],['tonight','Ce soir','#202258','#101425']
];

// Les dates sont celles du portail, y compris lorsque le navigateur est dans un autre fuseau.
export function forecastView(w,now,zone,condition,solar={},phase){
  const at=Math.floor(now/1000);
  const local=day(at,zone);
  const clock=new Intl.DateTimeFormat('fr-FR',{timeZone:zone,hour:'2-digit',minute:'2-digit'});
  const valid=h=>Number.isSafeInteger(h?.temp) && h.temp>=-80 && h.temp<=65 &&
    Number.isSafeInteger(h.code) && h.code>=0 && h.code<=99 && typeof h.day==='boolean';
  const hours=Array.isArray(w?.hours)?w.hours.filter(h=>valid(h) && Number.isSafeInteger(h.time) &&
    h.time>at && h.time-at<=86400):[];
  const next=hours.find(h=>h.time-at<=3600);
  const later=next && hours.find(h=>h.time-next.time===10800);
  const preview=[next,later].filter(Boolean).map(h=>
    clock.format(h.time*1000).replace(':00',' h')+' '+h.temp+'°').join(' · ');
  const [kind,description]=valid(w)?condition(w):['unknown','Indisponible'];
  const temp=valid(w)?w.temp+'°':'—';
  const evening=hours.filter(h=>day(h.time,zone)===local && clock.format(h.time*1000)>='18:00');
  const first=evening.find(h=>clock.format(h.time*1000)>='20:00')??evening[0];
  const second=first && evening.find(h=>h.time-first.time>=7200);
  const tonight=[first,second].filter(Boolean).map(h=>clock.format(h.time*1000)+'  '+condition(h)[1]);
  const {rise,set}=solar;
  const sun=w && Number.isSafeInteger(rise) && Number.isSafeInteger(set) &&
    rise<set && local && day(rise/1000,zone)===local && day(set/1000,zone)===local;
  const fraction=sun && now>=rise && now<set?(now-rise)/(set-rise):null;
  const progress=!sun?'—':fraction===null?'Nuit':Math.floor(fraction*100)+' %';
  const schedule=sun?'↑ '+clock.format(rise)+'   ↓ '+clock.format(set):'Indisponible';
  const f=Number.isFinite(phase)?(phase%1+1)%1:null;
  const illumination=f===null?null:(1-Math.cos(2*Math.PI*f))/2;
  const lunar=f===null?'Indisponible':['Nouvelle','Croissant','1er quartier','Gibbeuse',
    'Pleine','Gibbeuse','Dernier quart','Croissant'][Math.round(f*8)%8];
  const percent=illumination===null?'—':Math.round(illumination*100)+' %';
  return {temp,kind,description,preview,tonight,fraction,progress,schedule,lunar,percent,illumination,f};
}

const dot=(x,y,r,c,o=1)=>`<circle cx="${x}" cy="${y}" r="${r}" fill="${c}" opacity="${o}"/>`;
const label=(y,t,size=10,color='#fff')=>`<text x="55" y="${y}" text-anchor="middle" fill="${color}" font-family="system-ui" font-size="${size}" font-weight="600">${escapeText(t)}</text>`;
const stars=Array.from({length:44},(_,k)=>dot(13+(k*43%84),36+(k*k*17%37),.35+(k%4)*.16,'#fff',.25+k%6*.1)).join('');
const craters=Array.from({length:64},(_,k)=>dot(55+Math.sin(k*17)*Math.sqrt(k)*2.65,56+Math.cos(k*17)*Math.sqrt(k)*2.65,k%7===0?4.1:1+k%3*.55,k%3?'#54576b':'#fff',.19)).join('');

const constellation='<path d="M18 54L32 44 45 49 57 42 79 48 73 62 54 57 57 42" stroke="#aabafa" stroke-width=".9" fill="none"/>'+
  [[18,54],[32,44],[45,49],[57,42],[79,48],[73,62],[54,57]].map(([x,y])=>dot(x,y,3,'#8fbdff',.26)+dot(x,y,1.4,'white')).join('')+
  dot(89,58,2,'#ffd7a3');

function solarArc(f){
  if(f===null)return '';
  const x=16+78*f,y=74-140*f*(1-f);
  return `<path d="M16 74 Q${16+39*f} ${74-70*f} ${x} ${y}" stroke="#ffda88" stroke-width="2" fill="none"/>`+
    dot(x,y,13,'#ffb83b',.16)+dot(x,y,8,'#ffb83b',.28)+dot(x,y,5,'#fff1c1');
}
function lunarDisc(f,k){
  if(f===null)return '';
  // La partie éclairée est à droite au premier quartier et à gauche au dernier.
  const side=f<.5?0:1,curve=k>=.5?1-side:side;
  const shade=`M55 35A21 21 0 0 ${side} 55 77A${Math.abs(2*k-1)*21} 21 0 0 ${curve} 55 35`;
  return `<defs><radialGradient id="moonlight" cx=".68" cy=".32" r=".72"><stop stop-color="#fffcef"/><stop offset=".68" stop-color="#c5c6ce"/><stop offset="1" stop-color="#666979"/></radialGradient><clipPath id="moonDisc">${dot(55,56,21,'white')}</clipPath></defs>`+
    dot(55,56,21,'url(#moonlight)')+'<g clip-path="url(#moonDisc)">'+craters+
    `<path d="${shade}" fill="#14192c" opacity=".91"/></g>`;
}

export function paintForecast({temp,kind,description,preview,tonight,fraction,progress,schedule,lunar,percent,illumination,f},daylight){
  const light=kind==='sun'||kind==='partial'||kind==='moon';
  const sun=daylight?'#ffc450':'#f0efd0';
  const cloud=kind!=='sun' && kind!=='moon' && kind!=='unknown';
  const rows=[
    [[temp,description,preview],
      '<g transform="translate(-11 -9)">'+(light?dot(40,47,10,sun)+dot(40,47,14,sun,.19):'')+
      (cloud?'<path d="M37 62a7 7 0 1 1 2-14 11 11 0 0 1 21 3 6 6 0 1 1 1 11Z" fill="#effaff"/>':'')+
      '</g>'+`<text x="80" text-anchor="middle" y="52" fill="white" font-size="${temp.length>3?16:21}" font-weight="650">${escapeText(temp)}</text>`+
      label(74,description,12)+label(92,preview,preview.length>19?7:8.4,'#c9e8ff')],
    [[progress,schedule],
      '<path d="M16 74 Q55 4 94 74" fill="none" stroke="#fff5df88" stroke-dasharray="2 2"/><path d="M12 74H98" stroke="#ffcc8f88"/>'+
      solarArc(fraction)+label(67,progress,14)+label(88,schedule,9.2,'#fff3d8')],
    [[lunar,percent],stars+'<g transform="translate(0 -5)">'+lunarDisc(f,illumination)+'</g>'+
      label(87,lunar,10.5)+label(100,percent,9.5,'#dedbff')],
    [tonight.length?tonight:['Indisponible'],
      stars+(tonight.length>1?constellation:'<g transform="translate(0 5)">'+constellation+'</g>')+
      label(tonight.length>1?79:89,tonight[0]??'Indisponible',Math.min(10.4,158/(tonight[0]?.length||1)))+
      (tonight[1]?label(92,tonight[1],Math.min(10.4,138/tonight[1].length),'#c4d5ff'):'')]
  ];
  skyStyles.forEach(([id,title,top,bottom],j)=>{
    const button=document.querySelector('[data-key="'+id+'"]');
    const [values,art]=rows[j];
    paint(button,title,values.filter(Boolean).join(' · '),outline=>
      `<svg viewBox="0 0 110 127" aria-hidden="true"><defs><linearGradient id="sky${j}" x2=".24" y2="1"><stop stop-color="${top}"/><stop offset="1" stop-color="${bottom}"/></linearGradient></defs><path transform="translate(55 63.5) scale(1.025)" d="${outline}" fill="url(#sky${j})" stroke="#ffffff59"/>${id==='tonight'?label(30,title,11):''}${art}</svg>`);
  });
}
