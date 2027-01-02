import test from 'node:test';
import assert from 'node:assert/strict';

import {reference,appliquerPositions,numeroDecor} from '../site/portal/grille.js';
import {edition} from '../site/portal/placement.js';
import {completer} from '../site/portal/natifs.js';

test('La projection gérée réserve les cadrans du ciel et la date sans perdre la RAM, le décor ni les 37 places',()=>{
  const plan={positions:reference.slice(),libres:[6,9,14,28,32]};
  const visible=plan.positions.slice();
  visible[2]=null;
  Object.assign(visible,{1:'sun',6:'moon',9:'tonight',14:'date'});
  assert.equal(appliquerPositions(visible),true);
  assert.equal(numeroDecor(14,visible),null);
  assert.equal(numeroDecor(28,visible),'05');
  const model=edition(plan,visible);
  assert.equal(model.movable(2),false);
  assert.equal(model.movable(18),false);
  for(const [a,b] of [[6,1],[9,14],[0,6]]) assert.ok(model.accept(model.swap(a,b)));
  const {positions,ordre}=model.project();
  assert.equal(positions[1],'moon');
  assert.equal(positions[0],'sun');
  assert.equal(positions[14],'tonight');
  assert.equal(positions[9],'date');
  assert.equal(appliquerPositions(positions.with(28,'date')),false);
  assert.ok(appliquerPositions(positions,ordre));
  assert.equal(positions[18],'clock');
  const saved=model.current();
  assert.equal(saved.positions[0],'ram');
  assert.deepEqual(saved.libres,[1,14,9,28,32]);
  assert.deepEqual(edition(saved,positions).project().positions,positions);
  assert.equal(appliquerPositions(positions.with(1,null)),false);
  assert.equal(appliquerPositions(positions.with(9,'ram')),false);
  assert.equal(appliquerPositions(positions.with(9,'moon')),false);
  assert.ok(appliquerPositions(reference));
});

const nativeGrid=Object.assign(reference.slice(),{1:'sun',6:'moon',9:'tonight',14:'date'});
for (const [profile,visible,expected] of [
  ['historique',reference,1260],
  ['natif complet',nativeGrid,1260],
  ['natif sans RAID ni Seerr',nativeGrid.with(2,null).with(20,null),1122]
]) test('Échanges de grille · '+profile,t=>{
  const plan={positions:reference.slice(),libres:[6,9,14,28,32]};
  const model=edition(plan,visible);
  const fixed=i=>i===18 || (reference[i]!==null && visible[i]===null);
  // Les trois cadrans installés sur des cases libres conservent leur rang de décor.
  let rank=0,accepted=0,rejected=0;
  const ranks=reference.map((key,i)=>key===null || visible[i]===null ? ++rank : null);
  for(let i=0;i<37;i++)for(let j=0;j<37;j++){
    const pair=i+' → '+j;
    const next=model.swap(i,j);
    if(i===j || fixed(i) || fixed(j)){
      assert.equal(next,undefined,pair);
      assert.deepEqual(model.current(),plan,pair);
      rejected++;
      continue;
    }
    // Oracle indépendant du moteur : transposer les deux cases, toutes les autres restent fixes.
    const exchange=values=>values.with(i,values[j]).with(j,values[i]);
    assert.ok(model.accept(next),pair);
    assert.ok(model.changed(),pair);
    const saved=model.current();
    assert.deepEqual(saved.positions,exchange(plan.positions),pair);
    assert.deepEqual(saved.libres,plan.libres.map(k=>k===i?j:k===j?i:k),pair);
    const projected=model.project();
    assert.deepEqual(projected,{positions:exchange(visible),ordre:exchange(ranks)},pair);
    assert.deepEqual(edition(saved,projected.positions).project().positions,projected.positions,pair);
    assert.ok(model.accept(model.swap(j,i)),pair);
    assert.equal(model.changed(),false,pair);
    assert.ok(model.accept(next),pair);
    assert.deepEqual(model.restore(),{positions:visible,ordre:ranks},pair);
    assert.deepEqual(model.current(),plan,pair);
    accepted++;
  }
  assert.equal(accepted,expected);
  assert.equal(accepted+rejected,37*37);
  t.diagnostic(accepted+' échanges autorisés, '+rejected+' refusés');
});

test('Les cadrans du ciel sont passifs et réservés au mode natif',()=>{
  for(const monitoring of [true,false]){
    const catalog=['cpu','ram','storage','weather','myelectricaldata'].map(id=>({id,monitoring}));
    const widgets=new Map();
    completer(catalog,widgets);
    assert.equal(catalog.filter(m=>m.id==='date').length,1);
    assert.equal(widgets.get('date')?.passive,true);
    for(const id of ['sun','moon','tonight']){
      assert.equal(catalog.some(m=>m.id===id),monitoring);
      if(monitoring) assert.equal(widgets.get(id)?.passive,true);
    }
    assert.equal(!!catalog.find(m=>m.id==='weather').informative,monitoring);
    assert.equal(!!catalog.find(m=>m.id==='myelectricaldata').direct,monitoring);
    assert.equal(catalog.filter(m=>m.id==='ram').length,1);
  }
});

test('Voir le détail ouvre la seule page Monitoring gérée dans un nouvel onglet',async t=>{
  globalThis.document={createElement(tag){return {tag,dataset:{},setAttribute(name,value){this[name]=value}}}};
  t.after(()=>delete globalThis.document);
  const cpu=await import('../site/modules/cpu/widget.js');
  const heading={append(link){this.link=link}};
  cpu.headerView({heading,source:{}});
  assert.equal(heading.link,undefined);
  cpu.headerView({heading,source:{monitoring:true}});
  assert.equal(heading.textContent,'Monitoring');
  assert.equal(heading.link.tag,'a');
  assert.equal(heading.link.href,'/monitoring');
  assert.equal(heading.link.target,'_blank');
  assert.equal(heading.link.rel,'noopener noreferrer');
  assert.match(heading.link['aria-label'],/nouvel onglet/);
  for(const id of ['ram','raid','storage']){
    const widget=await import('../site/modules/'+id+'/widget.js');
    assert.equal(widget.headerView,undefined);
  }
});

import {format,seriesData,segments,charts,stacked} from '../src/appdata/server/monitoring/app.js';
const raw=(t,n=0)=>[t,0,n,n,n,1];

test('Les interruptions brutes et les agrégats incomplets ne sont jamais interpolés',()=>{
  const points=[[0,3600,22,10,30,60],[3600,3600,26,10,30,60],
    [7200,3600,27,10,30,55],[10800,3600,28,10,30,60],
    raw(14400),raw(14460),raw(14580),raw(14643)];
  const query={from:0,to:14645,points};
  assert.deepEqual(seriesData(query),query);
  assert.deepEqual(segments(points).map(group=>group.length),[2,1,1,2,2]);
  assert.deepEqual(segments([raw(1,100),raw(61,160),raw(121,1)],true).map(g=>g.length),[2,1]);
  assert.equal(format(0,'%'),'0 %');
  assert.equal(format(undefined,'o'),'Indisponible');
  assert.equal(format(null,'o'),'Indisponible');
  assert.equal(format(1048576,'o/s'),'1 Mio/s');
  assert.match(format(1048576,'o/s',true),/576 o\/s$/);
});
test('Une réponse hors période, trop volumineuse ou incohérente ne devient pas un graphe',()=>{
  const query={from:120,to:420,points:[]};
  for(const points of [[raw(119)],[raw(420)],[raw(180),raw(170)],[[120,3600,1,0,2,1]],
    [raw(120,NaN)],[raw(121,null)],[[130,0,0,0,0,2]]]){
    assert.throws(()=>seriesData({...query,points}));
  }
  assert.throws(()=>seriesData({...query,to:120+60*86400+1}));
  assert.throws(()=>seriesData({...query,to:120+60*86400,points:Array.from({length:4097},(_,i)=>raw(120+i*60))}));
  assert.deepEqual(seriesData(query).points,[]);
  for(const row of [[130,0,9,7,9,1],[130,120,23,2,21,2],raw(140,-1.25)]){
    assert.throws(()=>seriesData({...query,points:[row]}));
  }
  assert.equal(seriesData({...query,points:[raw(140,-1.25)]},true).points[0][2],-1.25);
});

import {readFileSync} from 'node:fs';
import {setImmediate as tick} from 'node:timers/promises';

test('Le monitoring place la lecture dans les courbes et regroupe le détail dans un volet',()=>{
  const html=readFileSync(new URL('../src/appdata/server/monitoring/index.html',import.meta.url),'utf8');
  assert.equal(/type="range"|Point de mesure|Valeurs du graphique|Agrandir|id="series"|id="sections"/.test(html),false);
  assert.match(html,/<dialog id="detail"/);
  assert.match(html,/<div id="charts"/);
});

test('La grille authentifiée suit la référence, les détails ne sont pas dupliqués en façade',()=>{
  const models=charts({
    cpu:{values:{busy:8,core0:22,core1:14}},ram:{values:{}},network:{values:{}},
    storage:{values:{},volumes:{root:'Système',data:'Data'},volume_raid:'data'},
    raid:{values:{synced:7}},docker:{values:{},containers:[]}
  });
  assert.deepEqual(models.map(c=>c.id),['busy','docker_cpu','used','docker_memory','load1','temperature',
      'root_used','root_inodes','root_read','rx','docker_network','docker_disk','rx_errors','tcp','swap',
      'data_used','data_inodes','data_read']);
  assert.deepEqual(models.filter(c=>c.detail).map(c=>c.id),['busy','root_read','rx','rx_errors','swap','data_read']);
  assert.deepEqual(models.filter(c=>c.filter).map(c=>c.id),['docker_cpu','docker_memory','temperature','docker_network','docker_disk']);
  const cpu=models[0];
  assert.equal(cpu.detail[0].lines.length,8);
  assert.deepEqual(cpu.detail.map(c=>c.title),['Répartition du temps CPU','Cœurs CPU','CPU 0','CPU 1']);
  assert.deepEqual(models.at(-1).detail.map(c=>c.title),['E/S Data','Utilisation E/S','Temps E/S','Profondeur de file d’attente','Attente E/S','Total lu','Total écrit']);
  assert.equal(models.at(-1).section,'raid');
  assert.equal(models.at(-1).detail[2].unit,'%');
  assert.equal(models.at(-1).detail[4].unit,'ms');
  assert.equal(models.find(c=>c.id==='rx').detail.length,4);
  assert.equal(models.find(c=>c.id==='rx_errors').detail.length,4);
  assert.equal(models.find(c=>c.id==='swap').detail.length,1);
  const tcp=models.find(c=>c.id==='tcp');
  assert.deepEqual(tcp.lines.map(c=>c.key),['tcp_established','tcp_time_wait']);
  assert.ok(tcp.line&&!tcp.detail);
  assert.match(tcp.note,/indisponibles/);
  const only=charts({cpu:{values:{}},ram:{values:{}},network:{values:{}},storage:{values:{},volumes:{home:'Home'}}});
  assert(!only.some(c=>c.id.startsWith('root')||c.id.startsWith('docker')||c.section==='raid'));
  assert(only.some(c=>c.id==='home_used'));
});

