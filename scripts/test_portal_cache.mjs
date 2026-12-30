import {test} from 'node:test';
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {readSheet,reconcileSheets,readPortal,suspendSheets,referenceClock} from '../site/portal/cache.js';

const version=body=>createHash('sha256').update(body).digest('hex').slice(0,20);
const first='[1]',second='[2]';
const read=body=>readSheet('demo',version(body),'demo');

test.afterEach(()=>reconcileSheets({}));

test('refuse une fiche météo modifiée à longueur identique',async()=>{
  const original=globalThis.fetch;
  const raw='{"temp":10}';
  try {
    globalThis.fetch=async()=>new Response(raw);
    const options={revision:version(raw)};
    assert.equal((await readPortal('meteo.json',options)).value.temp,10);
    globalThis.fetch=async()=>new Response('{"temp":11}');
    await assert.rejects(readPortal('meteo.json',options),{name:'RevisionMismatch'});
  } finally {globalThis.fetch=original}
});

test('heure du serveur, réponse âgée et reprise sans horloge fiable',()=>{
  let mono=0,wall=9000000;
  const clock=referenceClock(()=>mono,()=>wall);
  const date='Thu, 01 Jan 1970 01:00:00 GMT';
  assert.equal(clock.now(),wall);
  clock.sync(date,'20');
  assert.equal(clock.now(),3620000);
  mono+=1000;
  wall+=7200000;
  clock.sync(null);
  assert.equal(clock.now(),3621000);
  mono+=3600001;
  wall-=7200000;
  assert.equal(clock.now(),7221001);
  clock.sync(date,'-2');
  assert.equal(clock.now(),3600000);
});

test('la veille annule les fiches en cours et conserve les fiches validées',async t=>{
  let count=0;
  t.mock.method(globalThis,'fetch',async(_, {signal})=>{
    if(++count===2) return new Promise((_,reject)=>signal.addEventListener('abort',()=>reject(signal.reason)));
    return new Response(first);
  });
  const retained=await read(first);
  const pending=readSheet('slow',version(first),'slow');
  suspendSheets();
  await assert.rejects(pending,{name:'AbortError'});
  assert.equal(await read(first),retained);
  assert.deepEqual((await readSheet('slow',version(first),'slow')).items,[1]);
  assert.equal(count,3);
});

test('lecture et annulation sans les méthodes statiques récentes',async t=>{
  t.mock.method(AbortSignal,'any',()=>{throw Error('non pris en charge')});
  t.mock.method(AbortSignal,'timeout',()=>{throw Error('non pris en charge')});
  t.mock.method(globalThis,'fetch',async()=>new Response(first));
  assert.deepEqual((await read(first)).items,[1]);
  const controller=new AbortController();
  const pending=readPortal('demo',{signal:controller.signal});
  controller.abort();
  await assert.rejects(pending,{name:'AbortError'});
});

test('refuse la fiche quand sa révision est invérifiable',async t=>{
  t.mock.method(globalThis,'fetch',async()=>new Response(second));
  const original=Object.getOwnPropertyDescriptor(globalThis,'crypto');
  try {
    Object.defineProperty(globalThis,'crypto',{configurable:true,value:{}});
    await assert.rejects(read(first),/Vérification indisponible/);
  } finally {
    Object.defineProperty(globalThis,'crypto',original);
  }
});

test('ne conserve pas une fiche rejetée par le module',async t=>{
  const fetch=t.mock.method(globalThis,'fetch',async()=>new Response(first));
  await assert.rejects(readSheet('demo',version(first),'demo',()=>false),/incohérente/);
  assert.deepEqual((await read(first)).items,[1]);
  assert.equal(fetch.mock.callCount(),2);
});

test('partage la requête puis la fiche jusqu’au retrait de la source',async t=>{
  const fetch=t.mock.method(globalThis,'fetch',async()=>new Response(first));
  const a=read(first),b=read(first);
  assert.equal(a,b);
  assert.deepEqual((await a).items,[1]);
  reconcileSheets({demo:version(first)});
  await read(first);
  assert.equal(fetch.mock.callCount(),1);
  reconcileSheets({});
  await read(first);
  assert.equal(fetch.mock.callCount(),2);
});

test('ignore une ancienne réponse qui arrive après le nouveau relevé',async t=>{
  let release;
  const fetch=t.mock.method(globalThis,'fetch',async()=>new Response(second));
  fetch.mock.mockImplementationOnce(()=>new Promise(resolve=>{release=resolve}));
  const pending=read(first);
  reconcileSheets({demo:version(second)});
  const fresh=await read(second);
  release(new Response(first));
  await assert.rejects(pending,{name:'AbortError'});
  assert.equal(await read(second),fresh);
  assert.equal(fetch.mock.callCount(),2);
});

test('réessaie après une erreur réseau, HTTP ou une révision incohérente',async t=>{
  const fetch=t.mock.method(globalThis,'fetch',async()=>new Response(first));
  for(const failure of [()=>Promise.reject(new TypeError()),()=>new Response('',{status:503}),()=>new Response(second)]) {
    fetch.mock.mockImplementationOnce(failure);
    await assert.rejects(read(first));
  }
  assert.deepEqual((await read(first)).items,[1]);
  assert.equal(fetch.mock.callCount(),4);
});

test('une feuille partagée reprend pour son propriétaire actif, jamais après retrait',async t=>{
  const before=Object.fromEntries(['location','document'].map(k=>[k,Object.getOwnPropertyDescriptor(globalThis,k)]));
  t.after(()=>{
    for(const [key,descriptor] of Object.entries(before)) {
      if(descriptor) Object.defineProperty(globalThis,key,descriptor);
      else delete globalThis[key];
    }
  });
  const {loadStyle,retryAssets}=await import('../site/portal/cache.js');
  globalThis.location=new URL('https://mock.invalid/');
  globalThis.document={hidden:true,createElement:()=>({remove(){this.isConnected=false}}),
    head:{append(link){link.isConnected=true}}};
  t.mock.method(globalThis,'setTimeout',fn=>fn());
  const link=loadStyle('/portal/carousel.css','additions');
  link.onerror();
  document.hidden=false;
  retryAssets(new Set(['additions']),true);
  assert.ok(link.isConnected);
  assert.match(link.href,/retry=1/);
  document.hidden=true;
  link.onerror();
  document.hidden=false;
  retryAssets(new Set(['weather']),true);
  assert.ok(!link.isConnected);
});
