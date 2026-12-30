'use strict';
// Rejouer le même filtre sur des copies jetables de la projection réelle.
const assert=require('node:assert/strict');
const fs=require('node:fs');
const os=require('node:os');
const path=require('node:path');
const {spawnSync}=require('node:child_process');
const root=fs.realpathSync(process.argv[2]);
assert.equal(fs.readFileSync(path.join(root,'.next-portal-rust'),'utf8'),'isolated');
const slot=fs.readlinkSync(path.join(root,'current'));
assert.match(slot,/^\.public-[ab]\/site$/);
const temp=fs.mkdtempSync(path.join(os.tmpdir(),'next-projection-'));
const failures=[];
function run(name,edit) {
  const input=path.join(temp,name);
  const target=path.join(input,slot);
  const output=input+'-output';
  fs.mkdirSync(target,{recursive:true});
  fs.writeFileSync(path.join(input,'.next-portal-rust'),'isolated');
  fs.writeFileSync(path.join(target,'../.owner'),'next-portal-public-v1');
  fs.symlinkSync(slot,path.join(input,'current'));
  for(const entry of fs.readdirSync(path.join(root,slot))) {
    fs.cpSync(path.join(root,slot,entry),path.join(target,entry),
      {recursive:true,verbatimSymlinks:true});
  }
  if(edit) edit(target);
  const child=spawnSync(process.execPath,['tests/managed.cjs',input,output],
    {stdio:'pipe',timeout:12000});
  assert.ifError(child.error);
  assert.equal(child.signal,null);
  if(!edit) assert.equal(child.status,0,'Jeu intact refusé');
  else if(child.status!==1 || fs.existsSync(output) ||
    !child.stderr.includes('AssertionError')) failures.push(name);
}
try {
  run('temoin');
  for(const [name,field] of [['compteur','additions'],['etat','galleryStatus']]) {
    run(name,dir=>{
      const file=path.join(dir,'cadrans.json');
      const data=JSON.parse(fs.readFileSync(file));
      if(field==='additions')data.additions.counts.HorsListe=1;
      else data.galleryStatus.HorsListe={expired:false};
      fs.writeFileSync(file,JSON.stringify(data));
    });
  }
  run('registre',dir=>{
    const file=path.join(dir,'portal/modules.txt');
    fs.writeFileSync(file,fs.readFileSync(file,'utf8').replace(/^clock (.+)$/m,(_,encoded)=>{
      const clock=JSON.parse(Buffer.from(encoded,'base64'));
      clock.interface.apparence.titre='private-sentinel-test';
      return 'clock '+Buffer.from(JSON.stringify(clock)).toString('base64');
    }));
  });
  run('ressource',dir=>fs.writeFileSync(path.join(dir,'modules/bookorbit/private.json'),'{}'));
  run('historique',dir=>{
    const file=path.join(dir,'cadrans.json');
    fs.writeFileSync(file,JSON.stringify({...JSON.parse(fs.readFileSync(file)),history:{cpu:[[1,2]]}}));
  });
  run('revision',dir=>fs.appendFileSync(path.join(dir,'modules/clock/widget.js'),'\n'));
  assert.deepEqual(failures,[],'Mutations non arrêtées avant extraction');
  console.log('Jeu géré intact accepté et six altérations refusées avant extraction.');
} finally {
  fs.rmSync(temp,{recursive:true,force:true});
}
