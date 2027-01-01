'use strict';
// Extraire sur une copie de test uniquement ce que Caddy pourrait servir.
const fs=require('node:fs');
const path=require('node:path');
const assert=require('node:assert/strict');
const {createHash}=require('node:crypto');
const [input,output,variant]=process.argv.slice(2);
assert(variant===undefined || variant==='--alerts');
const alerts=variant==='--alerts';
assert(input && output);
const root=fs.realpathSync(input);
const marker='.next-portal-rust';
assert.equal(fs.readFileSync(path.join(root,marker),'utf8'),'isolated');
const name=fs.readlinkSync(path.join(root,'current'));
assert.match(name,/^\.public-[ab]\/site$/);
const current=fs.realpathSync(path.join(root,'current'));
assert.equal(current,path.join(root,name));
assert.equal(fs.readFileSync(path.join(current,'../.owner'),'utf8'),'next-portal-public-v1');
const destination=path.join(fs.realpathSync(path.dirname(output)),path.basename(output));
assert(!destination.startsWith(root+path.sep));
const read=file=>fs.readFileSync(path.join(current,file),'utf8');
const source=file=>JSON.parse(read(file));
const data=source('cadrans.json');
// L'inventaire concerne les deux démonstrations neuves et sans historique.
// Chaque ajout à la surface publique impose une nouvelle décision explicite.
const allowed=[
  'additions','airvpn','catalogScopes','disks','docker_updates','downloads','dsm','failures',
  'freebox','galleryStatus','location','maintenance','myelectricaldata','observed','plex','raid',
  'releases','requests','stale','status','storage','system','tautulli','timestamp','uploads','vpn',
  'waiting','weatherRevision','versions',
];
if(alerts) allowed.push('alerts');
assert.deepEqual(Object.keys(data).sort(),allowed.sort());
const past=stamp=>Number.isSafeInteger(stamp)&&stamp>0&&stamp<=data.timestamp;
assert(past(data.timestamp));
const services=['freebox-delta','airvpn','raid','raid','dockhand','plex','c411','seerr','releases',
  'bookorbit','tautulli','weather','radarr','sonarr','deemix'];
const resources=['storage','storage','storage','cpu','cpu','ram','dsm','dsm','myelectricaldata'];
assert.deepEqual(Object.keys(data.status).sort(),[...new Set([...services,...resources])].sort());
for(const status of Object.values(data.status)) {
  assert.deepEqual(Object.keys(status).sort(),['attempt','lastSuccess','state']);
  assert.equal(status.state,'fresh');
  assert(past(status.attempt)&&past(status.lastSuccess)&&status.lastSuccess<=status.attempt);
}
assert.deepEqual(fs.readdirSync(current).sort(),[
  'cadrans.json','details-plex.json','details-releases.json',
  'details-requests.json','icons','index.html','meteo.json','modules','nouveautes.json','portal'
]);
// Le jeu complet active les 30 cadrans historiques et leur module partagé.
// Les réglages privés ne font jamais partie des manifestes servis.
// Seuls les rangs publics du thème actif sont lisibles par la route des décors.
// La projection statique ne doit inclure ni le paquet complet ni les manifestes.
const files=fs.readdirSync('site',{recursive:true})
  .filter(file=>file!=='themes' && !file.startsWith('themes/'))
  .filter(file=>alerts || (file!=='modules/alerts' && !file.startsWith('modules/alerts/')));
const generated=['cadrans.json','details-plex.json','details-releases.json',
  'details-requests.json','meteo.json','nouveautes.json','portal/modules.txt'];
