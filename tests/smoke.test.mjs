import assert from 'node:assert/strict';
import test from 'node:test';
import fs from 'node:fs';
import {spawnSync} from 'node:child_process';
import os from 'node:os';
import path from 'node:path';
import {runInNewContext} from 'node:vm';

const candidate = 'sha256:' + 'a'.repeat(64);
const other = 'sha256:' + 'b'.repeat(64);
const container = 'c'.repeat(64);

// PATH ne contient que les doubles et Node. Aucun démon Docker n’est accessible.
function run(t, script, failure='', args=['synthetic', candidate]) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'smoke-test-'));
  t.after(() => fs.rmSync(dir, {recursive:true, force:true}));
  const log = path.join(dir,'trace');
  const env = {PATH:dir, DOCKER_CONTEXT:'synthetic', FAILURE:failure, LOG:log, TMPDIR:dir};
  fs.symlinkSync(process.execPath, path.join(dir,'node'));
  if (script === 'smoke') {
    fs.writeFileSync(path.join(dir,'docker'), smoke, {mode:0o700});
    if (failure === 'log-error' || failure === 'log-signal') {
      const preload = path.join(dir,'truncated.cjs');
      fs.writeFileSync(preload,`
        const cp = require('node:child_process');
        const original = cp.spawnSync;
        cp.spawnSync = (name,args,options) => {
          const result = original(name,args,options);
          if (name === 'docker' && args[0] === 'logs') {
            if (process.env.FAILURE === 'log-error') result.error = {code:'ENOBUFS'};
            else result.signal = 'SIGTERM';
            require('node:fs').appendFileSync(process.env.LOG,'fault\\n');
          }
          return result;
        };
      `);
      env.NODE_OPTIONS = '--require=' + JSON.stringify(preload);
    }
  } else {
    const preload = path.join(dir,'rehearsal.cjs');
    fs.writeFileSync(preload, '(' + fakeRehearsal.toString() + ')(' + JSON.stringify(candidate) + ')');
    env.NODE_OPTIONS = '--require=' + JSON.stringify(preload);
  }
  const result = spawnSync('/bin/sh',['scripts/'+script+'.sh',...args],{encoding:'utf8',timeout:15000,env});
  assert.ifError(result.error);
  assert(!/private-sentinel-test|smoke-csrf-test|smoke-header-test/i.test(result.stdout+result.stderr));
  result.trace = fs.existsSync(log) ? fs.readFileSync(log,'utf8').trim().split('\n') : [];
  return result;
}

const visible = 'additions airvpn docker_updates downloads dsm freebox location maintenance myelectricaldata plex raid releases requests storage system tautulli uploads vpn weather';
const hidden = 'bookorbit disks operation services volumes waiting';
const unavailable = {state:'unavailable',attempt:100,lastSuccess:null};
const sample = (keys,measured=true) => JSON.stringify({
  failures:{}, observed:Object.fromEntries(keys ? keys.split(' ').map(k => [k,true]) : []),
  status:{weather:{state:'unconfigured'},cpu:unavailable,ram:measured?{state:'fresh'}:unavailable,storage:unavailable},
  ...(measured?{system:{ram:42}}:{}),storage:{shared:false},weatherRevision:1,
  versions:{additions:1,plex:1,releases:1,requests:1}
});
const dials = 'cpu ram raid settings storage dockhand - beszel freebox-delta - homebridge myelectricaldata weather freetv - dsm tautulli releases clock plex seerr bookorbit agregarr freshrss posterizarr radarr sonarr c411 - prowlarr deemix github - cloudflare airvpn c411-site alerts'.split(' ');
const demoGrid = JSON.stringify({positions:dials.map(id=>id==='-'?null:id).with(14,'date')});
const grid = (...extra) => JSON.stringify({positions:dials.map((id,i)=>
  ({1:'sun',6:'moon',9:'tonight',14:'date'})[i] ??
  (['clock','weather','alerts','settings','cpu','storage',...extra].includes(id) ? id : null))});
const failure502 = {level:'error',logger:'http.log.error',status:502,
  msg:'dial unix /tmp/absente-smoke.sock: connect: no such file or directory'};
