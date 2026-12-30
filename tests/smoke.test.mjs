import assert from 'node:assert/strict';
import test from 'node:test';
import fs from 'node:fs';
import {spawnSync} from 'node:child_process';
import os from 'node:os';
import path from 'node:path';

// Le double s'arrête au premier lancement de profil régulier. Même un
// diagnostic correct ne prouve rien si sa commande a échoué.
function rehearsal(t, failure) {
  const dir=fs.mkdtempSync(path.join(os.tmpdir(),'smoke-test-'));
  t.after(()=>fs.rmSync(dir,{recursive:true,force:true}));
  fs.writeFileSync(path.join(dir,'docker'),`#!/bin/sh
set -eu
case "$1" in
  image) echo synthetic ;;
  run)
    case " $* " in
      *" --rm "*) exit 66 ;;
      *) echo probe ;;
    esac ;;
  inspect)
    case "$3" in
      '{{.State.Status}}') echo exited; test "$FAILURE" != status || exit 75 ;;
      '{{.State.ExitCode}}') echo 1; test "$FAILURE" != code || exit 76 ;;
      *) exit 88 ;;
    esac ;;
  logs)
    echo private-sentinel-test >&2
    if test "$FAILURE" != other; then echo 'Vérifiez les montages privés' >&2; fi
    test "$FAILURE" != logs || exit 77 ;;
  rm) echo clean >> "$LOG" ;;
  *) exit 88 ;;
esac
`,{mode:0o700});
  const log=path.join(dir,'trace');
  const result=spawnSync('/bin/sh',['scripts/smoke.sh','synthetic'],{
    encoding:'utf8',timeout:10000,
    env:{PATH:dir+':/usr/bin:/bin',DOCKER_CONTEXT:'synthetic',FAILURE:failure, LOG:log}
  });
  assert.ifError(result.error);
  assert(!/private-sentinel-test/.test(result.stdout+result.stderr));
  assert.equal(fs.readFileSync(log,'utf8'),failure?'clean\n':'clean\nclean\n');
  return result;
}

for(const [failure,expected] of [['status',75],['code',76],['logs',77],['other',1],['',66]]) {
  test('Le contrôle des droits exige deux refus prouvés · '+(failure||'témoin'), t=>{
    const run=rehearsal(t,failure);
    assert.equal(run.status,expected,run.stderr);
    assert.equal(run.stdout.includes('0755 et 0777 refusés'),!failure);
  });
}
