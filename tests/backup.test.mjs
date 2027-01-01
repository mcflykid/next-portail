// Exécuter le guide sur des données fictives avec un double de Docker.
import assert from 'node:assert/strict';
import {spawnSync} from 'node:child_process';
import fs from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import test from 'node:test';

const guide = fs.readFileSync(new URL('../docs/restauration.md', import.meta.url), 'utf8');
const parts = [...guide.matchAll(/^```sh\n([\s\S]*?)^```$/gm)].map(m=>m[1]);
const [stop, modern, old, scan, manifest, check, restore, validate] = parts;
const docker = `#!/bin/sh
set -eu
echo "$*" >> "$ROOT/trace"
case "$*" in
  'compose ps --all -q next-portail')
    if test "$CASE" = none; then exit 0; fi
    if test "$CASE" = several; then echo "$OTHER"; fi
    if test "$CASE" = changed && test -f "$ROOT/stopped"; then echo "$OTHER"; exit 0; fi
    echo "$CID"
    if test "$CASE" = error; then exit 26; fi ;;
  'compose ps -q next-portail') exit 0 ;;
  "inspect --type container --format {{.Image}} $CID") echo "sha256:$CID" ;;
  "image inspect --format {{.Id}} {{.Os}}/{{.Architecture}} {{json .RepoDigests}} sha256:$CID") echo "sha256:$CID linux/arm64 []" ;;
  'compose stop next-portail') touch "$ROOT/stopped" ;;
  "inspect --type container --format {{.State.Running}} $CID")
    test -f "$ROOT/stopped"
    if test "$CASE" = running; then echo true; else echo false; fi
    if test "$CASE" = inspect; then exit 28; fi ;;
  "cp -a $CID:/out/. "*)
    test "$#" = 4
    printf isolated > "$4/.next-portal-rust"
    printf '{}' > "$4/cadrans.json" ;;
  *) exit 99 ;;
esac
`;

function run(t, scenario, legacy=false) {
  const root = fs.mkdtempSync(join(tmpdir(), 'sauvegarde test '));
  t.after(()=>fs.rmSync(root,{recursive:true,force:true}));
  const stack = join(root,'pile');
  const source = join(root,'appdata','next-portail');
  fs.mkdirSync(stack);
  fs.mkdirSync(source, {recursive:true,mode:0o700});
  fs.writeFileSync(join(stack,'.env'),'PORTAL_MODE=--demo\n');
  fs.writeFileSync(join(stack,'compose.yaml'),'services: {}\n');
  for(const entry of ['config.yaml','portail.sqlite3','.portal.lock']) {
    fs.writeFileSync(join(source,entry),'original', {mode:0o600});
  }
  fs.writeFileSync(join(root,'docker'),docker,{mode:0o700});
  const body = [
    stop,legacy?old:modern,scan,manifest,
    'empreinte=$(sha256sum "$copie/manifeste.sha256" | cut -d " " -f1)',
    'case "$CASE" in',
    '  missing) unlink "$copie/pile/.env" ;;',
    '  extra) touch "$copie/donnees/.inattendu" ;;',
    '  link) ln -s version.txt "$copie/donnees/lien" ;;',
    '  changedFile) printf modification > "$copie/pile/.env" ;;',
    '  wrongDigest) empreinte=autre ;;',
    'esac',check,'printf "%s" "$travail" > "$ROOT/result"'
  ].join('\n');
  const trial=spawnSync('/bin/sh',['-c',body],{
    cwd:stack,encoding:'utf8',timeout:10000,
    env:{ROOT:root,HOME:root,CASE:scenario,CID:'a'.repeat(64),OTHER:'b'.repeat(64),
      PATH:root+':/usr/bin:/bin:/sbin:/usr/sbin'}
  });
  assert.ifError(trial.error);
  assert.equal(trial.signal,null);
  assert.equal(fs.readFileSync(join(stack,'.env'),'utf8'),'PORTAL_MODE=--demo\n');
  assert.equal(fs.readFileSync(join(source,'config.yaml'),'utf8'),'original');
  return {trial,result:join(root,'result'),trace:fs.readFileSync(join(root,'trace'),'utf8')};
}

