'use strict';
const assert = require('node:assert/strict');
const {test} = require('node:test');
const {EventEmitter} = require('node:events');
const vm = require('node:vm');
const {watchTarget, holdMs} = require('./early-close.cjs');
const {origin} = require('./measure.cjs');

const revision='a'.repeat(20);
const urls={airvpn:'/icons/vpn-map.svg', bookorbit:'/nouveautes.json?v='+revision,
  weather:'/meteo.json', plex:'/details-plex.json?v='+revision};

// Le pilote et le document avancent séparément. Ne jamais soustraire
// un temps du pilote à un horodatage de la page.
async function trial(id, updating, fault='', count=2) {
  const page=new EventEmitter();
  const index={versions:{additions:revision,plex:revision},plex:Array(count)};
  const sample={id,errors:[]};
  const observe=watchTarget(page,id,index,updating);
  const request={url:()=>origin+urls[id],method:()=>fault==='method'?'POST':'GET'};
  const wrong={...request,url:()=>request.url().replace(revision,'b'.repeat(20))};
  const track={events:[],frameSamples:3,distancePx:0,peakDistancePx:fault==='drift'?1.01:1};
  const event=(type,time)=>track.events.push({type,time,hit:fault!==type});
  const image=id==='airvpn';
  let present=image || fault==='initial', load;
  const target={checkVisibility:options=>!(options.checkOpacity && fault==='transparent'),
    addEventListener(type,fn){if(type==='load') load=fn},
    getBoundingClientRect:()=>({width:10,height:10})};
  const document={timeline:{currentTime:10000},querySelector:s=>{
    assert(s.includes(id) && (id!=='plex' || s.includes(count===1?'plex-single':'plex-carousel')));
    if(!present || (fault==='fleeting' && document.timeline.currentTime!==10003)) return null;
    return fault==='replace'?{...target}:target;
  }};
  let now=10000;
  const context=vm.createContext({window:{closeTrack:track},document,
    performance:{now:()=>++now},getComputedStyle:()=>({visibility:'visible',display:'block',opacity:'1'})});
  function run(fn,arg) {
    context.arg=arg;
    return vm.runInContext('('+fn.toString()+')(arg)',context);
  }
  page.evaluate=(fn,arg)=>{
    if(fn.name==='trackButton') return {x:2,y:4};
    if(arg===id) return {...track,closed:true,focusReturned:true};
    return run(fn,arg);
  };
  page.waitForFunction=(fn,arg)=>{
    if(fault==='released') event('pointerup',10002);
    for(const time of [10002,10002,10003,10003,10004,10004,10005]) {
      document.timeline.currentTime=time;
      now=time;
      if(run(fn,arg)) return;
    }
    throw Error('Aucun rendu');
  };
  page.locator=()=>({waitFor(){}});
  page.mouse={move(){},down(){event('pointerdown',now)},up(){event('pointerup',++now);event('click',++now)}};
  const start=()=>page.emit('request',fault==='revision'?wrong:request);
  if(!updating || fault==='early') start();
  const reply=()=>{
    if(updating && fault!=='early') start();
    if(fault==='duplicate') start();
    page.emit('response',{request:()=>fault==='identity'?{...request}:request,status:()=>fault==='status'?503:200});
    page.emit(fault==='abort'?'requestfailed':'requestfinished',fault==='finished'?{...request}:request);
    present=fault!=='deferred';
    if(image && fault!=='no-load') load?.({isTrusted:true});
  };
  if(fault==='before') reply();
  await observe(null,sample,()=>{
    if(fault==='blocked') return new Promise(()=>{});
    if(!['before','none'].includes(fault)) reply();
  });
  return sample;
}

test('la compatibilité demande un rendu sous appui pour les quatre ressources froides et les actualisations',async()=>{
  assert.equal(holdMs,120);
  for(const id of Object.keys(urls)) {
    for(const updating of id==='airvpn'?[false]:[false,true]) {
      for(const count of id==='plex'&&updating?[1,2]:[2]) {
        const sample=await trial(id,updating,'',count);
        assert.deepEqual(sample.errors,[]);
        assert(sample.received && sample.renderedDuringPress);
        assert.equal(sample.peakDistancePx,1);
      }
    }
  }
});

test('la révision et les identités de la requête, de la réponse 200 et de la fin sont indivisibles',async()=>{
  for(const fault of ['early','method','identity','finished','status','duplicate','abort','revision']) {
    const sample=await trial('plex',true,fault);
    assert(!sample.received && sample.errors.length>0,fault);
  }
  assert(!(await trial('weather',false,'before')).received);
});

test('ni une image non chargée ni un rendu hors appui ni un geste invalide ne passent',async()=>{
  assert((await trial('airvpn',false,'no-load')).errors.length>0);
  for(const fault of ['initial','deferred','released','pointerdown','pointerup','click','drift']) {
    const sample=await trial('weather',true,fault);
    assert(sample.errors.length>0,fault);
    if(fault==='deferred') assert(sample.received && !sample.renderedDuringPress);
  }
});

test('la garde ferme l’appui sans réponse ou si le déclenchement reste bloqué',async t=>{
  let expire;
  t.mock.method(globalThis,'setTimeout',(fn,ms)=>{
    assert.equal(ms,4500);
    expire=fn;
  });
  const flush=()=>new Promise(resolve=>setImmediate(resolve));
  for(const fault of ['none','blocked']) {
    expire=null;
    const pending=trial('weather',true,fault);
    await flush();
    expire();
    const sample=await Promise.race([pending,flush()]);
    assert(sample?.released && !sample.received && sample.errors.length>0,fault);
  }
});

for(const [fault,label] of [['transparent','parent transparent'],['fleeting','cible fugitive'],['replace','cible remplacée']]) {
  test('rendu refusé avec '+label,async()=>{
    const sample=await trial('weather',true,fault);
    assert(sample.received && !sample.renderedDuringPress && sample.errors.length>0);
  });
}

test('deux trames distinctes sont requises après la notification de fin',async()=>{
  const visible=await trial('weather',true);
  assert.deepEqual([...visible.targetFrames],[10003,10004]);
});
