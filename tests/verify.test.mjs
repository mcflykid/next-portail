import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';

// Les binaires factices n'ont ni réseau ni identifiants. Le script exercé est le vrai.
function fixture(t, failure = '') {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'next-guard-'));
  t.after(() => fs.rmSync(root, {recursive: true, force: true}));
  const temp = path.join(root, 'sorties de test');
  fs.mkdirSync(temp);
  fs.writeFileSync(path.join(temp, 'sentinelle'), 'garder');
  const log = path.join(root, 'steps');
  fs.writeFileSync(log, '');
  for (const command of ['node', 'cargo', 'docker', 'npm', 'gitleaks', 'cargo-audit']) {
    fs.writeFileSync(path.join(root, command), `#!/bin/sh
set -eu
name=$(basename "$0")
printf '%s %s\n' "$name" "$*" >> "$TRACE"
case "$name $1" in
  'cargo run')
    case "$FAILURE" in
      generation) exit 24 ;;
      signal) kill -TERM "$PPID"; exit 0 ;;
    esac
    ;;
  'node tests/browser.cjs')
    if test "$FAILURE" = browser; then exit 25; fi ;;
  'cargo clippy')
    if test "$FAILURE" = clippy; then exit 26; fi ;;
  'docker '*)
    exit 27 ;;
esac
exit 0
`, {mode: 0o700});
  }
  return (...args) => {
    const run = spawnSync('/bin/sh', ['scripts/verify.sh', ...args], {
      env: {PATH: root + ':/usr/bin:/bin', TMPDIR: temp, FAILURE: failure, TRACE: log, HOME: root},
      encoding: 'utf8', timeout: 10000
    });
    assert.ifError(run.error);
    return {code: run.status, trace: fs.readFileSync(log, 'utf8'), files: fs.readdirSync(temp), err: run.stderr};
  };
}

for (const [failure, code] of [['', 0], ['generation', 24], ['browser', 25], ['signal', 143]]) {
  test('F11, le répertoire isolé est nettoyé après ' + (failure || 'succès'), t => {
    const result = fixture(t, failure)('--browser');
    assert.match(result.trace, /cargo run /);
    assert.deepEqual(result.files, ['sentinelle']);
    assert.equal(result.code, code, result.err);
  });
}

test('une option de vérification inconnue est bloquante', t => {
  const result = fixture(t)('--browzer');
  assert.equal(result.code, 2);
  assert.equal(result.trace, '');
});

test('la livraison s’arrête si Clippy rejette le code', t => {
  const result = fixture(t, 'clippy')('--browser', '--security');
  assert.equal(result.code, 26);
  assert.doesNotMatch(result.trace, /^cargo test|docker |node tests\/browser/m);
});

test('une livraison ne peut réussir sans vérification Docker', t => {
  const result = fixture(t)('--release');
  assert.notEqual(result.code, 0);
  assert.doesNotMatch(result.trace, /docker push|imagetools create/);
});