const smoke = `#!/bin/sh
set -eu
candidate=${candidate}
other=${other}
id=${container}
stage=entry
if test -f "$LOG.stage"; then read -r stage < "$LOG.stage"; fi
name=
label=
if test -f "$LOG.owner"; then read -r name label < "$LOG.owner"; fi
case "$1" in
  image)
    echo "tag-$stage" >> "$LOG"
    image=$candidate
    if test "$FAILURE" = "tag-$stage"; then image=$other; fi
    if test "$3" = --format; then
      test "$5" = synthetic
      echo "$image"
    else
      test "$3" = synthetic
      if test "$FAILURE" = classic; then
        echo '[{"Id":"'$image'","Os":"linux","Architecture":"arm64","Config":{}}]'
      else
        echo '[{"Id":"'$image'","Os":"linux","Architecture":"arm64","Config":{},"Descriptor":{"digest":"'$image'"}}]'
      fi
    fi
    test "$FAILURE" != "inspect-$stage" || exit 71 ;;
  run)
    case " $* " in *" --pull=never "*" $candidate "*) ;; *) exit 88 ;; esac
    case " $* " in
      *" --rm "*) stage=profile; test "$FAILURE" != witness || exit 66 ;;
      *) stage=probe ;;
    esac
    echo "$stage" > "$LOG.stage"
    echo "$stage" >> "$LOG"
    if test "$FAILURE" = bad-id; then echo unrelated; exit 0; fi
    while test "$#" -gt 1; do
      case "$1" in --name) name=$2 ;; --label) label=$2 ;; esac
      shift
    done
    echo "$name $label" > "$LOG.owner"
    if test "$FAILURE" != lost-run; then echo "$id"; fi
    if test "$FAILURE" = "failed-run-$stage" || test "$FAILURE" = foreign-run || test "$FAILURE" = lost-run; then
      echo fault >> "$LOG"
      exit 73
    fi ;;
  ps)
    if test -z "$name" || test "$FAILURE" = foreign-run; then exit 0; fi
    case " $* " in *" name=^/$name$ "*) ;; *) exit 88 ;; esac
    case " $* " in *" label=$label "*) ;; *) exit 88 ;; esac
    test -n "$label"
    echo "$id" ;;
  inspect)
    case "$3" in
      '{{.State.Status}}') echo exited; test "$FAILURE" != status || exit 75 ;;
      '{{.State.ExitCode}}') echo 1; test "$FAILURE" != code || exit 76 ;;
      container)
        test "$4" = "$id" || test "$4" = "$name"
        image=$candidate
        manifest=$candidate
        test "$FAILURE" != "image-$stage" || image=$other
        test "$FAILURE" != "manifest-$stage" || manifest=$other
        echo "id-$stage" >> "$LOG"
        arch=arm64
        if test "$FAILURE" = bad-platform; then arch=amd64; echo fault >> "$LOG"; fi
        owner=\${label#*=}
        item='{"Id":"'$id'","Image":"'$image'","Name":"/'$name'","Config":{"Labels":{"next-portail.test":"'$owner'"}}'
        if test "$FAILURE" = classic; then
          echo "[$item}]"
        else
          echo '['$item',"ImageManifestDescriptor":{"digest":"'$manifest'","platform":{"os":"linux","architecture":"'$arch'"}}}]'
        fi
        test "$FAILURE" != "identity-$stage" || exit 78 ;;
      *) exit 88 ;;
    esac ;;
  logs)
    if test "$stage" = profile; then
      echo finished > "$LOG.stage"
      if test "$FAILURE" = logs-cut; then
        echo fault >> "$LOG"
        trap "exit 0" TERM
        printf "%1048577s" x
        printf private-sentinel-test
      fi
      exit 0
    fi
    echo private-sentinel-test >&2
    if test "$FAILURE" != other; then echo 'Vérifiez les montages privés' >&2; fi
    echo logs > "$LOG.stage"
    test "$FAILURE" != logs || exit 77 ;;
  rm) echo clean >> "$LOG"; echo removed > "$LOG.stage"; echo > "$LOG.owner" ;;
  stop) echo stop >> "$LOG"; echo stopped > "$LOG.stage"; echo > "$LOG.owner" ;;
  exec)
    if test "$2" = -i; then
      case "$8-$9" in 5-minimal|6-partial|31-demo) ;; *) exit 89 ;; esac
      echo "$9" > "$LOG.mode"
      exit 0
    fi
    if test "$3" = portal-start; then exit 0; fi
    read -r mode < "$LOG.mode"
    if test "$3" = sh; then
      test "$mode" = demo
      test "$4" = -eu && test "$5" = -c || exit 89
      echo proxy >> "$LOG"
      printf 'HTTP/1.1 502 Bad Gateway\\r\\n\\r\\n\\000'
      echo '${JSON.stringify(failure502)}'
      if test "$FAILURE" = proxy-leak; then echo fault >> "$LOG"; echo smoke-csrf-test; fi
      exit 0
    fi
    for path in "$@"; do :; done
    case "$path" in
      */api/positions)
        case "$mode-$FAILURE" in
          minimal-private-slots) echo fault >> "$LOG"; echo '${grid().slice(0,-1)},"libres":[6,9,14,28,32]}' ;;
          minimal-old-ram) echo fault >> "$LOG"; echo '${grid().replace('"sun"','"ram"')}' ;;
          minimal-missing-moon) echo fault >> "$LOG"; echo '${grid().replace('"moon"','null')}' ;;
          minimal-missing-date) echo fault >> "$LOG"; echo '${grid().replace('"date"','null')}' ;;
          minimal-hidden-plex) echo fault >> "$LOG"; echo '${grid('plex')}' ;;
          partial-missing-cpu) echo fault >> "$LOG"; echo '${grid('github').replace('"cpu"','null')}' ;;
          demo-missing-alerts) echo fault >> "$LOG"; echo '${demoGrid.replace('"alerts"','null')}' ;;
          minimal-*) echo '${grid()}' ;;
          partial-*) echo '${grid('cpu','github')}' ;;
          demo-*) echo '${demoGrid}' ;;
        esac
        exit 0 ;;
      */modules/clock/module.json)
        theme=espace
        if test "$FAILURE" = bad-theme; then echo fault >> "$LOG"; theme=nature; fi
        echo '{"interface":{"apparence":{"theme_decor":"'$theme'","couleur_lueur":"jaune"}}}'
        exit 0 ;;
    esac
    case "$mode-$3" in
      demo-cat) echo '${sample(visible+' '+hidden)}' ;;
      demo-wget) echo '${sample(visible)}' ;;
      *-cat) echo '${sample('storage volumes',false)}' ;;
      *-wget)
        case "$FAILURE" in
          false-ram) echo fault >> "$LOG"; echo '${sample('storage')}' ;;
          false-cpu) echo fault >> "$LOG"; echo '${sample('storage',false).replace('"cpu":{"state":"unavailable"','"cpu":{"state":"fresh"')}' ;;
          *) echo '${sample('storage',false)}' ;;
        esac ;;
    esac ;;
  *) exit 88 ;;
esac
`;