test('Le dernier relevé des capteurs distingue un millidegré de zéro',()=>{
  const values={};
  const sensors={Ok:[-1,0,1,42375].map((n,i)=>({kind:'temperature',value:{Ok:n},chip:1,channel:i+1}))};
  const all=charts({cpu:{values,host:{at:3600,sensors}},ram:{values},storage:{values},network:{values}});
  assert.deepEqual(all.find(c=>c.id==='temperature').info.split('\n').slice(1),[
    'Capteur 1 · 1 · -0,001 °C','Capteur 1 · 2 · 0 °C',
    'Capteur 1 · 3 · 0,001 °C','Capteur 1 · 4 · 42,375 °C'
  ]);
});

test('Docker classe chaque carte par cumul décroissant, sans modifier l’inventaire',()=>{
  const series=(a,b)=>({from:0,to:120,points:[raw(0,a),raw(60,b)]});
  const containers=[
    {name:'a',series:{cpu:series(1,8),memory:series(40,40),network:series(0,0)}},
    {name:'b',series:{cpu:series(6,5),memory:series(30,40),network:series(0,0)}},
    {name:'c',series:{cpu:series(1,1),memory:series(60,40),disk:series(13,0)}},
    {name:'vide',series:{cpu:{from:0,to:120,points:[]}}},
    {name:'inventaire'}
  ];
  const cards=charts({cpu:{values:{}},ram:{values:{}},network:{values:{}},storage:{values:{}},docker:{containers}});
  const lines=key=>cards.find(c=>c.id==='docker_'+key).lines;
  const labels=key=>lines(key).map(c=>c.label);
  assert.deepEqual(labels('cpu'),['b','a','c']);
  assert.deepEqual(labels('memory'),['c','a','b']);
  assert.deepEqual(labels('disk'),['c']);
  assert.deepEqual(labels('network'),['a','b']);
  assert.deepEqual(lines('cpu').map(c=>c.color),['hsl(0 60% 55%)','hsl(120 60% 55%)','hsl(240 60% 55%)']);
  assert.deepEqual(lines('network').map(c=>c.color),['hsl(0 60% 55%)','hsl(180 60% 55%)']);
  assert.deepEqual(containers.map(c=>c.name),['a','b','c','vide','inventaire']);
});

test('Les cumuls horaires exigent les mêmes minutes, même quand les effectifs coïncident',()=>{
  const read=(coverage,width=3600)=>seriesData({from:0,to:3600,points:[[0,width,2,1,3,2]],coverage}).points[0];
  const a=read([[0,1,1]]),same=read([[0,1,1]]),other=read([[0,2,1]]),older=read();
  const sum=(...rows)=>stacked(rows.map(p=>new Map([[p[0],p]])));
  assert.deepEqual(sum(a,other),[[],[]]);
  assert.deepEqual(sum(a,older),[[],[]]);
  assert.deepEqual(sum(older,older),[[],[]]);
  assert.deepEqual(sum(a,same).at(-1),[[0,3600,4,2,4,2]]);
  assert.deepEqual(sum(older),[[[0,3600,2,0,2,2]]]);
  for(const bad of [null,{},[[0,1,0]],[[0,-1,1]],[[0,1,2**30]],[[0,1,1],[0,1,1]],[[1,1,1]],[[0,1,1,0]]]){
    assert.throws(()=>read(bad));
  }
  assert.throws(()=>read([[0,1,1]],1800));
  assert.throws(()=>read(undefined,60));
  assert.doesNotThrow(()=>seriesData({from:60,to:1801,points:[[60,1741,1,1,1,2]],coverage:[[0,2**29,1]]}));
  const full=[0,3600,2,1,3,60];
  assert.equal(sum(full,full)[1][0][2],4,'les heures entières restent lisibles sur une ancienne base');
});

test('Les piles n’inventent pas les états absents',()=>{
  const series=[new Map([[0,raw(0,20)],[60,raw(60,40)]]),new Map([[0,raw(0,80)]])];
  assert.deepEqual(stacked(series),[[[0,0,20,0,20,1]],[[0,0,100,20,100,1]]]);
  assert.deepEqual(stacked(series,true),[[[0,0,100,80,100,1]],[[0,0,80,0,80,1]]]);
  assert.deepEqual(stacked([]),[]);
  assert.deepEqual(stacked([series[0],new Map()]),[[],[]]);
});

