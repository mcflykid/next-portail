import assert from 'node:assert/strict';
import {spawnSync} from 'node:child_process';
import {chmodSync, mkdtempSync, rmSync, symlinkSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join, resolve} from 'node:path';
import test from 'node:test';

const revision = 'a'.repeat(40);
const version = '0.2.0';
const arch = 'arm64';
const config = 'sha256:' + 'b'.repeat(64);
const digest = 'sha256:' + 'c'.repeat(64);
const descriptor = {digest, size:2124, mediaType:'application/vnd.docker.distribution.manifest.v2+json'};
test('Sonde • relier la preuve au troisième diff_id sans l’accepter pour le Portail',async()=>{
  const {imageProof}=await import('../scripts/evidence.mjs');
  const f=images();
  f.scan.ids.length=4;
  f.scan.layers=4;
  f.inspection[0].RootFS.Layers.length=4;
  assert.throws(()=>imageProof(f));
  assert.equal(imageProof({...f,probe:true}).binary_layer,f.scan.ids[2]);
  assert.throws(()=>imageProof({...images(),probe:true}));
});

function images(classic=false) {
  const labels = {'org.opencontainers.image.revision':revision,'org.opencontainers.image.version':version};
  const build = {'containerimage.config.digest':config};
  const local = {Id:classic ? config : digest,Architecture:arch,Os:'linux',Config:{Labels:{...labels}}};
  const ids = Array.from({length:11},(_,i)=>'sha256:' + i.toString(16).repeat(64));
  local.RootFS = {Type:'layers', Layers:[...ids]};
  const scan = {arch,config,labels,layers:11,ids};
  if (!classic) {
    build['containerimage.digest'] = digest;
    build['containerimage.descriptor'] = {...descriptor};
    local.Descriptor = {...descriptor};
    scan.manifest = {...descriptor};
  }
  return {scan,build,inspection:[local],arch,revision,version};
}

test('Docker 28 · le manifeste d’export provient de la configuration locale vérifiée',async()=>{
  const {imageProof} = await import('../scripts/evidence.mjs');
  const f=images(true);
  f.scan.manifest={...descriptor};
  f.build['containerimage.digest']=config;
  assert.throws(()=>imageProof(f));
  f.scan.legacyExport=true;
  assert.equal(imageProof(f).id,config);
  for (const change of [
    x=>{delete x.build['containerimage.digest'];},
    x=>{x.build['containerimage.digest']=digest;},
    x=>{x.build['containerimage.descriptor']=descriptor;},
    x=>{x.inspection[0].Descriptor=descriptor;},
    x=>{x.inspection[0].RootFS.Layers.reverse();},
    x=>{x.scan.manifest.digest=config;},
    x=>{delete x.scan.manifest;}
  ]) {
    const altered=structuredClone(f);
    change(altered);
    assert.throws(()=>imageProof(altered));
  }
});

for (const classic of [true,false]) {
  test('recoupe l’archive et le constructeur ' + (classic?'classique':'OCI'),async()=>{
    const {imageProof} = await import('../scripts/evidence.mjs');
    assert.deepEqual(imageProof(images(classic)),{id:classic?config:digest,config,layers:11,binary_layer:'sha256:'+'5'.repeat(64)});
  });
}
for (const [label,mutate] of [
  ['plateforme',f=>{f.scan.arch='amd64';}],
  ['type du système de fichiers',f=>{f.inspection[0].RootFS.Type='autre';}],
  ['couche absente dans le moteur',f=>{f.inspection[0].RootFS.Layers.pop();}],
  ['ordre des couches',f=>{f.inspection[0].RootFS.Layers.reverse();}],
  ['système de fichiers absent',f=>{delete f.inspection[0].RootFS;}],
  ['couches',f=>{f.scan.layers=10;}],
  ['configuration',f=>{f.scan.config=digest;}],
  ['étiquette révision',f=>{delete f.scan.labels['org.opencontainers.image.revision'];}],
  ['étiquette version',f=>{f.scan.labels['org.opencontainers.image.version']='0.2.1';}],
  ['révision absente',f=>{delete f.revision;delete f.version;}],
  ['manifeste attendu',f=>{delete f.scan.manifest;}],
  ['contenu',f=>{f.scan.manifest.digest=config;}],
  ['taille',f=>{f.scan.manifest.size++;}],
  ['format',f=>{f.scan.manifest.mediaType='application/vnd.oci.image.manifest.v1+json';}],
  ['identifiant local',f=>{f.inspection[0].Id=config;}],
  ['descripteur du moteur',f=>{f.inspection[0].Descriptor.size++;}],
]) {
  test('refuse la contradiction de ' + label,async()=>{
    const {imageProof} = await import('../scripts/evidence.mjs');
    const f=images();
    mutate(f);
    assert.throws(()=>imageProof(f));
  });
}