for (const script of ['smoke','rehearse']) {
  for (const [reason,args] of [
    ['absent',['synthetic']], ['tronqué',['synthetic',candidate.slice(0,-1)]],
    ['non hexadécimal',['synthetic',candidate.slice(0,-1)+'x']],
    ['majuscule',['synthetic',candidate.toUpperCase()]]
  ]) {
    test(script+' refuse un identifiant '+reason+' avant tout accès au moteur', t => {
      const result = run(t,script,'',args);
      assert.equal(result.status,2);
      assert.deepEqual(result.trace,[]);
    });
  }
}

for (const [failure,expected] of [['status',75],['code',76],['logs',77],['other',1],['witness',66]]) {
  test('Le contrôle des droits exige deux refus prouvés · '+failure, t => {
    const result = run(t,'smoke',failure);
    assert.equal(result.status,expected,result.stderr);
    assert.equal(result.trace.filter(k => k === 'clean').length,failure === 'witness' ? 2 : 1);
    assert.equal(result.stdout.includes('0755 et 0777 refusés'),failure === 'witness');
  });
}

for (const [failure,expected,last] of [
  ['tag-entry',1,'tag-entry'], ['inspect-entry',71,'tag-entry'], ['bad-id',1,'probe'],
  ['image-probe',1,'clean'], ['manifest-probe',1,'clean'], ['identity-probe',78,'clean'],
  ['image-logs',1,'clean'], ['tag-removed',1,'tag-removed'], ['inspect-removed',71,'tag-removed'],
  ['image-profile',1,'stop'], ['manifest-profile',1,'stop'], ['identity-profile',78,'stop'],
  ['image-finished',1,'stop'], ['tag-stopped',1,'tag-stopped']
]) {
  test('smoke bloque toute substitution ou inspection défaillante · '+failure, t => {
    const result = run(t,'smoke',failure);
    assert.equal(result.status,expected,result.stderr);
    assert.equal(result.trace.at(-1),last);
    if (['profile','finished','stopped'].includes(failure.split('-')[1])) {
      assert(result.stdout.includes('0755 et 0777 refusés'));
      assert(!result.stdout.includes('minimal OK'));
    }
    else assert(!result.stdout.includes('0755 et 0777 refusés'));
  });
}

function checkClient(script,port,request,response) {
  // Le client attend les en-têtes de cette requête avant la demi-fermeture.
  // Un processus timeout par sonde finit par saturer la limite de PID de la pile.
  assert(!/timeout\s+\d+\s+nc\b/.test(script));
  // Un délai dépassé reste une erreur, même après réception du bon statut.
  let at=0;
  for (const step of [
    'mkfifo -m 600 '+request, ': >'+response,
    'nc -w 3 127.0.0.1 '+port+' <'+request+' >'+response+' &',
    'client=$!', 'exec 3>'+request, 'printf ', ' >&3',
    "until awk '/^\\r$/ {ok=1;exit} END {exit !ok}' "+response+'; do',
    'kill -0 "$client" 2>/dev/null || break', 'exec 3>&-', 'wait "$client"\n'
  ]) {
    const index=script.indexOf(step,at);
    assert(index>=0,'Étape du client HTTP absente ou mal ordonnée sur le port '+port+' '+step);
    at=index+step.length;
  }
}

test('smoke exige la réponse de la socket Caddy même pour les refus de Réglages',()=>{
  const script = fs.readFileSync('scripts/smoke.sh','utf8');
  const probes = script.split("<<'PROBES'\n")[1].split('\nPROBES')[0];
  const syntax = spawnSync('/bin/sh',['-n'],{input:probes,encoding:'utf8'});
  assert.ifError(syntax.error);
  assert.equal(syntax.status,0,syntax.stderr);
  assert.match(probes,/test -S \/tmp\/next-portail\.sock/);
  assert.match(probes,/Cross-Origin-Resource-Policy: same-origin/);
  assert.match(probes,/Set-Cookie:/);
  for (const [method,path] of [['GET',''],['PATCH',''],['POST','/login'],['POST','/logout']]) {
    assert(probes.includes('probe '+method+' api/reglages'+path+' 404'));
  }
  for(const method of ['GET','PATCH']) assert(probes.includes('probe '+method+' api/alertes 404'));
  assert(probes.includes('probe GET api/positions 200'));
  for(const path of ['monitoring','monitoring/app.js','monitoring/app.css','monitoring/inter.woff2','api/monitoring/cpu','api/monitoring/raid/synced/60d']){
    assert(probes.includes('probe GET '+path+' 404'));
  }
  assert(probes.includes("font-src 'self';"));
  assert(probes.includes('/appdata/monitoring.sqlite3'));
  assert(probes.includes('probe HEAD decors/espace/01.webp 200'));
  assert(probes.includes('probe GET decors/nature/01.webp 404'));
  assert.match(script,/demo\).*PORTAL_SETTINGS_ORIGIN=https:\/\/essai\.invalid.*--demo/);
  const validation=probes.match(/awk -v status=.*? '([\s\S]*?)' \/tmp\/response/);
  assert(validation);
  for(const status of [200,499]){
    const result=spawnSync('awk',['-v','status=200','-v','method=GET','-v','path=api/positions',validation[1]],
      {input:'HTTP/1.1 '+status+' Test\r\n\r\n{}'});
    assert.ifError(result.error);
    assert.equal(result.status,status===200?0:1);
  }
  checkClient(probes,8080,'/tmp/request','/tmp/response');
});

