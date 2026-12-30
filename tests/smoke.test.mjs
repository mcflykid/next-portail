import assert from 'node:assert/strict';
import test from 'node:test';
import fs from 'node:fs';
import {spawnSync} from 'node:child_process';
import os from 'node:os';
import path from 'node:path';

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
  } else {
    const preload = path.join(dir,'rehearsal.cjs');
    fs.writeFileSync(preload, '(' + fakeRehearsal.toString() + ')(' + JSON.stringify(candidate) + ')');
    env.NODE_OPTIONS = '--require=' + JSON.stringify(preload);
  }
  const result = spawnSync('/bin/sh',['scripts/'+script+'.sh',...args],{encoding:'utf8',timeout:15000,env});
  assert.ifError(result.error);
  assert(!/private-sentinel-test/.test(result.stdout+result.stderr));
  result.trace = fs.existsSync(log) ? fs.readFileSync(log,'utf8').trim().split('\n') : [];
  return result;
}

const visible = 'additions airvpn docker_updates downloads dsm freebox location maintenance myelectricaldata plex raid releases requests storage system tautulli uploads vpn weather';
const hidden = 'bookorbit disks operation services volumes waiting';
const sample = keys => JSON.stringify({
  failures:{}, observed:Object.fromEntries(keys ? keys.split(' ').map(k => [k,true]) : []),
  status:{weather:{state:'unconfigured'},cpu:{state:'unconfigured'}}, weatherRevision:1,
  versions:{additions:1,downloads:1,plex:1,releases:1,requests:1}
});
const smoke = `#!/bin/sh
set -eu
candidate=${candidate}
other=${other}
id=${container}
stage=entry
if test -f "$LOG.stage"; then read -r stage < "$LOG.stage"; fi
case "$1" in
  image)
    test "$5" = synthetic
    echo "tag-$stage" >> "$LOG"
    if test "$FAILURE" = "tag-$stage"; then echo "$other"; else echo "$candidate"; fi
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
    echo "$id" ;;
  inspect)
    case "$3" in
      '{{.State.Status}}') echo exited; test "$FAILURE" != status || exit 75 ;;
      '{{.State.ExitCode}}') echo 1; test "$FAILURE" != code || exit 76 ;;
      container)
        test "$4" = "$id"
        image=$candidate
        manifest=$candidate
        test "$FAILURE" != "image-$stage" || image=$other
        test "$FAILURE" != "manifest-$stage" || manifest=$other
        echo "id-$stage" >> "$LOG"
        if test "$FAILURE" = classic; then
          echo '[{"Id":"'$id'","Image":"'$image'"}]'
        else
          echo '[{"Id":"'$id'","Image":"'$image'","ImageManifestDescriptor":{"digest":"'$manifest'"}}]'
        fi
        test "$FAILURE" != "identity-$stage" || exit 78 ;;
      *) exit 88 ;;
    esac ;;
  logs)
    if test "$stage" = profile; then echo finished > "$LOG.stage"; exit 0; fi
    echo private-sentinel-test >&2
    if test "$FAILURE" != other; then echo 'Vérifiez les montages privés' >&2; fi
    echo logs > "$LOG.stage"
    test "$FAILURE" != logs || exit 77 ;;
  rm) echo clean >> "$LOG"; echo removed > "$LOG.stage" ;;
  stop) echo stop >> "$LOG"; echo stopped > "$LOG.stage" ;;
  exec)
    if test "$2" = -i; then
      case "$8-$9" in 2-minimal|4-partial|31-demo) ;; *) exit 89 ;; esac
      echo "$9" > "$LOG.mode"
      exit 0
    fi
    if test "$3" = portal-start; then exit 0; fi
    read -r mode < "$LOG.mode"
    case "$mode-$3" in
      demo-cat) echo '${sample(visible+' '+hidden)}' ;;
      demo-wget) echo '${sample(visible)}' ;;
      *) echo '${sample('')}' ;;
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

for (const mode of ['classic','containerd']) {
  test('smoke vérifie chaque conteneur avant et après le profil · '+mode, t => {
    const result = run(t,'smoke',mode);
    assert.equal(result.status,0,result.stderr);
    assert(result.stdout.endsWith('minimal OK\npartial OK\ndemo OK\n'));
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
  const classic = FAILURE === 'classic';
  const old = prior.image+'@'+prior.digest;
  const native = prior.platforms.arm64;
  const oldId = classic ? 'sha256:'+'1'.repeat(64) : native;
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
  const volumes = new Map(), containers = new Map();
  let active, serial=0, step=0, after=false;
  const newId = () => (++serial).toString(16).padStart(64,'0');
  const options = {ReadonlyRootfs:true,NetworkMode:'none',Privileged:false,CapDrop:['ALL'],
    SecurityOpt:['no-new-privileges:true']};
  function image(ref) {
    const legacy = ref === old;
    const Id = legacy ? oldId : candidate;
    const item = {Id,Os:'linux',Architecture:'arm64',Config:{Labels:legacy ? {...labels} : {}},
      RepoDigests:[ref]};
    if (!classic) item.Descriptor = {digest:Id,platform:{architecture:'arm64',os:'linux'}};
    if (!legacy && change('tag-'+step)) item.Id = bad;
    if (!legacy && change('descriptor')) item.Descriptor.digest = bad;
    if (legacy && step === 5 && change('labels')) item.Config.Labels = {};
    if (!legacy && step === 4 && change('candidate-labels')) item.Config.Labels['org.opencontainers.image.version'] = '0.1.0';
    return [item];
  }
  function launch(legacy,helper,Labels,Mounts) {
    const Id = newId();
    const item = {Id,Image:legacy ? (classic ? oldId : prior.digest) : candidate,
      Config:{Labels,User:'1000:1000'},HostConfig:options,Mounts,State:{Status:'created'}};
    if (!classic) item.ImageManifestDescriptor = {digest:legacy ? native : candidate};
    containers.set(Id,item);
    if (!helper) { active = Id; after = false; }
    trace(helper ? 'helper' : 'service-'+step);
    return item;
  }
  function inspect(ref) {
    const c = structuredClone(containers.get(ref) ?? containers.get(active));
    const which = c.Id === active ? 'service-'+step :
      (c.State.Status === 'exited' ? 'finished' : 'helper');
    if (change('image-'+which)) c.Image = bad;
    if (change('manifest-'+which)) c.ImageManifestDescriptor.digest = bad;
    if (which === 'helper' && change('writable')) c.Mounts[0].RW = true;
    if (which === 'service-2' && after && change('after')) c.Image = bad;
    if (which === 'finished' && change('exit')) c.State.ExitCode = 1;
    return [c];
  }
  function helper(c) {
    const data = volumes.get(c.Mounts[0].Name).files;
    const cmd = c.command;
    if (cmd.includes('cp -a')) {
      const selection = cmd.match(/cp -a (.*) \/out\//)[1];
      const target = volumes.get(c.Mounts[1].Name).files;
      for (const name of selection === '.' ? data : selection.split(' ')) target.add(name);
    } else if (cmd.includes('/out/nouveautes.json')) {
      volumes.get(c.Mounts[1].Name).files.add('nouveautes.json');
    } else if (cmd.includes('sha256sum')) {
      return [...data].sort().map(key => 'a'.repeat(64)+'  ./'+key).join('\n');
    } else if (cmd.includes('base64')) {
      const header = Buffer.alloc(100);
      header.write('SQLite format 3\0');
      header.writeUInt32BE(3,60);
      header.writeUInt32BE(0x4e50544c,68);
      return header.toString('base64');
    } else throw Error();
    return '';
  }
  function docker(a,input) {
    const last = a.at(-1);
    if (a[0] === 'image' && a[1] === 'inspect') return image(last);
    if (a[0] === 'volume') {
      if (a[1] === 'create') {
        const name = newId();
        volumes.set(name,{files:new Set(),label:last.split('=')[1]});
        trace('volume');
        return name;
      }
      if (!volumes.has(last)) throw Error();
      if (a[1] === 'inspect') return [{Name:last,Driver:'local',Labels:{
        'next-portail.test':(step === 5 && change('foreign-volume')) ||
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
        const source = require('node:path').resolve(dir,'../appdata/next-portail');
        return {services:{'next-portail':{
          image:legacy ? old : prior.image+':latest',user:'1000:1000',read_only:true,cap_drop:['ALL'],
          security_opt:options.SecurityOpt,environment:{},command:['--network'],
          volumes:[legacy ? {target:'/out'} : {target:'/appdata',type:'bind',source}],
          tmpfs:['/out:rw,noexec,nosuid,nodev,size=1280m,uid=1000,gid=1000,mode=0700'],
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
      const names = legacy ? ['.next-portal-rust','cadrans.json','versions.json'] :
        ['.portal.lock','config.yaml','portail.sqlite3'];
      for (const name of names) data.add(name);
      step++;
      launch(legacy,false,svc.labels,[{Name,Type:'volume',Destination:legacy ? '/out' : '/appdata',RW:true}]);
      return '';
    }
    if (a[0] === 'inspect') return inspect(last);
    if (a[0] === 'ps') {
      if (!a.includes('--no-trunc') || !a.includes('--all') || !a.includes('--quiet')) throw Error();
      const filter = a.find(v=>v.startsWith('label=next-portail.test='));
      const item = containers.get(a.find(v => v.startsWith('id='))?.slice(3) ?? active);
      if (!item || filter !== 'label=next-portail.test='+item.Config.Labels['next-portail.test']) throw Error();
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
      const item = launch(false,true,{'next-portail.test':label},mounts);
      item.command = last;
      return item.Id;
    }
    if (a[0] === 'start') {
      const item = containers.get(last);
      item.State = {Status:'exited',ExitCode:0};
      trace('start-helper');
      return helper(item);
    }
    if (a[0] === 'exec') {
      if (last.endsWith('/cadrans.json')) return {failures:{},status:{plex:{state:'unconfigured'}}};
      if (last.endsWith('/module.json')) return {url:'https://example.invalid/films/',refreshSeconds:32};
      return '';
    }
    if (a[0] === 'logs') { after = true; return ''; }
    if (a[0] === 'stop') return '';
    if (a[0] === 'rm') {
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
      const fail = (a[0] === 'image' && change('inspect')) || (a[0] === 'start' && change('start')) ||
        (a[0] === 'create' && change('create')) ||
        (a[0] === 'inspect' && a.at(-1) !== active && containers.has(a.at(-1)) && change('inspect-helper')) ||
        (a[0] === 'inspect' && a.at(-1).endsWith('-app') && change('inspect-service'));
      return {status:fail ? 83 : 0,stdout:typeof value === 'string' ? value : JSON.stringify(value),stderr:''};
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
    assert(result.stdout.includes('retour arrière vérifiés'));
    assert.equal(result.trace.filter(k => k.startsWith('service-')).length,5);
    assert(result.trace.includes('helper'));
    assert.equal(result.trace.filter(k => k === 'helper').length,result.trace.filter(k => k === 'start-helper').length);
    assert.equal(result.trace.filter(k => k === 'volume').length,result.trace.filter(k => k === 'removed').length);
    assert.equal(result.trace.filter(k => k === 'clean').length,result.trace.filter(k => k === 'helper').length+5);
  });
}

for (const failure of ['tag-0','inspect','descriptor','image-service-1','manifest-service-1',
  'image-service-2','manifest-service-2','tag-2','image-helper','manifest-helper','image-finished',
  'manifest-finished','exit','start','create','tag-5','labels','candidate-labels','after','writable',
  'inspect-helper','inspect-service']) {
  test('la répétition bloque et nettoie les ressources du banc · '+failure, t => {
    const result = run(t,'rehearse',failure);
    assert.equal(result.status,1);
    assert(result.trace.includes('fault'),result.trace.slice(-5).join());
    assert(!result.trace.includes('unexpected'));
    assert(!result.stdout.includes('retour arrière vérifiés'));
    assert.equal(result.trace.filter(k => k === 'volume').length,result.trace.filter(k => k === 'removed').length);
    const launched = result.trace.filter(k => k === 'helper' || k.startsWith('service-')).length;
    assert.equal(result.trace.filter(k => k === 'clean').length,launched);
    if (failure.endsWith('-helper')) assert(!result.trace.includes('start-helper'));
  });
}

test('un volume dont l’étiquette a changé ne doit pas être supprimé', t => {
  const result = run(t,'rehearse','foreign-volume');
  assert.equal(result.status,1);
  assert(result.trace.includes('fault'));
  assert(!result.trace.includes('removed'));
  assert(result.stderr.includes('Nettoyage incomplet'));
});

test('un volume substitué avant la sauvegarde ne doit pas être lu', t => {
  const result = run(t,'rehearse','foreign-helper');
  assert.equal(result.status,1);
  assert(result.trace.includes('fault'));
  assert(!result.trace.includes('start-helper'));
  assert(!result.trace.includes('removed'));
});
