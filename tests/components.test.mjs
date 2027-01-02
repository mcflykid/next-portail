import {test} from 'node:test';
import assert from 'node:assert/strict';
import {activityMap,toneAt,curveStops,domain,bar,colors,percentage,duration,hourMinute,indicators,facts} from '../site/portal/components.js';
import {detailView as nasDetail} from '../site/modules/dsm/widget.js';
import {detailView as raidDetail} from '../site/modules/raid/widget.js';
import {megabits,missedCalls} from '../site/modules/freebox-delta/widget.js';

test('la couleur dépend du seuil absolu et de la fraîcheur, pas du maximum visible',()=>{
  for(const thresholds of [[75,95],[75,85],[75,90],[85,95],[45,55],[65,75]]) {
    const [warn,critical]=thresholds;
    for(const [value,tone] of [[0,'good'],[warn-.001,'good'],[warn,'warning'],[critical-.001,'warning'],
      [critical,'critical'],[130,'critical'],[null,'unknown'],[NaN,'unknown']]) {
      assert.equal(toneAt(value,thresholds,false),tone);
      assert.equal(toneAt(value,thresholds,true),'unknown');
    }
    for(const ceiling of [100,130]) {
      const stops=curveStops(ceiling,thresholds,false);
      assert.equal(stops[0][0],0);
      assert.equal(stops.at(-1)[0],1);
      assert.ok(stops.every(([p],i)=>p>=0&&p<=1&&(!i||p>=stops[i-1][0])));
      for(const [v,c] of [[warn,'warning'],[critical,'critical']])
        assert.ok(stops.some(([p,color])=>Math.abs(p-v/ceiling)<1e-8 && color===colors[c]));
      assert.ok(curveStops(ceiling,thresholds,true).every(([,color])=>color===colors.unknown));
    }
  }
  assert.equal(toneAt(99), 'neutral','un débit élevé n’est pas un incident');
});

test('la fenêtre de lecture garde des températures et seuils absolus',()=>{
  assert.deepEqual(domain([40,41,54],true),[30,60]);
  assert.deepEqual(domain([3,5,8,42],false),[0,50]);
  assert.deepEqual(domain([93,100],false),[0,100]);
  assert.deepEqual(domain([39,50,110],true),[30,110]);
  for(const [low,high] of [[30,60],[60,90],[80,130],[90,115]]) {
    const stops=curveStops(high,[75,85],false,low);
    assert.equal(stops[0][1],colors[toneAt(low,[75,85])]);
    assert.equal(stops.at(-1)[1],colors[toneAt(high,[75,85])]);
    assert.ok(stops.every(([p])=>p>=0&&p<=1));
    if(low<75 && high>75) assert.ok(stops.some(([p,c])=>c===colors.warning&&Math.abs(low+p*(high-low)-75)<1e-6));
  }
});

test('la barre 1 garde une unité et un nom accessibles, sans inventer de zéro',()=>{
  const root={append(child){this.child=child}};
  const old=globalThis.document;
  try {
    globalThis.document={createElement:()=>({dataset:{},setAttribute(key,v){this[key]=v}})};
    assert.equal(bar(root,{label:'Disque',value:null,max:65}),null);
    const meter=bar(root,{label:'Disque 1',value:55,max:65,unit:'°C',thresholds:[45,55]});
    assert.equal(root.child,meter);
    assert.equal(meter.dataset.bar,'1');
    assert.equal(meter.dataset.tone,'critical');
    assert.equal(meter.value,55);
    assert.equal(meter.max,65);
    assert.equal(meter['aria-label'],'Disque 1');
    assert.equal(meter['aria-valuetext'],'55 °C');
  } finally {globalThis.document=old}
});

test('la durée du NAS distingue absence, démarrage récent, fonctionnement et perte de liaison',t=>{
  const createElement=()=>({dataset:{},children:[],append(el){this.children.push(el)}});
  globalThis.document={createElement};
  t.after(()=>delete globalThis.document);
  const reading=(uptime,stale=null)=>{
    const list=createElement();
    nasDetail({list,data:{stale:{dsm:stale}},x:{cpu:91,ram:23,latency:1,uptime}});
    const row=list.children.find(el=>el.className==='fact');
    return [row.children[1].textContent,row.children[1].dataset.tone];
  };
  for(const bad of [null,undefined,-1,NaN])assert.deepEqual(reading(bad),['Indisponible','unknown']);
  assert.deepEqual(reading(0),['Depuis 0 s','good']);
  assert.deepEqual(reading(360),['Depuis 6 min','good']);
  assert.deepEqual(reading(867599),['Depuis 10 j 0 h','good']);
  assert.deepEqual(reading(360,100),['Connexion à confirmer','unknown']);
});