test('smoke exige le 502 de la socket absente et refuse chaque témoin dans les deux sorties',()=>{
  const script = fs.readFileSync('scripts/smoke.sh','utf8');
  const begin = script.indexOf('const privateMarker =');
  const end = script.indexOf('\ntry {',begin);
  assert(begin>=0 && end>begin);
  const {checkProxy,proxy} = runInNewContext(script.slice(begin,end)+'\n({checkProxy,proxy})',
    {},{timeout:1000,codeGeneration:{strings:false,wasm:false}});
  const syntax = spawnSync('/bin/sh',['-n'],{input:proxy,encoding:'utf8'});
  assert.ifError(syntax.error);
  assert.equal(syntax.status,0,syntax.stderr);
  for (const fragment of ['/etc/caddy/Caddyfile','bind 127.0.0.1','/tmp/absente-smoke.sock',
    'PATCH /api/reglages HTTP/1.1','X-CSRF-Token: smoke-csrf-test','X-Smoke: smoke-header-test']) {
    assert(proxy.includes(fragment));
  }
  const response = 'HTTP/1.1 502 Bad Gateway\r\n\r\n';
  const log = JSON.stringify(failure502);
  const packet = (reply=response,journal=log)=>reply+'\0'+journal;
  checkProxy(packet());
  for (const broken of [packet(response.replace('502','499')),packet(response.replace('502','404')),packet(response,''),packet(response,'{}'),
    packet(response,log.replace('502','500')),packet(response,log.replace('absente-smoke','autre')),
    packet(response,JSON.stringify({...failure502,request:{}}))]) {
    assert.throws(()=>checkProxy(broken));
  }
  for (const marker of ['smoke-csrf-test','smoke-header-test']) {
    assert.throws(()=>checkProxy(packet(response+marker)));
    assert.throws(()=>checkProxy(packet(response,log+'\n'+marker)));
  }
  checkClient(proxy,18080,'"$dir/request"','"$dir/response"');
});

for (const failure of ['failed-run-probe','failed-run-profile','foreign-run','lost-run','bad-platform',
  'private-slots','old-ram','missing-moon','missing-date','false-ram','false-cpu','hidden-plex','missing-cpu','missing-alerts','bad-theme','proxy-leak',
  'log-error','log-signal','logs-cut']) {
  test('smoke refuse un résultat incomplet et protège les autres conteneurs · '+failure, t => {
    const result = run(t,'smoke',failure);
    assert(result.trace.includes('fault'),result.trace.slice(-5).join());
    assert.equal(result.status,failure.includes('run') ? 73 : 1);
    assert(!result.stdout.includes('demo OK'));
    const cleaned = result.trace.filter(k => k === 'clean' || k === 'stop').length;
    const created = result.trace.filter(k => k === 'probe' || k === 'profile').length;
    assert.equal(cleaned, failure === 'foreign-run' ? 0 : created);
  });
}

for (const mode of ['classic','containerd']) {
  test('smoke vérifie chaque conteneur avant et après le profil · '+mode, t => {
    const result = run(t,'smoke',mode);
    assert.equal(result.status,0,result.stderr);
    assert(result.stdout.endsWith('minimal OK\npartial OK\ndemo OK\n'));
    assert.equal(result.trace.filter(k => k === 'proxy').length,1);
    assert.equal(result.trace.filter(k => k === 'id-probe').length,2);
    assert.equal(result.trace.filter(k => k === 'id-logs').length,2);
    assert.equal(result.trace.filter(k => k === 'id-profile').length,3);
    assert.equal(result.trace.filter(k => k === 'id-finished').length,3);
    assert.equal(result.trace.filter(k => k === 'tag-stopped').length,3);
  });
}

