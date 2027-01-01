import assert from 'node:assert/strict';
import {spawnSync} from 'node:child_process';
import {createHash} from 'node:crypto';
import * as fs from 'node:fs';
import {tmpdir} from 'node:os';
import {join,resolve} from 'node:path';
import test from 'node:test';

const marker = 'private-sentinel-test';
const refusal = /^Inventaire de l’image refusé · (?:arguments et destination|lecture de l’archive et des métadonnées|contrôle de l’archive Docker · archive tronquée|concordance des preuves de construction|préparation de Syft|exécution de Syft|validation du rapport SPDX|écriture et contrôle du rapport)\.\n$/;
const version = '0.2.0';
const revision = 'a'.repeat(40);
const config = 'sha256:'+'b'.repeat(64);
const id = 'sha256:'+'c'.repeat(64);
const layer = 'sha256:'+'5'.repeat(64);
const document = '{"spdxVersion":"SPDX-2.3"}\n';
const sbom = 'sha256:'+createHash('sha256').update(document).digest('hex');

function directory(t) {
  const dir = fs.realpathSync(fs.mkdtempSync(join(tmpdir(),'next inventaire ')));
  t.after(()=>fs.rmSync(dir,{recursive:true,force:true}));
  return dir;
}

function executable(file,body) {
  fs.writeFileSync(file,'#!/bin/sh\nset -eu\n'+body+'\n',{mode:0o700});
}

const targets = [
  ['Darwin','arm64','darwin_arm64','24818be31c9473ad791e80802412e0942da8a2747facb53432b0c3053a699053'],
  ['Darwin','x86_64','darwin_amd64','2c9a9b71cc4437e3cf32a4f1ff05867cb4afc8a8f7fa93ee1dc4dcd6de632cc4'],
  ['Linux','aarch64','linux_arm64','3d9c44f7ce58599d3bd81461dfec1db79d0df5590485376831b079896448b1e2'],
  ['Linux','x86_64','linux_amd64','8bf6b1b9f1cd0b9eaca595f8f4b45f5d2815850a5b0f78d31fac0023772d24e8']
];

// PATH contient exclusivement les doubles et les commandes locales de copie.
function install(t,[os,arch,platform],args=['--syft-only'],failure='') {
  const dir = directory(t);
  const bin = join(dir,'bin');
  fs.mkdirSync(bin);
  for (const [name,source] of Object.entries({
    mkdir:'/bin/mkdir',chmod:'/bin/chmod',rm:'/bin/rm',mv:'/bin/mv',cmp:'/usr/bin/cmp',
    mktemp:'/usr/bin/mktemp',node:process.execPath
  })) fs.symlinkSync(source,join(bin,name));
  executable(join(bin,'install'),`
    /usr/bin/install "$@"
    if test "$FAILURE" = replaced; then echo other > "$4"; fi`);
  executable(join(bin,'uname'),`
    case "$1" in -s) echo "$SYSTEM" ;; -m) echo "$MACHINE" ;; *) exit 83 ;; esac
    test "$FAILURE" != uname || exit 81`);
  executable(join(bin,'curl'),`
    echo "fetch $*" >> "$TRACE"
    case "$FAILURE" in HUP|INT|TERM) kill -s "$FAILURE" "$PPID" ;; esac
    for dest in "$@"; do :; done
    echo test > "$dest"
    test "$FAILURE" != curl || exit 82`);
  executable(join(bin,'shasum'),`
    test "$*" = "-a 256 -c -"
    read -r hash file
    test -s "$file"
    echo "check $hash" >> "$TRACE"
    test "$FAILURE" != hash || exit 83`);
  executable(join(bin,'tar'),`
    echo "extract $3" >> "$TRACE"
    echo '#!/bin/sh'
    echo 'echo "version $*" >> "$TRACE"'
    if test "$3" = syft; then
      echo 'test "$SYFT_CHECK_FOR_APP_UPDATE" = false || exit 84'
      echo 'echo "$VERSION_JSON"'
    fi
    test "$FAILURE" != tar || exit 85`);
  const log = join(dir,'trace');
  const child = spawnSync('/bin/sh',[resolve('scripts/security-tools.sh'),...args],{cwd:dir,encoding:'utf8',
    env:{PATH:bin,TMPDIR:dir,TRACE:log,SYSTEM:os,MACHINE:arch,FAILURE:failure,
      VERSION_JSON:JSON.stringify({application:'syft',version:failure === 'version' ? '1.0.0' : '1.58.0',
        platform:platform.replace('_','/')})},timeout:5000});
  assert.ifError(child.error);
  const output = join(dir,'target/verify-bin');
  return {status:child.status,log:fs.existsSync(log) ? fs.readFileSync(log,'utf8') : '',
    tools:fs.existsSync(output) ? fs.readdirSync(output).sort() : []};
}

