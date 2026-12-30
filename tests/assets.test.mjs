import assert from 'node:assert/strict';
import test from 'node:test';
import {spawnSync} from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import os from 'node:os';
import {fileURLToPath} from 'node:url';

const check = fileURLToPath(new URL('../scripts/check-assets.mjs', import.meta.url));

function inventory(t) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'next-assets-'));
  t.after(() => fs.rmSync(root, {force:true, recursive:true}));
  for (const dir of ['src', 'site']) fs.cpSync(dir,path.join(root,dir),{recursive:true});
  for (const file of fs.readFileSync('.dockerignore','utf8').split('\n')) {
    if (!file.startsWith('!') || /^!(site|src)\//.test(file)) continue;
    const target = path.join(root, file.slice(1));
    fs.mkdirSync(path.dirname(target), {recursive:true});
    fs.copyFileSync(file.slice(1),target);
  }
  fs.copyFileSync('.dockerignore',path.join(root,'.dockerignore'));
  const checkInventory = () => spawnSync(process.execPath, [check], {cwd:root, encoding:'utf8'});
  const before = checkInventory();
  assert.equal(before.status,0,before.stderr);
  return {root, checkInventory};
}

test('F10, le même nom avec une casse différente est refusé même sur macOS', t => {
  const {root,checkInventory} = inventory(t);
  const manifest = path.join(root,'site/modules/plex/module.json');
  const spec = JSON.parse(fs.readFileSync(manifest,'utf8'));
  spec.icon = 'Plex.svg';
  fs.writeFileSync(manifest, JSON.stringify(spec));
  assert.notEqual(checkInventory().status,0);
});

test('la liste Docker exclut les données privées et contient chaque source requise', t => {
  const {root,checkInventory} = inventory(t);
  const override = path.join(root,'Dockerfile.dockerignore');
  fs.writeFileSync(override, '!appdata/config.yaml\n');
  assert.notEqual(checkInventory().status,0,'ne pas remplacer le contexte approuvé');
  fs.unlinkSync(override);
  const file = path.join(root,'.dockerignore');
  const previous = fs.readFileSync(file,'utf8');
  for (const extra of ['!.env','!**','!src/**','!site/../config.yaml','!appdata/config.yaml']) {
    fs.writeFileSync(file, previous + '\n' + extra + '\n');
    assert.notEqual(checkInventory().status,0,extra);
  }
  fs.writeFileSync(file, previous.replace('!site/portal/core.js',''));
  assert.notEqual(checkInventory().status,0);
  fs.writeFileSync(file,previous);
  fs.symlinkSync('main.rs', path.join(root,'src/other.rs'));
  assert.notEqual(checkInventory().status,0);
});
