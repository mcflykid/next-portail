import assert from 'node:assert/strict';
import test from 'node:test';
import {spawnSync} from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import os from 'node:os';
import {fileURLToPath} from 'node:url';

const check = fileURLToPath(new URL('../scripts/check-assets.mjs', import.meta.url));

function inventory(t) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'next-assets-'));
  t.after(() => fs.rmSync(root, {force:true, recursive:true}));
  for (const dir of ['src', 'site']) fs.cpSync(dir,path.join(root,dir),{recursive:true});
  for (const file of fs.readFileSync('.dockerignore','utf8').split('\n')) {
    if (!file.startsWith('!') || /^!(site|src)\//.test(file)) continue;
    const target = path.join(root, file.slice(1));
    fs.mkdirSync(path.dirname(target), {recursive:true});
    fs.copyFileSync(file.slice(1),target);
  }
  fs.copyFileSync('.dockerignore',path.join(root,'.dockerignore'));
  const checkInventory = () => spawnSync(process.execPath, [check], {cwd:root, encoding:'utf8'});
  const before = checkInventory();
  assert.equal(before.status,0,before.stderr);
  return {root, checkInventory};
}

test('la police privée de Monitoring a une empreinte et un chemin uniques',t=>{
  const {root,checkInventory}=inventory(t);
  const font=path.join(root,'src/appdata/server/monitoring/inter.woff2');
  const bytes=fs.readFileSync(font);
  fs.writeFileSync(font,bytes.subarray(0,-1));
  assert.notEqual(checkInventory().status,0,'police altérée');
  fs.writeFileSync(font,bytes);
  fs.copyFileSync(font,path.join(root,'src/appdata/server/monitoring/autre.woff2'));
  fs.appendFileSync(path.join(root,'.dockerignore'),'\n!src/appdata/server/monitoring/autre.woff2\n');
  assert.notEqual(checkInventory().status,0,'autre police');
});

test('F10, le même nom avec une casse différente est refusé même sur macOS', t => {
  const {root,checkInventory} = inventory(t);
  const manifest = path.join(root,'site/modules/plex/module.json');
  const spec = JSON.parse(fs.readFileSync(manifest,'utf8'));
  spec.icon = 'Plex.svg';
  fs.writeFileSync(manifest, JSON.stringify(spec));
  assert.notEqual(checkInventory().status,0);
});

test('la liste Docker exclut les données privées et contient chaque source requise', t => {
  const {root,checkInventory} = inventory(t);
  const override = path.join(root,'Dockerfile.dockerignore');
  fs.writeFileSync(override, '!appdata/config.yaml\n');
  assert.notEqual(checkInventory().status,0,'ne pas remplacer le contexte approuvé');
  fs.unlinkSync(override);
  const file = path.join(root,'.dockerignore');
  const previous = fs.readFileSync(file,'utf8');
  for (const extra of ['!.env','!**','!src/**','!site/../config.yaml','!appdata/config.yaml']) {
    fs.writeFileSync(file, previous + '\n' + extra + '\n');
    assert.notEqual(checkInventory().status,0,extra);
  }
  fs.writeFileSync(file, previous.replace('!site/portal/core.js',''));
  assert.notEqual(checkInventory().status,0);
  fs.writeFileSync(file,previous);
  fs.symlinkSync('main.rs', path.join(root,'src/other.rs'));
  assert.notEqual(checkInventory().status,0);
});

test('seuls les quatre boîtiers du carrousel sont admis, intacts et sans métadonnées',t=>{
  const kinds=['bluray','cd','dvd','livre'];
  assert.deepEqual(fs.readdirSync('site/portal').filter(name=>name.endsWith('.webp')).sort(),
    kinds.map(kind=>'boitier-'+kind+'.webp'));
  const {root,checkInventory}=inventory(t);
  const dir=path.join(root,'site/portal');
  const list=path.join(root,'.dockerignore');
  const manifest=fs.readFileSync(list,'utf8');
  for(const kind of kinds) {
    const file=path.join(dir,'boitier-'+kind+'.webp');
    const bytes=fs.readFileSync(file);
    assert.ok(bytes.length<32*1024);
    assert.equal(bytes.toString('ascii',0,4),'RIFF');
    assert.equal(bytes.toString('ascii',8,12),'WEBP');
    assert.equal(bytes.readUInt32LE(4),bytes.length-8);
    assert.ok(!['EXIF','XMP ','ICCP'].some(tag=>bytes.includes(Buffer.from(tag))));
    fs.writeFileSync(file,bytes.subarray(0,-1));
    assert.notEqual(checkInventory().status,0,kind);
    fs.writeFileSync(file,bytes);
  }
  fs.copyFileSync(path.join(dir,'boitier-cd.webp'),path.join(dir,'boitier-perso.webp'));
  fs.writeFileSync(list,manifest+'!site/portal/boitier-perso.webp\n');
  assert.notEqual(checkInventory().status,0);
});

test('les trois matières et les quatre reliefs sont les seuls PNG du fond',t=>{
  const {root,checkInventory}=inventory(t);
  const dir=path.join(root,'site/portal');
  const list=path.join(root,'.dockerignore');
  const manifest=fs.readFileSync(list,'utf8');
  for(const name of ['metal-brosse.png','metal-texture.png','carbone.png',
    'relief-bleu.png','relief-jaune.png','relief-rouge.png','relief-vert.png']) {
    const file=path.join(dir,name);
    const bytes=fs.readFileSync(file);
    assert.equal(bytes.subarray(0,8).toString('hex'),'89504e470d0a1a0a');
    assert(bytes.length<=65536);
    const relief=name.startsWith('relief-');
    assert.equal(bytes.readUInt32BE(16),relief?256:352,'largeur '+name);
    assert.equal(bytes.readUInt32BE(20),relief?792:352,'hauteur '+name);
    fs.writeFileSync(file,'invalide');
    assert.notEqual(checkInventory().status,0,'texture altérée');
    fs.writeFileSync(file,bytes);
  }
  fs.copyFileSync(path.join(dir,'metal-brosse.png'),path.join(dir,'autre.png'));
  fs.writeFileSync(list,manifest+'\n!site/portal/autre.png\n');
  assert.notEqual(checkInventory().status,0,'texture hors inventaire');
});