// Les appels du script Node sont interceptés en mémoire. Les volumes, images
// et conteneurs ne sont que des entrées dans ces tables propres au processus.
function fakeRehearsal(candidate) {
  const fs = require('node:fs');
  const prior = JSON.parse(fs.readFileSync('scripts/previous-release.json'));
  const {FAILURE,LOG} = process.env;
  const classic = ['classic','index-classic'].includes(FAILURE);
  const old = prior.image+'@'+prior.digest;
  const native = prior.platforms.arm64;
  const oldId = FAILURE === 'index-classic' ? prior.digest : classic ? 'sha256:'+'1'.repeat(64) : native;
  const bad = 'sha256:'+'d'.repeat(64);
  const trace = value => fs.appendFileSync(LOG,value+'\n');
  const change = name => {
    if (name !== FAILURE) return false;
    trace('fault');
    return true;
  };
  const labels = {
    'org.opencontainers.image.revision':prior.revision,
    'org.opencontainers.image.version':prior.version
  };
  const version = fs.readFileSync('Cargo.toml','utf8').match(/^version = "([^"]+)"$/m)[1];
  const volumes = new Map(), containers = new Map();
  let active, oldOriginal, modernOriginal, serial=0, step=0, after=false, signaled=false, retry=false;
  const newId = () => (++serial).toString(16).padStart(64,'0');
  const options = {ReadonlyRootfs:true,NetworkMode:'none',Privileged:false,CapDrop:['ALL'],
    SecurityOpt:['no-new-privileges:true']};
  const tmp = 'rw,noexec,nosuid,nodev,size=16m,mode=1777';
  const out = 'rw,noexec,nosuid,nodev,size=1280m,uid=1000,gid=1000,mode=0700';
  function image(ref) {
    const legacy = ref === old;
    const Id = legacy ? oldId : candidate;
    const item = {Id,Os:'linux',Architecture:'arm64',Config:{Labels:legacy ? {...labels} :
      {'org.opencontainers.image.version':change('wrong-version') ? prior.version : version}},
      RepoDigests:[ref]};
    if (!classic) item.Descriptor = {digest:Id,platform:{architecture:'arm64',os:'linux'}};
    if (legacy && classic) change('index-classic');
    if (!legacy && change('unsafe-image-volume')) item.Config.Volumes = {'/host':{}};
    if (!legacy && change('tag-'+step)) item.Id = bad;
    if (!legacy && change('descriptor')) item.Descriptor.digest = bad;
    if (legacy && step === 4 && change('labels')) item.Config.Labels = {};
    if (!legacy && step === 4 && change('candidate-labels')) item.Config.Labels['org.opencontainers.image.version'] = '0.1.0';
    return [item];
  }
  function launch(legacy,helper,Labels,Mounts,name) {
    const Id = newId();
    const Tmpfs = legacy || helper ? {'/tmp':tmp} : {'/tmp':tmp,'/out':out};
    const item = {Id,Image:legacy ? (classic ? oldId : prior.digest) : candidate,
      Name:'/'+name,Config:{Labels,User:'1000:1000'},HostConfig:{...options,Tmpfs},
      Mounts:Mounts.map(m => ({...m,Driver:'local'})),State:{Status:'created'}};
    if (!classic) item.ImageManifestDescriptor = {digest:legacy ? native : candidate,
      platform:{os:'linux',architecture:'arm64'}};
    containers.set(Id,item);
    if (!helper) { active = Id; after = false; }
    trace(helper ? 'helper' : 'service-'+step);
    return item;
  }
  function inspect(ref) {
    const c = structuredClone(containers.get(ref) ?? [...containers.values()].find(c => c.Name === '/'+ref));
    const which = c.Id === active ? 'service-'+step :
      (c.State.Status === 'exited' ? 'finished' : 'helper');
    if (change('image-'+which)) c.Image = bad;
    if (change('manifest-'+which)) c.ImageManifestDescriptor.digest = bad;
    if (which === 'helper' && change('writable')) c.Mounts[0].RW = true;
    if (which === 'service-2' && after && change('after')) c.Image = bad;
    if (which === 'finished' && change('exit')) c.State.ExitCode = 1;
    if (which === 'helper' && change('extra-write')) c.Mounts.push({...c.Mounts[0],Destination:'/extra',RW:true});
    if (which === 'helper' && change('duplicate-target')) c.Mounts.push({...c.Mounts[0],RW:true});
    if (which === 'helper' && change('cap-helper')) c.HostConfig.CapAdd=['NET_ADMIN'];
    if (which === 'service-2' && change('cap-service')) c.HostConfig.CapAdd=['NET_ADMIN'];
    if (which === 'helper' && change('host-helper')) c.HostConfig.NetworkMode = 'bridge';
    if (which === 'helper' && change('wrong-helper-platform')) c.ImageManifestDescriptor.platform.os = 'windows';
    if (which === 'finished' && change('write-after')) c.Mounts[0].RW = true;
    if (which === 'service-2' && change('extra-service')) c.Mounts.push({...c.Mounts[0],Destination:'/extra'});
    if (which === 'service-2' && change('type-service')) c.Mounts[0].Type = 'bind';
    if (which === 'service-2' && change('wrong-platform')) c.ImageManifestDescriptor.platform.architecture = 'amd64';
    if (which === 'service-2' && change('missing-descriptor')) delete c.ImageManifestDescriptor;
    if (which === 'service-2' && change('name-service')) c.Name = '/unexpected';
    if (which === 'service-2' && change('unsafe-tmpfs')) c.HostConfig.Tmpfs['/extra'] = tmp;
    if (which === 'service-2' && after && change('mount-after')) c.Mounts[0].Name = 'f'.repeat(64);
    return [c];
  }
  function helper(c) {
    const data = volumes.get(c.Mounts[0].Name).files;
    const cmd = c.command;
    if (cmd.includes('cp -a')) {
      const selection = cmd.match(/cp -a (.*) \/out\//)[1];
      const target = volumes.get(c.Mounts[1].Name).files;
      if (selection === '.' && data.has('versions.json')) trace('prototype-copy');
      for (const name of selection === '.' ? data : selection.split(' ')) target.add(name);
    } else if (cmd.includes('/out/nouveautes.json')) {
      volumes.get(c.Mounts[1].Name).files.add('nouveautes.json');
    } else if (cmd.includes('/out/themes/jardin')) {
      const target = volumes.get(c.Mounts[1].Name).files;
      modernOriginal = target;
      target.add('themes/jardin/theme.yaml');
      for (let n=1;n<=36;n++) target.add('themes/jardin/'+String(n).padStart(2,'0')+'.webp');
      if (change('missing-decor')) target.delete('themes/jardin/36.webp');
    } else if (cmd.includes('sha256sum')) {
      return [...data].sort().map(key => {
        const mutated = step===4 && (
          (key==='themes/jardin/theme.yaml' && change('changed-theme')) ||
          (data===oldOriginal && key==='cadrans.json' && change('changed-prototype')) ||
          (data===modernOriginal && key==='config.yaml' && change('changed-modern')));
        return (mutated ? 'b' : 'a').repeat(64)+'  ./'+key;
      }).join('\n');
    } else if (cmd.includes('base64')) {
      const header = Buffer.alloc(200);
      header.write('SQLite format 3\0',100);
      header.writeUInt32BE(change('wrong-monitoring') ? 0x4e50544c : 0x4e504d31,168);
      header.write('SQLite format 3\0');
      header.writeUInt32BE(change('pre-origin-schema') ? 3 : 4,60);
      header.writeUInt32BE(0x4e50544c,68);
      return header.toString('base64');
    } else throw Error();
    return '';
  }
  function docker(a,input) {
    const last = a.at(-1);
    if (a.join(' ') === 'image inspect --help') return classic ? 'Options' : '--platform string';
    if (a[0] === 'image' && a[1] === 'inspect') return image(last);
    if (a[0] === 'volume') {
      if (a[1] === 'create') {
        const label = a[a.indexOf('--label')+1];
        const name = last === label ? newId() : last;
        if (volumes.has(name)) throw Error();
        volumes.set(name,{files:new Set(),label:label.split('=')[1]});
        trace('volume');
        return name;
      }
      if (!volumes.has(last)) throw Error();
      if (a[1] === 'inspect') return [{Name:last,Driver:'local',
        Options:change('volume-bind') ? {o:'bind',type:'none',device:'/synthetic'} :
          change('volume-malformed') ? [] : null,Labels:{
        'next-portail.test':(step === 4 && change('foreign-volume')) ||
          (step === 1 && change('foreign-helper')) ? 'other' : volumes.get(last).label
      }}];
      if (a[1] === 'rm') {
        volumes.delete(last);
        trace('removed');
        return '';
      }
    }
    if (a[0] === 'compose') {
      if (a.includes('config')) {
        const dir = a[a.indexOf('--project-directory')+1];
        const legacy = fs.readFileSync(dir+'/compose.yaml','utf8').includes(old);
        if (a.includes('--images')) {
          if (legacy || a.slice(-5).join(' ') !== '-f - config --images next-portail' ||
            JSON.parse(input).services['next-portail'].image !== candidate) throw Error();
          trace('pinned');
          return change('mutable-ref') ? prior.image+':latest' : candidate;
        }
        const source = require('node:path').resolve(dir,'../appdata/next-portail');
        return {services:{'next-portail':{
          image:legacy ? old : prior.image+':latest',user:'1000:1000',read_only:true,cap_drop:['ALL'],
          security_opt:options.SecurityOpt,environment:legacy ? {} : {
            PORTAL_SETTINGS_USER:'',PORTAL_SETTINGS_PASSWORD:'',
            PORTAL_SETTINGS_ORIGIN:change('enabled-settings') ? 'https://essai.invalid' : ''
          },command:['--network'],
          volumes:[legacy ? {target:'/out'} : {target:'/appdata',type:'bind',source}],
          tmpfs:legacy ? ['/tmp:'+tmp] : ['/tmp:'+tmp,'/out:'+out],
          logging:{driver:'local',options:{'max-size':'5m','max-file':'3'}},
          ports:[{host_ip:'127.0.0.1',target:8080}]
        }}};
      }
      const cfg = JSON.parse(input);
      const svc = cfg.services['next-portail'];
      const legacy = svc.image === old;
      if (!legacy && svc.image !== candidate) throw Error();
      if (svc.pull_policy !== 'never' || svc.network_mode !== 'none') throw Error();
      const Name = cfg.volumes.copy.name;
      const data = volumes.get(Name).files;
      if (legacy) {
        oldOriginal ??= data;
        trace('boot-prototype');
      } else if (data.has('themes/jardin/theme.yaml')) {
        const dir = require('node:path').dirname(a[a.indexOf('--env-file')+1]);
        trace(fs.existsSync(dir+'/../previous/Caddyfile') ? 'boot-with-caddy' : 'boot-without-caddy');
      } else trace('boot-migration');
      const names = legacy ? ['.next-portal-rust','cadrans.json','versions.json'] :
        ['.portal.lock','config.yaml','monitoring.sqlite3','portail.sqlite3'];
      for (const name of names) data.add(name);
      step++;
      launch(legacy,false,svc.labels,[{Name,Type:'volume',Destination:legacy ? '/out' : '/appdata',RW:true}],svc.container_name);
      return '';
    }
    if (a[0] === 'inspect') return inspect(last);
    if (a[0] === 'ps') {
      if (!a.includes('--no-trunc') || !a.includes('--all') || !a.includes('--quiet')) throw Error();
      const filter = a.find(v=>v.startsWith('label=next-portail.test='));
      const name = a.find(v=>v.startsWith('name=^/'));
      const item = name ? [...containers.values()].find(c => name === 'name=^'+c.Name+'$') :
        containers.get(a.find(v => v.startsWith('id='))?.slice(3) ?? active);
      if (!item) return '';
      if (!filter) throw Error();
      if (filter !== 'label=next-portail.test='+item.Config.Labels['next-portail.test']) return '';
      return item.Id;
    }
    if (a[0] === 'create') {
      if (!a.includes(candidate) || !a.includes('--pull=never') || !a.includes('--read-only')) throw Error();
      const mounts = a.filter(v => v.startsWith('type=volume,')).map(v => ({
        Type:'volume',Name:v.match(/source=([^,]+)/)[1],Destination:v.match(/target=([^,]+)/)[1],
        RW:!v.includes(',readonly')
      }));
      if (mounts[0].RW) throw Error();
      const label = a[a.indexOf('--label')+1].split('=')[1];
      const item = launch(false,true,{'next-portail.test':label},mounts,a[a.indexOf('--name')+1]);
      item.command = last;
      if (change('bad-create-id')) return 'truncated';
      if (change('foreign-container')) item.Config.Labels['next-portail.test'] = 'other';
      return item.Id;
    }
    if (a[0] === 'start') {
      const item = containers.get(last);
      item.State = {Status:'exited',ExitCode:0};
      trace('start-helper');
      return helper(item);
    }
    if (a[0] === 'exec') {
      if (last === '--health') trace('health-'+step);
      if (last.endsWith('/cadrans.json')) return {failures:{},status:{plex:{state:'unconfigured'}}};
      if (last.endsWith('/api/positions')) {
        const positions = Array(37).fill(null);
        const moved = step>2 && !change('unrestored-order');
        positions[moved?19:3]='settings';
        positions[moved?3:19]='plex';
        positions[0]='cpu';
        positions[1]='sun';
        positions[moved?9:6]='moon';
        positions[moved?6:9]='tonight';
        positions[4]='storage';
        positions[12]='weather';
        positions[14]='date';
        positions[18]='clock';
        positions[36]='alerts';
        return {positions};
      }
      if (last.endsWith('/modules/clock/module.json')) {
        return {interface:{apparence:{theme_decor:step===2 || change('unrestored-theme') ? 'espace' : 'jardin'}}};
      }
      if (last.includes('decors/') && last.includes('sha256sum')) {
        if (!last.includes('for rank in 03 06 10;')) throw Error();
        const order = step===2 || change('unrestored-art') ? 'abc' : 'cab';
        return [...order].map(ch=>ch.repeat(64)+'  /tmp/decor').join('\n');
      }
      if (last.endsWith('/module.json')) return {url:'https://example.invalid/films/',refreshSeconds:32};
      return '';
    }
    if (a[0] === 'logs') { after = true; return ''; }
    if (a[0] === 'stop') return '';
    if (a[0] === 'rm') {
      if (!retry && last !== active && change('helper-rm')) { retry = true; return ''; }
      if (!containers.delete(last)) throw Error();
      trace('clean');
      return '';
    }
    throw Error();
  }
  require('node:child_process').spawnSync = (name,a,opts) => {
    try {
      if (name !== 'docker' || opts.env.DOCKER_CONTEXT !== 'synthetic') throw Error();
      const value = docker(a,opts.input);
      if (!signaled && ((a[0] === 'image' && change('signal')) || (a[0] === 'start' && change('signal-helper')))) {
        signaled = true;
        process.kill(process.pid,'SIGTERM');
      }
      const error = (a[0] === 'logs' && change('logs-truncated')) || (a[0] === 'image' && change('timeout')) ||
        (a[0] === 'exec' && a.at(-1) === '--health' && change('health-error')) ||
        (a[0] === 'compose' && a.includes('up') && change('compose-error')) ||
        (a[0] === 'create' && change('create-error'));
      const signal = a[0] === 'logs' && change('logs-signal');
      const fail = (a[0] === 'image' && change('inspect')) || (a[0] === 'start' && change('start')) ||
        (a[0] === 'volume' && a[1] === 'create' && change('volume-status')) ||
        (a[0] === 'rm' && retry && containers.has(a.at(-1))) ||
        (a[0] === 'create' && change('create')) ||
        (a[0] === 'inspect' && (a.at(-1).endsWith('-helper') ||
          (a.at(-1) !== active && containers.has(a.at(-1)))) && change('inspect-helper')) ||
        (a[0] === 'inspect' && a.at(-1).endsWith('-app') && change('inspect-service'));
      return {status:fail ? 83 : 0,stdout:typeof value === 'string' ? value : JSON.stringify(value),stderr:'',
        error:error ? {code:FAILURE === 'timeout' ? 'ETIMEDOUT' : 'ENOBUFS'} : undefined,
        signal:signal ? 'SIGTERM' : undefined};
    } catch {
      trace('unexpected');
      return {status:84,stdout:'',stderr:'private-sentinel-test'};
    }
  };
}

