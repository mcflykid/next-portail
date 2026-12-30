// Exécuter le guide sur des données fictives avec un double de Docker.
import assert from 'node:assert/strict';
import {spawnSync} from 'node:child_process';
import fs from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import test from 'node:test';

const guide = fs.readFileSync(new URL('../docs/restauration.md', import.meta.url), 'utf8');
const parts = [...guide.matchAll(/^```sh\n([\s\S]*?)^```$/gm)].map(m=>m[1]);
const [stop, modern, old, scan, manifest, check] = parts;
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
