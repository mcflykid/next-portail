import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {spawnSync} from 'node:child_process';
import {mkdtempSync, readFileSync, rmSync, symlinkSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join, resolve} from 'node:path';
import {test} from 'node:test';
import {gzipSync} from 'node:zlib';

const read = file => readFileSync(file, 'utf8');
const lock = read('Cargo.lock');
const notices = read('licenses/cargo.txt');
const icons = read('ICONS.md');
const sha = data => createHash('sha256').update(data).digest('hex');

test('chaque paquet tiers verrouillé figure exactement une fois avec sa somme', () => {
  const crates = [...lock.matchAll(/^name = "(.+)"\nversion = "(.+)"\nsource = ".+"\nchecksum = "(.+)"$/gm)]
    .map(([,name,version,sum]) => [name,version,sum].join(' '));
  const rows = [...notices.matchAll(/^@ ([-\w]+ \S+ [0-9a-f]{64}) /gm)].map(([,key]) => key);
  assert.ok(crates.length > 0);
  assert.equal(crates.filter(row => !notices.includes(row.slice(0, row.lastIndexOf(' ')))).length, 0);
  assert.equal(rows.length, crates.length);
  assert.deepEqual(rows.sort(), crates.sort());
});

test('la copie vérifiée couvre les mentions imbriquées et les éditions multiples', async () => {
  const {checkNotices} = await import('../scripts/licenses.mjs');
  checkNotices(lock, notices);
  for (const file of ['LICENSE-WHATWG', 'LICENSE-BoringSSL', 'third_party/fiat/LICENSE',
    'src/polyfill/once_cell/LICENSE-MIT', 'src/chunked/LICENSE-MIT', '.licenses/ChenYuheng-MIT']) {
    assert.ok(notices.includes(' ' + file + '\n'), file);
  }
  assert.ok([...notices.matchAll(/^@ base64 /gm)].length > 1);
});

test('version, somme, licence, doublon, suppression ou texte altéré sont refusés', async () => {
  const {checkNotices} = await import('../scripts/licenses.mjs');
  const block = notices.match(/^@ [^\n]+\n(?:  [^\n]+\n)+/m)[0];
  for (const mutation of [
    notices.replace(block, ''),
    notices.replace(block, block + block),
    notices.replace(/^(@ \S+ )\S+/m, (_,name) => name + '999.0.0'),
    notices.replace(/^(@ \S+ \S+ )\S+/m, (_,key) => key + '0'.repeat(64)),
    notices.replace(/^(@ \S+ \S+ \S+ )(.+)$/m, (_,key) => key + 'Licence'),
    notices.replace(/^  [^\n]+$/m, '  ' + '0'.repeat(64) + ' LICENSE'),
    notices.replace(/(\n=== [a-f0-9]{64}\n)/, '$1x'),
    notices.slice(0, -10),
  ]) {
    assert.ok(mutation !== notices);
    assert.throws(() => checkNotices(lock, mutation));
  }
  assert.throws(() => checkNotices(lock.replace('registry+', 'git+'), notices));
  assert.throws(() => checkNotices(lock.replace(/checksum = ".+"/, 'checksum = "' + 'a'.repeat(64) + '"'), notices));
});

test('les références de distribution suivent les versions du Dockerfile', () => {
  const dockerfile = read('Dockerfile');
  const document = read('THIRD_PARTY.md');
  const rust = dockerfile.match(/^FROM rust:([0-9.]+)-alpine@/m)[1];
  const caddy = dockerfile.match(/^FROM caddy:([0-9.]+)-alpine@/m)[1];
  assert.ok(document.includes('/rust-lang/rust/blob/' + rust + '/COPYRIGHT'));
  assert.ok(document.includes('/caddyserver/caddy/blob/v' + caddy + '/LICENSE'));
  assert.ok(document.includes('/caddyserver/caddy/blob/v' + caddy + '/go.mod'));
});

test('une archive authentifiée garde chaque octet, y compris les espaces et les CRLF', async () => {
  const {readNotices} = await import('../scripts/licenses.mjs');
  const data = Buffer.from('texte   \r\nligne sans retour final');
  const header = Buffer.alloc(512);
  header.write('exemple-1.0.0/vendor/LICENSE-MIT');
  header.write(data.length.toString(8).padStart(11, '0'), 124);
  header[156] = 48;
  const archive = gzipSync(Buffer.concat([header, data, Buffer.alloc(1536 - data.length)]));
  const files = readNotices(archive, 'exemple-1.0.0', sha(archive));
  assert.equal(files.size, 1);
  assert.equal(files.get('vendor/LICENSE-MIT'), data.toString());
  assert.throws(() => readNotices(archive, 'exemple-1.0.0', '0'.repeat(64)));
  assert.throws(() => readNotices(archive, 'autre-1.0.0', sha(archive)));
  assert.throws(() => readNotices(archive, 'exemple-1.0.0', sha(archive), 'MIT'));
});