function compiler(t) {
  const dir = mkdtempSync(join(tmpdir(),'next preuves '));
  t.after(()=>rmSync(dir,{recursive:true,force:true}));
  const executable = join(dir,'next-portal');
  writeFileSync(executable,''); chmodSync(executable,0o700);
  const pkg = {name:'next-portal',id:'local',version,manifest_path:join(dir,'Cargo.toml')};
  const meta = {packages:[{name:'another',id:'other'},pkg],resolve:{root:pkg.id},workspace_members:[pkg.id]};
  const artifact = {reason:'compiler-artifact',package_id:pkg.id,target:{name:pkg.name,kind:['bin']},executable,
    profile:{test:false},filenames:[executable],manifest_path:pkg.manifest_path};
  const output = [{reason:'build-script-executed'},artifact,{reason:'build-finished',success:true}];
  const script=join(dir,'lien.mjs');
  symlinkSync(resolve('scripts/evidence.mjs'),script);
  function run(args) {
    writeFileSync(join(dir,'meta'),JSON.stringify(meta));
    writeFileSync(join(dir,'stream'),output.map(row=>JSON.stringify(row)).join('\n')+'\n');
    const child = spawnSync(process.execPath,[script,...args],{cwd:dir,encoding:'utf8'});
    assert.ifError(child.error);
    return child;
  }
  return {executable,meta,output,run};
}

test('la CLI retrouve uniquement le programme émis par Cargo, même dans un chemin avec espaces',t=>{
  const f=compiler(t);
  const child=f.run(['binary','meta','stream']);
  assert.equal(child.status,0,child.stderr);
  assert.equal(child.stdout,f.executable+'\n');
  assert.equal(f.run(['version','meta']).stdout,version+'\n');
});

for (const [label,mutate] of [
  ['identifiant nul',f=>{f.meta.resolve.root=f.meta.workspace_members[0]=f.meta.packages[1].id=f.output[1].package_id=null;}],
  ['autre manifeste',f=>{f.output[1].manifest_path+='.other';}],
  ['exécutable absent du résultat',f=>{f.output[1].filenames=[];}],
  ['profil de test',f=>{f.output[1].profile.test=true;}],
  ['liste des membres remplacée par une chaîne',f=>{f.meta.workspace_members='local-autre';}],
  ['cible remplacée par un objet',f=>{f.output[1].target.kind={0:'bin',length:1};}],
  ['autre paquet',f=>{f.output[1].package_id='other';}],
  ['librairie',f=>{f.output[1].target.kind=['lib'];}],
  ['autre binaire',f=>{f.output[1].target.name='essai';}],
  ['doublon',f=>f.output.unshift(f.output[1])],
  ['sans version racine',f=>{delete f.meta.resolve;}],
  ['flux incomplet',f=>f.output.pop()],
  ['échec final',f=>{f.output[2].success=false;}],
  ['chemin inexistant',f=>{f.output[1].executable+='-absent';}],
  ['fichier non exécutable',f=>chmodSync(f.executable,0o600)],
]) {
  test('une compilation ambiguë est bloquante, ' + label,t=>{
    const f=compiler(t);
    mutate(f);
    const child=f.run(['binary','meta','stream']);
    assert.equal(child.status,1);
    assert.equal(child.stdout,'');
    assert.ok(!child.stderr.includes(f.executable));
  });
}

test('aucune identité n’est produite sur une archive illisible ou une commande imprécise',t=>{
  const f=compiler(t);
  for (const args of [[],['binary','meta'],['version','meta','stream'],
    ['image','stream','meta','meta',arch,revision,version],['id','stream','meta','meta',arch,revision,version]]) {
    const child=f.run(args);
    assert.equal(child.status,1);
    assert.equal(child.stdout,'');
  }
});
