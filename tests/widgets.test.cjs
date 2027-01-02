const {test} = require('node:test');
const assert = require('node:assert/strict');

const maintenance = {running: 9, unhealthy: 1, total: 10};
function dockhandRows(widget, data) {
  const rows = [];
  widget.detailView({
    x: data.maintenance, data,
    highlight(title, info, percent) {
      rows.push({title, info, percent});
      return {style: {setProperty() {}}};
    }
  });
  return rows;
}

test('F09 les mises à jour Dockhand restent indépendantes du total du relais', async () => {
  const widget = await import('../site/modules/dockhand/widget.js');
  for (const docker_updates of [7, 17]) {
    const [containers, updates] = dockhandRows(widget, {maintenance, docker_updates});
    assert.match(containers.title, /8 sur 10/);
    assert.equal(containers.percent, 80);
    assert.match(updates.title, new RegExp('^' + docker_updates + ' mises à jour'));
    assert.doesNotMatch(updates.title, /sur|%/);
    assert.ok(updates.percent == null);
  }
  const [inventory, current] = dockhandRows(widget, {docker_updates: 1});
  assert.match(inventory.title, /indisponible/i);
  assert.match(current.title, /^1 mise à jour/);
  assert.ok(current.percent == null);
});

test('Dockhand distingue conteneurs lancés sans erreur signalée et santé vérifiée', async () => {
  const widget = await import('../site/modules/dockhand/widget.js');
  for (const [running, unhealthy, active] of [[10, 0, 10], [9, 1, 8], [0, 0, 0]]) {
    const [containers] = dockhandRows(widget, {maintenance:{total:10, running, unhealthy}});
    assert.equal(containers.title, active + ' sur 10 en cours sans erreur signalée');
    assert.equal(containers.percent, active * 10);
  }
  const [old] = dockhandRows(widget, {maintenance, stale:{maintenance:100}});
  assert.match(old.info, /Relevé ancien/);
});

test('Dockhand écarte les sources invalides ou anciennes indépendamment', async () => {
  const widget = await import('../site/modules/dockhand/widget.js');
  for (const x of [{...maintenance, running:null}, {...maintenance, running:'9'}, {...maintenance, running:11},
      {...maintenance, unhealthy:-1}, {...maintenance, unhealthy:undefined}]) {
    assert.ok(dockhandRows(widget, {maintenance:x})[0].percent == null);
  }
  for (const data of [{docker_updates: -1}, {docker_updates: '1'}, {docker_updates: 1.1},
      {docker_updates: Number.MAX_SAFE_INTEGER+1}, {docker_updates: 1, stale:{docker_updates:0}}]) {
    const [containers, updates] = dockhandRows(widget, {maintenance, ...data});
    assert.equal(containers.percent, 80);
    assert.match(updates.title, /indisponible|ancien/i);
  }
  const [, updates] = dockhandRows(widget, {maintenance, docker_updates: 2, stale:{maintenance:100}});
  assert.match(updates.title, /^2 mises à jour/);
});

test('Dockhand date son propre relevé, indépendamment du relais', async t => {
  const widget = await import('../site/modules/dockhand/widget.js');
  globalThis.document = {documentElement:{dataset:{zone:'UTC'}}};
  t.after(()=>{delete globalThis.document});
  const [, updates] = dockhandRows(widget, {maintenance, docker_updates:0,
    observed:{maintenance:7200, docker_updates:3660}});
  assert.match(updates.info, /Dockhand.*01:01/);
  assert.doesNotMatch(updates.title, /indisponible/i);
  assert.ok(updates.percent == null);
});

function tunnelRows(widget, data) {
  const texts = [];
  widget.detailView({
    data, x:data.vpn, rate:String, format:String, line:(...args)=>texts.push(...args),
    element(parent, tag, value) {
      if(value) texts.push(value);
      return {style:{setProperty() {}}};
    },
  });
  return texts;
}

