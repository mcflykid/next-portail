'use strict';
// Varier la configuration de la démonstration isolée sans toucher au premier jeu.
const fs=require('node:fs');
const path=require('node:path');
const assert=require('node:assert/strict');
const [out]=process.argv.slice(2);
assert(out && fs.lstatSync(out).isDirectory());
const read=f=>fs.readFileSync(path.join(out,f),'utf8');
assert.equal(read('managed/.next-portal-rust'),'isolated');
const yaml=read('appdata/config.yaml');
assert.match(yaml,/^  - id: clock$/m);
assert.match(yaml,/^  - id: plex$/m);
assert.match(yaml,/^    lien: https:\/\/plex\.example\.invalid\/$/m);
assert.match(yaml,/^raccourcis: \[\]$/m);
assert.doesNotMatch(yaml,/^\s*- (?:\{)?id: alerts/m);
const example=yaml.split('\n').find(line=>line.startsWith('#   - {id: alerts,'));
assert(example);
const dir=path.join(out,'appdata-alerts');
fs.mkdirSync(dir,{mode:0o700});
fs.writeFileSync(path.join(dir,'config.yaml'),
  yaml.replace(/^raccourcis:/m,example.slice(2)+'\nraccourcis:'),{mode:0o600,flag:'wx'});