for (const target of targets) {
  test('Syft seul utilise l’archive et la somme épinglées pour '+target[2],t=>{
    const f = install(t,target);
    assert.equal(f.status,0);
    assert.deepEqual(f.tools,['syft']);
    assert(f.log.includes('https://github.com/anchore/syft/releases/download/v1.58.0/syft_1.58.0_'+target[2]+'.tar.gz'));
    assert(f.log.includes('check '+target[3]+'\nextract syft\n'));
    assert.equal(f.log.match(/^fetch /gm).length,1);
  });
}

test('l’installation complète conserve les deux audits et ajoute Syft',t=>{
  const f = install(t,targets[0],[]);
  assert.equal(f.status,0);
  assert.deepEqual(f.tools,['cargo-audit','gitleaks','syft']);
  assert.equal(f.log.match(/^check /gm).length,3);
  assert(f.log.includes('version audit --version\n'));
  assert(f.log.includes('version version\n'));
});

for (const failure of ['uname','curl','hash','tar','version','replaced']) {
  test('un contrôle d’installation défaillant bloque Syft · '+failure,t=>{
    const f = install(t,targets[0],['--syft-only'],failure);
    assert.notEqual(f.status,0);
    assert.deepEqual(f.tools,[]);
    if (failure === 'hash') assert(!f.log.includes('extract '));
  });
}
test('aucune récupération pour une option inconnue ou en trop',t=>{
  for (const args of [['--other'],['--syft-only','--syft-only']]) {
    const f=install(t,targets[0],args);
    assert.equal(f.status,2);
    assert.equal(f.log,'');
  }
});

for (const [signal,code] of [['HUP',129],['INT',130],['TERM',143]]) {
  test('le téléchargement interrompu nettoie et conserve le statut de '+signal,t=>{
    const f = install(t,targets[0],['--syft-only'],signal);
    assert.equal(f.status,code);
    assert(f.log.includes('fetch '));
    assert(!f.log.includes('check '));
    assert.deepEqual(f.tools,[]);
  });
}

// Les doubles remplacent le format du tar et le profil SPDX dans une copie.
// Le recoupement des couches et des étiquettes reste celui d’imageProof.
function fakeSyft(spec) {
  const fs = require('node:fs');
  const assert = require('node:assert/strict');
  const {join,dirname} = require('node:path');
  const {arch,config,version,revision,document,marker,source,meta,destination,trace,failure} = spec;
  const [action,archive,...args] = process.argv.slice(2);
  const local = archive.slice('docker-archive:'.length);
  const output = args.at(-1).slice('spdx-json='.length);
  const cwd = process.cwd();
  assert.equal(action,'scan');
  assert.equal(archive,'docker-archive:'+local);
  assert.deepEqual(args,['--platform','linux/'+arch,'--source-name','next-portail-'+arch,
    '--source-version',[version,revision,config.slice(7)].join('-'),'-o','spdx-json='+output]);
  assert.equal(dirname(local),cwd);
  assert.equal(dirname(output),cwd);
  assert.equal(fs.statSync(cwd).mode & 0o777,0o700);
  assert(fs.readFileSync(source).equals(fs.readFileSync(local)));
  assert.equal(process.env.HOME,cwd);
  assert.equal(process.env.TMPDIR,cwd);
  assert.equal(process.env.SYFT_CHECK_FOR_APP_UPDATE,'false');
  assert.equal(process.env.SYFT_PARALLELISM,'2');
  assert(!process.env.TOKEN && !process.env.SYFT_CONFIG && !process.env.DOCKER_HOST);
  assert(!fs.existsSync(destination));
  fs.writeFileSync(trace,cwd);
  console.error(marker);
  console.log(marker);
  if (failure === 'absent') return;
  if (failure === 'symlink') {
    fs.writeFileSync(join(cwd,'other'),document);
    fs.symlinkSync('other',output);
    return;
  }
  fs.writeFileSync(output,failure === 'invalid' ? marker : document);
  if (failure === 'too-large') fs.truncateSync(output,2*1024*1024+1);
  if (failure === 'status') process.exit(83);
  if (failure === 'signal') process.kill(process.pid,'SIGTERM');
  if (failure === 'interrupt') process.kill(process.ppid,'SIGTERM');
  if (failure.startsWith('syft:')) process.kill(process.ppid,failure.split(':')[1]);
  if (failure === 'replace') {
    fs.renameSync(source,source+'.old');
    fs.copyFileSync(source+'.old',source);
  }
  if (failure === 'modified') fs.writeFileSync(source,'!'.repeat(fs.statSync(source).size));
  if (failure === 'temporary') fs.appendFileSync(local,'!');
  if (failure === 'metadata') fs.appendFileSync(meta,' ');
  if (failure === 'occupied') fs.writeFileSync(destination,'other',{flag:'wx'});
}

