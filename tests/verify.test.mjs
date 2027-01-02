import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';

// Les binaires factices n'ont ni réseau ni identifiants. Le script exercé est le vrai.
const old = 'b'.repeat(40);
const empty = '0'.repeat(40);
const tag = 'refs/tags/v0.2.0 ' + 'c'.repeat(40) + ' refs/tags/v0.2.0 ' + empty + '\n';
const branch = 'HEAD ' + 'a'.repeat(40) + ' refs/heads/topic ' + old + '\n';
function fixture(t, failure = '', {dual=false, hook=false, browsers=false, cwd=process.cwd(),
  input=tag, paths=''}={}) {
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
revision=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa
release_step() {
  printf 'contrôle %s\\n' "$1" >> "$TRACE"
  case "$FAILURE" in
    "$1-HUP") kill -HUP "$PPID" ;;
    "$1-INT") kill -INT "$PPID" ;;
    "$1-TERM") kill -TERM "$PPID" ;;
  esac
  if test "$FAILURE" = "$1"; then exit "$2"; fi
}
same_engine() {
  if test "$DUAL/$DOCKER_DEFAULT_PLATFORM" = 1/linux/amd64; then
    test "$DOCKER_CONTEXT" = invité
  else
    test "$DOCKER_CONTEXT" = banc-fictif
  fi
}
proof_id() {
  case "$DOCKER_CONTEXT/$DOCKER_DEFAULT_PLATFORM" in
    banc-fictif/linux/amd64) echo sha256:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb ;;
    banc-fictif/linux/arm64) echo sha256:cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc ;;
    invité/linux/amd64) echo sha256:dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd ;;
    *) exit 98 ;;
  esac
}
case "$name $1" in
  'cargo fmt')
    case "$*" in
      'fmt --all -- --check') release_step format 73 ;;
      'fmt --manifest-path sonde/Cargo.toml -- --check') release_step format-sonde 73 ;;
      *) exit 98 ;;
    esac ;;
  'cargo check')
    test "$*" = 'check --locked --all-targets'
    release_step contrôle 74 ;;
  'cargo test')
    case "$*" in
      'test --locked') release_step rust 75 ;;
      'test --manifest-path sonde/Cargo.toml --locked') release_step rust-sonde 75 ;;
      *) exit 98 ;;
    esac ;;
  'cargo metadata')
    test "$*" = 'metadata --format-version 1 --locked'
    echo metadata
    release_step metadata 50 ;;
  'cargo build')
    test "$*" = 'build --locked --bin next-portal --message-format=json'
    echo compiler
    release_step compilation 51 ;;
  'node --test')
    original="$*"
    set -- --test scripts/test*.mjs tests/*.test.mjs tests/*.test.cjs sonde/stack.test.mjs
    if test -z "$PATHS"; then test "$original" = "$*"; fi
    release_step node 52 ;;
  'node scripts/check-assets.mjs') release_step ressources 76 ;;
  'node scripts/licenses.mjs')
    test "$#" = 3 && test "$2" = --check || exit 99
    test "$(cat "$3")" = metadata
    release_step notices 53 ;;
  'sh scripts/attest.sh') exec /bin/sh "$@" ;;
  'node scripts/inventory.mjs')
    test "$#" = 8
    test "$DOCKER_DEFAULT_PLATFORM" = "linux/$5"
    test "$6" = "$revision"
    test "$7" = 0.2.0
    test "$(cat "$2")" = "save-$5"
    test "$(cat "$3")" = "build-$5"
    test "$(cat "$4")" = "inspect-$DOCKER_CONTEXT-$5"
    test "$8" = "$(dirname "$2")/$5.spdx.json"
    release_step "inventaire-$DOCKER_CONTEXT-$5" 81
    case "$FAILURE" in
      rapport-absent) ;;
      rapport-remplacé) echo remplacé >"$8" ;;
      rapport-lien) echo rapport >"$HOME/lien"; ln -s "$HOME/lien" "$8" ;;
      *) echo rapport >"$8" ;;
    esac
    ident=$(proof_id)
    if test "$FAILURE" = inventaire-divergent; then ident=sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa; fi
    echo "id=$ident"
    conf=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa
    layer=eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee
    if test "$FAILURE" = inventaire-configuration; then conf=$layer; fi
    if test "$FAILURE" = inventaire-binaire; then layer=$conf; fi
    echo "config=sha256:$conf"
    echo layers=11
    echo "binary_layer=sha256:$layer"
    if test "$FAILURE" = inventaire-tronqué; then exit 0; fi
    echo sbom=sha256:9d3488bbe8cf674f738791e0a932bdaf43d1ebe4463aaebb114fd576e8aafc46
    if test "$FAILURE" = inventaire-doublon; then echo "id=$ident"; fi ;;
  'node scripts/evidence.mjs')
    case "$2" in
      binary)
        test "$#" = 4
        test "$(cat "$3")" = metadata
        test "$(cat "$4")" = compiler
        echo "$HOME/binaire compilé"
        release_step binary 54 ;;
      version)
        test "$#" = 3
        test "$(cat "$3")" = metadata
        echo '0.2.0'
        release_step version 55 ;;
      id|image)
        test "$#" = 8
        test "$DOCKER_DEFAULT_PLATFORM" = "linux/$6"
        test "$7" = "$revision"
        test "$8" = 0.2.0
        test "$(cat "$3")" = "save-$6"
        test "$(cat "$4")" = "build-$6"
        test "$(cat "$5")" = "inspect-$DOCKER_CONTEXT-$6"
        if test "$FAILURE" = rapport-lien-tardif; then
          file="$(dirname "$3")/$6.spdx.json"
          mv "$file" "$HOME/initial"
          ln -s "$HOME/initial" "$file"
        fi
        if test "$2" = image; then
          same_engine
          echo "id=$(proof_id)"
          echo config=sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa
          echo layers=11
          echo binary_layer=sha256:eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee
        else
          proof_id
        fi
        release_step "id-$DOCKER_CONTEXT-$6" 56 ;;
      *) exit 97 ;;
    esac ;;
  'node tests/examples.cjs')
    test "$#" = 2
    test "$2" = "$HOME/binaire compilé"
    release_step exemples 57 ;;
  'node tests/moving-close.cjs')
    out=$(demo_root)
    test "$#" = 3 || { test "$#" = 4 && test "$4" = --compatibility || test "$4" = --actions; }
    case "$2:$3" in
      "$out/site:$out/croix-rapide") release_step moving 58 ;;
      "$out/public-alerts:$out/croix-alertes") release_step moving-alerts 59 ;;
      *) exit 95 ;;
    esac ;;
  'node tests/measure.cjs')
    out=$(demo_root)
    test "$#" = 4 || { test "$#" = 5 && test "$5" = --compatibility || test "$5" = --actions; }
    test "$2" = "$out/public-alerts"
    test "$3" = "$out/mesures-alertes"
    test "$4" = --alerts
    release_step t8 60 ;;
  'sh scripts/verify.sh')
    test "$#" -ge 3
    test "$2" = --push
    release_step crochet 61 ;;
  'sh scripts/security.sh') release_step security 62 ;;
  'sh scripts/sonde.sh')
    arch=$(basename "$DOCKER_DEFAULT_PLATFORM")
    test "$#" = 7
    test "$2" = "next-sonde:verify-$revision-$arch"
    test "$3" = "$(proof_id)"
    test "$4" = "$arch"
    test "$5" = "$revision"
    test "$6" = 0.2.0
    test "$7" = "$(dirname "$7")/sonde-$arch"
    release_step "sonde-$DOCKER_CONTEXT-$arch" 82 ;;
  'sh scripts/reference.sh')
    arch=$(basename "$DOCKER_DEFAULT_PLATFORM")
    release_step "référence-$DOCKER_CONTEXT-$arch" 63 ;;
  'sh scripts/smoke.sh'|'sh scripts/rotation.sh'|'sh scripts/rehearse.sh')
    arch=$(basename "$DOCKER_DEFAULT_PLATFORM")
    test "$#" = 3
    test "$2" = "next-portail:verify-$revision-$arch"
    test "$3" = "$(proof_id)"
    step=$(basename "$1" .sh)
    release_step "$step-$DOCKER_CONTEXT-$arch" 64 ;;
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
  'node scripts/browser-report.mjs')
    test "$#" = 3
    test "$2" = "$(demo_root)"
    case "$3" in local|compatibility|actions) ;; *) exit 88 ;; esac
    sed 's/^/code /' "$2/codes.tsv" >> "$TRACE"
    if test "$FAILURE" = report; then exit 87; fi ;;
  'node tests/early-close.cjs')
    case "$FAILURE" in early|multiple) exit 29 ;; esac ;;
  'node tests/measure-interactions.cjs')
    if test "$FAILURE:$5" = multiple:dismiss; then exit 30; fi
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
  'node tests/honeycomb.cjs')
    out=$(demo_root)
    test "$#" = 2 || { test "$#" = 3 && { test "$3" = --compatibility || test "$3" = --reflection; }; }
    test "$2" = "$out/public-alerts"
    release_step honeycomb 89 ;;
  'node tests/windows.cjs')
    if test "$FAILURE" = multiple; then exit 90; fi
    out=$(demo_root)
    test "$#" = 2
    test "$2" = "$out/public-alerts"
    release_step windows 90 ;;
  'node tests/alerts.cjs')
    if test "$FAILURE" = alerts; then exit 35; fi ;;
  'node tests/activate-alerts.cjs')
    if test "$FAILURE" = activate; then exit 36; fi ;;
  'cargo clippy')
    case "$*" in
      'clippy --locked --all-targets -- -D warnings') release_step clippy 26 ;;
      'clippy --manifest-path sonde/Cargo.toml --locked --all-targets -- -D warnings') release_step clippy-sonde 26 ;;
      *) exit 98 ;;
    esac ;;
  'git status')
    if test "$FAILURE" = status; then exit 77; fi
    if test "$FAILURE" = final && test -e "$HOME/status"; then exit 78; fi
    if test "$FAILURE" = dirty || { test "$FAILURE" = late && test -e "$HOME/status"; }; then echo '?? test'; fi
    touch "$HOME/status" ;;
  'git diff')
    case "$2" in
      --check) release_step diff 91 ;;
      --name-only)
        if test "$FAILURE" = paths; then exit 92; fi
        printf '%s\\n' "$PATHS" ;;
      *) exit 93 ;;
    esac ;;
  'git hash-object') echo dddddddddddddddddddddddddddddddddddddddd ;;
  'git rev-parse')
    test "$2" = --verify
    if test "$3" = HEAD; then
      if test -f "$HOME/head" && test "$FAILURE" = changed; then
        echo ffffffffffffffffffffffffffffffffffffffff
      else echo "$revision"; fi
      if test -f "$HOME/head"; then release_step head-final 67; fi
      touch "$HOME/head"
    else
      case "$3" in "$revision^{commit}"|'cccccccccccccccccccccccccccccccccccccccc^{commit}') ;; *) exit 94 ;; esac
      if test "$FAILURE" = not-head; then
        echo ffffffffffffffffffffffffffffffffffffffff
      else echo "$revision"; fi
      release_step resolution 66
    fi ;;
  'docker buildx')
    if test "$2" = version; then exit 0; fi
    if test "$2" = inspect; then
      echo 'Driver: docker'
      test "$3" = "$DOCKER_CONTEXT"
      if test "$FAILURE" = builder || test "$FAILURE/$DOCKER_CONTEXT" = builder-guest/invité; then
        echo 'Endpoint: autre'
      else
        echo "Endpoint: $DOCKER_CONTEXT"
      fi
    else
      test "$2" = build
      same_engine
      arch=$(basename "$DOCKER_DEFAULT_PLATFORM")
      shift 2
      test "$1" = --builder
      test "$2" = "$DOCKER_CONTEXT"
      test "$3" = --platform
      test "$4" = "$DOCKER_DEFAULT_PLATFORM"
      shift 4
      test "$1 $2 $3 $4" = '--pull --load --provenance=false --metadata-file'
      echo "build-$arch" > "$5"
      shift 5
      test "$*" = "--label org.opencontainers.image.revision=$revision --label org.opencontainers.image.version=0.2.0 -t next-portail:verify-$revision-$arch ."
      release_step "construction-$arch" 68
    fi ;;
  'docker image')
    arch=$(basename "$DOCKER_DEFAULT_PLATFORM")
    case "$2" in
      inspect)
        test "$3" = "next-portail:verify-$revision-$arch"
        same_engine
        if test "\${5-}" = '{{.Id}}'; then
          if test "$FAILURE" = identity; then echo changé; else proof_id; fi
          release_step "identité-$arch" 72
        elif test "$#" -gt 3; then
          echo "$DOCKER_DEFAULT_PLATFORM"
          release_step "plateforme-$arch" 69
        else
          echo "inspect-$DOCKER_CONTEXT-$arch"
          release_step "inspect-$DOCKER_CONTEXT-$arch" 70
        fi ;;
      save)
        test "$3" = -o
        test "$5" = "next-portail:verify-$revision-$arch"
        same_engine
        echo "save-$arch" > "$4"
        case "$FAILURE" in
          save-HUP) kill -HUP "$PPID" ;;
          save-INT) kill -INT "$PPID" ;;
          save-TERM) kill -TERM "$PPID" ;;
        esac
        release_step "save-$arch" 71 ;;
      load) exit 99 ;;
      *) exit 96 ;;
    esac ;;
  'docker '*)
    if test "$FAILURE" = final || test "$FAILURE" = builder || test "$DUAL" = 1; then
      case "$1" in
        version)
          if test "$DOCKER_CONTEXT" = invité && test "$FAILURE" != architecture; then
            echo linux/amd64
          else echo linux/arm64; fi
          exit 0 ;;
        info|compose) exit 0 ;;
      esac
    fi
    exit 27 ;;
  'sh -n'|'sh scripts/browser.sh') exec /bin/sh "$@" ;;
esac
exit 0
`, {mode: 0o700});
  }
  return (...args) => {
    const entry = hook ? '.githooks/pre-push' : browsers ? 'scripts/browser.sh' : 'scripts/verify.sh';
    const run = spawnSync('/bin/sh', [entry, ...args], {
      cwd,
      input:hook ? input : '',
      env: {PATH: root + ':/usr/bin:/bin', TMPDIR: temp, FAILURE: failure, TRACE: log, HOME: root,
        PATHS:paths,
        DUAL:dual?'1':'0', NEXT_TEST_DOCKER_AMD64_CONTEXT:dual?'invité':'',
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
  ['moving', 58],
  ['moving-alerts', 59],
  ['t8', 60],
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
  ['honeycomb', 89],
  ['windows', 90],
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

test('Ubuntu reprend tous les parcours locaux et réserve les mesures au banc',t=>{
  function calls(result) {
    assert.equal(result.code,0,result.err);
    assert.deepEqual(result.files,['sentinelle']);
    const dir = result.trace.match(/^cargo run --locked --quiet -- --demo site (.+)\/site --once$/m)[1];
    return result.trace.replaceAll(dir,'OUT').split('\n').filter(line=>
      line.startsWith('node tests/') && !line.startsWith('node tests/examples.cjs '));
  }
  const reference=calls(fixture(t)('--browser'));
  const linux=calls(fixture(t,'',{browsers:true})('source'));
  const local=calls(fixture(t,'',{browsers:true})('animations'));
  const compatibility=calls(fixture(t,'',{browsers:true})('compatibility'));
  assert.deepEqual(linux,['node tests/browser.cjs OUT/site','node tests/interaction-reliability.cjs OUT/site']);
  assert.deepEqual([...linux,...local],reference);
  assert(!reference.some(line=>line.includes('--compatibility')));
  const timed=/^node tests\/(early-close|moving-close|measure-interactions|honeycomb|measure)\.cjs /;
  assert.equal(local.filter(line=>timed.test(line)).length,7);
  const actions=/^node tests\/(moving-close|measure)\.cjs | --suite dismiss$/;
  assert.deepEqual(compatibility,local.map(line=>line+(actions.test(line)?' --actions':timed.test(line)?' --compatibility':'')));
  assert.deepEqual(reference.map(line=>line.split(' ')[1].slice(6,-4)),[
    'browser','interaction-reliability','early-close','moving-close','measure-interactions','measure-interactions',
    'personalization','galleries','managed','managed-mutations','browser','galleries','comparisons',
    'activate-alerts','managed','managed-mutations','alerts','honeycomb','windows','moving-close','measure'
  ]);
});

test('chaque tâche navigateur refuse les échecs et nettoie sa démonstration',t=>{
  for (const [part,failure,code] of [
    ['source','interactions',28],['animations','dismiss',30],['animations','honeycomb',89],['animations','windows',90],['animations','t8',60],
    ['compatibility','report',1],['animations','report',1],['inconnu','',2]
  ]) {
    const result=fixture(t,failure,{browsers:true})(part);
    assert.equal(result.code,code,result.err);
    assert.deepEqual(result.files,['sentinelle']);
  }
});

const codes=result=>Object.fromEntries([...result.trace.matchAll(/^code ([a-z0-9-]+)\t(\d+)$/gm)]
  .map(([,name,value])=>[name,Number(value)]));

test('la mesure Ubuntu conserve son propre refus et n’exécute que les séries chronométrées et leurs prérequis',t=>{
  for (const [failure,code] of [['',0],['moving',58],['moving-alerts',59],['t8',60],['dismiss',30],['honeycomb',89],['report',1]]) {
    const result=fixture(t,failure,{browsers:true})('diagnostics');
    assert.equal(result.code,code,result.err);
    assert.deepEqual(result.files,['sentinelle']);
    assert.equal(result.trace.match(/ --compatibility$/gm)?.length,4);
    assert.doesNotMatch(result.trace,/--actions|tests\/(?:personalization|galleries|windows|browser|early-close|alerts)\.cjs/);
    assert.deepEqual(result.trace.split('\n').filter(line=>line.includes('tests/honeycomb.cjs')).map(line=>line.split(' ').at(-1)),['--reflection']);
    const steps=codes(result);
    assert.deepEqual(Object.keys(steps),['generation','moving','dismiss','managed-generation','activate','check-config',
      'alerts-generation','managed-alerts','honeycomb','moving-alerts','t8']);
    if(code && failure!=='report') assert.equal(steps[failure],code);
    if(['moving','honeycomb'].includes(failure)) assert.equal(steps.t8,0);
  }
  const blocked=fixture(t,'activate',{browsers:true})('diagnostics');
  assert.equal(blocked.code,36);
  assert(!Object.hasOwn(codes(blocked),'honeycomb'));
  assert(!Object.hasOwn(codes(blocked),'moving-alerts'));
  assert(!Object.hasOwn(codes(blocked),'t8'));
});

test('une interruption du diagnostic restitue les groupes achevés sans valider le groupe en cours',t=>{
  const result=fixture(t,'t8-TERM',{browsers:true})('diagnostics');
  assert.equal(result.code,143,result.err);
  const steps=codes(result);
  assert.equal(steps.moving,0);
  assert.equal(steps.dismiss,0);
  assert.equal(steps['moving-alerts'],0);
  assert(!Object.hasOwn(steps,'t8'));
  assert.deepEqual(result.files,['sentinelle']);
});

test('la livraison exige tous les parcours Ubuntu et sépare les sept séries de référence',t=>{
  const result=fixture(t,'',{dual:true})('--release');
  assert.equal(result.code,0,result.err);
  const names=r=>{
    const dir=r.trace.match(/^cargo run --locked --quiet -- --demo site (.+)\/site --once$/m)[1];
    return r.trace.replaceAll(dir,'OUT').split('\n').filter(line=>
      line.startsWith('node tests/') && !line.startsWith('node tests/examples.cjs '));
  };
  const linux=fixture(t,'',{browsers:true})('source');
  const ci=fixture(t,'',{browsers:true})('compatibility');
  assert.deepEqual(names(result),[...names(linux),...names(ci)]);
  assert.equal(result.trace.match(/ --actions$/gm)?.length,4);
  assert.equal(result.trace.match(/ --compatibility$/gm)?.length,3);
  assert.equal(Object.keys(codes(result)).length,25);
  const strict=fixture(t,'',{browsers:true})('benchmark');
  assert.equal(strict.code,0,strict.err);
  assert.deepEqual(names(strict).filter(line=>!line.includes('activate-alerts')&&!line.includes('/managed.')),
    names(ci).filter(line=>/ --(actions|compatibility)$/.test(line)).map(line=>line.replace(/ --\S+$/,'')));
  assert.equal(Object.keys(codes(strict)).length,13);
  assert.doesNotMatch(strict.trace,/ --actions| --compatibility/);
  const late=fixture(t,'multiple',{browsers:true})('benchmark');
  assert.equal(late.code,29);
  assert.equal(codes(late).dismiss,30);
  assert.equal(codes(late).t8,0);
  assert.equal(fixture(t,'t8',{browsers:true})('benchmark').code,60);
});

test('la CI fonctionnelle refuse toute défaillance de geste ou de données indépendamment du diagnostic',t=>{
  for(const [name,code] of [['moving',58],['moving-alerts',59],['t8',60],['dismiss',30],['updates',30],['early',29]]) {
    const result=fixture(t,name,{browsers:true})('compatibility');
    assert.equal(result.code,code,result.err);
    assert.equal(codes(result)[name],code);
    assert.equal(result.trace.match(/ --actions$/gm)?.length,4);
    assert.equal(result.trace.match(/ --compatibility$/gm)?.length,3);
  }
});

test('trois échecs indépendants laissent trois preuves, un refus final et aucune image',t=>{
  const result=fixture(t,'multiple',{dual:true})('--release');
  assert.equal(result.code,29,result.err);
  assert.equal(result.trace.match(/ --actions$/gm)?.length,4);
  assert.equal(result.trace.match(/ --compatibility$/gm)?.length,3);
  const steps=codes(result);
  assert.equal(Object.keys(steps).length,25);
  assert.deepEqual(Object.entries(steps).filter(([,n])=>n),[['early',29],['dismiss',30],['windows',90]]);
  assert.equal(steps.t8,0);
  assert.doesNotMatch(result.trace,/docker buildx build |docker push|imagetools create/);
  assert.deepEqual(result.files,['sentinelle']);
});

test('Ubuntu refuse les trois échecs indépendants et bloque les consommateurs d’une projection absente',t=>{
  const result=fixture(t,'multiple',{browsers:true})('compatibility');
  assert.equal(result.code,29,result.err);
  const steps=codes(result);
  assert.equal(Object.keys(steps).length,23);
  assert.deepEqual(Object.entries(steps).filter(([,n])=>n),[['early',29],['dismiss',30],['windows',90]]);
  assert.equal(steps.t8,0);
  const lost=fixture(t,'managed-alerts',{browsers:true})('compatibility');
  assert.equal(lost.code,38);
  assert.equal(codes(lost)['mutations-alerts'],0);
  for(const name of ['alerts','honeycomb','windows','moving-alerts','t8']) assert(!Object.hasOwn(codes(lost),name));
  for(const r of [result,lost]) assert.deepEqual(r.files,['sentinelle']);
});

test('la perte d’une projection ne bloque que ses consommateurs',t=>{
  const run=name=>{
    const result=fixture(t,name,{browsers:true})('animations');
    assert.notEqual(result.code,0);
    assert.deepEqual(result.files,['sentinelle']);
    return codes(result);
  };
  const lost=run('managed');
  assert.equal(lost.managed,33);
  for(const name of ['public-browser','public-galleries','comparisons']) assert(!Object.hasOwn(lost,name));
  for (const name of ['mutations','activate','managed-alerts','t8']) assert.equal(lost[name],0);
  const alerts=run('managed-alerts');
  assert.equal(alerts['mutations-alerts'],0);
  for(const k of ['alerts','honeycomb','windows','moving-alerts','t8']) assert(!Object.hasOwn(alerts,k));
  const raw=run('generation');
  assert(!Object.hasOwn(raw,'early'));
  assert.equal(raw.t8,0);
  const config=run('check-config');
  assert.equal(config['check-config'],43);
  assert.equal(Object.keys(config).at(-1),'check-config');
  assert.equal(Object.keys(run('managed-generation')).at(-1),'managed-generation');
  assert.equal(Object.keys(run('activate')).at(-1),'activate');
  assert.equal(Object.keys(run('alerts-generation')).at(-1),'alerts-generation');
});

test('le défaut d’un parcours Linux ne fait pas disparaître son voisin',t=>{
  const source=fixture(t,'browser',{browsers:true})('source');
  assert.equal(source.code,25);
  assert.deepEqual(codes(source),{generation:0,browser:25,interactions:0});
  assert.deepEqual(source.files,['sentinelle']);
});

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

const checks = [
  ['format',73],['contrôle',74],['clippy',26],['rust',75],
  ['format-sonde',73],['clippy-sonde',26],['rust-sonde',75],['node',52],['ressources',76],
  ['metadata',50],['notices',53],['compilation',51],['binary',54],
  ['exemples',57],['version',55],['security',62],['moving',58],['honeycomb',89],['windows',90],['moving-alerts',59],['t8',60],
  ['construction-amd64',68],['inspect-invité-amd64',70],['plateforme-amd64',69],
  ['save-amd64',71],['inventaire-invité-amd64',81],['id-invité-amd64',56],['identité-amd64',72],
  ['référence-invité-amd64',63],['smoke-invité-amd64',64],
  ['rotation-invité-amd64',64],['rehearse-invité-amd64',64],['sonde-invité-amd64',82],
  ['construction-arm64',68],['inspect-banc-fictif-arm64',70],
  ['plateforme-arm64',69],['save-arm64',71],['inventaire-banc-fictif-arm64',81],['id-banc-fictif-arm64',56],['identité-arm64',72],
  ['référence-banc-fictif-arm64',63],['smoke-banc-fictif-arm64',64],
  ['rotation-banc-fictif-arm64',64],['rehearse-banc-fictif-arm64',64],['sonde-banc-fictif-arm64',82],
  ['head-final',67]
];
const controls = result => [...result.trace.matchAll(/^contrôle (\S+)$/gm)].map(match=>match[1]);

for(const failure of ['builder-guest','architecture','identity']){
  test('un banc amd64 incohérent bloque avant la recette · '+failure,t=>{
    const result=fixture(t,failure,{dual:true})('--release');
    assert.equal(result.code,1,result.err);
    assert.doesNotMatch(result.trace,/image load|sh scripts\/smoke|docker push|imagetools create/);
    if(failure==='identity')assert.equal(controls(result).at(-1),'identité-amd64');
    else assert.doesNotMatch(result.trace,/docker buildx build|cargo check/);
    assert.deepEqual(result.files,['sentinelle']);
  });
}

test('deux bancs, chaque image est construite, exportée et vérifiée sur son propre moteur',t=>{
  const result=fixture(t,'',{dual:true})('--release');
  assert.equal(result.code,0,result.err);
  assert.deepEqual(result.files,['sentinelle']);
  assert.deepEqual(controls(result),checks.map(([name])=>name));
  assert.match(result.trace,/docker buildx build --builder invité --platform linux\/amd64/);
  assert.match(result.trace,/docker buildx build --builder banc-fictif --platform linux\/arm64/);
  assert.doesNotMatch(result.trace,/docker image load/);
  assert.doesNotMatch(result.trace,/docker push|imagetools create/);
});
for (const [index,[failure,code]] of checks.entries()) {
  test('refus de la livraison à l’étape ' + failure,t=>{
    const result=fixture(t,failure,{dual:true})('--release');
    assert.equal(result.code,code,result.err);
    const browserEnd=checks.findIndex(([name])=>name==='t8');
    const last=['moving','honeycomb','windows','moving-alerts','t8'].includes(failure)?browserEnd:index;
    assert.deepEqual(controls(result),checks.slice(0,last+1).map(([name])=>name));
    if (last===browserEnd) assert.doesNotMatch(result.trace,/docker buildx build /);
    assert.deepEqual(result.files,['sentinelle']);
    assert.doesNotMatch(result.trace,/docker push|imagetools create/);
  });
}

for (const failure of ['rapport-absent','rapport-remplacé','rapport-lien','inventaire-divergent',
  'inventaire-tronqué','inventaire-doublon','inventaire-configuration','inventaire-binaire','rapport-lien-tardif']) {
  test('un inventaire inutilisable bloque les essais et l’envoi · '+failure,t=>{
    const result=fixture(t,failure,{dual:true})('--release');
    assert.equal(result.code,1,result.err);
    assert.ok(controls(result).includes('inventaire-invité-amd64'));
    assert.doesNotMatch(result.trace,/image load|sh scripts\/reference|docker push|imagetools create/);
    assert.deepEqual(result.files,['sentinelle']);
  });
}

for (const [failure,code] of [['',0],['resolution',66],['crochet',61],['head-final',67]]) {
  test('le crochet contrôle le commit émis et les erreurs Git, ' + (failure || 'succès'),t=>{
    const result=fixture(t,failure,{hook:true})();
    assert.equal(result.code,code,result.err);
    const order=['resolution','crochet','head-final'];
    assert.deepEqual(controls(result),failure ? order.slice(0,order.indexOf(failure)+1) : order);
    if(failure==='resolution') assert.doesNotMatch(result.trace,/sh scripts\/verify.sh/);
  });
}

test('pré-envoi · toutes les bases distantes sont transmises une seule fois',t=>{
  const result=fixture(t,'',{hook:true,input:branch+tag})();
  assert.equal(result.code,0,result.err);
  assert.deepEqual(controls(result),['resolution','resolution','crochet','head-final']);
  assert.ok(result.trace.includes('sh scripts/verify.sh --push '+old+' '+empty+'\n'));
});

const deletion='(delete) '+empty+' refs/heads/topic '+old;
for (const input of ['',branch+deletion+'\n',deletion,branch.trim().split(' ').slice(0,3).join(' ')+'\n']) {
  test('pré-envoi · aucune vérification sur lot vide, supprimé ou tronqué · '+input.length,t=>{
    const result=fixture(t,'',{hook:true,input})();
    assert.equal(result.code,input?1:0,result.err);
    assert.doesNotMatch(result.trace,/sh scripts\/verify/);
  });
}

test('pré-envoi · les vrais exemples des guides passent par le binaire',t=>{
  const result=fixture(t,'',{paths:'docs/modules/raid.md'})('--push',old);
  assert.equal(result.code,0,result.err);
  assert.ok(controls(result).includes('exemples'));
  assert.doesNotMatch(result.trace,/cargo test |docker /);
});

for (const [paths,rust,tests] of [
  ['CONTRIBUTING.md',false,'tests/examples.test.mjs'],
  ['src/smart_wire.rs',true,'sonde/stack.test.mjs'],
  ['src/smart_wire/storage.rs',true,'sonde/stack.test.mjs'],
  ['src/monitoring/physical.rs',true,'sonde/stack.test.mjs'],
  ['src/context/probe_key.rs',true,'sonde/stack.test.mjs'],
  ['src/journal/limite.rs',true,'sonde/stack.test.mjs'],
  ['sonde/host.rs',true,'sonde/stack.test.mjs'],
  ['.githooks/pre-push\nscripts/verify.sh\ntests/verify.test.mjs',false,'tests/verify.test.mjs'],
  ['scripts/inventory.mjs',false,'tests/inventory.test.mjs'],
  ['src/modules/volumes.rs\nsrc/runtime.rs',true,'tests/complications.test.mjs'],
  ['src/runtime.rs\nscripts/inventory.mjs\n.githooks/pre-push',true,'tests/inventory.test.mjs'],
  ['chemin imprévu avec espaces',true,'scripts/test_portal_cache.mjs']
]) {
  test('pré-envoi · sélection et sécurité · '+paths.split('\n')[0],t=>{
    const result=fixture(t,'',{paths})('--push',old);
    assert.equal(result.code,0,result.err);
    assert.deepEqual(result.files,['sentinelle']);
    assert.equal(result.trace.match(/^git status /gm)?.length,2);
    for (const control of ['diff','format','node','ressources','security','head-final'])
      assert.ok(controls(result).includes(control),control);
    for (const control of ['contrôle','clippy','rust']) assert.equal(controls(result).includes(control),rust);
    assert.ok(result.trace.includes('git diff --name-only --no-renames '+old+' '+'a'.repeat(40)+' --'));
    const command=result.trace.split('\n').find(line=>line.startsWith('node --test '));
    assert.ok(command.includes(tests));
    for (const control of ['format-sonde','clippy-sonde','rust-sonde']) {
      assert.equal(controls(result).includes(control),command.includes('sonde/stack.test.mjs'));
    }
    if (paths.includes('pre-push')) assert.ok(command.includes('tests/verify.test.mjs'));
    if (!rust) assert.ok(!command.includes('scripts/test_portal_cache.mjs'));
    assert.doesNotMatch(result.trace,/docker |sh scripts\/browser|--release/);
  });
}

test('pré-envoi · une nouvelle référence élargit la sélection à toutes les sources',t=>{
  const result=fixture(t,'',{paths:'TESTS.md'})('--push',old,empty);
  assert.equal(result.code,0,result.err);
  assert.equal(controls(result).filter(c=>c==='diff').length,2);
  assert.match(result.trace,/cargo test --locked/);
  assert.match(result.trace,/node --test scripts\/test_portal_cache\.mjs/);
});

for (const [failure,code] of [['dirty',1],['late',1],['status',77],['final',78],['changed',1],
  ['diff',91],['paths',92],['format',73],['clippy',26],['rust',75],['security',62],['node',52],['ressources',76]]) {
  test('pré-envoi · refus obligatoire · '+failure,t=>{
    const result=fixture(t,failure,{paths:'src/runtime.rs'})('--push',old);
    assert.equal(result.code,code,result.err);
    assert.doesNotMatch(result.trace,/docker |sh scripts\/browser/);
  });
}

for (const args of [['--push'],['--push','--release'],['--push','HEAD'],['--security','--push',old]]) {
  test('pré-envoi · refuse les bases et options ambiguës · '+args.join(' '),t=>{
    assert.equal(fixture(t)(...args).code,2);
  });
}

for (const [signal,code] of [['HUP',129],['INT',130],['TERM',143]]) {
  for (const stage of ['identité-amd64','référence-invité-amd64','smoke-invité-amd64','rotation-invité-amd64','rehearse-invité-amd64']) {
    test('F11, le sous-shell interrompt la recette sur '+signal+' à '+stage,t=>{
      const result=fixture(t,stage+'-'+signal,{dual:true})('--release');
      assert.equal(result.code,code,result.err);
      assert.equal(controls(result).at(-1),stage);
      assert.deepEqual(result.files,['sentinelle']);
      assert.doesNotMatch(result.trace,/construction-arm64|docker push|imagetools create/);
    });
  }
  test('F11, le signal ' + signal + ' pendant l’export arrête la recette et retire la copie',t=>{
    const result=fixture(t,'save-'+signal,{dual:true})('--release');
    assert.equal(result.code,code,result.err);
    assert.deepEqual(result.files,['sentinelle']);
    assert.ok(controls(result).includes('save-amd64'));
    assert.doesNotMatch(result.trace,/docker image load|sh scripts\/smoke\.sh/);
  });
}

for (const kind of ['répertoire','lien','vide','absent']) {
  test('refuse avant compilation une suite obligatoire remplacée ou absente · ' + kind,t=>{
    const cwd=fs.mkdtempSync(path.join(os.tmpdir(),'next-copie-'));
    t.after(()=>fs.rmSync(cwd,{recursive:true,force:true}));
    for (const dir of ['scripts','tests','.githooks']) fs.cpSync(dir,path.join(cwd,dir),{recursive:true});
    fs.copyFileSync('portal-start',path.join(cwd,'portal-start'));
    fs.mkdirSync(path.join(cwd,'sonde'));
    for (const name of ['stack.test.mjs','tests.rs']) {
      fs.copyFileSync(path.join('sonde',name),path.join(cwd,'sonde',name));
    }
    const target=path.join(cwd,'tests','journal.rs');
    fs.unlinkSync(target);
    if (kind==='répertoire') fs.mkdirSync(target);
    if (kind==='lien') fs.symlinkSync('appdata.rs',target);
    if (kind==='vide') fs.writeFileSync(target,'');
    const result=fixture(t,'',{cwd})();
    assert.equal(result.code,1,result.err);
    assert.match(result.err,/tests\/journal\.rs/);
    assert.doesNotMatch(result.trace,/cargo (check|clippy|test|build)|node --test/);
    assert.deepEqual(result.files,['sentinelle']);
  });
}

for (const failure of ['not-head','changed']) {
  test('le crochet refuse une divergence de révision · '+failure,t=>{
    const result=fixture(t,failure,{hook:true})();
    assert.equal(result.code,1,result.err);
    assert.deepEqual(controls(result),failure==='not-head' ? ['resolution'] : ['resolution','crochet','head-final']);
  });
}

test('la recette exige chaque suite de la révision, même si le fichier manque ensuite',()=>{
  const text=fs.readFileSync('scripts/verify.sh','utf8');
  const required=text.match(/for suite in ([^;]+); do/)[1].replace(/\\\n/g,' ').split(/\s+/);
  const files=[
    ...fs.readdirSync('scripts').filter(file=>/^test.*\.mjs$/.test(file)).map(file=>'scripts/'+file),
    ...fs.readdirSync('tests').filter(file=>/\.(rs|cjs|mjs)$/.test(file)).map(file=>'tests/'+file),
    ...fs.readdirSync('sonde').filter(file=>file==='tests.rs'||file.endsWith('.test.mjs')).map(file=>'sonde/'+file),
  ];
  assert.deepEqual(required.sort(),files.sort());
});

// Les tâches Docker natives relisent l’identité qu’elles ont éprouvée. La
// commande locale est exécutée plus haut avec un double de chaque programme.
function job(workflow,name) {
  const part=workflow.split('\n  '+name+':\n');
  assert.equal(part.length,2,name);
  return part[1].split(/\n  [a-z]+:\n/)[0];
}
function inOrder(source,steps) {
  let index=0;
  for (const step of steps) {
    const found=source.indexOf(step,index);
    assert.ok(found>=index,'Étape absente ou déplacée · '+step);
    index=found+step.length;
  }
}
function diagnosticBlock(workflow) {
  // Seule la commande de mesure isolée peut produire une étape non bloquante.
  const allowed=/^      - name: Mesurer les trajectoires sur le runner \(diagnostic temporaire nº 7\)\n        id: timings\n        if: \$\{\{ !cancelled\(\) && steps\.browsers\.outcome == 'success' \}\}\n        timeout-minutes: 15\n        continue-on-error: true\n        run: sh scripts\/browser\.sh diagnostics$/gm;
  assert.equal(workflow.match(allowed)?.length,1);
  assert.doesNotMatch(workflow.replace(allowed,''),/continue-on-error/);
  const part=job(workflow,'diagnostics'),required=job(workflow,'animations');
  assert.equal(part.split('      - name: Mesurer les trajectoires')[0],required.split('      - name: Vérifier les gestes')[0]);
  assert.doesNotMatch(part,/sh scripts\/browser\.sh compatibility|^    needs:/m);
  inOrder(part,['id: browsers','id: timings','sh scripts/browser.sh diagnostics',
    'steps.timings.outcome','::warning::','NP_TIMING','NP_TRACE','GITHUB_SHA','GITHUB_STEP_SUMMARY']);
  return required;
}
test('aucune exception sur un parcours obligatoire ou sur la fabrication des images',()=>{
  const workflow=fs.readFileSync('.github/workflows/check.yml','utf8');
  diagnosticBlock(workflow);
  for(const mutated of [
    workflow.replace('run: sh scripts/browser.sh compatibility','continue-on-error: true\n        run: sh scripts/browser.sh compatibility'),
    workflow.replace('run: sh scripts/browser.sh diagnostics','run: sh scripts/browser.sh compatibility'),
    workflow.replace('steps.timings.outcome','steps.timings.conclusion'),
    workflow.replace('  diagnostics:\n','  diagnostics:\n    needs: animations\n'),
    workflow.replace('  distribution:\n','  distribution:\n    continue-on-error: true\n')
  ]) assert.throws(()=>diagnosticBlock(mutated));
});

test('sécurité · les deux inventaires Rust sont audités sur la même base',()=>{
  const script=fs.readFileSync('scripts/security.sh','utf8');
  inOrder(script,['cargo-audit" audit --deny warnings --file Cargo.lock',
    'cargo-audit" audit --deny warnings --no-fetch --file sonde/Cargo.lock','npm audit']);
});

test('la distribution et la publication exigent les deux contrôles navigateur',()=>{
  const workflow=fs.readFileSync('.github/workflows/check.yml','utf8');
  const linux=job(workflow,'source'),compatibility=diagnosticBlock(workflow);
  for (const part of [linux,compatibility]) {
    assert.doesNotMatch(part,/^\s*if:|continue-on-error|\|\|/m);
    inOrder(part,['runs-on: ubuntu-24.04','rustup toolchain install 1.101.0','npm ci --ignore-scripts','playwright install --with-deps chromium webkit']);
  }
  inOrder(linux,['runs-on: ubuntu-24.04','sh scripts/verify.sh --security','sh scripts/browser.sh source']);
  assert.match(compatibility,/^      WEBKIT_SKIA_ENABLE_CPU_RENDERING: "1"$/m);
  assert.match(compatibility,/^      GALLIVM_PERF: nopt$/m);
  assert.match(compatibility,/^        run: sh scripts\/browser\.sh compatibility$/m);
  assert.match(job(workflow,'distribution'),/^    needs: \[source, animations\]$/m);
  assert.match(job(workflow,'distribution'),/^      fail-fast: false$/m);
  const release=fs.readFileSync('.github/workflows/release.yml','utf8');
  inOrder(job(release,'checks'),['uses: ./.github/workflows/check.yml','release: true']);
  assert.match(job(release,'native'),/^    needs: \[guard, checks\]$/m);
});

for (const [file,task] of [['check','distribution'],['release','native']]) {
  test('CI native · épreuve et inventaire de la même image · '+file,()=>{
    const workflow=fs.readFileSync('.github/workflows/'+file+'.yml','utf8');
    assert.match(workflow,/^defaults:\n  run:\n    shell: bash$/m);
    if(file==='check') diagnosticBlock(workflow);
    else assert.doesNotMatch(workflow,/continue-on-error/);
    assert.doesNotMatch(workflow,/pull_request_target/);
    const native=job(workflow,task);
    for(const arch of ['amd64','arm64']) assert(native.includes('arch: '+arch));
    assert.equal(native.match(/docker buildx build/g)?.length,1);
    assert.match(native,/--platform "\$DOCKER_DEFAULT_PLATFORM"/);
    assert.match(native,/--provenance=false/);
    assert.match(native,/org\.opencontainers\.image\.revision=\$GITHUB_SHA/);
    assert.match(native,/org\.opencontainers\.image\.version=\$VERSION/);
    inOrder(native,[
      'sh scripts/security-tools.sh --syft-only',
      "docker version --format 'Docker client={{.Client.Version}} serveur={{.Server.Version}} cible={{.Server.Os}}/{{.Server.Arch}}'",
      "docker info --format 'Stockage={{.Driver}}'",'docker buildx version',
      'docker buildx inspect "$DOCKER_CONTEXT" | awk \'/^Driver:|^BuildKit version:/ {print $1, $NF}\'',
      'docker buildx build','docker image inspect "$candidate"',
      'docker image save','sh scripts/attest.sh','tested=$(sed','sh scripts/reference.sh',
      'sh scripts/smoke.sh "$candidate" "$tested"','sh scripts/rotation.sh "$candidate" "$tested"',
      'sh scripts/rehearse.sh "$candidate" "$tested"',
      'sh scripts/sonde.sh', '"$tested" "$ARCH" "$GITHUB_SHA" "$VERSION"'
    ]);
    if(file==='check') assert.doesNotMatch(workflow,/packages: write|docker (login|push)|upload-artifact/);
    for(const action of workflow.matchAll(/uses: (?!\.\/)(\S+)/g)) assert.match(action[1],/@[a-f0-9]{40}$/);
  });
}

test('la source et les preuves précèdent tout envoi et la promotion ne se rejoue pas',()=>{
  const workflow=fs.readFileSync('.github/workflows/release.yml','utf8');
  assert.match(workflow,/cancel-in-progress: false/);
  const guard=job(workflow,'guard'), native=job(workflow,'native'), publish=job(workflow,'publish');
  assert.match(guard,/source: \${{ steps\.sources\.outputs\.source }}/);
  assert.match(guard,/node scripts\/release-source\.mjs pin >> "\$GITHUB_OUTPUT"/);
  assert.match(native,/needs: \[guard, checks\]/);
  assert.match(publish,/needs: \[guard, native\]/);
  for(const step of [native,publish]) {
    assert.match(step,/SOURCE_PIN: \${{ needs\.guard\.outputs\.source }}/);
    assert.equal(step.match(/node scripts\/release-source\.mjs check/g)?.length,1);
  }
  for(const field of ['id','config','layers','sbom']) assert(native.includes('steps.build.outputs.'+field+' }}'));
  assert.match(native,/retention-days: 1/);
  assert.match(native,/if-no-files-found: error/);
  inOrder(native,[
    'sh scripts/rehearse.sh','sha256sum','uses: actions/upload-artifact@',
    'node scripts/release-source.mjs check','docker push','node scripts/promotion.mjs native',
    'docker image pull','node scripts/evidence.mjs id'
  ]);
  assert.match(publish,/INDEX_METADATA:/);
  assert.match(publish,/SONDE_INDEX_METADATA:/);
  for (const field of ['id','config','layers','sbom']) assert(native.includes('steps.build.outputs.sonde_'+field+' }}'));
  for (const ref of ['next-sonde-$ARCH.spdx.json','sonde/native.proof','sonde-$STAGING','sonde-$CANDIDATE']) {
    assert(workflow.includes(ref),ref);
  }
  assert.match(native,/--sonde/);
  const local=fs.readFileSync('scripts/sonde.sh','utf8');
  inOrder(local,['docker buildx build','-f sonde/Dockerfile','docker image save',
    'sh scripts/attest.sh --sonde','test "$current" = "$probe"','python3 -B -I scripts/couple.py']);
  assert.doesNotMatch(local,/docker (login|push)|imagetools create/);
  inOrder(publish,[
    'node scripts/release-source.mjs check','docker buildx imagetools create',
    '--metadata-file "$INDEX_METADATA"','"$IMAGE@$AMD64" "$IMAGE@$ARM64"','node scripts/promotion.mjs publish'
  ]);
  assert.equal(workflow.match(/docker push /g)?.length,1);
  assert.equal(workflow.match(/node scripts\/promotion\.mjs publish/g)?.length,1);
})
