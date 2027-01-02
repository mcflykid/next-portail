// Les cadrans et les fenêtres lisent la même projection. Un détail privé ne
// survit ni au dialogue ni à sa session et n'est jamais recopié dans l'index.
import {bar,colors,duration,node} from './components.js';
import {beforeExpiry,current,hostAge} from './complications.js';
import {aLaReprise,debutPrive,restePrive,surDeconnexion} from './cache.js';

const decimal=new Intl.NumberFormat('fr-FR',{maximumFractionDigits:1});
const measured=(v,limit)=>Number.isFinite(v) && v>=0 && v<=limit;
const toneOf=(value,tone)=>value!=null && Object.hasOwn(colors,tone)?tone:'unknown';
// Un relevé peut périmer entre deux lectures de l’index. Un seul réveil
// suffit pour les tuiles et les fenêtres partageant ces mêmes mesures.
export function watchHost(data,now,update) {
  const deadlines=new Map();
  const start=now();
  function add(id,seconds){
    const until=seconds*1000;
    if(!Number.isSafeInteger(seconds) || until<=start || until-start>hostAge*1000)return false;
    if(!deadlines.has(until))deadlines.set(until,new Set());
    deadlines.get(until).add(id);
    return true;
  }
  add('cpu',data.system?.until);
  add('ram',data.system?.until);
  add('cpu',data.system?.tempUntil);
  add('raid',data.raidUntil);
  if(data.storage?.names)add('storage',data.observed?.storage+hostAge);
  if(typeof data.raidSmart==='boolean' && Object.hasOwn(data,'raidSmartUntil') &&
     !add('raid',data.raidSmartUntil))data.raidSmart=null;
  let timer;
  function refresh(at=now()){
    const expired=new Set();
    for(const [until,ids] of deadlines){
      if(until>at)continue;
      for(const id of ids)expired.add(id);
      deadlines.delete(until);
    }
    if(deadlines.size)timer=setTimeout(refresh,Math.ceil(Math.min(...deadlines.keys())-at));
    if(expired.size)update(expired);
  }
  if(deadlines.size)refresh(start);
  return ()=>clearTimeout(timer);
}

export function gauges(data,now) {
  const x=data.system??{};
  const last=x.temperatures?.at(-1);
  const at=Math.floor(now/1000);
  const measuredTemp=Number.isSafeInteger(last?.[0]) && last[0]<=at && at-last[0]<=180 && last[1]===x.temp &&
    (!Object.hasOwn(x,'tempUntil') || (Number.isSafeInteger(x.tempUntil) && at<x.tempUntil));
  function gauge(key,ok,limit,unit) {
    const n=ok && measured(x[key],limit)?x[key]:null;
    return {text:n===null?'—':Math.round(n)+' '+unit,tone:toneOf(n,x.tones?.[key])};
  }
  return {
    cpu:gauge('cpu',beforeExpiry(x.until,now) && current(data,'cpu',now),100,'%'),
    ram:gauge('ram',beforeExpiry(x.until,now) && current(data,'ram',now),100,'%'),
    temp:gauge('temp',measuredTemp && current(data,'cpu',now),130,'°C')
  };
}

// Les capacités sont arrondies indépendamment au centième de Gio.
export function validVolume(v) {
  return v && [v.total,v.used,v.free,v.percent].every(Number.isFinite) &&
    v.total>0 && v.used>=0 && v.free>=0 && v.used<=v.total && v.free<=v.total &&
    v.used+v.free<=v.total+.02 && measured(v.percent,100)?v:null;
}
const agreement=new Intl.PluralRules('fr-FR',{maximumFractionDigits:1});
export function size(v,adjective){
  const n=v>=1024?v/1024:v;
  const text=(n>0 && n<.1?'< 0,1':decimal.format(n))+(v>=1024?' Tio':' Gio');
  return adjective?text+' '+adjective+(agreement.select(n)==='one'?'':'s'):text;
}
const roles={root:['Système','local_free'],home:['Home','portal_free'],data:['Data','host_free']};
export function volumes(data,now) {
  const s=data.storage??{}, fresh=current(data,'storage',now);
  return Object.entries(roles).flatMap(([key,[title,metric]])=>{
    if(key==='home' && s.shared===true)return [];
    if(s.names?!Object.hasOwn(s.names,key):!Object.hasOwn(s,key))return [];
    const name=s.names?.[key]??title;
    if(typeof name!=='string' || !name || name.length>24 || name.includes('/'))return [];
    const value=fresh?validVolume(s[key]):null;
    const free=value?size(value.free,'libre'):'Indisponible';
    return [{key,name,metric,value,free,tone:toneOf(value,value?.tone)}];
  });
}
export function rotation(rows) {
  const critical=rows.filter(v=>v.tone==='critical');
  const absent=rows.filter(v=>!v.value);
  const active=critical.length?critical:absent.length?absent:rows;
  return ['root','data','home'].flatMap(key=>active.filter(r=>r.key===key));
}
export function arrayStatus(data,now) {
  const visible=current(data,'raid',now);
  const state=visible && beforeExpiry(data.raidUntil,now)?data.raid:'unknown';
  const smart=visible && beforeExpiry(data.raidSmartUntil,now)?data.raidSmart:null;
  const failed=smart===false;
  const bad=state==='degraded'||state==='offline';
  const text=bad?(state==='offline'?'Hors ligne':'Dégradé'):failed?'SMART !':
    state==='healthy' && smart===true?'Sain':
    state==='healthy'||state==='warning'?'À vérifier':state==='busy'?'En cours':'Inconnu';
  const {synced,total}=data.raidCount??{};
  const count=visible && state!=='unknown' && Number.isInteger(synced) && Number.isInteger(total) &&
    total>0 && total<=1024 && synced>=0 && synced<=total ?synced+' / '+total+' disque'+(total>1?'s':''):'Indisponible';
  return {text,count,bad:failed||bad};
}