function fixture(t,arch='arm64',failure='') {
  const [phase,signal] = failure.split(':');
  const root = directory(t);
  const scripts = join(root,'scripts');
  const bin = join(root,'target','verify-bin');
  const temp = join(root,'tmp');
  fs.mkdirSync(scripts);
  fs.mkdirSync(bin,{recursive:true});
  fs.mkdirSync(temp);
  for (const name of ['inventory','evidence','promotion','distribution']) {
    fs.copyFileSync('scripts/'+name+'.mjs',join(scripts,name+'.mjs'));
  }
  const source = join(root,'archive test.tar');
  const meta = join(root,'build.json');
  const inspect = join(root,'inspect.json');
  const destination = join(root,'inventory test.spdx.json');
  const trace = join(root,'trace');
  const tool = join(bin,'syft');
  const labels = {'org.opencontainers.image.revision':revision,'org.opencontainers.image.version':version};
  const ids = Array.from({length:11},(_,i)=>'sha256:'+i.toString(16).repeat(64));
  const manifest = {digest:id,mediaType:'application/vnd.docker.distribution.manifest.v2+json',size:2200};
  const scan = {ids,layers:11,arch,config,labels,manifest};
  const build = {'containerimage.digest':id,'containerimage.config.digest':config,'containerimage.descriptor':manifest};
  const local = {Id:id,Os:'linux',Architecture:arch,Descriptor:manifest,Config:{Labels:labels},
    RootFS:{Type:'layers',Layers:[...ids]}};
  fs.writeFileSync(source,JSON.stringify(scan));
  fs.writeFileSync(meta,JSON.stringify(build));
  fs.writeFileSync(inspect,JSON.stringify([local]));
  fs.writeFileSync(join(scripts,'image-scan.mjs'),`
    import {readFileSync} from 'node:fs';
    export const readArchive = file=>readFileSync(file);
    export const scanImage = bytes=>JSON.parse(bytes);
    export const imageReason = ()=>'archive illisible ou incompatible';
  `);
  fs.writeFileSync(join(scripts,'sbom.mjs'),`
    import assert from 'node:assert/strict';
    export function checkSBOM(bytes,proof) {
      assert.deepEqual(proof,${JSON.stringify({probe:false,arch,config,revision,version,layer})});
      assert(bytes.equals(Buffer.from(${JSON.stringify(document)})));
      if (${phase === 'check' || phase === 'multiple'}) process.kill(process.pid,${JSON.stringify(signal)});
      return 'sbom=${sbom}';
    }
  `);
  const spec = {arch,config,version,revision,document,marker,source,meta,destination,trace,failure};
  executable(tool,`exec "${process.execPath}" - "$@" <<'JS'
    (${fakeSyft.toString()})(${JSON.stringify(spec)});
JS`);
  const args = [source,meta,inspect,arch,revision,version,destination];
  function run() {
    const hooks = [];
    if (failure === 'stamp' || failure === 'altered') {
      const hook = `
        import fs from 'node:fs';
        import {syncBuiltinESMExports} from 'node:module';
        const link = fs.linkSync;
        fs.linkSync = (file,dest)=>{
          fs.appendFileSync(${failure === 'stamp' ? JSON.stringify(meta) : 'file'},'!');
          link(file,dest);
        };
        syncBuiltinESMExports();
      `;
      hooks.push('--import','data:text/javascript,'+encodeURIComponent(hook));
    }
    if (['link','cleanup','reread','multiple','foreign','cleanup-error','rewrite','removed','replaced','mode','linked'].includes(phase)) {
      const hook = `
        import fs from 'node:fs';
        import {syncBuiltinESMExports} from 'node:module';
        const method = ${JSON.stringify(phase === 'link' ? 'linkSync' : 'rmSync')};
        const original = fs[method];
        fs[method] = (...args)=>{
          const signal = ${JSON.stringify(phase === 'multiple' ? 'SIGTERM' : signal)};
          if (signal && ${phase !== 'reread'}) process.kill(process.pid,signal);
          const value = original(...args);
          const dest = ${JSON.stringify(destination)};
          if (${phase === 'reread'}) {
            const read = fs.readSync;
            fs.readSync = (...params)=>{
              process.kill(process.pid,signal);
              return read(...params);
            };
            syncBuiltinESMExports();
          }
          if (${phase === 'cleanup-error'}) throw Error('interruption');
          if (${phase === 'rewrite'}) fs.writeFileSync(dest,'!'.repeat(fs.statSync(dest).size));
          if (${phase === 'removed'}) fs.unlinkSync(dest);
          if (${phase === 'mode'}) fs.chmodSync(dest,0o644);
          if (${phase === 'linked'}) fs.linkSync(dest,dest+'.other');
          if (${phase === 'foreign' || phase === 'replaced'}) {
            fs.unlinkSync(dest);
            fs.writeFileSync(dest,${JSON.stringify(phase === 'foreign' ? 'autre' : document)},{flag:'wx',mode:0o600});
          }
          return value;
        };
        syncBuiltinESMExports();
      `;
      hooks.push('--import','data:text/javascript,'+encodeURIComponent(hook));
    }
    const child = spawnSync(process.execPath,[...hooks,join(scripts,'inventory.mjs'),...args],{cwd:root,timeout:10000,
      encoding:'utf8',env:{HOME:root,TMPDIR:temp,PATH:root,TOKEN:marker,SYFT_CONFIG:marker,
        DOCKER_HOST:marker,SYFT_CHECK_FOR_APP_UPDATE:'true',SYFT_PARALLELISM:'9'}});
    assert.ifError(child.error);
    assert(!child.signal);
    assert(!child.stdout.includes(marker) && !child.stderr.includes(marker));
    assert.deepEqual(fs.readdirSync(temp),[]);
    if (fs.existsSync(trace)) assert(!fs.existsSync(fs.readFileSync(trace,'utf8')));
    return child;
  }
  return {source,meta,inspect,local,tool,bin,destination,args,run,trace,scripts};
}