test('la démo exige 28 jaquettes numérotées et refuse tout ajout ou suffixe ambigu', t => {
  const {root,checkInventory}=inventory(t);
  const dir=path.join(root,'src/demo-art');
  const rules=path.join(root,'.dockerignore');
  const original=fs.readFileSync(rules,'utf8');
  const item=path.join(dir,'101.jpg');
  assert.equal(fs.readdirSync(dir).length,28);
  for (const extra of ['105.jpg','801.jpg','PHOTO.jpg','101.jpeg','105.JPG']){
    fs.copyFileSync(item,path.join(dir,extra));
    fs.writeFileSync(rules,original+'\n!src/demo-art/'+extra+'\n');
    assert.notEqual(checkInventory().status,0,extra);
    fs.unlinkSync(path.join(dir,extra));
  }
  fs.renameSync(item,path.join(dir,'101.JPG'));
  fs.writeFileSync(rules,original.replace('101.jpg','101.JPG'));
  assert.notEqual(checkInventory().status,0);
  fs.unlinkSync(path.join(dir,'101.JPG'));
  fs.writeFileSync(rules,original.replace('!src/demo-art/101.jpg',''));
  assert.notEqual(checkInventory().status,0,'ne pas réduire la collection en modifiant la liste');
});

test('la construction ne lance pas un exécutable étranger dans l’étage livré', t=>{
  const {root,checkInventory}=inventory(t);
  const file=path.join(root,'Dockerfile');
  const current=fs.readFileSync(file,'utf8');
  for(const instruction of ['RUN mkdir /essai', '  run --mount=type=tmpfs,target=/tmp true']) {
    fs.writeFileSync(file,current+'\n'+instruction+'\n');
    assert.notEqual(checkInventory().status,0);
  }
});

test('Caddy accepte chaque élément du cœur et refuse les autres chemins du portail',()=>{
  const text=fs.readFileSync('Caddyfile','utf8');
  const line=text.match(/^\s*path_regexp public (\S+)$/m);
  assert.ok(line,'Règle explicite de la projection publique');
  const allowed=new RegExp(line[1]);
  // Le nom peut être autorisé alors que le module ne fournit plus de feuille.
  // Dans ce cas, garder les règles de réponse du site jusqu'au 404 explicite.
  assert.ok(allowed.test('/modules/tautulli/style.css'));
  assert.match(text,/file_server @portal\s*\{\s*pass_thru\s*\}\s*respond 404/);
  const files=fs.readdirSync('site/portal').sort();
  const served=new Set([...fs.readFileSync('src/engine.rs','utf8')
    .matchAll(/^\s+"portal\/([a-z0-9._-]+)",$/gm)].map(m=>m[1]));
  assert.deepEqual([...served].sort(),files);
  assert.deepEqual(files.filter(name=>!allowed.test('/portal/'+name)),[],'Fichier absent de la projection HTTP');
  for(const name of ['private.js','boitier-perso.webp','boitier-dvd.jpg','boitier-livres.webp','boitier-livre.jpg',
    'cache.css','panels.js','components.js.bak','dev.css','../config.yaml','.env',
    'appdata/icons/next.svg','portail.sqlite3','carousel.js.map'])
    assert.ok(!allowed.test('/portal/'+name),name);
});

test('seuls les deux thèmes intégrés intacts entrent dans la construction',t=>{
  const {root,checkInventory}=inventory(t);
  const allow=path.join(root,'.dockerignore');
  const initial=fs.readFileSync(allow,'utf8');
  const themes=['espace','nature'];
  const files=Array.from({length:36},(_,n)=>String(n+1).padStart(2,'0')+'.webp').concat('theme.yaml');
  assert.deepEqual(fs.readdirSync(path.join(root,'site/themes')).sort(),themes);
  for(const name of themes) {
    const dir=path.join(root,'site/themes',name);
    assert.deepEqual(fs.readdirSync(dir).sort(),files);
    for(const entry of ['01.webp','theme.yaml']) {
      const file=path.join(dir,entry);
      const original=fs.readFileSync(file);
      fs.writeFileSync(file,original.subarray(0,-1));
      assert.notEqual(checkInventory().status,0,'altération '+entry);
      fs.unlinkSync(file);
      fs.symlinkSync('02.webp',file);
      assert.notEqual(checkInventory().status,0,'lien '+entry);
      fs.unlinkSync(file);
      fs.writeFileSync(allow,initial.replace('!site/themes/'+name+'/'+entry+'\n',''));
      assert.notEqual(checkInventory().status,0,'omission simultanée '+entry);
      fs.writeFileSync(file,original);
      fs.writeFileSync(allow,initial);
    }
    fs.copyFileSync(path.join(dir,'01.webp'),path.join(dir,'37.webp'));
    fs.writeFileSync(allow,initial+'!site/themes/'+name+'/37.webp\n');
    assert.notEqual(checkInventory().status,0,'hors liste '+name);
    fs.unlinkSync(path.join(dir,'37.webp'));
    fs.writeFileSync(allow,initial);
  }
  assert.equal(checkInventory().status,0);
});
