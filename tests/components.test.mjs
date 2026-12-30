import {test} from 'node:test';
import assert from 'node:assert/strict';
import {toneAt,curveStops,domain,bar,colors} from '../site/portal/components.js';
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