test('icônes locales, références amont et visuels synthétiques restent associés', async () => {
  const {checkIcons} = await import('../scripts/licenses.mjs');
  checkIcons(icons);
  for (const mutation of [
    icons.replace(/^.*\/agregarr\.svg.*$/m, ''),
    icons.replace('/agregarr.svg', '/autre.svg'),
    icons.replace('`bookorbit`', '`autre`'),
    icons.replace(/[a-f0-9]{64}/, '0'.repeat(64)),
    icons.replace('a3b1928ca23eb004d33577c7473474aeb0d58bef', '0'.repeat(40)),
  ]) {
    assert.ok(mutation !== icons);
    assert.throws(() => checkIcons(mutation));
  }
});

const sourceName = 'alpine-3.24.4-sources.tar';
const sourceSha = '36b766d8b177c258fb621fe93cf2f6eddfdccdd82ff4adb751f2d0b57b40fdd3';
const extra = ['licenses/alpine-3.24.4-NOTICE.txt','licenses/caddy-go.txt','licenses/rust/rust-runtime.txt'];

test('la commande lancée depuis un lien exécute vraiment le contrôle', t => {
  const temp = mkdtempSync(join(tmpdir(), 'next-licences-'));
  t.after(() => rmSync(temp,{force:true,recursive:true}));
  const script = join(temp,'control.mjs');
  symlinkSync(resolve('scripts/licenses.mjs'),script);
  const check = (...args) => spawnSync(process.execPath,[script,...args],{encoding:'utf8'});
  const refused = check('--check');
  assert.equal(refused.status,1);
  assert.match(refused.stderr,/Commande attendue/);
  const valid = check();
  assert.equal(valid.status,0);
  assert.match(valid.stdout,/paquets Cargo/);
});

test('la construction normalise les droits et n’embarque que les notices', () => {
  const rules = read('.dockerignore').split(/\r?\n/);
  for (const path of extra) assert.ok(rules.includes('!' + path),path);
  assert.ok(!rules.some(r => r.includes('tools/') || /\.(?:py|tar)$/.test(r)));
  const dockerfile = read('Dockerfile');
  const [builder,final] = dockerfile.split(/^FROM caddy:/m);
  const steps = builder.replace(/[ \t]*\\\r?\n[ \t]*/g,' ').split('\n');
  const copy = steps.indexOf('COPY site/ /public/');
  assert.ok(copy >= 0);
  assert.equal(steps[copy+1],
    'RUN find /public -type d -exec chmod 0755 {} + && find /public -type f -exec chmod 0644 {} +');
  assert.deepEqual(final.split('\n').filter(line => line.endsWith(' /site/')),
    ['COPY --from=builder --chown=1000:1000 /public/ /site/']);
  const list = dockerfile.split('\n').filter(line => line.endsWith(' /usr/share/licenses/next-portail/'));
  // Un mode 0644 appliqué aux dossiers créés par BuildKit interdit leur traversée.
  assert.deepEqual(list,['COPY --chmod=u=rwX,go=rX LICENSE ICONS.md THIRD_PARTY.md licenses/cargo.txt ' +
    extra.join(' ') + ' /usr/share/licenses/next-portail/']);
});

test('les versions indépendantes du Portail et de la Sonde suivent chacune leur verrou et leur archive', async () => {
  const {checkDistribution} = await import('../scripts/licenses.mjs');
  const {probeSource, releaseURL} = await import('../scripts/distribution.mjs');
  const manifest = read('sonde/Cargo.toml');
  const version = manifest.match(/^version = "([^"]+)"$/m)[1];
  const next = '99.8.7';
  const files = {
    'sonde/Cargo.toml': manifest.replace('version = "' + version + '"', 'version = "' + next + '"'),
    'sonde/Cargo.lock': read('sonde/Cargo.lock').replace(
      'name = "next-portail-smart"\nversion = "' + version + '"',
      'name = "next-portail-smart"\nversion = "' + next + '"'),
    'THIRD_PARTY.md': read('THIRD_PARTY.md').replace(
      releaseURL(version,probeSource.name), releaseURL(next,probeSource.name)),
  };
  const check = changes => checkDistribution(path => Object.hasOwn(changes,path) ?
    Buffer.from(changes[path]) : readFileSync(path));
  check(files);
  for (const file of Object.keys(files)) {
    assert.throws(() => check({...files,[file]:read(file)}),undefined,file);
  }
});