const views=new WeakMap();
export function privateSnapshot({id,signal,detail,data,panel}) {
  const route=id==='cpu'?'summary':id==='raid'?'raid':null;
  if(!route || !signal || signal.aborted || document.hidden)return null;
  let state=views.get(signal);
  if(!state){
    state={stamp:undefined,value:null};
    views.set(signal,state);
    // Une seule minuterie par fenêtre. L'échéance du bail de session
    // et celle de chaque disque sont aussi contrôlées au retour de veille.
    const recheck=(notify=true)=>{
      if(!state.value || (state.next && restePrive(state.next,state.start)>0))return;
      clearTimeout(state.expiry);
      const left=restePrive(state.limit,state.start);
      let changed=!left;
      if(!left)state.value=null;
      else{
        const {disks,now,raidUntil}=state.value;
        state.next=state.limit;
        const due=until=>{
          if(until===undefined)return false;
          const dt=(until-now)*1000;
          if(!restePrive(dt,state.start))return true;
          state.next=Math.min(state.next,dt);
          return false;
        };
        const md=due(raidUntil);
        if(md){
          state.value.raid='unknown';
          state.value.values={};
          delete state.value.array;
          delete state.value.raidUntil;
          changed=true;
        }
        for(const disk of disks||[]){
          if(md){
            disk.state='unknown';
            delete disk.display;
            if(!disk.smartAt)delete disk.size;
          }
          if(!due(disk.smartUntil))continue;
          disk.smart='stale';
          for(const key of ['ok','power','temp','size','smartAt','smartUntil'])delete disk[key];
          changed=true;
        }
        state.expiry=setTimeout(()=>{state.next=0;recheck();},restePrive(state.next,state.start));
      }
      if(changed && notify && !signal.aborted && !state.hidden)detail(id);
    };
    aLaReprise(signal,recheck);
    state.check=recheck;
    const clear=()=>{
      clearTimeout(state.expiry);
      state.request?.abort();
      state.request=null;
      state.value=null;
    };
    signal.addEventListener('abort',()=>{
      clear();
      if(id==='cpu')panel?.querySelector('footer.readings')?.replaceChildren();
    },{once:true});
    const hide=()=>{
      clear();
      state.stamp=undefined;
      state.hidden=true;
      detail(id);
    };
    const show=()=>{
      if(!document.hidden && state.hidden){state.hidden=false;detail(id);}
    };
    surDeconnexion(signal,()=>{
      state.denied=true;
      clear();
      if(!state.hidden)detail(id);
    });
    document.addEventListener('visibilitychange',()=>document.hidden?hide():show(),{signal});
    window.addEventListener('pagehide',hide,{signal});
    window.addEventListener('pageshow',show,{signal});
  }
  const key=id==='cpu'?'system':'raid';
  if(state.hidden || state.denied || data.offline || data.stale?.[key])return null;
  const stamp=data.observed?.[key]??null;
  state.check(false);
  if(state.stamp===stamp || state.request)return state.value;
  state.stamp=stamp;
  const request=state.request=new AbortController();
  const start=debutPrive();
  const deadline=setTimeout(()=>request.abort(),4000);
  const redraw=()=>{if(!signal.aborted && !state.hidden)detail(id)};
  (async()=>{
    try {
      const response=await fetch('/api/monitoring/'+route,{signal:request.signal,credentials:'same-origin',
        cache:'no-store',redirect:'error',referrerPolicy:'no-referrer'});
      if(response.status!==200){
        // Une révision concurrente (409) permet une nouvelle lecture au prochain relevé.
        state.denied=[401,403,404].includes(response.status);
        throw Error();
      }
      const result=await response.json();
      const limit=Math.min(result.reste_ms,(result.expires-result.now)*1000);
      const left=restePrive(limit,start);
      if(request.signal.aborted || !Number.isSafeInteger(result.reste_ms) || result.reste_ms>300000 ||
         !Number.isSafeInteger(result.now) || !Number.isSafeInteger(result.expires) || !(left>0))throw Error();
      state.value=result;
      state.limit=limit;
      state.start=start;
      state.next=0;
      state.check(false);
    } catch { if(state.request===request)state.value=null; }
    finally {
      clearTimeout(deadline);
      if(state.request===request){
        state.request=null;
        redraw();
      }
    }
  })();
  return state.value;
}

