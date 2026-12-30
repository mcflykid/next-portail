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
  for (const command of ['node', 'cargo', 'docker', 'git', 'sh']) {
    fs.writeFileSync(path.join(root, command), `#!/bin/sh
set -eu
name=$(basename "$0")
printf '%s %s\n' "$name" "$*" >> "$TRACE"
# Rattacher les six appels au même répertoire créé par le vrai mktemp.
demo_root() {
  set -- "$TMPDIR"/next-portal.*
  test "$#" -eq 1 && test -d "$1" && printf '%s' "$1"
}
demo_step() {
  printf 'étape %s\n' "$1" >> "$TRACE"
  if test "$FAILURE" = "$1"; then exit "$2"; fi
}
case "$name $1" in
  'cargo run')
    out=$(demo_root)
    test "$2" = --locked
    test "$3" = --quiet
    test "$4" = --
    case "$#" in
      6)
        test "$5" = --check-config
        test "$6" = "$out/appdata-alerts/config.yaml"
        test -z "\${PORTAL_APPDATA+x}"
        demo_step check-config 43 ;;
      8)
        test "$5" = --demo
        test "$6" = site
        test "$8" = --once
        case "$7" in
          "$out/site")
            test -z "\${PORTAL_APPDATA+x}"
            if test "$FAILURE" = signal; then kill -TERM "$PPID"; exit 0; fi
            demo_step generation 24 ;;
          "$out/managed")
            test "\${PORTAL_APPDATA-}" = "$out/appdata"
            demo_step managed-generation 41 ;;
          "$out/managed-alerts")
            test "\${PORTAL_APPDATA-}" = "$out/appdata-alerts"
            demo_step alerts-generation 44 ;;
          *) exit 1 ;;
        esac ;;
      *) exit 1 ;;
    esac ;;
  'node tests/browser.cjs')
    out=$(demo_root)
    test "$#" -eq 2
    test -z "\${PORTAL_APPDATA+x}"
    case "$2" in
      "$out/site") demo_step browser 25 ;;
      "$out/public") demo_step public-browser 42 ;;
      *) exit 1 ;;
    esac ;;
  'node tests/interaction-reliability.cjs')
    if test "$FAILURE" = interactions; then exit 28; fi ;;
  'node tests/early-close.cjs')
    if test "$FAILURE" = early; then exit 29; fi ;;
  'node tests/measure-interactions.cjs')
    if test "$FAILURE" = "$5"; then exit 30; fi ;;
  'node tests/personalization.cjs')
    if test "$FAILURE" = personalization; then exit 31; fi ;;
  'node tests/galleries.cjs')
    case "$FAILURE:$#:$2:$3" in
      galleries:3:*/site:*/galeries) exit 32 ;;
      public-galleries:4:*/public:*/galeries-publiques) test "$4" != --public || exit 37 ;;
    esac ;;
  'node tests/managed.cjs')
    case "$FAILURE:$#:$2:$3" in
      managed:3:*/managed:*/public) exit 33 ;;
      managed-alerts:4:*/managed-alerts:*/public-alerts) test "$4" != --alerts || exit 38 ;;
    esac ;;
  'node tests/managed-mutations.cjs')
    case "$FAILURE:$#:$2" in
      mutations:2:*/managed) exit 34 ;;
      mutations-alerts:3:*/managed-alerts) test "$3" != --alerts || exit 39 ;;
    esac ;;
  'node tests/comparisons.cjs')
    case "$FAILURE:$#:$2:$3" in
      comparisons:3:*/public:*/comparaisons) exit 40 ;;
    esac ;;
  'node tests/alerts.cjs')
    if test "$FAILURE" = alerts; then exit 35; fi ;;
  'node tests/activate-alerts.cjs')
    if test "$FAILURE" = activate; then exit 36; fi ;;
  'cargo clippy')
    if test "$FAILURE" = clippy; then exit 26; fi ;;
  'git status')
    if test "$FAILURE" = status; then exit 77; fi
    if test "$FAILURE" = final && test -e "$HOME/status"; then exit 78; fi
    touch "$HOME/status" ;;
  'git rev-parse') echo abcd ;;
  'docker buildx')
    if test "$2" = inspect; then
      echo 'Driver: docker'
      if test "$FAILURE" = builder; then
        echo 'Endpoint: autre'
      else
        echo 'Endpoint: banc-fictif'
      fi
    fi ;;
  'docker image')
    case "$3" in
      *-arm64) echo linux/arm64 ;;
      *-amd64) echo linux/amd64 ;;
    esac ;;
  'docker '*)
    if test "$FAILURE" = final || test "$FAILURE" = builder; then exit 0; fi
    exit 27 ;;
  'sh -n') exec /bin/sh "$@" ;;
esac
exit 0
`, {mode: 0o700});
  }
  return (...args) => {
    const run = spawnSync('/bin/sh', ['scripts/verify.sh', ...args], {
      env: {PATH: root + ':/usr/bin:/bin', TMPDIR: temp, FAILURE: failure, TRACE: log, HOME: root,
        PORTAL_APPDATA: path.join(root, 'réglages hérités'), NEXT_TEST_DOCKER_CONTEXT: 'banc-fictif'},
      encoding: 'utf8', timeout: 10000
    });
    assert.ifError(run.error);
    return {code: run.status, trace: fs.readFileSync(log, 'utf8'), files: fs.readdirSync(temp), err: run.stderr};
  };
}

