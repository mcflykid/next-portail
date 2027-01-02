import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';

const routes = readFileSync('Caddyfile', 'utf8').match(/^\s*path_regexp public (\S+)$/m);
assert.ok(routes);
const publicFile = new RegExp(routes[1]);
const code = readFileSync('src/engine.rs', 'utf8').match(/const CORE_FILES:[^=]*= &\[([\s\S]*?)\];/);
assert.ok(code);
const core = [...code[1].matchAll(/"([^"]+)"/g)].map(m => m[1]);
const rules = readFileSync('.dockerignore','utf8').split(/\r?\n/);
const grid = [
  'accueil.js', 'backdrop.css', 'backdrop.js', 'cadrans.js', 'circuit.js', 'core.js',
  'grid.css', 'grid.js', 'grille.js', 'identite.js', 'lumiere.js', 'modules.js', 'natifs.js', 'onde.js',
  'placement.js', 'preferences.js', 'radial.js', 'reglages.css', 'reglages.js',
  'relief-bleu.png', 'relief-jaune.png', 'relief-rouge.png', 'relief-vert.png',
  'roue.svg', 'synthese.js', 'verticale.js',
].map(name => 'portal/' + name);
grid.push('index.html');

test('la ruche est distribuée une seule fois par le moteur, le contexte et la route publique', () => {
  for (const name of grid) {
    assert.equal(core.filter(s => s === name).length, 1, 'moteur ' + name);
    assert.equal(rules.filter(s => s === '!site/' + name).length, 1, 'contexte ' + name);
    assert.ok(publicFile.test('/' + name), 'route ' + name);
  }
  assert.equal(new Set(core).size, core.length);
  for (const file of core) assert.ok(publicFile.test('/' + file), file);
});

test('la liste statique reste fermée aux chemins privés et aux ressources étrangères', () => {
  for (const name of [
    '.env', 'config.yaml', 'appdata/config.yaml', 'appdata/logo.webp', 'logo.png', 'logo.next', 'portal/lumiere.js.map', 'portal/relief-noir.png', 'portal/relief-vert.jpg', 'portal/reglages.yaml', 'portal/aide.svg',
    'portal/roue.svg.bak', 'portal/reglages.js.map', 'themes/prive/theme.yaml',
    'monitoring','monitoring/app.js','monitoring/app.css','monitoring/inter.woff2','api/monitoring/cpu/busy/1h',
    'api/positions', 'api/reglages', 'api/reglages/login', 'api/reglages/logout', 'decors/espace/01.webp',
  ]) {
    assert.equal(publicFile.test('/' + name), false, name);
    assert.ok(!core.includes(name));
    assert.ok(!rules.includes('!site/' + name));
  }
  assert.ok(!rules.includes('!.env') && !rules.includes('!config.yaml'));
});

test('les 74 originaux entrent dans le contexte sans route publique ni copie dans le cœur', () => {
  const expected=[];
  for (const id of ['espace','nature']) {
    const files=['theme.yaml',...Array.from({length:36},(_,i)=>String(i+1).padStart(2,'0')+'.webp')];
    for (const file of files) {
      const path='themes/'+id+'/'+file;
      expected.push('!site/'+path);
      assert.equal(publicFile.test('/'+path),false,path);
      assert.ok(!core.includes(path),path);
    }
  }
  assert.deepEqual(rules.filter(v=>v.startsWith('!site/themes/')).sort(),expected.sort());
});

test('le frontal limite les routes dynamiques au canal local et aux méthodes prévues',()=>{
  const text=readFileSync('Caddyfile','utf8');
  const expected=[
    ['readGrid','GET HEAD','/api/positions /decors/*'],
    ['readMonitoring','GET','/monitoring /monitoring/app.js /monitoring/app.css /monitoring/inter.woff2 /api/monitoring/*'],
    ['readSettings','GET','/api/reglages /api/alertes'],
    ['writeSettings','PATCH','/api/reglages /api/alertes'],
    ['session','POST','/api/reglages/login /api/reglages/logout']
  ];
  const rules=[...text.matchAll(/^\s*reverse_proxy\s+(\S+)\s+(\S+)\s*$/gm)];
  assert.deepEqual(rules.map(m=>m.slice(1)),expected.map(([name])=>['@'+name,'unix//tmp/next-portail.sock']));
  for(const [name,methods,paths] of expected){
    const block=text.split('@'+name+' {')[1]?.split('}')[0]?.trim().replace(/\s+/g,' ');
    assert.equal(block,'method '+methods+' path '+paths);
  }
  assert.ok(text.lastIndexOf('reverse_proxy')<text.indexOf('respond @denied 405'));
  assert.ok(text.indexOf('respond @denied 405')<text.indexOf('file_server @portal'));
  assert.match(text,/Cache-Control "no-store"/);
  assert.doesNotMatch(text,/root \* \/(?:appdata|site)/);
});