for (const mode of ['classic','containerd']) {
  test('répétition complète simulée avec '+mode, t => {
    const result = run(t,'rehearse',mode);
    assert.equal(result.status,0,result.stderr+result.trace.slice(-5));
    assert.equal(result.trace.filter(k => k === 'pinned').length,4);
    assert.deepEqual(result.trace.filter(k => k.startsWith('boot-')),
      ['boot-prototype','boot-migration','boot-without-caddy','boot-with-caddy']);
    assert.equal(result.trace.filter(k => k === 'prototype-copy').length,1);
    assert.deepEqual(result.trace.filter(k => k.startsWith('health-')),['health-1','health-2','health-3','health-4']);
    assert.equal(result.trace.filter(k => k.startsWith('service-')).length,4);
    const version = fs.readFileSync('Cargo.toml','utf8').match(/^version = "([^"]+)"$/m)[1];
    assert.equal(result.stdout.trim(),'linux/arm64 · Migration depuis 0.1.0 vers '+version+' et deux restaurations de '+version+' vérifiées.');
    assert(result.trace.includes('helper'));
    assert.equal(result.trace.filter(k => k === 'helper').length,result.trace.filter(k => k === 'start-helper').length);
    assert.equal(result.trace.filter(k => k === 'volume').length,result.trace.filter(k => k === 'removed').length);
    assert.equal(result.trace.filter(k => k === 'clean').length,result.trace.filter(k => k === 'helper').length+4);
  });
}