test('La page privée suit la section, filtre en mémoire et efface les données à la révocation',async t=>{
  // Contrat DOM réduit, sans prétendre tester le rendu d’un navigateur.
  let plotWidth=320;
  function element(tag){
    return {tag,children:[],dataset:{},style:{setProperty(){}},showModal(){this.open=true;},close(){this.open=false;},
      get firstElementChild(){return this.children[0];},
      append(child){this.children.push(child);},
      replaceChildren(){this.children=[];this.textContent='';this.value='';},
      setAttribute(k,v){this[k]=String(v);},removeAttribute(k){delete this[k];},
      querySelectorAll(tag){return this.children.filter(n=>n.tag===tag);},
      get value(){return this.choice||this.children[0]?.value||'';},set value(v){this.choice=v;},
      get selectedOptions(){return [this.children.find(n=>n.value===this.value)||this.children[0]];},
      getBoundingClientRect(){return {width:plotWidth,left:0};}};
  }
  const html=readFileSync(new URL('../src/appdata/server/monitoring/index.html',import.meta.url),'utf8');
  const dom=Object.fromEntries([...html.matchAll(/<(\w+)\b[^>]*\bid="([\w-]+)"/g)].map(([,tag,id])=>[id,element(tag)]));
  dom.period.value='1h';
  const original=globalThis.fetch;
  globalThis.document=Object.assign(new EventTarget(),{documentElement:element('html'),getElementById:id=>dom[id],
    createElement:element,createElementNS:(_,tag)=>element(tag)});
  globalThis.window=new EventTarget();
  let session;
  window.BroadcastChannel=class {
    constructor(name){this.name=name;session=this;}
    close(){this.closed=true;}
  };
  globalThis.location={hash:'#cpu'};
  let scroll=0;
  window.scrollTo=(_x,y)=>{scroll=y;};
  t.after(()=>{
    window.dispatchEvent(new Event('pagehide'));
    for(const key of ['window','location','document'])delete globalThis[key];
    globalThis.fetch=original;
  });
  const calls=[];
  t.mock.timers.enable({apis:['setTimeout']});
  let locked=false,enabled=false,refusal=0,revision='a'.repeat(43);
  const deadlines={};
  const live={cpu:{busy:0,core0:50,core1:40},ram:{percent:42},storage:{home:15},raid:{synced:1},network:{rx_bytes:0},docker:{running:1,total:3}};
  globalThis.fetch=async (url,options)=>{
    calls.push([url,options.credentials,options.cache,options.headers?.['X-Portal-Revision']]);
    const [section,metric]=url.slice('/api/monitoring/'.length).split('/');
    const points=['read_bytes','write_bytes','rx_bytes','tx_bytes','used','read'].includes(metric)
      ? [raw(0,120),raw(60,200),raw(120,0),raw(180,20)] : [raw(0),raw(60),raw(240,15)];
    if(metric==='data_inodes'&&deadlines.storage)return {status:200,json:async()=>({from:0,to:300,points:[]})};
    if(metric==='home_queue')return {status:200,json:async()=>({from:0,to:120,points:[raw(0),raw(60,.001)]})};
    if(url.endsWith('ram/used/12h')||url.endsWith('ram/buffers/24h'))return {status:503};
    if(url.endsWith('/12h')&&section==='ram'&&['cache','buffers'].includes(metric)){
      return {status:200,json:async()=>({from:0,to:43200,points:[raw(7200,metric==='cache'?4:6)]})};
    }
    if(url.endsWith('cpu/busy/12h')){
      const first=Date.UTC(2026,9,25,0,30)/1000;
      return {status:200,json:async()=>({from:first-21600,to:first+21600,points:[raw(first,20),raw(first+3600,20)]})};
    }
    if(url.endsWith('/24h')){
      // Deux séries lues de part et d’autre d’une seconde.
      const from=metric==='load5'?1:0;
      return {status:200,json:async()=>({from,to:86400+from,points:[raw(7200,10)]})};
    }
    if(url.endsWith('/7d')&&['rx','tx','used','cache','buffers'].includes(metric)){
      const late=metric==='tx'||metric==='buffers';
      return {status:200,json:async()=>({from:0,to:604800,
        points:[[0,3600,4,2,6,2],[3600,3600,4,2,6,2]],coverage:[[0,late?2:1,1],[1,1,1]]})};
    }
    if(url.endsWith('cpu/busy/7d'))return {status:200,json:async()=>({from:0,to:604800,points:[
      [0,3600,15,10,20,60],[3600,3600,40,30,50,60],raw(10800,75)
    ]})};
    const status=locked?401:refusal&&metric?refusal:section==='raid'&&!enabled?404:200;
    return {status,json:async()=>metric?{from:0,to:300,points}:
      {values:live[section],revision:section==='cpu'?revision:undefined,at:section==='raid'&&!Object.keys(live.raid).length?190:200,now:200,expires:deadlines[section]??300,theme:'sombre',reste_ms:60000,raid_declare:enabled,docker:enabled,
       ...(section==='storage' && enabled ? {volumes:{home:'Home',data:'Images'},issues:{data:'denied'}}:{}),
       host:section==='cpu'?{state:'current',at:190,uptime:{Ok:180},sensors:{Ok:[
         {kind:'fan',channel:1,chip:2,value:{Ok:0}},{kind:'temperature',channel:1,chip:2,value:{Err:'denied'}}]}}:undefined,
       raid:deadlines.md?'healthy':'unknown',raidUntil:deadlines.md,disks:[{slot:1,state:'sync',display:'Atlas A12 · n° 1',ok:false,smartAt:190,smartUntil:deadlines.disk},...['standby','missing','unavailable','timeout','denied','unsupported','stale','unknown'].map(smart=>({smart,ok:null}))],containers:[{name:'unité-A',stack:'pile-locale',health:null,
         series:deadlines.docker?{cpu:{from:0,to:120,points:[raw(0,0),raw(60,19)]}}:undefined},{name:'autre',health:false}]}};
  };
  await import('../src/appdata/server/monitoring/app.js?parcours');
  await tick();
  const chartsFor=place=>dom[place].children;
  const card=(key,side=false)=>chartsFor(side?'detail-charts':'charts').find(n=>n.dataset.key===key);
  const elPlot=figure=>figure.children[1],chart=figure=>elPlot(figure).children[0].children[0];
  const open=key=>card(key).children[0].children[1].onclick();
  const keydown=(plot,key)=>plot.onkeydown({key,preventDefault(){}});
  const route=async name=>{location.hash='#'+name;window.dispatchEvent(new Event('hashchange'));await tick();};
  const callsTo=name=>calls.filter(v=>v[0].endsWith(name)).length;
  assert.equal(dom.sections,undefined);
  assert(card('busy')&&card('load1')&&card('temperature')&&card('used')&&card('rx'));
  assert.equal(card('docker_cpu'),undefined);
  assert.equal(callsTo('/api/monitoring/raid'),0);
  assert(calls.some(([p,m,c])=>p==='/api/monitoring/cpu/busy/1h'&&m==='same-origin'&&c==='no-store'));
  assert.match(card('temperature').children[0].children[0].title,/0 tr\/min/);
  assert.match(card('temperature').children[0].children[0].title,/Accès refusé/);
  assert.match(card('busy').children[0].children[0].title,/démarrage/);
  const legend=figure=>figure.children.at(-1).children.map(n=>n.textContent);
  assert.deepEqual(legend(card('busy')),['Utilisation du CPU']);
  assert.deepEqual(legend(card('tcp')),['Établies','Time wait']);
  assert.equal(calls[0][3],undefined);
  assert(calls.slice(1).every(([path,,,guard])=>guard===revision&&!path.includes(guard)),
    'Les sections et les courbes portent la révision de la grille, jamais dans l’adresse');
  assert.equal(callsTo('network/tcp_established/1h'),1);
  assert.equal(callsTo('network/tcp_time_wait/1h'),1);
  assert.deepEqual(legend(card('used')),['Utilisé','Cache / Tampons']);
  const temps=card('temperature'),search=temps.firstElementChild.children[1].firstElementChild;
  assert.equal(search.placeholder,'Filtrer…');
  const beforeSearch=calls.length;
  search.value='absent';search.oninput();
  assert.equal(elPlot(temps).role,'img');
  assert.match(elPlot(temps)['aria-label'],/Aucun résultat/);
  assert.equal(elPlot(temps)['aria-valuetext'],undefined);
  assert.equal(elPlot(temps).onpointerdown,null);
  assert.deepEqual(legend(temps),[]);
  assert.equal(chart(temps).children.find(p=>p.class==='line').opacity,'0.1');
  search.value='processeur';search.oninput();
  assert.deepEqual(legend(temps),['Processeur']);
  assert.equal(elPlot(temps).role,'slider');
  assert(!elPlot(temps)['aria-valuetext'].includes('Capteur'));
  search.value='';search.oninput();
  assert.equal(legend(temps).length,2);
  assert.equal(calls.length,beforeSearch);
  const plot=elPlot(card('busy'));
  const tracks=figure=>chart(figure).children.filter(n=>['line','point'].includes(n.class)).reduce((count,n)=>count+n.d.split('M').length-1,0);
  assert.equal(tracks(card('busy')),2);
  assert(!chart(card('busy')).children.some(n=>n.d?.includes('NaN')));
  assert.match(plot['aria-valuetext'],/15 %/);
  const aria=plot.setAttribute;
  let writes=0;
  plot.setAttribute=function(k,v){
    if(k==='aria-valuetext')writes++;
    aria.call(this,k,v);
  };
  for(let i=0;i<60;i++)plot.onpointermove({clientX:5+i*.3,pointerType:'mouse'});
  assert.equal(writes,1);
  assert.match(plot['aria-valuetext'],/0 %/);
  plot.onpointerleave({pointerType:'mouse'});
  assert.equal(plot.children[1].hidden,true);
  plot.onpointermove({clientX:30,pointerType:'mouse'});
  assert.equal(plot.children[1].hidden,false);
  assert.equal(writes,1);
  keydown(plot,'End');
  assert.equal(writes,2);
  assert.match(plot['aria-valuetext'],/15 %/);
  keydown(plot,'ArrowLeft');
  const chosen=plot['aria-valuetext'];
  open('busy');
  await tick();
  assert.equal(dom.detail.open,true);
  assert.equal(callsTo('cpu/core0/1h'),1);
  assert.equal(callsTo('cpu/core1/1h'),1);
  assert.equal(chartsFor('detail-charts').length,4);
  assert.deepEqual(legend(card('core1',true)),['Utilisation']);
  dom['detail-period'].value='12h';
  dom['detail-period'].onchange();await tick();
  assert.equal(callsTo('cpu/core0/12h'),1);
  assert.equal(dom.period.value,'1h');
  assert.equal(plot,elPlot(card('busy')));
  assert.equal(callsTo('cpu/busy/1h'),1);
  dom.close.onclick();
  assert.equal(dom.detail.open,false);
  assert.equal(plot['aria-valuenow'],'1');
  assert.equal(plot['aria-valuetext'],chosen);
  plotWidth=760;
  const labels=()=>chart(card('busy')).children.filter(c=>c.tag==='text').slice(5).map(c=>c.textContent);
  dom.period.value='12h';
  await dom.period.onchange();await tick();
  assert.deepEqual(legend(card('used')),['Cache / Tampons']);
  keydown(elPlot(card('used')),'End');
  assert.match(elPlot(card('used'))['aria-valuetext'],/Cache \/ Tampons.*10 o/,
    'Sans relevé utilisé, le cache seul ne remplace jamais la somme du cache et des tampons');
  const hours=elPlot(card('busy'));
  keydown(hours,'Home');
  const atFirst=hours['aria-valuetext'];
  keydown(hours,'End');
  assert.notEqual(hours['aria-valuetext'],atFirst,'Deux heures civiles identiques gardent deux lectures distinctes');
  assert.equal(new Set(labels()).size,labels().length,'Repères uniques au passage à l’heure d’hiver');
  dom.period.value='24h';
  await dom.period.onchange();await tick();
  assert.deepEqual(legend(card('used')),['Utilisé'],'Sans tampons, garder la mémoire utilisée seule');
  assert.equal(new Set(labels()).size,labels().length,'La journée ne répète pas son heure de départ');
  const times=chart(card('load1')).children.filter(c=>c.tag==='text').slice(5);
  assert(times.length>2 && times.every(c=>c.textContent.includes(':')),'Une seconde de décalage garde les graduations horaires');
  dom.period.value='7d';
  await dom.period.onchange();await tick();
  assert.equal(new Set(labels()).size,7);
  assert.equal(labels().length,7,'Un repère par date à largeur suffisante');
  plotWidth=320;
  const grouped=elPlot(card('busy'));
  const firstX=type=>parseFloat(chart(card('busy')).children.find(n=>n.class===type).d.slice(1));
  assert.equal(tracks(card('busy')),2);
  keydown(grouped,'Home');
  const label=grouped['aria-valuetext'];
  assert.match(label,/moy. 15 %/);
  assert(Math.abs(firstX('guide')-firstX('line'))<.01,'Guide au centre de la première heure');
  grouped.onpointerdown({clientX:firstX('line')+.12});
  assert.equal(grouped['aria-valuetext'],label,'Même heure au pointeur et au clavier');
  keydown(grouped,'End');
  assert.match(grouped['aria-valuetext'],/75 %/);
  assert(Math.abs(firstX('guide')-firstX('point'))<.01,'Relevé brut à son instant exact');
  const network=elPlot(card('rx')),memory=elPlot(card('used'));
  for(const plot of [network,memory])keydown(plot,'Home');
  assert.match(network['aria-valuetext'],/Reçu.*4/);
  assert.match(network['aria-valuetext'],/Envoyé.*4/);
  assert.doesNotMatch(network['aria-valuetext'],/Total/);
  assert.match(memory['aria-valuetext'],/Cache \/ Tampons.*Indisponible/);
  for(const plot of [network,memory])keydown(plot,'End');
  assert.match(network['aria-valuetext'],/Total.*8/);
  assert.match(memory['aria-valuetext'],/Cache \/ Tampons.*8/);
  dom.period.value='60d';
  await dom.period.onchange();
  await tick();
  assert.equal(callsTo('cpu/busy/60d'),1);
  assert.equal(elPlot(card('busy'))['aria-valuenow'],'2');
  await route('storage');
  scroll=1112;
  const beforeReturn=calls.length;
  await route('cpu');
  assert.equal(scroll,0,'Retour au titre et à la carte CPU');
  assert.equal(calls.length,beforeReturn,'Retour sans nouvelle lecture');
  await route('storage');
  assert.equal(dom.inventory.hidden,false);
  assert.equal(dom.drives.children[0].children[3].textContent,'Échec');
  assert.equal(dom.drives.children[0].children[1].textContent,'Atlas A12');
  assert.notEqual(dom.drives.children[0].children[8].textContent,'—');
  // Le débit passe par un maximum puis par zéro. À chaque inversion,
  // les deux points de contrôle de la tangente restent à la hauteur du relevé.
  const path=chart(card('read')).children.find(n=>n.class==='line').d;
  const cubics=path.split('C').slice(1).map(part=>part.split(' ').map(p=>Number(p.split(',')[1])));
  assert.equal(cubics.length,3);
  for(let i=0;i<2;i++){
    assert.equal(cubics[i][1],cubics[i][2]);
    assert.equal(cubics[i][2],cubics[i+1][0]);
  }
  for(const [section,trigger,keys] of [
    ['storage','read',['read','read_bytes','write_bytes']],['ram',null,['used']],['network','rx',['rx_bytes','tx_bytes']]
  ]){
    await route(section);
    if(trigger){open(trigger);await tick();}
    for(const key of keys){
      const samples=chart(card(key,!!trigger)).children.filter(n=>['line','point'].includes(n.class));
      const first=samples[0].stroke;
      const measured=samples.filter(n=>n.stroke===first).map(n=>n.d).join('');
      assert.equal(measured.match(/M/g).length,key.endsWith('_bytes')?2:1,key);
      if(key==='read')assert.equal(new Set(samples.map(n=>n.stroke)).size,2,'lecture et écriture sont distinctes');
    }
    dom.close.onclick();
  }
  await route('raid');
  assert.equal(dom.monitor.hidden,true);
  assert.match(dom.status.textContent,/indisponible/);
  assert.doesNotMatch(dom.status.textContent,/Session terminée/);
  assert.equal(dom.status.children[0].href,'#cpu');
  const previousRoot=callsTo('storage/root_used/60d');
  assert(previousRoot>0);
  enabled=true;
  await route('storage');
  assert.equal(dom.inventory.hidden,false);
  const names=dom.charts.children.map(n=>n.dataset.key);
  assert.deepEqual(names.filter(n=>/^(home|data)_/.test(n)),
    ['home_used','home_inodes','home_read','data_used','data_inodes','data_read']);
  assert.equal(callsTo('storage/root_used/60d'),previousRoot);
  assert.match(card('data_used').children[0].children[0].children[1].textContent,/Accès refusé/);
  assert.equal(callsTo('storage/home_read/60d'),1);
  assert.equal(callsTo('storage/data_read/60d'),1);
  assert.equal(callsTo('storage/home_read_time/60d'),0);
  open('home_read');await tick();
  assert.equal(callsTo('storage/home_read_time/60d'),1);
  const queue=card('home_queue',true);
  assert.deepEqual(chart(queue).children.filter(c=>c.tag==='text').slice(0,5).map(c=>c.textContent),
    ['0','0,00025','0,0005','0,00075','0,001'],'Les graduations de file d’attente restent distinctes');
  keydown(elPlot(queue),'End');
  assert.match(elPlot(queue)['aria-valuetext'],/File.*0,001/);
  assert.equal(callsTo('storage/home_read/60d'),1);
  const last=calls.length;
  document.hidden=true;
  document.dispatchEvent(new Event('visibilitychange'));
  window.dispatchEvent(new Event('hashchange'));
  await tick();
  assert.deepEqual([dom.charts.children.length,dom.detail.open,calls.length-last,dom.monitor.hidden],[0,false,0,true]);
  document.hidden=false;
  document.dispatchEvent(new Event('visibilitychange'));
  await tick();
  assert.equal(dom.period.value,'60d');
  for(const name of ['ram','raid','docker']){
    await route(name);
    assert(callsTo('/api/monitoring/'+name)>0);
  }
  // Une grappe partiellement mesurée dispose d'une date d'observation.
  assert.notEqual(dom.drives.children[0].children.at(-1).textContent,'—');
  deadlines.md=202;
  await dom.refresh.onclick();await tick();
  assert.equal(dom.drives.children[0].children[3].textContent,'Fonctionnel');
  dom.drives.children[1].onclick();
  const memberState=()=>dom['detail-charts'].children[0].children[1].children.at(-1).textContent;
  assert.equal(memberState(),'Synchronisé');
  t.mock.timers.tick(2000);
  assert.equal(dom.drives.children[0].children[3].textContent,'Inconnu');
  assert.equal(dom.drives.children[1].children[3].textContent,'Échec');
  assert.equal(dom.drives.children[1].children[1].textContent,'—');
  assert.equal(memberState(),'Inconnu');
  dom.close.onclick();
  deadlines.md=245;
  deadlines.disk=203;
  await dom.refresh.onclick();await tick();
  dom.drives.children[1].onclick();
  t.mock.timers.tick(3000);
  assert.equal(dom.drives.children[0].children[3].textContent,'Fonctionnel');
  assert.equal(dom.drives.children[1].children[3].textContent,'Périmé');
  assert.equal(dom.drives.children[1].children[8].textContent,'—');
  assert.equal(dom.drives.children[2].children[3].textContent,'En veille');
  assert.equal(memberState(),'Synchronisé');
  dom.close.onclick();
  delete deadlines.md;
  delete deadlines.disk;
  // Si md est illisible, la seule date de section vient du disque en panne.
  live.raid={};
  await dom.refresh.onclick();await tick();
  assert.equal(dom.drives.children[0].children[3].textContent,'Inconnu');
  assert.equal(dom.drives.children[0].children.at(-1).textContent,'—');
  const checked=dom.drives.children[1].children.at(-1).textContent;
  assert.notEqual(checked,'—');
  dom.drives.children[0].onclick();
  const facts=dom['detail-charts'].children[0].children[1].children;
  const updated=facts.findIndex(n=>n.textContent==='Mis à jour');
  assert.ok(updated>=0);
  assert.equal(facts[updated+1].textContent,'—');
  dom.close.onclick();
  assert.deepEqual(dom.drives.children.slice(1).map(row=>row.children[3].textContent),
    ['Échec','En veille','Absent','Inaccessible','Délai dépassé','Accès refusé','Non pris en charge','Périmé','Inconnu']);
  dom['disk-filter'].value='atlas';
  dom['disk-filter'].oninput();
  assert.equal(dom.drives.children.length,1);
  dom.drives.children[0].onclick();
  assert.equal(dom.detail.open,true);
  assert(dom['detail-period'].hidden);
  assert.match(dom['detail-title'].textContent,/Emplacement 1/);
  dom.close.onclick();
  const rows=dom['inventory-rows'];
  assert.equal(rows.children.length,2);
  dom.filter.value='  UNITÉ-';
  dom.filter.oninput();
  assert.equal(rows.children.length,1);
  assert.match(dom.coverage.textContent,/1 ligne sur 3 · Inventaire partiel/);
  assert.equal(rows.children[0].children[7].textContent,'Inconnue');
  for(const i of [2,3,4,5,6])assert.equal(rows.children[0].children[i].textContent,'—');
  assert.equal(card('docker_cpu').children[2].textContent,'Statistiques par conteneur indisponibles.');
  rows.children[0].onclick();
  assert.equal(dom.detail.open,true);
  assert(dom['detail-period'].hidden);
  dom.close.onclick();
  await route('cpu');
  for(const status of [409,401,403]){
    refusal=status;
    const beforeRefusal=calls.length;
    await dom.period.onchange();await tick();
    const rejected=calls.slice(beforeRefusal).filter(([url])=>url.endsWith('/60d'));
    assert.equal(rejected.length,2,'Aucune courbe supplémentaire ne part après le premier '+status);
    assert.equal(dom.monitor.hidden,true);
    assert.equal(rows.children.length,0);
    assert.equal(dom.filter.value,'');
    assert.match(dom.status.textContent,status===409?/configuration/i:/Session terminée/);
    if(status===409)assert.doesNotMatch(dom.status.textContent,/Session terminée/);
  }
  refusal=0;
  revision='';
  const missing=calls.length;
  await dom.refresh.onclick();await tick();
  assert.equal(calls.length,missing+1,'Une révision absente interdit de charger les autres sections');
  assert.equal(dom.monitor.hidden,true);
  assert.match(dom.status.textContent,/configuration/i);
  revision='b'.repeat(43);
  const afterConflict=calls.length;
  for(let i=2;i<32;i++)live.cpu['core'+i]=i;
  await dom.refresh.onclick();await tick();
  assert.equal(dom.monitor.hidden,false);
  open('busy');await tick();
  assert.equal(calls[afterConflict][3],undefined);
  assert(calls.slice(afterConflict+1).every(([,,,guard])=>guard===revision),'Le volet utilise la révision actuelle');
  const dense=elPlot(card('core0',true));
  dense.onfocus();
  const list=dense.children[1].children[1];
  assert.equal(list.children.length,32);
  assert.match(dense['aria-valuetext'],/CPU 31/);
  list.scrollTop=0;
  let handled=0;
  const wheel={deltaX:0,deltaY:1,deltaMode:1,preventDefault(){handled++;}};
  dense.onwheel({...wheel,ctrlKey:true});
  dense.onwheel({...wheel,deltaX:2});
  assert.equal(handled,0);
  dense.onwheel(wheel);
  assert.equal(list.scrollTop,16);
  assert.equal(handled,1);
  dense.onblur();
  dense.onwheel(wheel);
  assert.equal(handled,1);
  dom.close.onclick();
  // Une température en fin de validité n’invalide ni un inventaire récent
  // ni le panneau d’un disque qui a été contrôlé indépendamment.
  Object.assign(deadlines,{cpu:204,docker:212,raid:218,storage:204});
  await dom.refresh.onclick();await tick();
  const dataSubtitle=key=>card(key).children[0].children[0].children[1].textContent;
  assert.match(dataSubtitle('data_used'),/Accès refusé/);
  assert.match(card('data_inodes').children[2].textContent,/Accès refusé/);
  const former=chart(card('data_used'));
  const dockerControls=()=>['docker_cpu','docker_memory','docker_disk','docker_network'].map(id=>{
    const strip=card(id).firstElementChild.children[1];
    const [button,panel]=strip.firstElementChild.children;
    return {button,panel,field:strip.children[1]};
  });
  assert.deepEqual(legend(card('docker_cpu')),['unité-A']);
  const first=dockerControls()[0];
  const selectedCpu=()=>elPlot(card('docker_cpu'))['aria-valuetext'];
  assert.match(selectedCpu(),/unité-A.*19 %/);
  assert.doesNotMatch(selectedCpu(),/Total/,'Un second conteneur ne fournit pas son CPU');
  first.field.value='unité';first.field.oninput();
  assert.match(selectedCpu(),/Total.*19 %/,'La sélection mesurée est complète');
  elPlot(card('docker_cpu')).onkeydown({key:'Home',preventDefault(){}});
  assert.match(selectedCpu(),/Total.*0 %/,'Un zéro mesuré est significatif');
  first.field.value='';first.field.oninput();
  assert.doesNotMatch(selectedCpu(),/Total/);
  const check=first.panel.querySelectorAll('label')[0].firstElementChild;
  check.checked=true;
  check.onchange();
  first.field.value='unité';
  first.field.oninput();
  dom.drives.children[1].onclick();
  const prior=calls.length;
  t.mock.timers.tick(5000);
  assert.equal(card('temperature').firstElementChild.firstElementChild.title,undefined);
  assert.equal(dataSubtitle('data_used'),'Utilisation du disque de Images');
  assert.equal(dataSubtitle('data_inodes'),'Utilisation des inodes de Images');
  assert.doesNotMatch(card('data_inodes').children[2].textContent,/Accès refusé/);
  assert.ok(chart(card('data_used'))===former,'L’échéance du dernier état ne retire pas la courbe historique');
  delete deadlines.storage;
  assert.equal(dom.refresh.hidden,false);
  assert.equal(rows.children.length,2,'Inventaire plus récent que les capteurs');
  assert.equal(dom.detail.open,true,'Échéance SMART indépendante des capteurs');
  for(const {button,field} of dockerControls()){
    assert.equal(button.textContent,'pile-locale');
    assert.equal(field.value,'unité');
  }
  t.mock.timers.tick(8000);
  assert.equal(dom.containers.hidden,true);
  assert.equal(rows.children.length,0);
  assert.equal(dom.detail.open,true,'Échéance SMART indépendante de Docker');
  assert.deepEqual(legend(card('docker_cpu')),[],'Un libellé de série ne survit pas à son inventaire');
  assert.equal(elPlot(card('docker_cpu')).children.length,0);
  assert.equal(elPlot(card('docker_cpu')).onfocus,null);
  assert.ok(elPlot(card('used')).children.length);
  for(const {button,panel,field} of dockerControls()){
    assert.equal(button.textContent,'Toutes les piles');
    assert.equal(panel.querySelectorAll('label').length,0);
    assert.equal(button['aria-expanded'],'false');
    assert.equal(field.value,'');
    assert.ok(button.disabled&&field.disabled);
  }
  t.mock.timers.tick(6000);
  assert.equal(dom.inventory.hidden,true);
  assert.equal(dom.drives.children.length,0);
  assert.equal(dom.detail.open,false);
  assert.equal(calls.length,prior,'Aucune relecture automatique');
  Object.assign(deadlines,{raid:204,docker:210});
  await dom.refresh.onclick();await tick();
  for(const {button,panel,field} of dockerControls()){
    assert.ok(!button.disabled&&!field.disabled);
    assert.equal(panel.querySelectorAll('label').length,1);
  }
  rows.children[0].onclick();
  t.mock.timers.tick(5000);
  assert.equal(dom.drives.children.length,0);
  assert.equal(dom.detail.open,true,'L’inventaire reste consultable après péremption du RAID');
  t.mock.timers.tick(6000);
  assert.equal(dom.detail.open,false);
  assert.equal(dom.detail['aria-label'],undefined);
  assert.equal(rows.children.length,0);
  for(const key of Object.keys(deadlines))delete deadlines[key];
  // Sur certaines reprises, les minuteurs et l'horloge monotone n'ont
  // pas avancé avec l'horloge civile. Aucun pagehide n'est garanti.
  const real=Date.now();
  let wall=real;
  t.mock.method(Date,'now',()=>wall);
  Object.assign(deadlines,{docker:212,raid:218});
  await dom.refresh.onclick();await tick();
  rows.children[0].onclick();
  const priorWake=calls.length;
  wall-=86400000;
  window.dispatchEvent(new Event('focus'));
  assert.equal(dom.detail.open,true);
  wall=real+13000;
  window.dispatchEvent(new Event('focus'));
  assert.equal(rows.children.length,0,'Le relevé Docker a expiré pendant la veille');
  assert.equal(dom.detail.open,false);
  assert.notEqual(dom.drives.children.length,0,'Les disques ont encore leur propre durée de validité');
  assert.equal(dom.monitor.hidden,false);
  wall+=6000;
  document.dispatchEvent(new Event('pointerdown'));
  assert.equal(dom.drives.children.length,0);
  wall+=42000;
  document.dispatchEvent(new Event('keydown'));
  assert.equal(dom.monitor.hidden,true);
  assert.equal(dom.charts.children.length,0);
  assert.equal(dom.refresh.hidden,false);
  assert.match(dom.status.textContent,/Vue privée masquée/);
  assert.equal(calls.length,priorWake,'La reprise ne réauthentifie personne');
  for(const key of Object.keys(deadlines))delete deadlines[key];
  // Réveil sans focus ni clic, avec pointeur déjà au-dessus d'un graphique.
  globalThis.cancelAnimationFrame=()=>{};
  globalThis.requestAnimationFrame=fn=>{fn();return 1;};
  t.after(()=>{delete globalThis.cancelAnimationFrame;delete globalThis.requestAnimationFrame;});
  for(const kind of ['pointermove','pointerover','wheel','scroll','resize','hashchange']){
    Object.assign(deadlines,{docker:212});
    await dom.refresh.onclick();await tick();
    const before=calls.length;
    const target=['resize','hashchange'].includes(kind)?window:document;
    wall+=13000;
    target.dispatchEvent(new Event(kind));
    assert.equal(rows.children.length,0,'Échéance Docker avant '+kind);
    assert.equal(dom.monitor.hidden,false);
    wall+=48000;
    target.dispatchEvent(new Event(kind));
    assert.equal(dom.monitor.hidden,true,'Vue masquée avant '+kind);
    assert.equal(calls.length,before,'Aucun accès automatique sur '+kind);
  }
  delete deadlines.docker;
  const direct=globalThis.fetch;
  // Page à 60 jours, deux conteneurs partagent la même pile réseau.
  const cohort='b'.repeat(32),roster=[
    {name:'passerelle',stack:'fictif',members:2,group:0,sharedNetwork:60},
    {name:'compagnon',stack:'fictif',members:2,group:0},
    {name:'seul',network:180}
  ];
  const batches=[];
  let scenario='',late,held;
  globalThis.fetch=async (url,options)=>{
    if(url.endsWith('/docker')&&scenario==='inventaire')return {status:412};
    if(url.endsWith('/docker'))return {status:200,json:async()=>({
      at:200,now:200,expires:scenario==='expire'?undefined:231,docker:true,raid_declare:true,cohort,
      values:{total:scenario==='partiel'?4:3},containers:roster.map((item,i)=>({
        ...item,...(i===0&&scenario==='confusion'?{network:60}:{}),...(i===1&&scenario==='groupe'?{group:2}:{}),...(i===2&&scenario==='doublon'?{name:'passerelle'}:{})
      }))
    })};
    if(!url.includes('/docker/'))return direct(url,options);
    const [,metric,period,offset]=url.split('/').slice(-4);
    const start=Number(offset);
    batches.push([metric,period,start,options.headers?.['X-Portal-Revision'],options.headers?.['X-Portal-Cohort']]);
    if(metric==='cpu'&&start===2){
      if(scenario==='change')return {status:412};
      if(scenario==='session')return {status:401};
      if(scenario==='tardif'){
        held=options.signal;
        await new Promise(resolve=>{late=resolve;});
      }
    }
    const values=metric==='network'?[60,null,180]:[0,12,16];
    const page={start,next:start===0?2:null,items:values.slice(start,start+2).map(value=>({
      from:0,to:201,points:value==null?[]:[[0,201,value,value,value,2]],
      coverage:value==null?[]:[[0,scenario==='decale'&&value===180?5:3,0]]
    }))};
    if(scenario==='ordre'&&start===2)page.start=1;
    return {status:200,json:async()=>page};
  };
  const measure=async name=>{scenario=name;batches.length=0;await dom.refresh.onclick();await tick();};
  const traffic=()=>elPlot(card('docker_network'))['aria-valuetext'];
  await measure('');
  assert.equal(batches.length,8,'deux pages par graphe');
  for(const metric of ['cpu','memory','network','disk'])assert.deepEqual(
    batches.filter(([key])=>key===metric),[0,2].map(start=>[metric,'60d',start,revision,cohort]));
  assert.match(selectedCpu(),/Total\s+28 %/);
  assert.match(traffic(),/passerelle · réseau partagé \(2\).*60 o\/s/);
  assert.match(traffic(),/Total\s+240 o\/s/);
  const tableTraffic=()=>rows.children.map(row=>row.children[4]?.textContent);
  assert.deepEqual(tableTraffic(),['—','—','180 o/s'],'Une mesure partagée ne devient jamais individuelle');
  const networkSearch=dockerControls()[2].field;
  networkSearch.value='passerelle';networkSearch.oninput();
  assert.match(traffic(),/réseau partagé/);
  assert.doesNotMatch(traffic(),/Total/);
  const sameChart=chart(card('docker_network'));
  networkSearch.value='passer';networkSearch.oninput();
  assert.ok(chart(card('docker_network'))===sameChart,'Une sélection inchangée conserve le tracé');
  networkSearch.value='seul';networkSearch.oninput();
  assert.match(traffic(),/Total\s+180 o\/s/);
  networkSearch.value='e';networkSearch.oninput();
  assert.doesNotMatch(traffic(),/Total/,'Même sélection, mais filtre actif sur un réseau partagé');
  networkSearch.value='';networkSearch.oninput();
  assert.match(traffic(),/Total\s+240 o\/s/,'Retour à la vue sans filtre');
  assert.equal(batches.length,8,'filtres purement locaux');
  for(const mode of ['partiel','doublon','groupe','ordre','decale']){
    await measure(mode);
    assert.doesNotMatch(traffic()||'',/Total/,mode);
  }
  for(const mode of ['expire','confusion']){
    await measure(mode);
    assert.deepEqual(tableTraffic(),[undefined],'Lot incohérent écarté · '+mode);
    assert.equal(batches.length,0);
  }
  dom.period.value='1m';
  await measure('duree');
  assert.equal(traffic(),undefined,'Un graphe d’une minute ne reçoit pas 201 secondes');
  dom.period.value='60d';
  await measure('tardif');
  assert.ok(held&&!held.aborted);
  t.mock.timers.tick(31000);
  assert.equal(held.aborted,true);
  late();await tick();
  assert.equal(selectedCpu(),undefined);
  assert.deepEqual(legend(card('docker_cpu')),[]);
  assert.equal(dom.containers.hidden,true);
  assert.ok(elPlot(card('used')).children.length);
  await measure('change');
  assert.equal(dom.containers.hidden,true);
  assert.equal(selectedCpu(),undefined);
  assert.equal(traffic(),undefined);
  assert.ok(elPlot(card('used')).children.length);
  await measure('inventaire');
  assert.equal(dom.monitor.hidden,false,'La rotation Docker préserve les mesures indépendantes');
  assert.ok(elPlot(card('used')).children.length);
  assert.equal(batches.length,0);
  assert.equal(dom.refresh.hidden,false);
  await measure('session');
  assert.equal(dom.monitor.hidden,true);
  globalThis.fetch=direct;
  let downloads=0,uploads=0;
  globalThis.fetch=async (url,options)=>{
    if(url.endsWith('network/rx/60d')&&++downloads===1)return {status:503};
    if(url.endsWith('network/tx/60d'))uploads++;
    return direct(url,options);
  };
  await dom.refresh.onclick();await tick();
  assert.equal(downloads,1,'Aucune répétition automatique après indisponibilité');
  assert.deepEqual(legend(card('rx')),['Envoyé']);
  open('rx');await tick();
  assert.equal(downloads,2,'Voir plus peut relire le seul sens momentanément indisponible');
  assert.equal(uploads,1);
  assert.deepEqual(legend(card('rx',true)),['Interface physique']);
  dom.close.onclick();
  for(const section of ['cpu','docker']){
    globalThis.fetch=async (url,options)=>{
      const response=await direct(url,options);
      if(url.endsWith('/'+section))wall+=61000;
      return response;
    };
    await dom.refresh.onclick();await tick();
    assert.equal(dom.monitor.hidden,true,'La réponse ne rajeunit pas une session échue');
    assert.equal(dom.charts.children.length,0);
    assert.equal(dom.refresh.hidden,false);
  }
  globalThis.fetch=direct;
  let aborts=0;
  const stalled=signal=>new Promise((resolve,reject)=>{
    signal.addEventListener('abort',()=>{aborts++;reject(new DOMException('Annulé','AbortError'));},{once:true});
  });
  // Un serveur peut envoyer les en-têtes sans jamais terminer le corps.
  globalThis.fetch=async (url,options)=>url.endsWith('cpu/busy/60d')?{status:200,json:()=>stalled(options.signal)}:direct(url,options);
  void dom.period.onchange();
  await tick();
  t.mock.timers.tick(9999);
  assert.match(card('busy').children[2].textContent,/Lecture/);
  t.mock.timers.tick(1);
  await tick();
  assert.equal(aborts,1);
  assert.equal(card('busy').children[2].textContent,'Historique indisponible.');
  assert.equal(dom.monitor.hidden,false);
  globalThis.fetch=(url,{signal})=>stalled(signal);
  void dom.refresh.onclick();
  t.mock.timers.tick(10000);
  await tick();
  assert.equal(aborts,2);
  assert.equal(dom.monitor.hidden,true);
  assert.match(dom.status.textContent,/Monitoring indisponible/);
  void dom.refresh.onclick();
  globalThis.fetch=direct;
  await dom.refresh.onclick();await tick();
  assert.equal(aborts,3);
  assert.equal(dom.monitor.hidden,false);
  assert.doesNotMatch(dom.status.textContent,/indisponible/);
  globalThis.fetch=(url,{signal})=>url.endsWith('cpu')?direct(url,{signal}):stalled(signal);
  void dom.period.onchange();await tick();
  assert.equal(aborts,3);
  window.dispatchEvent(new Event('pagehide'));
  await tick();
  assert.equal(aborts,5,'au plus deux séries simultanées, file annulée avec la page');
  assert.equal(dom.status.textContent,'');
  assert.equal(dom.charts.children.length,0);
  globalThis.fetch=direct;
  await route('docker');
  assert.equal(rows.children.length,2);
  rows.children[0].onclick();
  assert.equal(dom.detail['aria-label'],'autre');
  assert.equal(session.name,'next-portail:session');
  session.onmessage({data:'inconnu'});
  assert.equal(dom.detail.open,true);
  session.onmessage({data:'logout'});
  assert.equal(dom.detail.open,false);
  assert.equal(rows.children.length,0);
  assert.equal(dom.monitor.hidden,true);
  assert.equal(session.closed,true);
  assert.match(dom.status.textContent,/Session terminée/);
  delete window.BroadcastChannel;
  await route('docker');
  assert.equal(rows.children.length,2);
  rows.children[0].onclick();
  locked=true;
  await dom.refresh.onclick();
  assert.equal(dom.monitor.hidden,true);
  assert.match(dom.status.textContent,/Session terminée/);
  assert.equal(dom.filter.value,'');
  assert.equal(dom.filter.oninput,null);
  assert.equal(dom.detail.open,false);
  assert.equal(dom.detail['aria-label'],undefined);
  assert.equal(dom['detail-title'].textContent,'');
  for(const name of ['charts','detail-charts','container-columns','drives','inventory-rows','drive-columns','coverage']){
    assert.equal(dom[name].children.length,0);
    assert.equal(dom[name].textContent,'');
  }
});

