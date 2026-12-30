'use strict';
// Extraire sur une copie de test uniquement ce que Caddy pourrait servir.
const fs=require('node:fs');
const path=require('node:path');
const assert=require('node:assert/strict');
const {createHash}=require('node:crypto');
const [input,output]=process.argv.slice(2);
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
assert.deepEqual(fs.readdirSync(current).sort(),[
  'cadrans.json','details-downloads.json','details-plex.json','details-releases.json',
  'details-requests.json','icons','index.html','meteo.json','modules','nouveautes.json','portal'
]);
for(const filename of fs.readdirSync(current,{recursive:true})){
  const item=fs.lstatSync(path.join(current,filename));
  assert(item.isDirectory() || item.isFile());
  assert(!filename.split(path.sep).some(f=>f.startsWith('.')));
  if(item.isFile() && /\.(js|json|txt|css|html)$/.test(filename)){
    assert.doesNotMatch(read(filename),/private-sentinel-test|hidden-example|Livres audio|array-example|device-example/);
  }
}
for(const key of ['incidents','gallerySamples','library_count','_bookScope','operation','debug','secrets']){
  assert(!Object.hasOwn(data,key),key);
}
assert.deepEqual(data.failures,{});
assert.deepEqual(Object.keys(data.versions).sort(),['additions','downloads','plex','releases','requests']);
for (const [key,version] of Object.entries({...data.versions,weather:data.weatherRevision})){
  const file=key==='weather'?'meteo':key==='additions'?'nouveautes':'details-'+key;
  assert.equal(createHash('sha256').update(read(file+'.json')).digest('hex').slice(0,20),version,key);
}
const groups=['Albums','BD','Comics','Films','Livres','Manga','Séries'];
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
assert.match(data.catalogScopes.additions,/^[0-9a-f]{16}$/);
assert.equal(read('portal/modules.txt').trimEnd().split('\n').length,32);
fs.mkdirSync(destination,{mode:0o700});
for (const item of fs.readdirSync(current)) {
  fs.cpSync(path.join(current,item),path.join(destination,item),
    {recursive:true,force:false,errorOnExist:true});
}
fs.writeFileSync(path.join(destination,marker),'isolated',{flag:'wx',mode:0o600});
console.log('Démonstration gérée, projection publique et six révisions vérifiées.');
