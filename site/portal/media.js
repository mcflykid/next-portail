import {element, format} from './ui.js';

function statusCard(label,value,warn,critical,stale) {
  const color=value==null||stale?'#91a1b5':value>=critical?'#ff424e':value>=warn?'#ffa135':'#38d89e';
  label.style.backgroundColor='color-mix(in srgb,'+color+' 21%,transparent)';
}
export function readingTime(label,stamp) {
  if(stamp) {
    const date=new Date(stamp*1000);
    const reading=element(label,'time','Dernier relevé à ');
    reading.dateTime=date.toISOString();
    element(reading,'b',date.toLocaleTimeString('fr-FR',{hour:'2-digit',minute:'2-digit',timeZone:(document.documentElement.dataset.zone||'Europe/Paris')}));
  }
}

// Une date par mesure, y compris quand la courbe courte manque ou que la
// température suit une cadence différente. Ne pas interpoler les jours absents.
let dateOnly,dateTime,signed;
// Comparer les jours civils du portail, jamais ceux du navigateur ni
// une durée fixe de 24 h autour d’un changement d’heure.
export function readingDay(t) {
  if(!Number.isSafeInteger(t) || t<=0 || t>8640000000000) return null;
  const timeZone=document.documentElement.dataset.zone || 'Europe/Paris';
  dateOnly??=new Intl.DateTimeFormat('fr-FR',{timeZone,day:'2-digit',month:'2-digit',year:'numeric'});
  const parts=Object.fromEntries(dateOnly.formatToParts(t*1000).map(p=>[p.type,p.value]));
  return [parts.year,parts.month,parts.day].join('-');
}
export function comparisons(parent,data,source,{metric,label,value,unit,factor=1,max=Infinity,at,day}) {
  const record=data.comparisons?.[metric];
  if(!record || !Number.isSafeInteger(data.timestamp) || !Number.isFinite(value) || value<0 || value>max) return;
  const observed=data.observed?.[source];
  const valid=t=>Number.isSafeInteger(t) && t>0 && t<=data.timestamp && t<=8640000000000;
  if(!valid(observed) || !valid(record.at)) return;
  if(day!=null) {
    if(day!==readingDay(record.at) || day>=readingDay(observed)) return;
  } else {
    if(record.at!==(at ?? observed)) return;
    const timeZone=document.documentElement.dataset.zone || 'Europe/Paris';
    dateTime??=new Intl.DateTimeFormat('fr-FR',{timeZone,day:'2-digit',month:'2-digit',year:'2-digit',hour:'2-digit',minute:'2-digit'});
  }
  const date=(node,t)=>{
    const time=element(node,'time',(day==null?dateTime:dateOnly).format(t*1000));
    time.dateTime=new Date(t*1000).toISOString();
  };
  let table;
  for(const [key,days] of [['week',7],['month',30],['year',365]]) {
    const sample=record[key];
    if(!valid(sample?.at) || Math.abs(record.at-sample.at-days*86400)>43200) continue;
    const delta=sample.delta;
    if(!Number.isFinite(delta)) continue;
    const previous=value-delta,scaled=delta*factor;
    if(!Number.isFinite(previous) || previous<0 || previous>max || !Number.isFinite(scaled) || (scaled===0 && delta!==0)) continue;
    if(!table) {
      table=element(parent,'table');
      table.className='comparisons';
      table.dataset.comparison=metric;
      const caption=element(table,'caption',label+' ');
      date(caption,record.at);
    }
    const row=element(table,'tr');
    element(row,'th',days+' jours').scope='row';
    date(element(row,'td'),sample.at);
    // Garder le signe des petites variations, jusqu’à un octet par seconde.
    signed??=new Intl.NumberFormat('fr-FR',{signDisplay:'exceptZero',maximumSignificantDigits:5});
    const amount=signed.format(scaled).replace('-','−');
    element(row,'td',amount+' '+(unit==='pt' && Math.abs(delta)>1?'pts':unit));
  }
}