import {arrayStatus,gauges,privateSnapshot,rotation,size,trend,volumes,watchHost} from '../site/portal/synthese.js';

test('Expiration des compteurs CPU et RAM avant la sonde thermique',t=>{
  t.mock.timers.enable({apis:['Date','setTimeout'],now:114000});
  const data={timestamp:114,observed:{system:100},system:{cpu:0,ram:72,temp:48,
    temperatures:[[95,48]],until:115,tempUntil:185}};
  const calls=[];
  const cancel=watchHost(data,Date.now,ids=>calls.push([...ids].sort()));
  const values=()=>Object.values(gauges(data,Date.now())).map(x=>x.text);
  assert.deepEqual(values(),['0 %','72 %','48 °C']);
  t.mock.timers.tick(1000);
  assert.deepEqual(values(),['—','—','48 °C']);
  assert.deepEqual(calls,[['cpu','ram']]);
  t.mock.timers.tick(70000);
  assert.deepEqual(values(),['—','—','—']);
  assert.deepEqual(calls,[['cpu','ram'],['cpu']]);
  cancel();
});

test('La fin du relevé md ne masque ni ne prolonge une panne SMART',t=>{
  t.mock.timers.enable({apis:['Date','setTimeout'],now:144000});
  const data={timestamp:144,observed:{raid:141},raid:'busy',raidCount:{total:2,synced:1},
    raidUntil:145,raidSmart:false,raidSmartUntil:149};
  const calls=[];
  const cancel=watchHost(data,Date.now,ids=>calls.push([...ids]));
  assert.equal(arrayStatus(data,Date.now()).count,'1 / 2 disques');
  t.mock.timers.tick(1000);
  assert.deepEqual(arrayStatus(data,Date.now()),{text:'SMART !',bad:true,count:'Indisponible'});
  assert.deepEqual(calls,[['raid']]);
  t.mock.timers.tick(4000);
  assert.deepEqual(calls,[['raid'],['raid']]);
  assert.deepEqual(arrayStatus(data,Date.now()),{text:'Inconnu',bad:false,count:'Indisponible'});
  cancel();
});