for (const legacy of [false,true]) test('sauvegarde à l’arrêt et reprise · '+(legacy?'0.1.0':'appdata'),t=>{
  const {trial,result,trace} = run(t,'ok',legacy);
  assert.equal(trial.status,0,trial.stderr);
  assert.match(trace,/compose stop next-portail/);
  const copy = fs.readFileSync(result,'utf8');
  assert.equal(fs.readFileSync(join(copy,'pile','.env'),'utf8'),'PORTAL_MODE=--demo\n');
  const target = legacy ? '.next-portal-rust' : '.portal.lock';
  assert.equal(fs.readFileSync(join(copy,'donnees',target),'utf8'),legacy?'isolated':'original');
});
for (const scenario of ['none','several','changed','error','running','inspect',
  'missing','extra','link','changedFile','wrongDigest']) {
  test('le guide de reprise s’arrête · '+scenario,t=>{
    const {trial,result,trace}=run(t,scenario);
    assert.notEqual(trial.status,0);
    assert(!fs.existsSync(result));
    if(['none','several','error'].includes(scenario)) assert(!trace.includes('compose stop'));
    if(scenario==='error') assert.equal(trial.status,26);
    if(scenario==='inspect') assert.equal(trial.status,28);
  });
}

// Le Compose sauvegardé pointe sur un latest local différent de l’original.
for (const scenario of ['ok','latest','missing','wrongId','platform','occupied','otherContainer','several']) {
  test('reprise par identifiant · '+scenario,t=>{
    const root=fs.mkdtempSync(join(tmpdir(),'reprise image '));
    t.after(()=>fs.rmSync(root,{recursive:true,force:true}));
    const saved='sha256:'+'1'.repeat(64);
    fs.writeFileSync(join(root,'version.txt'),'date\n'+saved+' linux/amd64 []\n');
    fs.writeFileSync(join(root,'compose.yaml'),'services:\n  next-portail:\n    image: next-portail:latest\n');
    fs.writeFileSync(join(root,'.env'),'');
    fs.writeFileSync(join(root,'docker'),`#!/bin/sh
set -eu
test "$DOCKER_CONTEXT" = banc && test -z "\${DOCKER_HOST+x}" || exit 97
echo "$*" >> trace
if test "$1" = compose; then
  test "$2 $3 $4 $5 $6" = "-p reprise -f compose.yaml -f"
  grep -Fq "image: \\"$SAVED\\"" "$7"
  shift 7
  case "$*" in
    'config --images next-portail')
      if test "$CASE" = latest; then echo next-portail:latest; else echo "$SAVED"; fi ;;
    'ps --all -q next-portail') if test "$CASE" = occupied; then echo "$CID"; fi ;;
    'up -d --no-deps --no-build --pull never --wait --wait-timeout 120 next-portail') touch started ;;
    'ps -q next-portail') echo "$CID"; if test "$CASE" = several; then echo "$CID"; fi ;;
    'exec -T next-portail portal-start --health') touch healthy ;;
    'exec -T next-portail next-portal --check-config /appdata/config.yaml') touch valid ;;
    *) exit 98 ;;
  esac
elif test "$*" = "image inspect --format {{.Id}} {{.Os}}/{{.Architecture}} $SAVED"; then
  case "$CASE" in
    missing) exit 11 ;;
    wrongId) echo "sha256:$CID linux/amd64" ;;
    platform) echo "$SAVED linux/arm64" ;;
    *) echo "$SAVED linux/amd64" ;;
  esac
elif test "$*" = "inspect --type container --format {{.Image}} $CID"; then
  if test "$CASE" = otherContainer; then echo "sha256:$CID"; else echo "$SAVED"; fi
else exit 99; fi
`,{mode:0o700});
    const result=spawnSync('/bin/sh',['-c','DOCKER_CONTEXT=banc\n'+restore+'\n'+validate],{cwd:root,encoding:'utf8',timeout:5000,
      env:{PATH:root+':/usr/bin:/bin',travail:root,projet:'reprise',DOCKER_HOST:'interdit',
        SAVED:saved,CID:'2'.repeat(64),CASE:scenario}});
    assert.ifError(result.error);
    assert.equal(result.status===0,scenario==='ok',result.stderr);
    assert.equal(fs.existsSync(join(root,'started')),['ok','otherContainer','several'].includes(scenario));
    assert.equal(fs.existsSync(join(root,'healthy')),scenario==='ok');
    assert.equal(fs.existsSync(join(root,'valid')),scenario==='ok');
    assert.match(fs.readFileSync(join(root,'compose.yaml'),'utf8'),/next-portail:latest/);
  });
}