for (const failure of ['mutable-ref','tag-0','inspect','descriptor','image-service-1','manifest-service-1',
  'image-service-2','manifest-service-2','tag-2','image-helper','manifest-helper','image-finished',
  'image-service-3','manifest-service-3','image-service-4','manifest-service-4',
  'manifest-finished','exit','start','create','tag-4','labels','candidate-labels','after','writable',
  'inspect-helper','inspect-service','index-classic','unsafe-image-volume','extra-write','duplicate-target',
  'cap-helper','cap-service','host-helper','wrong-helper-platform','write-after','extra-service','type-service','wrong-platform',
  'missing-descriptor','name-service','unsafe-tmpfs','mount-after','volume-status','helper-rm',
  'signal','signal-helper','logs-truncated','timeout','health-error','compose-error','create-error','logs-signal',
  'bad-create-id','wrong-monitoring','pre-origin-schema','wrong-version','enabled-settings','missing-decor',
  'changed-prototype','changed-modern','changed-theme','unrestored-order','unrestored-theme','unrestored-art']) {
  test('la répétition bloque et nettoie les ressources du banc · '+failure, t => {
    const result = run(t,'rehearse',failure);
    assert.equal(result.status,1);
    assert(result.trace.includes('fault'),result.trace.slice(-5).join());
    assert(!result.trace.includes('unexpected'));
    assert.equal(result.stdout,'');
    if (failure === 'mutable-ref') assert(!result.trace.some(k=>k.startsWith('boot-')));
    assert.equal(result.trace.filter(k => k === 'volume').length,result.trace.filter(k => k === 'removed').length);
    const launched = result.trace.filter(k => k === 'helper' || k.startsWith('service-')).length;
    assert.equal(result.trace.filter(k => k === 'clean').length,launched);
    if (failure.endsWith('-helper') && failure !== 'signal-helper') assert(!result.trace.includes('start-helper'));
    if (failure === 'signal') assert(!result.trace.includes('volume'));
    if (failure === 'signal-helper') assert(!result.trace.includes('service-2'));
  });
}

test('un conteneur dont le propriétaire diffère reste hors du nettoyage', t => {
  const result = run(t,'rehearse','foreign-container');
  assert.equal(result.status,1);
  assert(result.trace.includes('fault'));
  assert(!result.trace.includes('start-helper'));
  assert.equal(result.trace.filter(k => k === 'clean').length,1);
});

for (const failure of ['foreign-volume','volume-bind','volume-malformed']) {
  test('un volume étranger ou redirigé ne doit pas être supprimé · '+failure, t => {
    const result = run(t,'rehearse',failure);
    assert.equal(result.status,1);
    assert(result.trace.includes('fault'));
    assert(!result.trace.includes('removed'));
    assert(result.stderr.includes('Nettoyage incomplet'));
  });
}

test('un volume substitué avant la sauvegarde ne doit pas être lu', t => {
  const result = run(t,'rehearse','foreign-helper');
  assert.equal(result.status,1);
  assert(result.trace.includes('fault'));
  assert(!result.trace.includes('start-helper'));
  assert(!result.trace.includes('removed'));
});