test('Une seule échéance rafraîchit les capteurs déjà affichés et respecte le prochain index',t=>{
  t.mock.timers.enable({apis:['Date','setTimeout'],now:1_000_500});
  const data={system:{tempUntil:1002},observed:{storage:913},storage:{names:{root:'Système'}},
    raidSmart:false,raidSmartUntil:1002};
  const calls=[];
  const update=ids=>calls.push([...ids].sort());
  const stop=watchHost(data,Date.now,update);
  t.mock.timers.tick(1499);
  assert.deepEqual(calls,[]);
  t.mock.timers.tick(1);
  assert.deepEqual(calls,[['cpu','raid']]);
  t.mock.timers.tick(1000);
  assert.deepEqual(calls,[['cpu','raid'],['storage']]);
  stop();
  const cancel=watchHost({system:{tempUntil:1004}},Date.now,update);
  cancel();
  const saved={raidSmart:true,raidSmartUntil:1094};
  watchHost(saved,Date.now,update);
  assert.equal(saved.raidSmart,null,'Un délai SMART hors contrat est rejeté');
  const legacy={raidSmart:true,storage:{root:{}},observed:{storage:1002}};
  watchHost(legacy,Date.now,update);
  t.mock.timers.tick(95000);
  assert.equal(legacy.raidSmart,true);
  assert.equal(calls.length,2,'Ni le délai annulé, ni les anciens formats ne provoquent de rappel');
});