// Courbes sur une heure. Un point isolé ne forme jamais une surface inventée.
export function trend(rows,field,at,period,limit) {
  if(!Array.isArray(rows)||rows.length>480||!Number.isSafeInteger(at))return [];
  let previous=0,part=[];
  const series=[];
  for(const row of rows){
    const t=row?.[0],n=row?.[field];
    if(!Number.isSafeInteger(t)||t<=previous||t>at)return [];
    if(t-previous>period*1.5)part=[];
    previous=t;
    if(t<=at-3600 || !measured(n,limit)){part=[];continue;}
    if(!part.length)series.push(part);
    part.push([t,n]);
  }
  return series;
}
function graph(parent,parts,at){
  const values=parts.flat().map(p=>p[1]);
  if(!values.length){node(parent,'small','trend-empty','Aucun relevé');return;}
  const lo=Math.min(...values),hi=Math.max(...values);
  const svg=document.createElementNS('http://www.w3.org/2000/svg','svg');
  svg.setAttribute('viewBox','0 0 216 44');
  svg.setAttribute('preserveAspectRatio','none');
  svg.setAttribute('aria-hidden','true');
  const shape=(tag,attrs)=>{
    const el=document.createElementNS(svg.namespaceURI,tag);
    for(const [name,value] of Object.entries(attrs))el.setAttribute(name,value);
    svg.append(el);
  };
  shape('path',{d:'M0 42H216M0 22H216',stroke:'currentColor',opacity:.14});
  for(const part of parts){
    const points=part.map(([t,v])=>[216*(1+(t-at)/3600),hi===lo?22:40-36*(v-lo)/(hi-lo)]);
    const [x,y]=points[0];
    if(points.length===1){shape('circle',{cx:x,cy:y,r:2.5,fill:'currentColor'});continue;}
    shape('polygon',{points:x+',44 '+points.join(' ')+' '+points.at(-1)[0]+',44',fill:'currentColor',opacity:.10});
    shape('polyline',{points:points.join(' '),fill:'none',stroke:'currentColor','stroke-width':2,
      'stroke-linejoin':'round','vector-effect':'non-scaling-stroke'});
  }
  parent.append(svg);
}
export function monitoring(options) {
  const {now,data,list,panel,content,refreshSeconds}=options;
  const sample=privateSnapshot(options);
  const {cpu,ram,temp}=gauges(data,now);
  const at=Math.floor(now/1000);
  const rx=measured(sample?.rx,Number.MAX_SAFE_INTEGER)?sample.rx*8/1e6:null;
  const network={text:rx===null?'—':(rx>0&&rx<.1?'< 0,1':decimal.format(rx))+' Mbit/s'};
  const card=node(list,'div','summary-host');
  if(Object.hasOwn(data,'raid')){
    const raid=arrayStatus(data,now);
    if(raid.bad || raid.text!=='Sain')node(card,'div','alert','RAID · '+raid.text+' · '+raid.count);
  }
  node(card,'div','context','Tendances sur 1 h · Échelles individuelles');
  const grid=node(card,'div','metrics');
  const period=Math.max(30,refreshSeconds);
  for(const [label,reading,color,series] of [
    ['CPU',cpu,'#ffcb87',trend(data.system?.history,1,at,period,100)],
    ['RAM',ram,'#b4cef1',trend(data.system?.history,2,at,period,100)],
    ['Réseau ↓',network,'#95d4cb',trend(sample?.network,1,at,60,Number.MAX_SAFE_INTEGER)],
    ['CPU · Température',temp,'#f4b77a',trend(sample?.thermal??data.system?.temperatures,1,at,60,130)]]){
    const cell=node(grid,'div','summary-card');
    const active=['warning','critical'].includes(reading.tone);
    cell.style.setProperty('--tone',active?colors[reading.tone]:color);
    node(cell,'strong','',label);
    const value=node(cell,'b','',reading.text);
    if(active)value.dataset.tone=reading.tone;
    graph(cell,series,at);
  }
  const capacity=node(grid,'div','volumes');
  const rows=volumes(data,now);
  if(!rows.length)node(capacity,'div','context','Stockage indisponible');
  for(const {name,tone,value,free} of rows){
    const cell=node(capacity,'div','summary-card');
    const line=node(cell,'div','pair');
    node(line,'strong','',name);
    node(line,'small','',free);
    node(line,'b','',value?Math.round(value.percent)+' %':'—').dataset.tone=tone;
    if(value)bar(cell,{value:value.percent,label:name,tone});
  }
  const age=duration(sample?.uptime);
  panel.querySelector('footer.readings').textContent=age?'En ligne depuis '+age:'';
  const scroll=content.scrollTop;
  content.replaceChildren(list);
  content.scrollTop=scroll;
  return true;
}