test('l’espace libre du NAS ne s’arrondit pas à zéro quand il reste des octets',t=>{
  const createElement=()=>({dataset:{},children:[],append(el){this.children.push(el)},setAttribute(k,v){this[k]=v}});
  globalThis.document={createElement};
  t.after(()=>delete globalThis.document);
  const reading=(free,total)=>{
    const list=createElement();
    nasDetail({list,data:{},x:{uptime:1,latency:1,volume:{free,total}},compare(){},
      format:n=>n.toLocaleString('fr-FR',{maximumFractionDigits:2})});
    const row=list.children.find(el=>el.className==='capacity');
    return row.children.find(el=>el.className==='keys').children[1].textContent;
  };
  assert.equal(reading(20,1000),'20 o sur 1 ko');
  assert.equal(reading(4096,2e12),'4,1 ko sur 2 To');
  assert.equal(reading(0,1e9),'0 Mo sur 1 Go');
  assert.equal(reading(12.5e6,50e9),'12,5 Mo sur 50 Go');
});

test('la fenêtre RAID choisit les seuils de la Sonde ou ceux de l’ancien modèle',t=>{
  const createElement=()=>({dataset:{},children:[],append(el){this.children.push(el)},setAttribute(k,v){this[k]=v}});
  globalThis.document={createElement};
  t.after(()=>delete globalThis.document);
  const reading=(disk,temp,stale=false)=>{
    const list=createElement();
    raidDetail({list,data:{disks:[{slot:1,state:'sync',temp,ok:true,...disk}],stale:{raid:stale}},x:'healthy'});
    const meter=list.children.find(el=>el.className==='drive').children[1];
    if(!meter)return null;
    const gauge=meter.children[0];
    assert.equal(gauge.dataset.tone,meter.dataset.tone);
    return [gauge.dataset.tone,gauge.max];
  };
  const nvme={power:{kind:'nvme'},display:'Banc · n° 1'};
  assert.deepEqual(reading(nvme,56),['good',85]);
  assert.deepEqual(reading(nvme,65),['warning',85]);
  assert.deepEqual(reading(nvme,75),['critical',85]);
  assert.deepEqual(reading(nvme,75,true),['unknown',85]);
  assert.deepEqual(reading({power:{kind:'ata'},model:'NVMe'},56),['critical',65]);
  assert.deepEqual(reading({model:'NVMe'},56),['good',85]);
  assert.deepEqual(reading({},45),['warning',65]);
  assert.equal(reading(nvme,null),null);
});

test('La fenêtre RAID conserve la panne SMART quand la grappe expire',async t=>{
  const createElement=()=>({dataset:{},children:[],append(el){this.children.push(el)},setAttribute(k,v){this[k]=v}});
  const controller=new AbortController();
  const original=globalThis.fetch;
  globalThis.document=Object.assign(new EventTarget(),{createElement});
  globalThis.window=new EventTarget();
  t.after(()=>{
    controller.abort();
    globalThis.fetch=original;
    delete globalThis.window;
    delete globalThis.document;
  });
  const calls=[];
  globalThis.fetch=async route=>{
    calls.push(route);
    return {status:200,json:async()=>({now:100,expires:150,reste_ms:30000,raidUntil:114,disks:[
      {slot:1,display:'Modèle du banc',state:'sync',smartAt:99,smartUntil:130,ok:false}
    ]})};
  };
  const options={id:'raid',source:{monitoring:true},signal:controller.signal,detail(){},
    data:{timestamp:100,observed:{raid:100},raidUntil:114,raidSmart:false,raidSmartUntil:130},x:'healthy'};
  const render=now=>{
    const list=createElement();
    raidDetail({...options,list,now});
    return list.children.find(item=>item.className==='drive')?.children[0].children;
  };
  assert.equal(render(100000),undefined);
  await new Promise(resolve=>setImmediate(resolve));
  const [name,info]=render(100000);
  assert.equal(name.textContent,'Modèle du banc');
  assert.match(info.textContent,/Synchronisé · Erreur SMART/);
  const [unknown,failure]=render(114000);
  assert.equal(unknown.textContent,'Emplacement 1');
  assert.equal(unknown.dataset.tone,'critical');
  assert.match(failure.textContent,/Appartenance inconnue · Erreur SMART/);
  assert.deepEqual(calls,['/api/monitoring/raid']);
});