test('La température de la Sonde cesse de qualifier le CPU dès son échéance propre',t=>{
  t.after(()=>delete globalThis.document);
  globalThis.document={body:{hasAttribute:()=>false},createElement:()=>({setAttribute(){}})};
  const button={
    dataset:{},getAttribute(k){return this[k]},setAttribute(k,v){this[k]=v},
    firstElementChild:{querySelector(){return {getAttribute:()=> 'M0 0'}},prepend(n){this.art=n}}
  };
  const data={timestamp:1089,observed:{system:1089},
    system:{cpu:12,temp:95,temperatures:[[1000,95]],tempUntil:1090,tones:{cpu:'good',temp:'critical'}}};
  assert.equal(gauges(data,1089999).temp.text,'95 °C');
  assert.deepEqual(gauges(data,1090000).temp,{text:'—',tone:'unknown'});
  assert.equal(gauges(data,1090000).cpu.text,'12 %');
  metric(button,'cpu',data,{now:()=>1089999});
  assert.match(button['aria-label'],/95 °C/);
  metric(button,'cpu',data,{now:()=>1090000});
  assert.match(button['aria-label'],/CPU 12 %.*Température CPU —/);
  assert.doesNotMatch(button.firstElementChild.art.innerHTML,/95 °C/);
  delete data.system.tempUntil;
  assert.equal(gauges(data,1090000).temp.text,'95 °C','Source ancienne sans délai de sonde');
});

test('La synthèse joint CPU et RAM et préserve le zéro et les mesures indépendantes',()=>{
  const data={timestamp:100,observed:{system:98,raid:98},status:{raid:{state:'partial'}},
    system:{cpu:0,ram:76,temp:48,temperatures:[[90,48]],tones:{cpu:'good',ram:'warning',temp:'good'}},
    raid:'unknown',raidSmart:false,raidCount:{synced:0,total:2}};
  const actual=gauges(data,100000);
  assert.equal(actual.cpu.text,'0 %');
  assert.equal(actual.ram.tone,'warning');
  assert.equal(actual.temp.text,'48 °C');
  assert.deepEqual(arrayStatus(data,100000),{text:'SMART !',bad:true,count:'Indisponible'});
  data.raid='offline';
  assert.equal(arrayStatus(data,100000).text,'Hors ligne');
  data.raid='degraded';
  assert.equal(arrayStatus(data,100000).count,'0 / 2 disques');
  data.system.temp=44;
  data.status.cpu={state:'unavailable'};
  assert.deepEqual(Object.values(gauges(data,100000)).map(v=>v.text),['—','76 %','—']);
  assert(Object.values(gauges(data,190000)).every(v=>v.text==='—'));
  data.stale={raid:80};
  assert.equal(arrayStatus(data,101000).text,'Inconnu');
});

test('Stockage • chaque quantité s’accorde avec son unité affichée',()=>{
  assert.equal(size(0,'disponible'),'0 Gio disponible');
  assert.equal(size(.01,'libre'),'< 0,1 Gio libre');
  assert.equal(size(1,'disponible'),'1 Gio disponible');
  assert.equal(size(2,'utilisé'),'2 Gio utilisés');
  assert.equal(size(1024,'utilisé'),'1 Tio utilisé');
  assert.equal(size(2048,'libre'),'2 Tio libres');
  assert.equal(size(3072),'3 Tio');
});

test('Les trois capacités suivent leur rôle, le volume en défaut et le délai indépendant',()=>{
  const volume=(used=0,tone='good')=>({percent:used,total:100,used,free:100-used,tone});
  const data={timestamp:108,observed:{storage:100},storage:{names:{data:'Films',home:'Dossiers',root:'OS'},
    root:volume(),data:volume(30),home:volume(20)}};
  const rows=()=>volumes(data,110000);
  const names=()=>rotation(rows()).map(r=>r.name);
  assert.deepEqual(rows().map(r=>r.name),['OS','Dossiers','Films']);
  assert.deepEqual(names(),['OS','Films','Dossiers']);
  data.storage.data=volume(81,'critical');
  assert.deepEqual(names(),['Films']);
  data.status={storage:{state:'partial'}};
  data.storage.home=null;
  assert.deepEqual(names(),['Films']);
  assert.equal(rows()[1].free,'Indisponible');
  data.storage.data=volume(30);
  assert.deepEqual(names(),['Dossiers']);
  delete data.storage.names.home;
  assert.deepEqual(names(),['OS','Films']);
  data.timestamp=190;
  assert(volumes(data,190000).every(r=>!r.value));
});

