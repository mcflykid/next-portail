export const slot=12;
export function headerView({heading}) {
  heading.textContent='Météo';
  // Réserver la prévision jusqu'à la fermeture, y compris si elle échoue.
  panel.toggleAttribute('data-forecast',weatherAvailable() || awaitingForecast());
}

export function detailView({list, line}) {
  const result=forecast(list,line);
  if(!result?.time) return;
  const stamp=element(result.foot,'span','Dernier relevé à ');
  element(stamp,'strong',new Date(result.time*1000).toLocaleTimeString('fr-FR',{
    hour:'2-digit',minute:'2-digit',timeZone:(document.documentElement.dataset.zone||'Europe/Paris')
  }));
}

// Même phase pour le ciel, le cadran et les huit prévisions.
export const phaseAt=time=>((time-Date.UTC(2000,0,6,18,14)/1000)/2551442.9)%1;

import {panel,element} from '/portal/ui.js';
import {forecastView,paintForecast} from '/portal/cadrans.js';
import {readPortal,portalClock} from '/portal/cache.js';
let clock=portalClock;
const parisDate=new Intl.DateTimeFormat('sv-SE',{timeZone:(document.documentElement.dataset.zone||'Europe/Paris')});
function celebration(date) {
  return (weather?.date===date && weather?.celebration) || new Intl.DateTimeFormat('fr-FR',{weekday:'long',day:'numeric',month:'long',timeZone:'UTC'}).format(new Date(date+'T12:00Z'));
}
let weather=null, nextWeather=0, weatherRequest, waitingForClock=false;
function sky({code,day}) {
  if(code===0) return day?['sun','Ensoleillé']:['moon','Nuit claire'];
  if(code<=2) return ['partial',code===1?'Peu nuageux':'Éclaircies'];
  if(code===3) return ['cloud','Couvert'];
  if(code<=48) return ['fog','Brouillard'];
  if(code>=95) return ['storm','Orages'];
  if((code>=71 && code<=77)||code===85||code===86) return ['snow','Neige'];
  return ['rain',code<60?'Bruine':code>=80?'Averses':'Pluie'];
}
function layer(parent,name,width,height) {
  const canvas=document.createElement('canvas');
  canvas.className=name;
  canvas.width=width;
  canvas.height=height;
  canvas.setAttribute('aria-hidden','true');
  parent.append(canvas);
  return canvas.getContext('2d');
}

function randomSequence(seed) {
  return ()=>((seed=Math.imul(seed,1664525)+1013904223>>>0)/4294967296);
}

// Bruit périodique pour joindre les deux bords sans rupture au défilement.
function texture(width,height,seed) {
  const random=randomSequence(seed);
  const values=new Float32Array(width*height);
  for(let n=4,gain=.6;n<=128;n*=2,gain*=.56) {
    const rows=Math.ceil(n*height/width*2);
    const grid=Float32Array.from({length:n*(rows+1)},random);
    for(let y=0;y<height;y++) {
      const v=y*rows/height,row=Math.floor(v),t=v-row,b=t*t*(3-2*t);
      for(let x=0;x<width;x++) {
        const u=x*n/width,col=Math.floor(u),s=u-col,a=s*s*(3-2*s);
        const i=row*n+col,j=row*n+(col+1)%n;
        values[y*width+x]+=gain*((1-b)*(grid[i]*(1-a)+grid[j]*a)+b*(grid[i+n]*(1-a)+grid[j+n]*a));
      }
    }
  }
  return values;
}

const cache=[];
function clouds(parent,index) {
  const w=480,h=128;
  const ctx=layer(parent,'cloud-bank',2*w,h);
  if(!cache[index]) {
    const noise=texture(w,h,47+index);
    const image=ctx.createImageData(w,h);
    for(let i=0;i<noise.length;i++) {
      const y=Math.floor(i/w)/h;
      const mass=noise[i]+y*.48-(index ? .93 : .83);
      const rim=140+(noise[i]-noise[Math.max(0,i-w*4)])*390-Math.max(0,mass)*240;
      const offset=4*i;
      image.data[offset]=rim*.87;
      image.data[offset+1]=rim;
      image.data[offset+2]=rim+31;
      image.data[offset+3]=mass*1250;
    }
    cache[index]=image;
  }
  ctx.putImageData(cache[index],0,0);
  ctx.putImageData(cache[index],w,0);
}

