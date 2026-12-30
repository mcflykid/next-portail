import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {readFileSync} from 'node:fs';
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