test('Freebox convertit les octets par seconde et conserve les bits par seconde',()=>{
  for(const [raw,unit,result] of [[0,'B/s','0'],[1,'B/s','0,000008'],[600,'B/s','0,0048'],
    [80000,'B/s','0,64'],[125000000,'B/s','1\u202f000'],[1,'bit/s','0,000001'],
    [8000000000,'bit/s','8\u202f000'],[700000000,'bit/s','700']])
    assert.equal(megabits(raw,unit),result);
  for(const n of [null,undefined,'0',-1,NaN,Infinity]) assert.equal(megabits(n,'B/s'),null);
  for(const n of [null,undefined,'0',-1,NaN,1.5]) assert.equal(missedCalls(n),'Indisponible');
  assert.equal(missedCalls(0),'0');
  assert.equal(missedCalls(2),'2');
});

test('un taux nécessite un périmètre commun et un total strictement positif',()=>{
  assert.equal(percentage(0,8),0);
  assert.equal(percentage(1,8),12.5);
  assert.equal(percentage(5,5),100);
  for(const [part,total] of [[0,0],[1,null],[null,1],[-1,2],[3,2],[NaN,1],[1,Infinity],['1',2]])
    assert.equal(percentage(part,total),null);
});

test('heures de relevé et durées conservent leurs unités et leur précision',()=>{
  assert.equal(hourMinute(3660,'UTC'),'01:01');
  assert.equal(hourMinute(3660,'Europe/Paris'),'02:01');
  assert.equal(hourMinute(8640000000001,'UTC'),null);
  for(const n of [null,undefined,-1,1.1,'1',NaN]) {
    assert.equal(hourMinute(n,'UTC'),null);
    assert.equal(duration(n),null);
  }
  for(const [seconds,expected] of [[0,'< 1 min'],[60,'1 min'],[3720,'1 h 2 min'],[90000,'1 j 1 h']])
    assert.equal(duration(seconds),expected);
  assert.equal(duration(0,{showSeconds:true}),'0 s');
  assert.equal(duration(59,{showSeconds:true}),'59 s');
  assert.equal(duration(60,{showSeconds:true}),'1 min');
});

test('les cellules, la période et les faits restent paginables indépendamment',t=>{
  const createElement=()=>({dataset:{},children:[],append(el){this.children.push(el)}});
  globalThis.document={createElement};
  t.after(()=>delete globalThis.document);
  const list=createElement();
  const cells=indicators(list,[{label:'Valides',value:0,total:2,tone:'good'}],
    {stale:true,period:'4 dernières heures',note:'Relevé ancien'});
  const figure=cells.children[0].children[0];
  assert.equal(figure.dataset.tone,'unknown');
  assert.deepEqual(figure.children.map(el=>el.textContent),['0',' / ','2']);
  facts(list,[{label:'Fichiers',value:0,tone:'good'},{label:'Source',detail:'Absente',value:null}]);
  facts(list,[{label:'Santé',value:'Sain',tone:'good'}],{stale:true});
  assert.deepEqual(list.children.map(el=>el.className),['indicators','section-title','fact','fact','fact']);
  assert.deepEqual(list.children[1].children.map(el=>el.textContent),['4 dernières heures','Relevé ancien']);
  assert.deepEqual(list.children.slice(2).map(el=>el.children[1].textContent),[0,'Indisponible','Sain']);
  assert.deepEqual(list.children.slice(2).map(el=>el.children[1].dataset.tone),['good','unknown','unknown']);
});

test('Tautulli parcourt la même journée de semaine malgré les cases vides',()=>{
  let focus;
  const buttons=[];
  const element=(_,tag)=>{
    const node={style:{},dataset:{},setAttribute(){},append(){},focus(){focus=node.dataset.date;node.onfocus()}};
    if(tag==='button')buttons.push(node);
    return node;
  };
  const history={'2026-06-30':2,'2026-07-01':3,'2026-07-07':0,'2026-07-21':1,'2026-07-22':4};
  activityMap({element,history,date:new Date('2026-12-31T12:00:00Z'),content:{querySelector(){return null}},formatCount:String});
  const cells=Object.fromEntries(buttons.map(b=>[b.dataset.date,b]));
  assert.deepEqual(Object.keys(cells),Object.keys(history));
  cells['2026-06-30'].focus();
  for(const [key,expected] of [
    ['ArrowRight','2026-07-07'],['ArrowRight','2026-07-21'],['ArrowRight','2026-07-21'],
    ['ArrowLeft','2026-07-07'],['ArrowUp','2026-07-01'],['ArrowDown','2026-07-07']
  ]){
    cells[focus].onkeydown({key,preventDefault(){}});
    assert.equal(focus,expected,key);
    assert.deepEqual(Object.keys(cells).filter(d=>cells[d].tabIndex===0),[expected]);
  }
});
