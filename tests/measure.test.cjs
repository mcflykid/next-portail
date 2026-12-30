const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const {test} = require('node:test');
const {prepare, quantile, cls, differences, summarize} = require('./measure.cjs');

function sandbox(t) {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'next-portal-measure-'));
  t.after(() => fs.rmSync(tmp, {recursive:true, force:true}));
  const demo = (name, value, mode = 'isolated') => {
    const root = path.join(tmp, name);
    fs.mkdirSync(root);
    fs.writeFileSync(path.join(root, '.next-portal-rust'), mode);
    fs.writeFileSync(path.join(root, 'cadrans.json'), JSON.stringify({timestamp:value}));
    fs.writeFileSync(path.join(root, 'index.html'), name);
    return root;
  };
  return {tmp, demo};
}

test('refuse une installation connectée et les sorties internes ou existantes', t => {
  const {tmp, demo} = sandbox(t);
  const root = demo('site', 100);
  const out = path.join(tmp, 'mesures');
  assert.throws(() => prepare(demo('live', 200, 'network'), out), /isolated/);
  assert(!fs.existsSync(out));
  assert.throws(() => prepare(root, path.join(root, 'result')), /extérieur/);
  assert.throws(() => prepare(root, path.join(__dirname, 'result')), /extérieur/);
  fs.mkdirSync(out);
  assert.throws(() => prepare(root, out), /EEXIST/);
});

test('rejoue les mêmes données avec le nouveau site et refuse les autres origines', t => {
  const {tmp, demo} = sandbox(t);
  const previous = path.join(tmp, 'avant');
  const before = prepare(demo('original', 100), previous);
  assert.equal(fs.statSync(previous).mode & 0o777, 0o700);
  const report = path.join(previous, 'report.json');
  fs.writeFileSync(report, JSON.stringify({fixtures:before.fixtures}));
  const current = demo('modifié', 200);
  fs.symlinkSync(report, path.join(current, 'link.js'));
  const after = prepare(current, path.join(tmp, 'après'), report);
  assert.equal(after.fixtures.timestamp, 100);
  assert.equal(fs.readFileSync(after.resolve('https://mock.test/'), 'utf8'), 'modifié');
  assert.equal(JSON.parse(fs.readFileSync(after.resolve('https://mock.test/cadrans.json?v=2'))).timestamp, 100);
  for (const url of ['https://exemple.invalid/', 'http://mock.test/', 'https://mock.test/link.js',
    'https://mock.test/.next-portal-rust', 'https://mock.test/%2e%2e%2favant/report.json']) {
    assert.equal(after.resolve(url), undefined);
  }
  fs.writeFileSync(path.join(previous, 'fixtures', 'cadrans.json'), '{"timestamp":300}');
  assert.throws(() => prepare(current, path.join(tmp, 'falsifié'), report), /modifiées/);
});

test('les métriques manquantes ne deviennent ni zéro, ni une amélioration', () => {
  assert.equal(quantile([], .95), null);
  assert.equal(quantile([9, 0, 7, 5, null, 2], .5), 5);
  assert.equal(quantile([9, 0, 7, 5, null, 2], .95), 9);
  assert.deepEqual(differences({readyMs:5, cpuMs:null}, {readyMs:9, cpuMs:1, cls:0}),
    {readyMs:4, cpuMs:null, cls:null});
});

test('le CLS retient la pire session hors interactions et coupe après cinq secondes', () => {
  const shifts = [0, 900, 1800, 2700, 3600, 4500, 5400, 7500].map(startTime => ({startTime, value:.125}));
  shifts.push({startTime:7600, value:2, hadRecentInput:true});
  assert.equal(cls(shifts), .75);
  assert.equal(cls([]), 0);
  assert.equal(cls(null), null);
});

test('une fermeture par le fond et un clic tardif ne valident pas la croix en mouvement', () => {
  const normal = {phase:'first', contentMs:42, frames:[15, 17], closeHit:true, closed:true, focusReturned:true};
  const rapid = {...normal, phase:'early', contentMs:2, moving:true};
  const result = summarize({
    samples:[normal, {...rapid, closeHit:false}, {...rapid, moving:false}, {...rapid, closed:false}],
    requests:[], metrics:{}, errors:[]
  });
  assert.equal(result.firstContentP50Ms, 42);
  assert.equal(result.earlyMisses, 2);
  assert.equal(result.earlyLate, 1);
  assert.equal(result.reopenContentP50Ms, null);
  assert.equal(result.cpuThreadMs, null);
});

test('distingue la fermeture effective du clic perdu et du scénario non exercé', () => {
  const {assessHold} = require('./early-close.cjs');
  const result = {pressed:true, clicked:true, released:true, received:true, closed:true, focusReturned:true};
  assert.deepEqual(assessHold(result), []);
  assert(assessHold({...result, received:false}).length);
  assert(assessHold({...result, pressed:false}).length);
  assert(assessHold({...result, closed:false}).length);
  assert(assessHold({...result, clicked:false, released:false}).length);
});