test('AirVPN ne déduit jamais la santé du tunnel de la seule session du compte', async () => {
  const widget = await import('../site/modules/airvpn/widget.js');
  for (const [vpn, expected, stale] of [
    [undefined, 'Indisponible'], ['absent', 'Absent'], ['unknown', 'Inconnu'], ['unexpected', 'Inconnu'],
    ['healthy', 'Inconnu', {vpn:0}], ['starting', 'Démarrage'],
    ['unhealthy', 'Erreur'], ['stopped', 'Arrêté'], ['healthy', 'Actif'],
    ['absent', 'Inconnu', {vpn:100}], ['stopped', 'Inconnu', {vpn:100}],
  ]) {
    const data = {vpn, stale, timestamp:120, location:{country:'France'},
      airvpn:{matched:true, since:60, days:5, download:2, upload:1, received:20, sent:10}};
    let aria;
    widget.iconView({data, link:{setAttribute(name, value) {if(name==='aria-label') aria=value}}});
    assert.equal(aria.split(' · ').at(-1), expected);
    const texts = tunnelRows(widget, data);
    assert.ok(texts.includes(expected));
    assert.equal(texts.includes('Sortie'), expected === 'Actif');
    assert.equal(texts.includes('Trafic de la session'), expected === 'Actif');
    assert.ok(texts.includes('Abonnement'));
  }
});

test('AirVPN conserve les petits compteurs de trafic dans leurs unités décimales', async () => {
  const widget = await import('../site/modules/airvpn/widget.js');
  const data = {vpn:'healthy', timestamp:120, airvpn:{matched:true, since:60, received:1, sent:1024}};
  assert.ok(tunnelRows(widget,data).includes('↓ 1 o · ↑ 1,02 ko'));
  Object.assign(data.airvpn,{received:0,sent:2e9});
  assert.ok(tunnelRows(widget,data).includes('↓ 0 Mo · ↑ 2 Go'));
});

test('AirVPN rattache le trafic à une session déjà ouverte au relevé du compte', async () => {
  const widget=await import('../site/modules/airvpn/widget.js');
  const data={vpn:'healthy',timestamp:150,observed:{airvpn:100},
    airvpn:{matched:true,days:2,since:100,received:1,sent:2,download:0,upload:0}};
  assert.ok(tunnelRows(widget,data).includes('Trafic de la session'));
  for(const since of [101,151,-1,null,undefined]){
    data.airvpn.since=since;
    const values=tunnelRows(widget,data);
    assert.ok(values.includes('Actif') && values.includes('2 j restants'));
    assert.equal(values[values.indexOf('Débit actuel')+1],'Indisponible');
    assert.ok(!values.includes('Trafic de la session'));
    assert.ok(!values.some(v=>v?.startsWith('Session depuis')));
  }
});

test('AirVPN ne fabrique ni trafic, ni débit, ni échéance en cas de compte incomplet', async () => {
  const widget = await import('../site/modules/airvpn/widget.js');
  const data = {vpn:'healthy', timestamp:120, airvpn:{matched:true, since:60, download:-1, upload:0}};
  const texts = tunnelRows(widget, data);
  assert.equal(texts[texts.indexOf('Débit actuel')+1], 'Indisponible');
  assert.equal(texts[texts.indexOf('Abonnement')+1], 'Indisponible');
  assert.ok(!texts.includes('Trafic de la session'));
  const stale = tunnelRows(widget, {...data, stale:{airvpn:0}});
  assert.ok(stale.includes('Relevé ancien'));
  assert.ok(!stale.some(t=>t.includes('Session depuis')));
});

test('Stockage distingue les mesures du conteneur, du portail et de l’hôte', async () => {
  const {storageVolumes} = await import('../site/modules/storage/widget.js');
  const volume = {percent:50, total:10, used:5, free:5};
  const home = {percent:60, total:10, used:6, free:4};
  const data = {percent:70, total:10, used:7, free:3};
  const distinct = storageVolumes({root:volume, home, data, shared:false});
  assert.deepEqual(distinct, [
    ['Conteneur',volume,'Racine du conteneur','local_free'],
    ['Portail',home,'Données du portail','portal_free'],
    ['Hôte',data,'Volume de l’hôte','host_free']
  ]);
  const common = storageVolumes({root:volume, home:null, shared:true, data});
  assert.deepEqual(common, [
    ['Local',volume,'Conteneur et portail · volume commun','local_free'],
    distinct[2]
  ]);
});

test('Stockage laisse une mesure absente ou incohérente indisponible', async () => {
  const {storageVolumes} = await import('../site/modules/storage/widget.js');
  for(const data of [null, {percent:20}, {percent:'20',total:10,used:2,free:8},
      {percent:120,total:10,used:12,free:-2}, {percent:80,total:10,used:8,free:6}]) {
    assert.ok(storageVolumes({data})[2][1] == null);
  }
});