export function paintSky(parent,day,code) {
  parent.dataset.day=String(day);
  parent.style.setProperty('--cover',[0,.36,.62,.86][code]??.95);
  if(!day&&code<=3) {
    const random=randomSequence(514);
    for(let group=0;group<2;group++) {
      const ctx=layer(parent,'starlight',800,240);
      for(let i=0;i<[61,34,19,7][code];i++) {
        ctx.fillStyle='rgba(225,240,255,'+(.3+.7*random())+')';
        ctx.beginPath();
        ctx.arc(random()*800,random()*240,.45+1.6*random()**5,0,Math.PI*2);
        ctx.fill();
      }
    }
  }
  if(code) {
    clouds(parent,0);
    clouds(parent,1);
  }
}

let serial=0;
function weatherShape(w) {
  const [kind]=sky(w);
  const id='sky'+(++serial);
  const paint=key=>'url(#'+id+key+')';
  // Un seul contour continu, modelé par la lumière et l'ombre des lobes.
  const contour='M13 44C.4 44 .6 22 15.6 23.8C19 10.1 38.3 9.5 42.2 24.7Q51 24.4 54 31C63.6 30.2 63.7 44 54.2 44Z';
  const defs='<defs>'+
    '<radialGradient id="'+id+'sun" cx="73%" cy="17%" r="86%"><stop stop-color="#fffdd5"/><stop offset=".24" stop-color="#ffe979"/><stop offset=".76" stop-color="#ffc13e"/><stop offset=".94" stop-color="#ffac33"/><stop offset="1" stop-color="#ffd969"/></radialGradient>'+
    '<radialGradient id="'+id+'moon" cx=".7" cy=".2" r=".85"><stop stop-color="#fffff8"/><stop offset=".55" stop-color="#fff1bc"/><stop offset="1" stop-color="#d8c295"/></radialGradient>'+
    '<linearGradient id="'+id+'body" x2="0" y2="1"><stop stop-color="white"/><stop offset=".39" stop-color="#f8fcff"/><stop offset=".83" stop-color="#bedbf5"/><stop offset=".96" stop-color="#9bbedd"/><stop offset="1" stop-color="#c1d9ee"/></linearGradient>'+
    '<linearGradient id="'+id+'shade"><stop stop-color="#548bbe" stop-opacity=".68"/><stop offset=".42" stop-color="#84afe0" stop-opacity=".32"/><stop offset="1" stop-color="#fff" stop-opacity=".2"/></linearGradient>'+
    '<radialGradient id="'+id+'glow"><stop stop-color="#fff"/><stop offset="1" stop-color="#fff" stop-opacity="0"/></radialGradient>'+
    '<radialGradient id="'+id+'haze"><stop stop-color="#598cc8" stop-opacity=".4"/><stop offset="1" stop-color="#7eb4ee" stop-opacity="0"/></radialGradient>'+
    '<clipPath id="'+id+'edge"><path d="'+contour+'"/></clipPath></defs>';
  const sun='<g class="sun" stroke="none"><circle cx="32" cy="32" r="22.5" fill="'+paint('sun')+'"/>'+
    '<ellipse cx="43" cy="19" rx="11" ry="5" transform="rotate(42 43 19)" fill="'+paint('glow')+'" opacity=".65"/></g>';
  const phase=phaseAt(w.time||clock.now()/1000);
  const edge=Math.cos(phase*2*Math.PI);
  const moon='<g class="moon"><g transform="translate(32 32) scale('+(phase<.5?1:-1)+' 1)">'+
    '<circle r="22" fill="#435378" stroke="#bcc7ed" stroke-width=".8"/>'+
    '<path fill="'+paint('moon')+'" stroke="none" d="M0 -22A22 22 0 0 1 0 22A'+Math.abs(edge*22)+' 22 0 0 '+(edge>0?0:1)+' 0 -22Z"/>'+
    '<g fill="#8d7b6b" opacity=".14" stroke="none"><circle cx="10" cy="-7" r="4"/><circle cx="4" cy="-11" r="1.8"/><circle cx="12" cy="8" r="2.4"/><circle cx="-8" cy="12" r="3"/></g></g></g>';
  if(kind==='sun'||kind==='moon') return defs+(kind==='sun'?sun:moon);
  const light=kind==='partial'?'<g transform="translate(28 2) scale(.64)">'+(w.day?sun:moon)+'</g>':'';
  const cloud='<g transform="translate(0 '+(kind==='partial'?6:kind==='cloud'?4:-1)+')"><g class="cloud" stroke="none">'+
    '<path d="'+contour+'" fill="'+paint('body')+'"/><g clip-path="'+paint('edge')+'">'+
    '<path d="'+contour+'" fill="'+paint('shade')+'"/>'+
    '<ellipse cx="19" cy="30" rx="6" ry="15" transform="rotate(-26 19 30)" fill="'+paint('haze')+'"/>'+
    '<ellipse cx="14" cy="26" rx="7" ry="10" transform="rotate(-25 14 26)" fill="'+paint('glow')+'" opacity=".7"/>'+
    '<ellipse cx="34" cy="19" rx="16" ry="21" transform="rotate(-36 34 19)" fill="'+paint('glow')+'"/>'+
    '<ellipse cx="47" cy="28" rx="13" ry="9" fill="'+paint('glow')+'"/>'+
    '<ellipse cx="57" cy="33" rx="7" ry="7" fill="'+paint('glow')+'"/>'+
    '<path d="'+contour+'" fill="none" stroke="#e8f7ff" stroke-width="1" opacity=".68"/></g></g></g>';
  const marks={
    rain:'<path class="drops" stroke="#78ceff" d="M22 48l-4 8m16-8-4 8m16-8-4 8"/>',
    snow:'<path class="drops" stroke-width="5" d="M18 50h.1M32 56h.1M45 50h.1"/>',
    storm:'<path class="bolt" stroke="#ffce54" d="M35 36l-9 12h10l-6 11"/>',
    fog:'<path d="M12 50h39M20 58h25"/>'
  };
  return defs+light+cloud+(marks[kind]||'');
}
const degree=n=>n+'°';
const localTime=(time,options)=>new Date(time*1000).toLocaleTimeString('fr-FR',{timeZone:(document.documentElement.dataset.zone||'Europe/Paris'),...options});
// Calcul en UTC pour traverser les changements d'heure sans saut.
const dayMs=86400000;
function solarTimes(midnight) {
  const values=weather?.sun?.[new Date(midnight).toISOString().slice(0,10)];
  if(!Array.isArray(values)||values.length!==2||!values.every(Number.isSafeInteger)||values[0]>=values[1])return {};
  return {rise:values[0]*1000,set:values[1]*1000};
}
let cycle,renderedDay;
function solarRing(now) {
  const midnight=Date.parse(parisDate.format(now)+'T00:00:00Z');
  const {rise,set}=solarTimes(midnight);
  cycle=now<rise ? {start:solarTimes(midnight-dayMs).set??set-dayMs,end:rise,day:false}
    : now<set ? {start:rise,end:set,day:true}
    : {start:set,end:solarTimes(midnight+dayMs).rise??rise+dayMs,day:false};
  const {start,end,day}=cycle;
  if(!(start<=now && now<end)){
    cycle={day:Boolean(weather?.day),end:null};
    return {...cycle,progress:0,color:cycle.day?'#ffc450':'#797aff'};
  }
  const progress=(now-start)/(end-start);
  const stops=day
    ? [[0,'#ff9944'],[.25,'#ffda56'],[.5,'#fff6b8'],[.75,'#ffc450'],[1,'#ff7345']]
    : [[0,'#ff7345'],[.06,'#ab73f7'],[.14,'#797aff'],[.86,'#797aff'],[.94,'#e88ad9'],[1,'#ff9944']];
  const i=stops.findIndex(([at])=>at>progress);
  const [a,from]=stops[i-1], [b,to]=stops[i];
  const color=`color-mix(in srgb, ${from}, ${to} ${100*(progress-a)/(b-a)}%)`;
  return {progress,color,day,end};
}
function updateRing() {
  const button=document.querySelector('[data-key="weather"]');
  if (!button) return;
  const {progress,color,day,end}=solarRing(clock.now());
  button.style.setProperty('--solar',color);
  const midnight=panel.querySelector('.midnight em');
  if(midnight)midnight.textContent=midnight.dataset.day>parisDate.format(clock.now())?'Demain':'';
  const remaining=Math.ceil((end-clock.now())/60000);
  const countdown=panel.querySelector('[data-solar]');
  if(countdown && end) countdown.textContent=(day?'Coucher':'Lever')+' dans '+(remaining>=60?Math.floor(remaining/60)+' h ':'')+remaining%60+' min';
  const next=weather?.hours?.find(h=>h.time>clock.now()/1000);
  const rain=next && next.time<=clock.now()/1000+3600 && next.rain>=60 && weatherAvailable();
  button.classList.toggle('rain-soon',!!rain);
  button.title=rain?'Précipitations possibles dans l’heure · '+next.rain+' %':'';
  if(!end){button.removeAttribute('aria-description');return}
  const time=localTime(end/1000,{hour:'2-digit',minute:'2-digit'});
  button.setAttribute('aria-description',(day?'Jour':'Nuit')+' à '+Math.floor(progress*100)+' %, '+
    (day?'coucher':'lever')+' du soleil à '+time+(rain?', '+button.title:''));
}
export function validWeather(result, now=clock.now()/1000) {
  const fresh=stamp=>Number.isFinite(stamp) && now-stamp<=3600 && stamp-now<=900;
  return fresh(result?.updated) && (result.time==null || fresh(result.time));
}
function weatherAvailable() {
  return validWeather(weather);
}
let renderedForecast;
function renderForecast(){
  const now=clock.now();
  const valid=weatherAvailable()?weather:null;
  const minute=Math.floor(now/60000);
  const zone=document.documentElement.dataset.zone||'Europe/Paris';
  if(renderedForecast?.sample===valid && renderedForecast.minute===minute && renderedForecast.zone===zone)return;
  const midnight=Date.parse(parisDate.format(now)+'T00:00:00Z');
  const solar=valid?solarTimes(midnight):{};
  paintForecast(forecastView(valid,now,zone,sky,solar,phaseAt(now/1000)),valid?.day);
  renderedForecast={minute,sample:valid,zone};
}
// L’édition attribue le rôle bouton au cadran informatif sans changer sa nature.
const illustrated=tile=>tile?.localName==='span';
function renderWeather() {
  const b=document.querySelector('[data-key="weather"]');
  if (!b) return;
  if(illustrated(b))return renderForecast();
  const stale=!weatherAvailable();
  b.classList.toggle('unknown',stale);
  updateRing();
  renderedDay=cycle.day;
  b.style.setProperty('--hi',stale?'#97a5b4':'#93dbff');
  b.querySelector('b').textContent=stale?'—':degree(weather.temp);
  const current=stale?{code:3}:{...weather,day:cycle.day};
  b.querySelector('svg').innerHTML=weatherShape(current);
  b.setAttribute('aria-label','Météo, '+(stale?'indisponible':degree(weather.temp)+', '+sky(current)[1]));

}
let weatherTimer, indexRevision, indexScope, notify;
function awaitingForecast() {
  return !!weatherRequest || (!!indexRevision && !nextWeather);
}
export function onIndex(index) {
  const revision=index?.weatherRevision;
  const scope=index?.catalogScopes?.weather;
  if(!notify || (revision===indexRevision && scope===indexScope)) return;
  // Une nouvelle origine peut publier les mêmes octets. Seule une mise à
  // jour de la même origine peut conserver le dernier relevé en cas de panne.
  const revoked=!revision || scope!==indexScope;
  indexRevision=revision;
  indexScope=scope;
  cancelWeather();
  nextWeather=0;
  if(revoked) {
    weather=null;
    renderWeather();
    notify();
  }
  if(revision) scheduleWeather(notify);
}
export function onRetire(id) {
  if(id==='weather') onIndex({});
}
function scheduleWeather(onChange) {
  clearTimeout(weatherTimer);
  if(document.hidden) return;
  weatherTimer=setTimeout(()=>refreshWeather(onChange).catch(()=>console.warn('Actualisation météo interrompue')),
    Math.max(1,nextWeather-clock.now()));
}
async function refreshWeather(onChange) {
  if(document.hidden) return;
  if(illustrated(document.querySelector('[data-key="weather"]')))renderForecast();
  else {
    updateRing();
    if(weather && renderedDay!==cycle?.day) renderWeather();
  }
  const feast=panel.querySelector('[data-feast]');
  if(feast)feast.textContent=celebration(parisDate.format(clock.now()));
  const first=panel.querySelector('.hours')?.dataset.first;
  const hero=panel.querySelector('.weather-now');
  if((first && Number(first)<=clock.now()/1000)||(hero && hero.dataset.day!==String(cycle.day)))onChange();
  if(weatherRequest) return;
  if(weather && !weatherAvailable()) {
    weather=null;
    renderWeather();
    onChange();
  }
  if(!(waitingForClock && clock.synced) && clock.now()<nextWeather) {
    scheduleWeather(onChange);
    return;
  }
  clearTimeout(weatherTimer);
  waitingForClock=!clock.synced;
  const controller=weatherRequest=new AbortController();
  try {
    const {value:result,date,age}=await readPortal('meteo.json',{
      cache:'no-store',signal:controller.signal,revision:indexRevision
    });
    if(controller.signal.aborted || ![12,24].includes(result.hours?.length)) throw new Error();
    if(!clock.synced) clock.sync(date,age);
    if(!validWeather(result))throw new Error();
    weather=result;
  } catch {
    if(controller.signal.aborted) return;
    nextWeather=weatherRetry(weather);
    scheduleWeather(onChange);
    return;
  } finally {
    if(weatherRequest===controller) {
      weatherRequest=null;
      if(!weatherAvailable()) onChange();
    }
  }
  const expires=Math.min(weather.updated,weather.time ?? weather.updated)*1000+3600000;
  nextWeather=Math.max(weatherRetry(weather),Math.min(expires-45000,weather.updated*1000+weatherPeriod+15000));
  scheduleWeather(onChange);
  renderWeather();
  onChange();
}
// Laisser une tentative avant expiration, même pour une mesure déjà ancienne.
function weatherRetry(sample) {
  const now=clock.now();
  waitingForClock=!clock.synced;
  const expires=sample && Math.min(sample.updated,sample.time ?? sample.updated)*1000+3600000;
  return now+(expires>now ? Math.min(30000,Math.max(5000,(expires-now)/2)) : 30000);
}
export function cancelWeather() {
  clearTimeout(weatherTimer);
  weatherRequest?.abort();
  weatherRequest=null;
}
export {renderWeather,refreshWeather};
export function forecast(list,line) {
  const now=clock.now(),date=parisDate.format(now);
  const {rise,set}=solarTimes(Date.parse(date+'T00:00:00Z'));
  const hm=t=>localTime(t/1000,{hour:'2-digit',minute:'2-digit'});
  const solar=document.createElement('div');
  solar.className='sun-times';
  solarRing(now);
  solar.hidden=!cycle.end;
  if(cycle.end)element(solar,'span','Lever '+hm(rise)+' · Coucher '+hm(set));
  const minutes=Math.ceil((solarRing(now).end-now)/60000);
  if(cycle.end)element(solar,'span',(cycle.day?'Coucher':'Lever')+' dans '+(minutes>=60?Math.floor(minutes/60)+' h ':'')+minutes%60+' min').dataset.solar='';
  const w={...weather,day:cycle.day};
  const foot=document.createElement('footer');
  const feast=element(foot,'span',(weather?.date===date && weather?.celebration)?'Fête du jour · ':'');
  element(feast,'strong',celebration(date)).dataset.feast='';
  if(!weatherAvailable()) {
    list.append(solar);
    line(awaitingForecast()?'Chargement des prévisions…':'Météo indisponible');
    list.append(foot);
    return;
  }
  const icon=(parent,entry)=>{
    const box=element(parent,'span');
    box.innerHTML='<svg viewBox="0 0 64 64" fill="none" stroke="currentColor" stroke-width="4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">'+weatherShape(entry)+'</svg>';
    box.title=sky(entry)[1];
  };
  const hero=element(list,'div');
  hero.className='weather-now';
  const intro=element(hero,'div');
  element(intro,'strong',degree(w.temp));
  element(intro,'p',sky(w)[1]);
  element(intro,'small','Ressenti '+degree(w.feels)+'  ·  Max. '+degree(w.high)+'  ·  Min. '+degree(w.low));
  hero.dataset.sky=sky(w)[0];
  paintSky(hero,cycle.day,w.code);
  icon(hero,{...w,time:now/1000});

  list.append(solar);
  const hours=w.hours.filter(h=>h.time>now/1000).slice(0,8);
  if(!hours.length){line('Prévisions indisponibles');return}
  const wet=hours.find(h=>h.rain>=60);
  if(wet)element(list,'small','Précipitations possibles à '+localTime(wet.time,{hour:'2-digit'})+' · '+wet.rain+' %');
  const chart=element(list,'div');
  chart.dataset.first=hours[0].time;
  chart.setAttribute('aria-label','Prévisions des huit prochaines heures');
  chart.setAttribute('role','group');
  chart.className='hours';
  chart.style.setProperty('--hours',hours.length);
  const temps=hours.map(h=>h.temp);
  const low=Math.min(...temps),high=Math.max(...temps);
  const points=[];
  hours.forEach((h,i)=>{
    const cell=element(chart,'div');
    cell.className=h.day?'day':'night';
    const hour=localTime(h.time,{hour:'2-digit'});
    if(localTime(h.time,{hour:'2-digit',hourCycle:'h23'}).startsWith('00')) {
      cell.classList.add('midnight');
      const day=parisDate.format(h.time*1000);
      element(cell,'em',day>date?'Demain':'').dataset.day=day;
    }
    cell.setAttribute('aria-label',hour+', '+sky(h)[1]+', '+h.temp+' degrés, risque de précipitations '+h.rain+' %');
    element(cell,'span',hour);
    icon(cell,h);
    const y=high===low?44:23+43*(high-h.temp)/(high-low);
    points.push([25+i*50,y]);
    const label=element(cell,'b',degree(h.temp));
    label.style.top=(y+39)+'px';
    const rain=element(cell,'i');
    rain.style.setProperty('--rain',h.rain+'%');
    rain.style.setProperty('--delay',i*40+'ms');
    element(cell,'small',h.rain+'%');
  });
  let path='M'+points[0].join(' ');
  for(let i=1;i<points.length;i++){
    const [x,y]=points[i],mid=x-25;
    path+=' C'+mid+' '+points[i-1][1]+' '+mid+' '+y+' '+x+' '+y;
  }
  const graph=element(chart,'div');
  graph.className='curve';
  graph.innerHTML='<svg aria-hidden="true" viewBox="0 0 '+hours.length*50+' 80" preserveAspectRatio="none"><path pathLength="1" d="'+path+'" stroke="#e9f4ff" stroke-width="2" fill="none"/>'+points.map(([x,y])=>'<circle cx="'+x+'" cy="'+y+'" r="3" fill="white" stroke="#26364a"/>').join('')+'</svg>';
  list.append(foot);
  return {foot, time:w.time ?? w.updated};
}

let weatherPeriod=900000;
export const allowEmpty=true;
export const dynamicSymbol=true;
export const suspend=cancelWeather;
export function refresh(onChange,seconds,reference=portalClock,index) {
  clock=reference;
  weatherPeriod=1000*(Number.isInteger(seconds)?Math.min(1800,Math.max(900,seconds)):900);
  notify=onChange;
  if(index) {
    onIndex(index());
    if(!indexRevision) return;
  }
  return refreshWeather(onChange);
}
export const initialize=renderWeather;