const tree=fs.readdirSync(current,{recursive:true});
assert.deepEqual(tree.sort(),[...files,...generated].sort());
for(const filename of tree){
  const item=fs.lstatSync(path.join(current,filename));
  assert(item.isDirectory() || item.isFile());
  assert(!filename.split(path.sep).some(f=>f.startsWith('.')));
  if(!generated.includes(filename)){
    const original=path.join('site',filename);
    assert.equal(item.isFile(),fs.lstatSync(original).isFile());
    if(item.isFile() && !filename.endsWith('/module.json')){
      assert(fs.readFileSync(path.join(current,filename)).equals(fs.readFileSync(original)),filename);
    }
  }
  if(item.isFile() && /\.(js|json|txt|css|html)$/.test(filename)){
    assert.doesNotMatch(read(filename),/private-sentinel-test|hidden-example|Livres audio|array-example|device-example/);
  }
}
const rows=read('portal/modules.txt').split('\n');
assert.equal(rows.shift(),'catalog-v1');
assert.equal(rows.pop(),'');
const expected=fs.readdirSync('site/modules').filter(id=>alerts || id!=='alerts').sort();
assert.equal(expected.length,alerts?32:31);
assert.deepEqual(rows.map(row=>row.split(' ')[0]),expected);
for(const line of rows){
  const [id,encoded]=line.split(' ');
  const prefix='modules/'+id+'/';
  const manifest=read(prefix+'module.json');
  assert.equal(line,id+' '+Buffer.from(manifest).toString('base64'));
  const decoded=JSON.parse(Buffer.from(encoded,'base64'));
  assert.deepEqual(decoded,JSON.parse(manifest));
  const keys=['name','url','icon','access','order','portrait','short','dial','refreshSeconds',
    'category','color','size','placement','interface','revision','assets'];
  if(id==='clock'){
    keys.push('brand');
    assert.equal(decoded.brand,'next','Signature par défaut de la démo AppData');
  }
  assert(Object.keys(decoded).every(key=>keys.includes(key)),id);
  if(decoded.url)assert.equal(decoded.url,'https://'+id+'.example.invalid/');
  const assets=[...(decoded.icon?[decoded.icon]:[]),...decoded.assets];
  assert.deepEqual(fs.readdirSync(path.join(current,prefix)).sort(),['module.json',...assets].sort());
  const digest=createHash('sha256');
  for(const file of assets)digest.update(fs.readFileSync(path.join(current,prefix,file)));
  if(id==='clock')digest.update('portal-brand-next');
  assert.equal(decoded.revision,digest.digest('hex').slice(0,16),id);
}
for(const key of ['history','_report','_providers','_notifications','incidents','gallerySamples','library_count','_bookScope','operation','debug','secrets']){
  assert(!Object.hasOwn(data,key),key);
}
assert.deepEqual(data.failures,{});
assert.deepEqual(Object.keys(data.versions).sort(),['additions','plex','releases','requests']);
assert.deepEqual(data.downloads,{count:1,speed:12000,stalled:false,eta:3750,sharing:3,freeBytes:137438953472});
assert.deepEqual(data.uploads,{count:1,speed:2000});
assert.equal(data.waiting,0);
assert.deepEqual(data.freebox,{down:80000,up:600,bandwidth_down:8000000000,bandwidth_up:700000000,uptime:200000,missed:2});
for (const [key,version] of Object.entries({...data.versions,weather:data.weatherRevision})){
  const file=key==='weather'?'meteo':key==='additions'?'nouveautes':'details-'+key;
  assert.equal(createHash('sha256').update(read(file+'.json')).digest('hex').slice(0,20),version,key);
}
const groups=['Albums','BD','Comics','Films','Livres','Manga','Séries'];
assert.deepEqual(Object.keys(data.additions.counts).sort(),groups);
assert.deepEqual(Object.keys(data.galleryStatus).sort(),groups);
const items=source('nouveautes.json');
assert.deepEqual(Object.keys(items).sort(),groups);
for(const key of groups){
  assert.equal(items[key].length,4);
  assert.equal(data.additions.counts[key],4);
  assert.equal(data.galleryStatus[key].expired,false);
  for(const entry of items[key]) {
    assert.match(entry.ref,/^[0-9a-f]{20}$/);
    assert(entry.cover?.length>0);
    assert(!Object.hasOwn(entry,'id'));
  }
}
assert.equal(data.status.bookorbit.state,'fresh');
assert.equal(data.status.raid.state,'fresh');
assert.equal(data.status.plex.state,'fresh');
assert.deepEqual(data.plex,[{playing:true,paused:false,buffering:false},{playing:false,paused:true,buffering:false}]);
assert.deepEqual(source('details-plex.json'),[{title:'Session Plex'},{title:'Session Plex'}]);
assert(!Object.hasOwn(data,'playback'));
assert.match(data.catalogScopes.additions,/^[0-9a-f]{16}$/);
assert.equal(read('portal/modules.txt').trimEnd().split('\n').length,alerts?33:32);
if(alerts) {
  const report=data.alerts;
  assert.equal(report.updatedAt,data.timestamp);
  assert(Number.isSafeInteger(report.validUntil)&&report.validUntil>report.updatedAt&&
    report.validUntil-report.updatedAt<=180);
  assert.equal(report.level,'ok');
  assert.equal(report.title,'Aucune anomalie détectée');
  assert.equal(typeof report.summary,'string');
  assert.match(report.summary,/Plex/);
  assert.match(report.summary,/demandes/);
  assert.deepEqual(Object.keys(report).sort(),
    ['incidents','level','recoveries','resources','summary','title','updatedAt','validUntil','verified']);
  assert.deepEqual(report.incidents,[]);
  assert.deepEqual(report.recoveries,[]);
  for(const [key,modules] of [['resources',resources],['verified',services]]){
    const entries=report[key];
    assert(Array.isArray(entries));
    assert.deepEqual(entries.map(row=>row.module).sort(),modules.slice().sort());
    assert.equal(new Set(entries.map(row=>row.module+'/'+row.title)).size,modules.length);
    for(const entry of entries){
      assert.deepEqual(Object.keys(entry).sort(),['advice','at','level','module','since','text','title']);
      assert.equal(typeof entry.module,'string');
      assert(Object.hasOwn(data.status,entry.module));
      assert.equal(entry.level,'ok');
      assert(past(entry.at));
      const observed=entry.module==='cpu'&&entry.title==='Température'
        ?data.system.temperatures.at(-1)[0]:data.status[entry.module].lastSuccess;
      assert.equal(entry.at,observed);
      assert(entry.at>=data.timestamp-180);
      assert.equal(entry.since,null);
      assert.equal(entry.advice,null);
      for(const field of ['title','text']) {
        assert.equal(typeof entry[field],'string');
        assert(entry[field].trim());
      }
    }
  }
  assert(!JSON.stringify(report).includes('private-sentinel-test'));
} else assert(!Object.hasOwn(data,'alerts'));
fs.mkdirSync(destination,{mode:0o700});
for (const item of fs.readdirSync(current)) {
  fs.cpSync(path.join(current,item),path.join(destination,item),
    {recursive:true,force:false,errorOnExist:true});
}
fs.writeFileSync(path.join(destination,marker),'isolated',{flag:'wx',mode:0o600});
console.log('Démonstration gérée, projection publique et cinq révisions vérifiées.');