export function makeChart(id, {list, data}, period=30) {
  function chart({points:history=[],thermal=false,field=1,value,title,critical,hint,note}) {
    const unit=thermal?' °C':' %';
    const row = element(list,'article');
    row.className='chart';
    row.dataset.metric=thermal?'temperature':id;
    const label = element(row,'div');
    element(label,'strong',value==null?'—':format(value)+unit);
    element(label,'span',title);
    statusCard(label,value,75,critical,data.stale?.system);
    if(hint) element(row,'small',hint);
    function changes() {
      if(!data.comparisons) return;
      if(thermal) {
        const [at,temp]=history.at(-1) ?? [];
        if(!Number.isSafeInteger(at) || data.timestamp-at>180 || !Number.isFinite(temp) || Math.abs(temp-value)>.55) return;
        comparisons(row,data,'system',{metric:'temperature',label:'Écarts de température',value,unit:'°C',max:130,at});
      } else {
        comparisons(row,data,'system',{metric:id,label:id==='cpu'?'Écarts de charge':'Écarts de RAM utilisée',value,unit:'pt',max:100});
      }
    }
    // CPU et RAM partagent les dates. Le curseur et les statistiques ne
    // portent que sur les mesures réelles de la colonne affichée.
    const measured=p=>Number.isFinite(p?.[field]);
    const points=history.filter(measured);
    if(points.length<2 || points.at(-1)[0]<=points[0][0]) {
      element(row,'p',thermal&&value==null?'Température indisponible':'La courbe apparaîtra au prochain relevé.');
      changes();
      return;
    }
    const canvas = element(row,'canvas');
    canvas.width=960;
    canvas.height=340;
    canvas.setAttribute('aria-label',thermal?'Température du processeur en degrés Celsius':'Utilisation en pourcentage');
    const ctx = canvas.getContext('2d');
    const first = points[0][0], last = points.at(-1)[0];
    const scale=thermal?326/Math.max(100,...points.map(p=>p[1])):3.26;
    ctx.save();
    ctx.strokeStyle='#ffffff38';ctx.lineWidth=2;ctx.setLineDash([9,9]);
    ctx.fillStyle='#b8c5d6';ctx.font='27px system-ui';
    for(const pct of [25,50,75]) {
      const y=333-scale*pct;
      ctx.fillText(pct+unit.trim(),4,y-8);
      ctx.beginPath();ctx.moveTo(6,y);ctx.lineTo(954,y);ctx.stroke();
    }
    ctx.restore();
    const gradient = ctx.createLinearGradient(0,0,0,340);
    gradient.addColorStop(0,'#46e49d55');
    gradient.addColorStop(1,'#46e49d00');
    ctx.fillStyle=gradient;
    const load=ctx.createLinearGradient(0,333,0,7);
    for(const [level,color] of [[0,'#4ee7a4'],[.55,'#4ee7a4'],[.78,'#ffd084'],[.95,'#ff7777'],[1,'#ff7777']])
      load.addColorStop(level,color);
    ctx.strokeStyle=load;
    ctx.lineWidth=5;
    ctx.lineJoin='round';
    ctx.lineCap='round';
    // Les températures Beszel ont leur propre cadence, à la minute.
    const maxGap=thermal?75:Math.max(75,period*1.5);
    let start, previous;
    // Garder les blancs comme ruptures, même entre deux mesures proches.
    for(const [i,p] of history.entries()) {
      if(!measured(p)) continue;
      const px = 6+948*(p[0]-first)/(last-first);
      const py = 333-scale*p[field];
      if(!previous) {
        ctx.beginPath();
        start=px;
        ctx.moveTo(px,py);
      } else {
        ctx.quadraticCurveTo(previous.px,previous.py,(px+previous.px)/2,(py+previous.py)/2);
      }
      const next=history[i+1];
      if(!measured(next) || next[0]-p[0]>maxGap) {
        ctx.lineTo(px,py);
        ctx.stroke();
        ctx.lineTo(px,340);
        ctx.lineTo(start,340);
        ctx.fill();
        previous=null;
      } else previous={px,py};
    }
    const footer=element(row,'footer');
    const time=t=>new Date(t*1000).toLocaleTimeString('fr-FR',{timeZone:(document.documentElement.dataset.zone||'Europe/Paris'),hour:'2-digit',minute:'2-digit',second:last-first<180?'2-digit':undefined});
    element(footer,'span',time(first));
    if(last-first>=180) element(footer,'span',time((first+last)/2));
    element(footer,'span',time(last));
    const values=points.map(p=>p[field]);
    const average=values.reduce((sum,n)=>sum+n,0)/values.length;
    const stats=element(row,'div');
    stats.className='stats';
    for(const [name,n] of [['Moyenne',average],['Maximum',Math.max(...values)]]) {
      const cell=element(stats,'span',name);
      element(cell,'b',format(Math.round(n*10)/10)+unit);
    }
    const cursor=element(row,'output');
    cursor.className='reading';
    canvas.tabIndex=0;
    canvas.setAttribute('role','slider');
    canvas.setAttribute('aria-valuemin','0');
    canvas.setAttribute('aria-valuemax',String(points.length-1));
    const bitmap=ctx.getImageData(0,0,960,340);
    let index=points.length-1;
    function inspect(i,selected=true) {
      const next=Math.max(0,Math.min(points.length-1,i));
      if(next===index && selected===canvas.hasAttribute('data-selected') && cursor.textContent) return;
      index=next;
      const [stamp]=points[index];
      if(selected)canvas.dataset.selected=stamp;
      else delete canvas.dataset.selected;
      const text=new Date(stamp*1000).toLocaleTimeString('fr-FR',{timeZone:(document.documentElement.dataset.zone||'Europe/Paris')})+' · '+format(values[index])+unit;
      canvas.setAttribute('aria-valuenow',String(index));
      canvas.setAttribute('aria-valuetext',text);
      cursor.textContent=text;
      ctx.putImageData(bitmap,0,0);
      const x=6+948*(stamp-first)/(last-first);
      ctx.save();ctx.strokeStyle='#e3f7ff99';ctx.lineWidth=3;
      ctx.beginPath();ctx.moveTo(x,0);ctx.lineTo(x,340);ctx.stroke();
      ctx.fillStyle='#fff';ctx.beginPath();ctx.arc(x,333-scale*values[index],8,0,2*Math.PI);ctx.fill();ctx.restore();
    }
    canvas.restorePoint=t=>inspect(points.reduce((best,p,i)=>Math.abs(p[0]-t)<Math.abs(points[best][0]-t)?i:best,0));
    canvas.onpointermove=canvas.onpointerdown=event=>{
      const box=canvas.getBoundingClientRect();
      const t=first+((event.clientX-box.left)*960/box.width-6)*(last-first)/948;
      canvas.restorePoint(t);
    };
    canvas.onkeydown=event=>{
      const next={ArrowLeft:index-1,ArrowRight:index+1,Home:0,End:points.length-1}[event.key];
      if(next!=null){event.preventDefault();inspect(next)}
    };
    canvas.onpointerleave=event=>{if(event.pointerType==='mouse')inspect(points.length-1,false)};
    inspect(index,false);
    changes();
    if(note) element(row,'small',note);
  }
  return chart;
}