function refused(result,code=1) {
  assert.equal(result.status,code);
  assert.equal(result.stdout,'');
  assert.match(result.stderr,refusal);
}

for (const arch of ['amd64','arm64']) {
  test('exécute Syft isolé et dépose exclusivement les octets validés · '+arch,t=>{
    const f = fixture(t,arch);
    const child = f.run();
    assert.equal(child.status,0,child.stderr);
    assert.equal(child.stderr,'');
    assert.equal(child.stdout,'id='+id+'\nconfig='+config+'\nlayers=11\nbinary_layer='+layer+'\nsbom='+sbom+'\n');
    assert.equal(fs.readFileSync(f.destination,'utf8'),document);
    assert.equal(fs.statSync(f.destination).mode & 0o777,0o600);
    refused(f.run());
    assert.equal(fs.readFileSync(f.destination,'utf8'),document);
  });
}

for (const failure of ['absent','symlink','invalid','too-large','status','signal','interrupt','modified',
  'replace','temporary','metadata','occupied','stamp','altered']) {
  test('un échec pendant ou après Syft ne dépose aucun inventaire · '+failure,t=>{
    const f = fixture(t,'arm64',failure);
    const result = f.run();
    refused(result,failure === 'interrupt' ? 143 : 1);
    assert(fs.existsSync(f.trace));
    if (failure === 'status') assert.match(result.stderr,/· exécution de Syft\./);
    if (failure === 'occupied') assert.equal(fs.readFileSync(f.destination,'utf8'),'other');
    else assert(!fs.existsSync(f.destination));
  });
}