test('Une lacune sépare les courbes et un relevé isolé reste un point',()=>{
  const at=16000;
  const full=Array.from({length:480},(_,i)=>[at-(479-i)*30,8,38]);
  for(const field of [1,2]){
    assert.equal(trend(full,field,at,30,100)[0].length,120);
    assert.deepEqual(trend([[at-14400,4,36],...full],field,at,30,100),[]);
  }
  const partial=[[145,40,60],[165,null,61],[170,14,64]];
  assert.deepEqual(trend(partial,1,170,30,100),[[[145,40]],[[170,14]]]);
  assert.deepEqual(trend(partial,2,170,30,100),[[[145,60],[165,61],[170,64]]]);
  assert.deepEqual(trend([[145,40,60],[150,null,null],[170,14,64]],2,170,30,100),[[[145,60]],[[170,64]]]);
  const rows=[[120,0],[150,1],[180,null],[210,14],[360,20]];
  assert.deepEqual(trend(rows,1,365,30,100),[[[120,0],[150,1]],[[210,14]],[[360,20]]]);
  assert.deepEqual(trend([[90,1],[150,2],[280,3]],1,300,60,100),[[[90,1],[150,2]],[[280,3]]]);
  for(const s of [[[110,4],[100,2]],[[0,5]],[[310,2]],Array(481).fill([0,5])])
    assert.deepEqual(trend(s,1,300,60,100),[]);
});

test('La veille invalide les aperçus privés CPU et RAID même sans changement de visibilité', async t=>{
  const original=globalThis.fetch;
  globalThis.window=new EventTarget();
  globalThis.document=Object.assign(new EventTarget(),{hidden:false});
  const controllers=[];
  t.after(()=>{
    for(const c of controllers)c.abort();
    delete globalThis.window;delete globalThis.document;globalThis.fetch=original;
  });
  let wall=Date.now(),late=false,calls=0;
  t.mock.method(Date,'now',()=>wall);
  const tick=()=>new Promise(resolve=>setImmediate(resolve));
  globalThis.fetch=async url=>{
    calls++;
    const cpu=url.endsWith('summary');
    return {status:200,json:async()=>{
      if(late)wall+=31000;
      return {now:100,expires:cpu?110:150,reste_ms:30000,rx:0,raidUntil:114,disks:[
        {slot:1,state:'sync',ok:true,smartAt:90,smartUntil:111,power:{cycles:20},temp:48},
        {slot:2,state:'sync',ok:false,smartAt:99}]};
    }};
  };
  const views=['cpu','raid'].map(id=>{
    const c=new AbortController();controllers.push(c);
    const opts={id,signal:c.signal,data:{observed:{system:100,raid:100}},detail(){opts.last=privateSnapshot(opts)}};
    opts.detail();
    return opts;
  });
  await tick();
  assert.equal(views[0].last.rx,0);
  assert.equal(views[1].last.disks.length,2);
  assert.equal(views[1].last.disks[0].ok,true);
  wall+=12000;
  window.dispatchEvent(new Event('focus'));
  assert.equal(views[0].last,null);
  const [first,other]=views[1].last.disks;
  assert.equal(first.smart,'stale');
  assert.equal(first.state,'sync');
  for(const key of ['ok','power','temp','smartAt'])assert.ok(first[key]==null);
  assert.equal(other.ok,false);
  wall+=2000;
  window.dispatchEvent(new Event('focus'));
  assert.equal(views[1].last.disks[1].state,'unknown');
  assert.equal(views[1].last.disks[1].ok,false);
  wall+=17000;
  document.dispatchEvent(new Event('pointerdown'));
  assert.equal(views[1].last,null);
  assert.equal(calls,2);
  late=true;
  views[1].data.observed.raid++;
  views[1].detail();
  await tick();
  assert.equal(privateSnapshot(views[1]),null);
  assert.equal(calls,3);
});

test('La déconnexion retire les deux aperçus privés et toute réponse tardive', async t=>{
  const original=globalThis.fetch;
  const channels=new Set();
  class Channel {
    constructor(name){assert.equal(name,'next-portail:session');channels.add(this)}
    close(){channels.delete(this)}
  }
  globalThis.window=Object.assign(new EventTarget(),{BroadcastChannel:Channel});
  globalThis.document=Object.assign(new EventTarget(),{hidden:false});
  const controller=new AbortController();
  t.after(()=>{
    controller.abort();
    release(result);
    delete globalThis.window;
    delete globalThis.document;
    globalThis.fetch=original;
  });
  const calls=[];
  let release;
  const late=new Promise(resolve=>{release=resolve});
  const tick=()=>new Promise(resolve=>setImmediate(resolve));
  const result={rx:50,disks:[{slot:1}],now:100,expires:160,reste_ms:30000};
  globalThis.fetch=async (path,{signal})=>{
    calls.push({path,signal});
    return {status:200,json:async()=>calls.length<=2?result:late};
  };
  const views=['cpu','raid'].map(id=>{
    const ctrl=new AbortController();
    controller.signal.addEventListener('abort',()=>ctrl.abort());
    const options={id,signal:ctrl.signal,data:{observed:{system:100,raid:100}},
      detail(){options.last=privateSnapshot(options)}};
    options.detail();
    return options;
  });
  await tick();
  for(const view of views)assert.equal(view.last,result);
  views[1].data.observed.raid++;
  views[1].detail();
  await tick();
  assert.equal(calls.length,3);
  assert.equal(calls.at(-1).signal.aborted,false);
  for(const bus of channels)bus.onmessage({data:'autre'});
  assert.equal(views[1].last,result);
  for(const bus of channels)bus.onmessage({data:'logout'});
  assert.deepEqual(views.map(view=>view.last),[null,null]);
  assert.equal(calls.at(-1).signal.aborted,true);
  release(result);
  await tick();
  for(const view of views){
    view.data.observed.system++;
    view.data.observed.raid++;
    assert.equal(privateSnapshot(view),null);
  }
  assert.equal(calls.length,3);
  controller.abort();
  assert.equal(channels.size,0);
});

test('Le dialogue révoque les détails privés en cas de refus, masquage et fermeture',async t=>{
  const original=globalThis.fetch;
  globalThis.window=new EventTarget();
  globalThis.document=Object.assign(new EventTarget(),{hidden:false});
  const controller=new AbortController();
  t.after(()=>{controller.abort();delete globalThis.window;delete globalThis.document;globalThis.fetch=original});
  const calls=[];
  let deferred,closed=false;
  const opts={id:'cpu',signal:controller.signal,data:{observed:{system:100}},detail(){privateSnapshot(opts)}};
  const tick=()=>new Promise(resolve=>setImmediate(resolve));
  globalThis.fetch=async (url,options)=>{
    calls.push([url,options.cache,options.credentials,options.redirect]);
    if(deferred)return deferred;
    return {status:closed?401:200,json:async()=>({rx:0,uptime:800,now:900,expires:960,reste_ms:30000})};
  };
  assert.equal(privateSnapshot(opts),null);
  await tick();
  assert.equal(privateSnapshot(opts).rx,0);
  assert.deepEqual(calls,[['/api/monitoring/summary','no-store','same-origin','error']]);
  assert(!('rx' in opts.data));
  document.hidden=true;
  document.dispatchEvent(new Event('visibilitychange'));
  assert.equal(privateSnapshot(opts),null);
  document.hidden=false;
  document.dispatchEvent(new Event('visibilitychange'));
  await tick();
  assert.equal(privateSnapshot(opts).uptime,800);
  // Une publication concurrente a invalidé la lecture, pas la session.
  deferred=Promise.resolve({status:409});
  opts.data.observed.system++;
  privateSnapshot(opts);
  await tick();
  assert.equal(privateSnapshot(opts),null);
  assert.equal(calls.length,3);
  deferred=null;
  opts.data.observed.system++;
  privateSnapshot(opts);
  await tick();
  assert.equal(privateSnapshot(opts)?.uptime,800);
  assert.equal(calls.length,4);
  closed=true;
  opts.data.observed.system++;
  privateSnapshot(opts);
  await tick();
  assert.equal(privateSnapshot(opts),null);
  opts.data.observed.system++;
  assert.equal(privateSnapshot(opts),null);
  assert.equal(calls.length,5);
  controller.abort();
  let resolve;
  deferred=new Promise(r=>resolve=r);
  const next=new AbortController();
  const raid={...opts,id:'raid',signal:next.signal,detail(){assert.fail('mise à jour après fermeture')}};
  assert.equal(privateSnapshot(raid),null);
  next.abort();
  resolve({status:200,json:async()=>({disks:[{slot:1}],now:900,expires:960,reste_ms:30000})});
  await tick();
  assert.equal(privateSnapshot(raid),null);
  assert.equal(calls.at(-1)[0],'/api/monitoring/raid');
  assert.equal(privateSnapshot({...opts,id:'dockhand'}),null);
});

import {energy,energyWeek,metric} from '../site/portal/cadrans.js';

test('Électricité • la veille locale fixe les sept jours, même au changement d’heure',()=>{
  const now=Date.parse('2026-03-29T22:04:00Z'),at=now/1000;
  const sample={end:'2026-03-29',days:[1000,0,500,0,1500,1000,3000]};
  const data={timestamp:at,observed:{myelectricaldata:at},myelectricaldata:sample};
  const read=()=>energyWeek(data,now,'Europe/Paris');
  assert.equal(read().value,'7,0');
  assert.match(read().date,/23.*29 mars/);
  sample.days[1]=null;
  assert.equal(read().date,'Incomplet');
  assert.equal(read().value,'—');
  assert.equal(read().days[1],null);
  sample.days.fill(0);
  assert.equal(read().value,'0,0');
  sample.end='2026-03-28';
  assert.equal(read().date,'Ancien');
  assert.equal(read().value,'—');
  sample.end='2026-03-29';
  data.stale={myelectricaldata:at};
  assert.equal(read().date,'Indisponible');
  delete data.stale;
  for(const bad of [false,-1,Number.MAX_SAFE_INTEGER+1,'<script>',NaN,Infinity]){
    sample.days[0]=bad;
    assert.equal(read().date,'Indisponible');
  }
  sample.days=Array(7).fill(null);
  assert.equal(read().date,'Indisponible');
});