for (const [failure, code] of [
  ['', 0],
  ['generation', 24],
  ['signal', 143],
  ['browser', 25],
  ['interactions', 28],
  ['early', 29],
  ['updates', 30],
  ['dismiss', 30],
  ['personalization', 31],
  ['galleries', 32],
  ['managed-generation', 41],
  ['managed', 33],
  ['mutations', 34],
  ['public-browser', 42],
  ['public-galleries', 37],
  ['comparisons', 40],
  ['activate', 36],
  ['check-config', 43],
  ['alerts-generation', 44],
  ['managed-alerts', 38],
  ['mutations-alerts', 39],
  ['alerts', 35],
]) {
  test('F11, le répertoire isolé est nettoyé après ' + (failure || 'succès'), t => {
    const result = fixture(t, failure)('--browser');
    assert.match(result.trace, /cargo run /);
    assert.deepEqual(result.files, ['sentinelle']);
    assert.equal(result.code, code, result.err);
    if (!failure) {
      const steps = [...result.trace.matchAll(/^étape (\S+)$/gm)].map(match => match[1]);
      assert.deepEqual(steps, [
        'generation', 'browser', 'managed-generation', 'public-browser', 'check-config', 'alerts-generation'
      ]);
    }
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
  assert.equal(result.code, 27);
  assert.match(result.trace, /docker version/);
  assert.doesNotMatch(result.trace, /docker push|imagetools create/);
});

test('une erreur Git sans sortie est bloquante dès le premier contrôle', t => {
  const result = fixture(t, 'status')('--release');
  assert.equal(result.code, 77);
  assert.doesNotMatch(result.trace, /docker |cargo /);
});

test('une erreur Git après les deux répétitions bloque toujours l’envoi', t => {
  const result = fixture(t, 'final')('--release');
  assert.equal(result.code, 78, result.err);
  assert.equal(result.trace.match(/^sh scripts\/rehearse\.sh /gm)?.length, 2);
  assert.equal(result.trace.match(/^git status /gm)?.length, 2);
});

test('un constructeur relié à un autre moteur ne peut recevoir le contexte', t => {
  const result = fixture(t, 'builder')('--release');
  assert.equal(result.code, 1, result.err);
  assert.match(result.trace, /docker buildx inspect banc-fictif/);
  assert.doesNotMatch(result.trace, /docker buildx build /);
});

test('les trois filières exigent la référence publique avant la restauration',t=>{
  for (const name of ['check','release']) {
    const source=fs.readFileSync('.github/workflows/'+name+'.yml','utf8');
    assert.match(source,/DOCKER_CONTEXT: default/);
    const step=source.indexOf('sh scripts/reference.sh');
    assert(step>=0 && step<source.indexOf('sh scripts/rehearse.sh'));
  }
  const result=fixture(t,'final')('--release');
  assert.equal(result.trace.match(/^sh scripts\/reference\.sh$/gm)?.length,2,result.trace);
  const blocks=result.trace.split(/^sh scripts\/reference\.sh$/m);
  assert(!blocks[0].includes('rehearse.sh next-portail:'));
  assert(blocks.slice(1).every(block=>block.includes('sh scripts/rehearse.sh next-portail:')));
});
