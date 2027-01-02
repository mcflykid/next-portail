'use strict';
const assert=require('node:assert/strict');
const {test}=require('node:test');
const {gridService,measurement,phases,origin,localPage,clockAlignment}=require('./measure.cjs');

test('Horloge, un pixel physique exact dans les deux sens, y compris à double densité',()=>{
  // Les pointes sont symétriques. Leur médiane dans la capture est la ligne 32,5.
  for(const [sign,top,digits] of [[1,1.25,[28,39]],[-1,.5,[26,37]]]) {
    for(const density of [1,2]) {
      const bounds={edgeTop:top/density,edgeBottom:(65.25-top)/density,faceHeight:65.25/density};
      const result=clockAlignment(bounds,66,digits);
      assert.equal(result.withinPixel,true,String(result.delta));
      assert.equal(result.delta,sign);
    }
  }
});

test('Horloge, la moindre dérive mesurée au-delà de chaque limite est refusée',()=>{
  for(const [sign,digits] of [[1,[28,39]],[-1,[26,37]]]) {
    const at=shift=>clockAlignment({edgeTop:1.25,edgeBottom:64+shift,faceHeight:65.25},66,digits);
    for(const step of [2**-40,1/64,1]) {
      assert.equal(at(sign*step).withinPixel,true);
      assert.equal(at(-sign*step).withinPixel,false);
    }
  }
});

// Projection de référence du serveur, sans le raccourci facultatif GitHub.
const expected=['cpu','ram','raid','settings','storage','dockhand',null,'beszel','freebox-delta',
  null,'homebridge','myelectricaldata','weather','freetv','date','dsm','tautulli','releases','clock',
  'plex','seerr','bookorbit','agregarr','freshrss','posterizarr','radarr','sonarr','c411',null,
  'prowlarr','deemix',null,null,'cloudflare','airvpn','c411-site','alerts'];
const catalog=theme=>new Map(expected.filter(Boolean).filter(k=>k!=='settings' && k!=='date').map(k=>[k,k==='clock'?
  {interface:{apparence:{theme_decor:theme}}}:{}]));
const file=name=>Buffer.from(name);
const ids='airvpn alerts bookorbit c411 cpu deemix dockhand dsm freebox-delta myelectricaldata plex radarr raid ram releases seerr settings sonarr storage tautulli weather'.split(' ');

test('La projection publique conserve les réservations et ne sert que les rangs de la collection choisie',()=>{
  const active=catalog('espace');
  const grid=gridService(active,file);
  const read=url=>grid.resolve(origin+url)?.toString();
  assert.deepEqual(JSON.parse(read('/api/positions')),{positions:expected});
  assert.deepEqual([1,2,3,4,5,6].map(i=>read('/decors/espace/0'+i+'.webp')),
    [1,2,3,4,6,5].map(i=>'espace/0'+i+'.webp'));
  for(const name of ['/api/positions?x','/api/reglages','/api/positions/','/themes/espace/01.webp',
    '/decors/espace/07.webp','/decors/espace/01.webp?x','/decors/espace/theme.yaml','/decors/nature/01.webp'])
    assert.equal(read(name),undefined);
  assert.equal(grid.resolve('https://autre.invalid/api/positions'),undefined);
  active.set('github',{});
  const full=gridService(active,file);
  assert.equal(full.positions[31],'github');
  assert.equal(full.resolve(origin+'/decors/espace/05.webp').toString(),'espace/05.webp');
  assert.equal(full.resolve(origin+'/decors/espace/06.webp'),undefined);
  assert.equal(grid.positions[31],null);
});

test('Les natifs persistent, le thème nul laisse la matière et une absence rend sa propre case libre',()=>{
  const active=catalog(null);
  for(const id of ['alerts','weather','sonarr']) active.delete(id);
  const grid=gridService(active,()=>assert.fail('lecture de décor inattendue'));
  assert.deepEqual(grid.positions,expected.with(26,null));
  assert.equal(grid.resolve(origin+'/decors/espace/01.webp'),undefined);
  assert.equal(gridService(catalog(undefined),file).resolve(origin+'/decors/espace/01.webp').toString(),'espace/01.webp');
  assert.equal(gridService(catalog('nature'),file).resolve(origin+'/decors/nature/01.webp').toString(),'nature/01.webp');
  assert.throws(()=>gridService(catalog('../prive'),file));
});

