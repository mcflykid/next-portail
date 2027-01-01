'use strict';
const assert=require('node:assert/strict');
const {test}=require('node:test');
const {gridService}=require('./measure.cjs');
const {requestPath,checkGrid,checkNative}=require('./safari.cjs');

const all='cpu ram raid storage dockhand beszel freebox-delta homebridge myelectricaldata freetv dsm tautulli releases plex seerr bookorbit agregarr freshrss posterizarr radarr sonarr c411 prowlarr deemix cloudflare airvpn c411-site';
const fixture=theme=>{
  const catalog=new Map(all.split(' ').map(k=>[k,{}]));
  catalog.set('clock',{interface:{apparence:{theme_decor:theme}}});
  return gridService(catalog,name=>Buffer.from(name));
};

test('Safari refuse les paramètres, autres collections, rangs et routes privées',()=>{
  const host='127.0.0.1:12345';
  const ask=(grid,url,patch={})=>requestPath({method:'GET',url,headers:{host},socket:{remoteAddress:'127.0.0.1'},...patch},host,grid);
  for(const name of ['espace','nature']){
    const grid=fixture(name),prefix='/decors/'+name+'/';
    for(const url of ['/api/positions','/api/reglages',prefix+'01.webp',prefix+'06.webp']){
      assert.equal(ask(grid,url),url);
      for(const patch of [{method:'PATCH'},{headers:{host,origin:'https://autre.invalid'}},
        {headers:{host,'content-length':'1'}}])assert.equal(ask(grid,url,patch),null);
      assert.equal(ask(grid,url+'?x'),null);
      assert.equal(ask(undefined,url),null);
    }
    for(const url of ['/api/reglages/login','/api/reglages/logout','/api/positions/','/api/positions.json',
      '/themes/'+name+'/01.webp',prefix+'00.webp',prefix+'07.webp',prefix+'theme.yaml',
      '/decors/'+(name==='espace'?'nature':'espace')+'/01.webp'])assert.equal(ask(grid,url),null);
  }
  assert.equal(ask(fixture(null),'/decors/espace/01.webp'),null);
});

test('Les 25 gestes historiques restent présents et deux fiches natives sont attendues',()=>{
  const grid=fixture('espace');
  const ids='airvpn alerts bookorbit c411 cpu deemix dockhand dsm freebox-delta myelectricaldata plex radarr raid ram releases seerr settings sonarr storage tautulli weather'.split(' ');
  const p=grid.positions;
  const startup={motion:true,dials:37,ids,grid:{inert:true,images:true,positions:p,keys:p.filter(Boolean),
    center:p.slice(15,22),clock:{x:720,y:455,size:100},plex:{x:836,y:455,size:100},width:1440,height:910}};
  const sequence=checkGrid(startup,grid);
  assert.deepEqual(sequence.close.slice(0,19),ids.filter(k=>k!=='alerts' && k!=='settings'));
  assert.deepEqual(sequence.close.slice(19),['alerts','settings']);
  assert.deepEqual(sequence.escape,['cpu','plex','bookorbit']);
  assert.deepEqual(sequence.backdrop,['airvpn','weather','plex']);
  for(const patch of [{images:false},{inert:false},{positions:p.with(31,'github')},{positions:p.with(18,null)},{positions:p.with(14,null)}])
    assert.throws(()=>checkGrid({...startup,grid:{...startup.grid,...patch}},grid));
  assert.throws(()=>checkGrid({...startup,ids:ids.slice(1)},grid));
});

test('Une indisponibilité n’est admise que pour le repli exact sans bilan publié',()=>{
  const empty={fallback:true,unavailable:true};
  assert(checkNative('alerts',empty,false));
  assert(!checkNative('alerts',empty,true));
  assert(checkNative('alerts',{report:true,unavailable:false},true));
  assert(!checkNative('alerts',{report:true,unavailable:true},true));
  assert(checkNative('settings',{unconfigured:true,unavailable:false},false));
  assert(!checkNative('settings',empty,false));
  assert(!checkNative('cpu',empty,false));
});