test('les notices et les sources sont figées pour les deux socles de cette version', async () => {
  const {checkDistribution} = await import('../scripts/licenses.mjs');
  const {source,noticeDigests,releaseURL} = await import('../scripts/distribution.mjs');
  assert.deepEqual(source,{name:sourceName,bytes:82585600,sha256:sourceSha});
  assert.deepEqual(Object.keys(noticeDigests),extra);
  for (const path of extra) assert.equal(sha(readFileSync(path)),noticeDigests[path]);
  const version = read('Cargo.toml').match(/^version = "([^"]+)"$/m)[1];
  assert.match(version,/^\d+\.\d+\.\d+$/);
  assert.ok(lock.includes('name = "next-portal"\nversion = "' + version + '"'));
  assert.equal(releaseURL(version),'https://github.com/mcflykid/next-portail/releases/download/v' + version + '/' + sourceName);
  for (const bad of [null,1,'0','v1.0.0','1.0.0-rc1','0.2.0/..','01.0.2']) assert.throws(() => releaseURL(bad));
  checkDistribution();
  for (const [file,mutate] of [
    ...extra.map(path => [path,bytes => bytes.subarray(0,-1)]),
    ...['tools/sources/sonde/sources.lock.json','tools/sources/sonde/assemble.py','tools/sources/sonde/packages.tsv',
      'licenses/alpine-3.24.4-sonde-NOTICE.txt'].map(path=>[path,b=>b.subarray(0,-1)]),
    ['sonde/Cargo.toml',b=>Buffer.from(b.toString().replace(/^version = ".+"$/m,'version = "99.8.7"'))],
    ['sonde/Cargo.toml',b=>Buffer.from(b.toString().replace('name = "next-portail-smart"','name = "other"'))],
    ['sonde/Cargo.lock',b=>Buffer.from(b.toString().replace(/checksum = ".{64}"/,'checksum = "'+'a'.repeat(64)+'"'))],
    ['sonde/Dockerfile',b=>Buffer.from(b.toString().replace('smartmontools=7.5-r0','smartmontools=7.4-r1'))],
    ['THIRD_PARTY.md',b=>Buffer.from(b.toString().replace('alpine-3.24.4-sonde-sources.tar','inconnu.tar'))],
    ['tools/sources/kit/targets.json',bytes => Buffer.concat([bytes,Buffer.from('\n')])],
    ['licenses/rust/verify-runtime.py',bytes => bytes.subarray(1)],
    ['Dockerfile',b => Buffer.from(b.toString().replace('FROM caddy:', 'FROM caddy:9'))],
    ['Dockerfile',b => Buffer.from(b.toString().replace(/sha256:[a-f0-9]+/, 'sha256:' + '0'.repeat(64)))],
    ['THIRD_PARTY.md',b => Buffer.from(b.toString().replace(sourceSha, '0'.repeat(64)))],
    ['THIRD_PARTY.md',b => Buffer.from(b.toString().replace('82 585 600','10 001'))],
    ['THIRD_PARTY.md',b => Buffer.from(b.toString().replace('Next Portail ' + version,'Next Portail 0.1.0'))],
    ['THIRD_PARTY.md',b => Buffer.from(b.toString().replace('tools/sources/kit/USAGE.md','kit/absent.md'))],
    ['THIRD_PARTY.md',b => Buffer.from(b.toString().replace(releaseURL(version),'https://example.invalid/'))],
    ['Cargo.toml',b => Buffer.from(b.toString().replace(version,'9.0.0'))],
    ['Cargo.toml',b => Buffer.from(b.toString().replace('name = "next-portal"','name = "other"'))],
    ['Cargo.lock',b => Buffer.from(b.toString().replace('name = "next-portal"','name = "other"'))],
  ]) {
    const original = readFileSync(file);
    const changed = mutate(original);
    assert.ok(!original.equals(changed),file);
    assert.throws(() => checkDistribution(path => path === file ? changed : readFileSync(path)),undefined,file);
  }
});