test('Diagnostic du mouvement, seule la date de la démo doit être figée',async()=>{
  const {runInNewContext}=require('node:vm');
  const {EventEmitter}=require('node:events');
  const native={performance:{},setTimeout(){},requestAnimationFrame(){},cancelAnimationFrame(){}};
  const globals={...native};
  const page=Object.assign(new EventEmitter(),{
    setDefaultTimeout(){},
    clock:{setFixedTime(){assert.fail('Cette horloge remplace aussi les trames du navigateur')}},
    addInitScript(fn,at){runInNewContext('('+fn.toString()+')('+at+')',globals)}
  });
  const context={routeWebSocket(){},route(){},newPage:()=>page,close(){}};
  const browser={browserType:()=>({name:()=>'chromium'}),newContext:()=>context};
  const demo={fixtures:{timestamp:100},nativeFrames:true,grid:{}};
  await localPage(browser,demo,'desktop',[],()=>{});
  for(const [name,value] of Object.entries(native))assert.equal(globals[name],value);
  const clock=globals.Date;
  assert.equal(clock.now(),100000);
  assert.equal(+new clock(),100000);
  assert.equal(clock(),new Date(100000).toString());
  assert.equal(+new clock(0),0);
  assert.equal(+new clock('2027-01-01T00:00:00Z'),clock.UTC(2027,0,1));
});

test('Les deux bancs partagent les mêmes routes en lecture seule et les vrais volumes',async()=>{
  const grid=gridService(catalog('espace'),file);
  const errors=[],requests=[];
  let handler;
  const {EventEmitter}=require('node:events');
  const page=Object.assign(new EventEmitter(),{setDefaultTimeout(){},clock:{setFixedTime(){}}});
  const context={routeWebSocket(){},route(_,fn){handler=fn},newPage:()=>page,close:()=>page.emit('close')};
  const browser={browserType:()=>({name:()=>'chromium'}),newContext:()=>context};
  const demo={fixtures:{timestamp:100},grid,resolve:()=>assert.fail('lecture hors du service')};
  await localPage(browser,demo,'desktop',errors,(...row)=>{requests.push(row)});
  const call=(name,method='GET')=>handler({request:()=>({url:()=>origin+name,method:()=>method}),
    fulfill:result=>result,abort:()=>false});
  const positions=await call('/api/positions'),image=await call('/decors/espace/05.webp');
  assert.equal(positions.contentType,'application/json');
  assert.deepEqual(JSON.parse(positions.body),{positions:expected});
  assert.equal(image.contentType,'image/webp');
  assert.equal(image.body.toString(),'espace/06.webp');
  assert.deepEqual(requests,[['/api/positions',positions.body.length],['/decors/espace/05.webp',image.body.length]]);
  assert.deepEqual(errors,[]);
  assert.equal(await call('/api/positions','POST'),false);
  assert.equal(await call('/api/reglages'),false);
  assert.equal(await call('/decors/espace/07.webp'),false);
  assert.equal(errors.length,3);
  page.emit('console',{type:()=>'warning',args:()=>['grille'],text:()=>'grille'});
  assert.equal(errors.length,4);
  assert.equal(errors.at(-1),'warning grille');
  // Les avertissements remontent immédiatement, sans compteur différé.
  assert.equal(page.listenerCount('close'),0);
  await context.close();
  assert.equal(page.listenerCount('close'),0);
});

test('T8 garde 352 parcours avec les 21 cibles dont Réglages, et refuse une grille déplacée',()=>{
  const grid=gridService(catalog(null),file);
  const mode=measurement({grid},'1.65.1');
  const startup={motion:true,dials:37,ids,grid:{
    keys:expected.filter(Boolean),positions:expected,inert:true,active:true,center:expected.slice(16,21),
    clock:{x:195,y:422,size:50},plex:{x:257,y:422,size:50},width:390,height:844
  }};
  const run=state=>{
    const errors=[];
    const result=phases(state,mode,errors);
    assert.deepEqual(errors,[]);
    return result;
  };
  assert.deepEqual(Object.values(run(startup)).map(s=>s.length),[19,14,7]);
  mode.priority=[...mode.priority,'alerts'];
  mode.expected={ids:ids.filter(id=>id!=='settings'),keys:expected.filter(Boolean).sort()};
  const series=run(startup);
  assert.deepEqual(Object.values(series).map(s=>s.length),[20,16,8]);
  assert(!series.first.includes('settings'));
  assert.equal(Object.values(series).flat().length*8,352);
  for(const change of [{positions:expected.with(31,'github')},{inert:false},{active:false},
    {positions:expected.with(18,null)},{clock:{x:195,y:410,size:50}}])
    assert.throws(()=>run({...startup,grid:{...startup.grid,...change}}));
  assert.throws(()=>run({...startup,ids:ids.filter(k=>k!=='settings')}));
  assert.throws(()=>run({...startup,dials:36}));
});