for (const [signal,code] of [['SIGHUP',129],['SIGINT',130],['SIGTERM',143]]) {
  for (const phase of ['syft','check','link','cleanup','reread']) {
    test('interruption sans dépôt ni sortie de succès · '+phase+' '+signal,t=>{
      const f = fixture(t,'arm64',phase+':'+signal);
      refused(f.run(),code);
      assert(fs.existsSync(f.trace));
      assert(!fs.existsSync(f.destination));
    });
  }
}

test('le premier signal fixe le code même si un autre survient au nettoyage',t=>{
  const f = fixture(t,'arm64','multiple:SIGINT');
  refused(f.run(),130);
  assert(!fs.existsSync(f.destination));
});

test('une erreur de nettoyage ne masque pas le premier signal',t=>{
  const f = fixture(t,'arm64','cleanup-error:SIGHUP');
  refused(f.run(),129);
  assert(!fs.existsSync(f.destination));
});

test('une annulation tardive préserve le fichier déposé par un tiers',t=>{
  const f = fixture(t,'arm64','foreign:SIGTERM');
  refused(f.run(),143);
  assert.equal(fs.readFileSync(f.destination,'utf8'),'autre');
});

for (const mutation of ['rewrite','removed','replaced','mode','linked']) {
  test('relecture de la destination après nettoyage · '+mutation,t=>{
    const f = fixture(t,'arm64',mutation);
    refused(f.run());
    if (mutation === 'replaced') assert.equal(fs.readFileSync(f.destination,'utf8'),document);
    else assert(!fs.existsSync(f.destination));
    if (mutation === 'linked') assert.equal(fs.readFileSync(f.destination+'.other','utf8'),document);
  });
}

for (const [label,change,phase] of [
  ['argument manquant',f=>f.args.pop()],
  ['argument en trop',f=>f.args.push('unknown')],
  ['architecture',f=>{f.args[3]='amd64';}],
  ['révision',f=>{f.args[4]='c'.repeat(40);}],
  ['version',f=>{f.args[5]='0.2.1';}],
  ['métadonnées tronquées',f=>fs.writeFileSync(f.meta,'{'),'concordance des preuves de construction'],
  ['métadonnées contradictoires',f=>{
    const data = fs.readFileSync(f.meta,'utf8');
    fs.writeFileSync(f.meta,'{"containerimage.digest":"'+marker+'",'+data.slice(1));
  }],
  ['inspection incomplète',f=>fs.writeFileSync(f.inspect,'[]')],
  ['couche différente',f=>{
    f.local.RootFS.Layers[5] = config;
    fs.writeFileSync(f.inspect,JSON.stringify([f.local]));
  }],
  ['archive absente',f=>fs.unlinkSync(f.source),'lecture de l’archive et des métadonnées'],
  ['lien sur l’archive',f=>{fs.renameSync(f.source,f.source+'.real');fs.symlinkSync(f.source+'.real',f.source);}],
  ['outil absent',f=>fs.unlinkSync(f.tool),'préparation de Syft'],
  ['outil non exécutable',f=>fs.chmodSync(f.tool,0o600)],
  ['outil modifiable par un tiers',f=>fs.chmodSync(f.tool,0o777)],
  ['outil lié',f=>{fs.renameSync(f.tool,f.tool+'.real');fs.symlinkSync(f.tool+'.real',f.tool);}],
  ['répertoire d’outils lié',f=>{fs.renameSync(f.bin,f.bin+'.real');fs.symlinkSync(f.bin+'.real',f.bin);}],
  ['archive non Docker',f=>fs.copyFileSync('scripts/image-scan.mjs',join(f.scripts,'image-scan.mjs')),
    'contrôle de l’archive Docker · archive tronquée']
]) {
  test('refus avant Syft · '+label,t=>{
    const f = fixture(t);
    change(f);
    const result = f.run();
    refused(result);
    if (phase) assert.equal(result.stderr,'Inventaire de l’image refusé · '+phase+'.\n');
    assert(!fs.existsSync(f.trace));
    assert(!fs.existsSync(f.destination));
  });
}

test('la destination préexistante et les liens ne sont jamais suivis ni remplacés',t=>{
  const f = fixture(t);
  fs.symlinkSync(f.meta,f.destination);
  const old = fs.readFileSync(f.meta);
  refused(f.run());
  assert.equal(fs.readlinkSync(f.destination),f.meta);
  assert(fs.readFileSync(f.meta).equals(old));
  assert(!fs.existsSync(f.trace));
});