test('Électricité • minuit conserve les six jours communs sans publier un total décalé',()=>{
  for(const [stamp,oldEnd,newEnd] of [
    ['2027-01-01T23:09:05Z','2026-12-31','2027-01-01'],
    ['2026-03-29T22:04:00Z','2026-03-28','2026-03-29'],
    ['2026-10-25T23:04:00Z','2026-10-24','2026-10-25']
  ]){
    const now=Date.parse(stamp),at=now/1000;
    const sample={end:oldEnd,days:[7500,0,3200,1800,1200,4000,800]};
    const data={timestamp:at-1,observed:{myelectricaldata:at-1000},myelectricaldata:sample};
    const read=()=>energyWeek(data,now,'Europe/Paris');
    const overlap=[0,3200,1800,1200,4000,800,null];
    assert.deepEqual(read(),{value:'—',days:overlap,date:'Incomplet'});
    assert.deepEqual(read().days,overlap,'aucune mutation de la fiche en cache');
    sample.days[2]=null;
    assert.deepEqual(read().days,overlap.with(1,null),'aucun trou comblé');
    sample.days=[7500,null,null,null,null,null,null];
    assert.deepEqual(read(),{value:'—',days:[],date:'Indisponible'});
    sample.days=overlap;
    sample.end='2026-01-01';
    assert.deepEqual(read().days,[],'données trop anciennes');
    sample.end=oldEnd;
    data.observed.myelectricaldata=at-1861;
    assert.equal(read().date,'Indisponible');
    data.observed.myelectricaldata=at-1;
    assert.equal(read().date,'Ancien','date incohérente avec une lecture de ce matin');
    sample.end=newEnd;
    data.status={myelectricaldata:{state:'partial'}};
    assert.deepEqual(read(),{value:'—',days:overlap,date:'Incomplet'});
    sample.days[6]=0;
    assert.equal(read().value,'11,0','dernier jour mesuré à zéro');
    data.failures={myelectricaldata:true};
    assert.deepEqual(read().days,[]);
  }
});

test('Électricité • une seule ligne de période sous la courbe, sept jours dans le nom accessible',t=>{
  const button={dataset:{},getAttribute(k){return this[k]},setAttribute(k,v){this[k]=v},
    firstElementChild:{querySelector(){return {getAttribute:()=> 'M0 0'}},prepend(n){this.art=n}}};
  t.after(()=>delete globalThis.document);
  globalThis.document={body:{hasAttribute:()=>false},createElement:()=>({setAttribute(){}})};
  const now=Date.parse('2027-01-02T13:00:00Z'),at=now/1000;
  const data={timestamp:at,observed:{myelectricaldata:at},
    myelectricaldata:{end:'2027-01-01',days:[10000,30000,12000,55000,21000,64000,45500]}};
  const paint=()=>{
    energy(button,data,now,'Europe/Paris');
    return button.firstElementChild.art.innerHTML;
  };
  const full=paint();
  assert.match(button['aria-label'],/7 jours · 237,5 kWh · 26 déc.*2026.*1 janv.*2027/);
  assert.match(full,/<polyline points="[^"]+"/);
  assert.doesNotMatch(full,/>7 jours</);
  assert.match(full,/<text [^>]*y="91"[^>]*>26\/12–01\/01<\/text>/);
  data.myelectricaldata.days[2]=null;
  assert.match(paint(),/y="91"[^>]*>Incomplet<\/text>/);
  assert.equal(button['aria-label'],'MyElectricalData · 7 jours · — kWh · Incomplet');
});

test('Électricité • la période tient dans le bas du cadran en gardant la date accessible',()=>{
  const read=end=>{
    const now=Date.parse(end+'T23:40:00Z'),at=now/1000;
    return energyWeek({timestamp:at,observed:{myelectricaldata:at},
      myelectricaldata:{end,days:[100,100,100,100,100,100,400]}},now,'Europe/Paris');
  };
  const winter=read('2027-01-01');
  assert.equal(winter.value,'1,0');
  assert.equal(winter.period,'26/12–01/01');
  assert.match(winter.date,/26 déc.*2026.*1 janv.*2027/);
  const fall=read('2026-10-04');
  assert.equal(fall.period,'28/09–04/10');
  assert.match(fall.date,/28 sept.*4 oct/);
  const week=read('2026-09-29');
  assert.match(week.date,/23.*29 sept/);
  assert.match(week.period,/^23–29 sept\.?$/);
});

import {forecastView,paintForecast} from '../site/portal/cadrans.js';

test('Ciel • les créneaux viennent de la même fiche et respectent le fuseau de la grille',()=>{
  const now=Date.parse('2026-06-11T12:00Z'),at=now/1000;
  const zone='Europe/Paris';
  const w={code:2,temp:22,day:true,hours:Array.from({length:24},(_,i)=>({
    code:i+1,temp:i,time:at+(i+1)*3600,day:i<6
  }))};
  const solar={rise:now-7*3600000,set:now+7*3600000};
  const sky=h=>['partial','Prévision '+h.code];
  const view=forecastView(w,now,zone,sky,solar,.25);
  assert.equal(view.temp,'22°');
  assert.equal(view.preview,'15 h 0° · 18 h 3°');
  assert.equal(view.progress,'50 %');
  assert.equal(view.schedule,'↑ 07:00   ↓ 21:00');
  assert.deepEqual(view.tonight,['20:00  Prévision 6','22:00  Prévision 8']);
  assert.equal(view.lunar,'1er quartier');
  assert.equal(view.percent,'50 %');
  const night=forecastView(w,solar.set,zone,sky,solar,.5);
  assert.equal(night.progress,'Nuit');
  assert.equal(night.fraction,null);
  assert.equal(night.percent,'100 %');
  assert.deepEqual(night.tonight,['22:00  Prévision 8']);
  const missing=forecastView(null,now,zone,sky,solar,0);
  assert.equal(missing.schedule,'Indisponible');
  assert.equal(missing.percent,'0 %');
  assert.equal(missing.description,'Indisponible');
  assert.deepEqual(missing.tonight,[]);
  w.hours[0].temp=null;
  w.hours[3].time=at-1;
  w.code='privé';
  const invalid=forecastView(w,now,zone,sky,{rise:solar.rise-86400000,set:solar.set});
  assert.equal(invalid.preview,'');
  assert.equal(invalid.schedule,'Indisponible');
  assert.equal(invalid.lunar,'Indisponible');
  assert.ok(!JSON.stringify(invalid).includes('privé'));
});

test('Ciel • composition du cadran, prévision unique et Lune nommée sans double titre',t=>{
  const nodes=Object.fromEntries(['weather','sun','moon','tonight'].map(id=>[id,{
    dataset:{},getAttribute(k){return this[k]},setAttribute(k,v){this[k]=v},
    firstElementChild:{querySelector(){return {getAttribute:()=> 'M0 0'}},prepend(n){this.art=n}}
  }]));
  t.after(()=>delete globalThis.document);
  globalThis.document={body:{hasAttribute:()=>false},createElement:()=>({setAttribute(){}}),
    querySelector:sel=>nodes[sel.split('"')[1]]};
  const text=id=>[...nodes[id].firstElementChild.art.innerHTML.matchAll(/<text [^>]* y="(\d+)"[^>]*>([^<]+)<\/text>/g)]
    .map(([,y,line])=>[Number(y),line]);
  const view={temp:'14°',kind:'rain',description:'Bruine',preview:'23 h 14° · 02 h 15°',
    tonight:['23:00  Bruine'],fraction:null,progress:'Nuit',schedule:'Indisponible',
    lunar:'Dernier quart',percent:'50 %',illumination:.5,f:.75};
  paintForecast(view,false);
  assert.deepEqual(text('weather').map(([,s])=>s),[view.temp,view.description,view.preview]);
  assert.ok(text('weather')[0][0]<55 && text('weather')[2][0]>=91);
  assert.equal(nodes.moon['aria-label'],'Lune · Dernier quart · 50 %');
  assert.deepEqual(text('moon').map(([,s])=>s),[view.lunar,view.percent]);
  const single=text('tonight');
  assert.deepEqual(single.map(([,s])=>s),view.tonight);
  assert.equal(nodes.tonight['aria-label'],'Ce soir · 23:00  Bruine');
  paintForecast({...view,tonight:['20:00  Pluie',...view.tonight]},false);
  const two=text('tonight');
  assert.deepEqual(two.map(([,s])=>s),['20:00  Pluie','23:00  Bruine']);
  assert.ok(two[0][0]<single[0][0] && single[0][0]<two[1][0]);
  paintForecast({...view,tonight:[]},false);
  assert.deepEqual(text('tonight').map(([,s])=>s),['Indisponible']);
  assert.equal(nodes.tonight['aria-label'],'Ce soir · Indisponible');
  assert.deepEqual(text('sun').map(([,s])=>s),[view.progress,view.schedule]);
});

test('Horloge • deux matrices, minuit local, édition et rattrapage sans réveils inutiles',async t=>{
  let editing=false;
  globalThis.document={documentElement:{dataset:{zone:'Europe/Paris'}},hidden:false,
    body:{hasAttribute:()=>editing},createElement:()=>({setAttribute(){}})};
  t.mock.timers.enable({apis:['Date','setInterval'],now:Date.parse('2026-12-31T22:59:30Z')});
  const clock=await import('../site/modules/clock/widget.js');
  t.after(()=>{clock.suspend();delete globalThis.document});
  const tile=()=>({
    dataset:{},writes:0,getAttribute(k){return this[k]},setAttribute(k,v){this[k]=v;this.writes++},
    firstElementChild:{querySelector(){return {getAttribute:()=> 'M0 0'}},prepend(n){this.art=n}}
  });
  const button=tile(),calendar=tile(),svg=n=>n.firstElementChild.art.innerHTML;
  clock.dialView({button,calendar});
  assert.equal(button['aria-label'],'Horloge · 23:59');
  assert.match(calendar['aria-label'],/^Date · jeudi 31 décembre 2026$/);
  const lastDay=svg(calendar),before=svg(button);
  assert.match(lastDay,/>JEU\.</);
  assert.match(lastDay,/>DÉC\.</);
  assert.doesNotMatch(before,/<text/);
  assert.match(before,/#ffc04c/);
  // Safari peut ne rien peindre pour un trait de longueur sous-pixel.
  // Une surface fermée par point, groupée par couleur, même pour les points éteints.
  for(const [art,count,paths] of [[before,21*7,3],[lastDay,10*7,2]]){
    const layers=art.split('class="matrix"')[1].split('</g>')[0];
    assert.equal(layers.match(/<path /g)?.length,paths);
    assert.equal(layers.match(/z/gi)?.length,count);
  }
  t.mock.timers.tick(29000);
  assert.equal(button.writes,1);
  assert.equal(calendar.writes,1);
  button['aria-label']='Déplacer';
  editing=true;
  t.mock.timers.tick(1000);
  assert.equal(button['aria-label'],'Déplacer');
  assert.notEqual(svg(button),before);
  assert.notEqual(svg(calendar),lastDay);
  assert.match(svg(calendar),/>JANV\.</);
  editing=false;
  t.mock.timers.tick(1000);
  assert.equal(button['aria-label'],'Horloge · 00:00');
  assert.equal(calendar['aria-label'],'Date · vendredi 1 janvier 2027');
  clock.suspend();
  t.mock.timers.tick(125000);
  assert.equal(button.writes,2);
  clock.resume();
  assert.equal(button['aria-label'],'Horloge · 00:02');
  assert.equal(button.writes,3);
  assert.equal(calendar.writes,2);
});
