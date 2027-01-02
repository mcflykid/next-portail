import {test} from 'node:test';
import assert from 'node:assert/strict';
import {complication} from '../site/portal/complications.js';

// 00 h 15 à Paris, juste après la journée de 23 heures.
const now = Date.parse('2026-03-29T22:15:00Z');
const timestamp = now / 1000;
const fresh = {state:'fresh', lastSuccess:timestamp};
const unknown = {text:'Inconnu', tone:'unknown'};
const check = {text:'À vérifier', tone:'warning'};
const healthy = {text:'Sain', tone:'good'};
const error = {text:'Erreur', tone:'error'};
const normal = text => ({text, tone:'normal'});
const read = (id, fields, zone) => complication(id, {timestamp, ...fields}, now, zone);

test('Un lien, une autre intégration ou une collecte réussie ne prouvent pas la santé du service', () => {
  for (const id of ['github', 'airvpn', 'tautulli', 'c411-site', 'freetv', 'agregarr', 'beszel',
    'homebridge', 'posterizarr', 'prowlarr', 'cloudflare', 'freshrss', 'dsm', 'raccourci',
    'clock', 'weather', 'c411', 'constructor', '__proto__']) {
    assert.equal(read(id, {
      status:{[id]:fresh}, observed:{[id]:timestamp}, system:{cpu:18},
      dsm:{uptime:20, cpu:5, ram:20, latency:2}, maintenance:{total:1, running:1, unhealthy:0},
      docker_updates:4, vpn:'healthy', unread:5
    }), null, id);
  }
});

test('Plex compte seulement les lectures actives vérifiables sans titre ni compteur nul', () => {
  const active = {paused:false, playing:true, buffering:false, title:'ne-pas-afficher'};
  const data = {observed:{plex:timestamp}, plex:[active, {playing:false, paused:true}, {playing:false, paused:false, buffering:true}]};
  assert.deepEqual(read('plex', data), normal('1 lecture'));
  assert.deepEqual(read('plex', {...data, plex:[active, active]}), normal('2 lectures'));
  for (const plex of [[], null, [{paused:true}], [{}], [null], [{paused:'false'}], [{paused:false}],
    [{playing:true, paused:true}], [{playing:true, buffering:true}], [{playing:'true', paused:false}]]) {
    assert.equal(read('plex', {...data, plex}), null);
  }
  assert.equal(read('plex', {...data, observed:{plex:timestamp-70}}), null);
  assert.deepEqual(complication('plex', {...data,timestamp,observed:{plex:timestamp-70}},
    now,'Europe/Paris',120), normal('1 lecture'));
  for (const extra of [{stale:{plex:timestamp}}, {offline:true}, {observed:{}}, {status:{plex:{state:'partial'}}}]) {
    assert.equal(read('plex', {...data, ...extra}), null);
  }
});

test('Demandes et sorties ont des compteurs distincts, y compris à zéro et au changement de jour', () => {
  const data = {observed:{requests:timestamp, releases:timestamp}, requests:{count:1}, releases:{count:3}};
  assert.deepEqual(read('seerr', data), normal('1 demande'));
  assert.deepEqual(read('releases', data), normal('3 sorties'));
  for(const n of [1,2]) {
    const suffix=n===1?'':'s';
    assert.deepEqual(read('seerr', {...data,requests:{count:n}}), normal(n+' demande'+suffix));
    assert.deepEqual(read('releases', {...data,releases:{count:n}}), normal(n+' sortie'+suffix));
  }
  assert.deepEqual(read('releases', {...data, releases:{count:0}}), normal('Aucune sortie'));
  assert.deepEqual(read('seerr', {...data, requests:{count:0}}), normal('0 demande'));
  assert.deepEqual(read('releases', {...data, observed:{releases:timestamp-1000}}), check);
  for (const count of [NaN, -1, 0.1, '1', null, 2 ** 53]) {
    assert.deepEqual(read('seerr', {...data, requests:{count}}), unknown);
  }
});

test('Une source commune ne prête ni ses mesures ni sa fraîcheur au cadran voisin', () => {
  const data = {observed:{system:timestamp}, system:{cpu:8, temp:41, ram:38, total:16, free:10}};
  assert.deepEqual(read('cpu', data), normal('8 % · 41 °C'));
  assert.deepEqual(read('ram', data), normal('10 / 16 Go libres'));
  const memory=(free,total)=>read('ram',{...data,system:{free,total}});
  assert.deepEqual(memory(4.23,7.88),normal('4,2 / 7,9 Go libres'));
  assert.deepEqual(memory(0,32),normal('0 / 32 Go libres'));
  assert.deepEqual(memory(.03,7.5),normal('< 0,1 / 7,5 Go libres'));
  assert.deepEqual(memory(22.5,31.2),normal('22,5 / 31,2 Go libres'));
  assert.deepEqual(read('cpu', {...data, system:{cpu:0}}), normal('0 %'));
  assert.deepEqual(read('ram', {...data, system:{ram:25}}), normal('75 % libres'));
  assert.deepEqual(read('cpu', {...data, system:{temp:41, ram:20}}), unknown);
  assert.deepEqual(read('ram', {...data, system:{total:12, free:18}}), unknown);
  assert.deepEqual(read('ram', {...data, status:{ram:{state:'waiting'}, cpu:fresh}}), unknown);
  assert.deepEqual(read('cpu', {...data, status:{ram:{state:'partial'}, cpu:fresh}}), normal('8 % · 41 °C'));
});

test('Un instantané ancien ou incomplet ne suffit jamais à annoncer une panne', () => {
  const data = {observed:{raid:timestamp}, raid:'offline'};
  for (const state of ['partial', 'stale', 'unavailable']) {
    assert.deepEqual(read('raid', {...data, status:{raid:{state}}}), check);
  }
  for (const extra of [{offline:true}, {stale:{raid:timestamp}}, {expiredSamples:new Set(['raid'])},
    {observed:{raid:timestamp-3600}}, {timestamp:timestamp-90, observed:{raid:timestamp-90}}]) {
    assert.deepEqual(read('raid', {...data, ...extra}), check);
  }
  for (const extra of [{observed:{}}, {observed:{raid:timestamp+1}}, {timestamp:timestamp+10},
    {status:{raid:{state:'unconfigured'}}}]) {
    assert.deepEqual(read('raid', {...data, ...extra}), unknown);
  }
});

test('L’échéance de la Sonde vaut aussi pour les deux cadrans de charge',()=>{
  const data={observed:{system:timestamp-15},system:{cpu:20,ram:45,until:timestamp}};
  for(const id of ['cpu','ram'])assert.deepEqual(read(id,data),unknown);
});

test('Santé RAID et état SMART doivent concorder', () => {
  const data = {observed:{raid:timestamp}, raid:'healthy', disks:[{state:'sync', ok:true}]};
  assert.deepEqual(read('raid', data), healthy);
  assert.deepEqual(read('raid', {...data, disks:[{state:'sync', ok:false}]}), error);
  assert.deepEqual(read('raid', {...data, disks:[{state:'sync'}]}), check);
  assert.deepEqual(read('raid', {...data, disks:[]}), check);
  for (const raid of ['offline', 'degraded']) assert.deepEqual(read('raid', {...data, raid}), error);
  for (const raid of ['warning', 'busy']) assert.deepEqual(read('raid', {...data, raid}), check);
  assert.deepEqual(read('raid', {...data, raid:'unknown'}), unknown);
  const probe={observed:data.observed,raid:'healthy',raidUntil:timestamp,raidSmart:true};
  assert.deepEqual(read('raid',probe),unknown);
  assert.deepEqual(read('raid',{...probe,raidSmart:false}),error);
  assert.deepEqual(read('raid',{...probe,raidSmart:false,raidSmartUntil:timestamp}),unknown);
});

test('Dockhand sépare mises à jour et inventaire Docker, même si leurs périmètres diffèrent', () => {
  const data = {observed:{docker_updates:timestamp, maintenance:timestamp}, docker_updates:0,
    maintenance:{total:2, running:2, unhealthy:0}, status:{dockhand:fresh}};
  assert.deepEqual(read('dockhand', data), {text:'0 MAJ', tone:'good'});
  assert.deepEqual(read('dockhand', {...data, maintenance:{total:2, running:2, unhealthy:1}}),
    {text:'Problème', tone:'warning'});
  assert.deepEqual(read('dockhand', {...data, docker_updates:12}), {text:'12 MAJ', tone:'warning'});
  assert.deepEqual(read('dockhand', {...data, docker_updates:3, stale:{maintenance:timestamp},
    status:{dockhand:{state:'partial'}}}), {text:'3 MAJ', tone:'warning'});
  assert.deepEqual(read('dockhand', {...data, docker_updates:12, stale:{docker_updates:timestamp}}), check);
  assert.deepEqual(read('dockhand', {...data, maintenance:{total:2, running:1, unhealthy:0}}),
    {text:'Problème', tone:'warning'});
  for (const extra of [{docker_updates:null}, {maintenance:{total:0, running:0, unhealthy:0}},
    {maintenance:null}, {status:{dockhand:{state:'partial'}}}, {stale:{maintenance:timestamp}}]) {
    assert.notEqual(read('dockhand', {...data, ...extra})?.tone, 'good');
  }
});

test('Stockage identifie le volume le plus rempli sans addition ni doublon des montages', () => {
  const volume = percent => ({used:percent, free:100-percent, total:100, percent});
  const storage = {root:volume(45), home:volume(90), data:volume(67)};
  const data = {observed:{storage:timestamp}, storage};
  assert.deepEqual(read('storage', data), normal('Portail 90 %'));
  assert.deepEqual(read('storage', {...data, storage:{...storage, shared:true}}), normal('Hôte 67 %'));
  assert.deepEqual(read('storage', {...data, storage:{root:{...volume(30), free:80}}}), unknown);
});

test('Freebox affiche sa durée effective et ne déduit aucune durée du débit', () => {
  const box = freebox => read('freebox-delta', {observed:{freebox:timestamp}, freebox});
  assert.deepEqual(box({online:true, uptime:200000}), normal('2 j 7 h'));
  assert.deepEqual(box({online:true, uptime:180}), normal('3 min'));
  assert.deepEqual(box({online:true, uptime:0}), normal('< 1 min'));
  assert.deepEqual(box({uptime:180}), normal('3 min'));
  assert.deepEqual(box({online:false, uptime:180}), normal('3 min'),'une ancienne clé ne remplace pas la durée');
  assert.deepEqual(box({missed:2}), unknown);
  assert.deepEqual(box({down:3000}), unknown);
});

function energy(end, last = 7098) {
  return {observed:{myelectricaldata:timestamp}, myelectricaldata:{end, days:[900, 0, 0, 0, 0, 0, last]}};
}

test('MyElectricalData garde son logo sans transférer de consommation sur la grille', () => {
  const reading=energy('2026-03-29');
  for(const sample of [reading,energy('2026-03-28',4),energy('2026-03-28',0),energy('2025-12-31'),
    {...reading,observed:{myelectricaldata:timestamp-1000}}, {...reading,offline:true},
    ...['2026-03-30','2026-04-01','2026-02-29','libellé'].map(end=>energy(end)),energy('2026-03-29',-1)]) {
    for(const zone of ['Europe/Paris','America/New_York','zone-inconnue']) {
      assert.equal(read('myelectricaldata',sample,zone),null);
    }
  }
  assert.equal(reading.myelectricaldata.days.at(-1),7098,'La fenêtre conserve les relevés');
});

test('Le changement d’heure ne réintroduit pas de chiffre sur le logo', () => {
  const end = Date.parse('2026-10-25T22:30:00Z');
  const data = {...energy('2026-10-24', 2800), timestamp:end/1000, observed:{myelectricaldata:end/1000}};
  assert.equal(complication('myelectricaldata', data, end), null);
});

test('Les ajouts Plex exigent le groupe et le jour exacts sans inférer la santé d’une application', () => {
  const group = {at:timestamp, stale:false, expired:false};
  const data = {additions:{day:'2026-03-30', counts:{Films:2, Séries:1, Albums:0}},
    galleryStatus:{Films:group, Séries:group, Albums:group}, status:{radarr:fresh, sonarr:fresh, deemix:fresh}};
  assert.deepEqual(read('radarr', data), normal('2 ajouts'));
  assert.deepEqual(read('sonarr', data), normal('1 ajout'));
  assert.equal(read('deemix', data), null);
  assert.equal(read('radarr', {...data, galleryStatus:{Séries:group}}), null);
  assert.equal(read('radarr', data, 'America/New_York'), null);
  assert.equal(read('sonarr', {...data, additions:{...data.additions, counts:{Séries:0}}}), null);
  const partial = {...data, additions:{...data.additions, limitedGroups:['Séries']}};
  assert.deepEqual(read('sonarr', partial), check);
  assert.deepEqual(read('radarr', partial), normal('2 ajouts'));
  assert.deepEqual(read('radarr', {...data, galleryStatus:{Films:{...group, stale:true}}}), check);
});

test('BookOrbit évalue uniquement ses rubriques autorisées, chacune avec sa propre preuve', () => {
  const group = {at:timestamp, stale:false, expired:false};
  const data = {additions:{day:'2026-03-30', counts:{BD:0}},
    galleryStatus:{BD:group, Films:{...group, stale:true}}, status:{bookorbit:fresh}};
  assert.deepEqual(read('bookorbit', data), healthy);
  assert.deepEqual(read('bookorbit', {...data, galleryStatus:{BD:group, Manga:{...group, expired:true}}}), check);
  assert.deepEqual(read('bookorbit', {...data, status:{bookorbit:{state:'partial'}}}), check);
  assert.notEqual(read('bookorbit', {...data, galleryStatus:{Films:group, Audio:group}})?.tone, 'good');
  assert.notEqual(read('bookorbit', {...data, status:{bookorbit:{state:'fresh', lastSuccess:null}}})?.tone, 'good');
  assert.notEqual(read('bookorbit', {...data, galleryStatus:{BD:{...group, at:timestamp-10}}})?.tone, 'good');
});

test('Alertes exige le bilan courant, ses constats et sa propre échéance', () => {
  const fact = {module:'cpu', level:'ok', at:timestamp};
  const report = {updatedAt:timestamp, validUntil:timestamp+60, level:'ok', incidents:[], verified:[], resources:[fact]};
  const state = alerts => read('alerts', {status:{cpu:fresh}, alerts});
  assert.deepEqual(state(report), healthy);
  assert.deepEqual(state({...report, level:'critical', incidents:[{...fact,level:'critical'}]}), error);
  assert.deepEqual(state({...report, level:'warning', incidents:[{...fact,level:'warning'}]}),
    {text:'Problème', tone:'warning'});
  assert.deepEqual(state({...report, resources:[]}), unknown);
  assert.deepEqual(state({...report, updatedAt:timestamp-1}), unknown);
  assert.deepEqual(state({...report, validUntil:timestamp}), check);
  assert.deepEqual(state({...report, level:'critical'}), unknown);
  assert.deepEqual(state({...report, resources:[{...fact, at:timestamp-2000}]}), unknown);
  assert.deepEqual(state({...report, resources:[fact, {...fact,module:'inconnu'}]}), unknown);
});

test('Sans premier relevé les mesures restent inconnues et les liens gardent leur logo', () => {
  for(const id of ['cpu','ram','raid','freebox-delta','releases','seerr','dockhand']) {
    assert.deepEqual(complication(id,{},now),unknown);
  }
  for(const id of ['github','plex','myelectricaldata','airvpn','c411-site','freetv','tautulli','clock']) {
    assert.equal(complication(id,{},now),null);
  }
});

test('Un document incomplet ne doit ni lever une exception ni altérer les autres mesures', () => {
  const data = Object.freeze({timestamp, observed:Object.freeze({system:timestamp}),
    system:Object.freeze({cpu:8}), expiredSamples:{}, galleryStatus:{BD:{at:timestamp}},
    additions:{day:'2026-03-30', counts:{BD:2}, limitedGroups:{}}});
  assert.equal(complication('cpu', data, now).text, '8 %');
  assert.notEqual(complication('bookorbit', data, now)?.tone, 'good');
});

test('Le bilan SMART seul conserve les alarmes du RAID sans exposer de disque',()=>{
  const base={observed:{raid:timestamp},raid:'healthy',status:{raid:fresh}};
  assert.deepEqual(read('raid',{...base,raidSmart:true}),healthy);
  assert.deepEqual(read('raid',{...base,raidSmart:false}),error);
  assert.deepEqual(read('raid',{...base,raidSmart:null}),check);
  const partial={...base,raid:'unknown',status:{raid:{state:'partial'}},raidSmart:false};
  assert.deepEqual(read('raid',partial),error);
  for(const extra of [{offline:true},{stale:{raid:timestamp}},{status:{raid:{state:'stale'}}},
      {expiredSamples:new Set(['raid'])},{observed:{raid:timestamp-2000}}]){
    assert.deepEqual(read('raid',{...partial,...extra}),check);
  }
  assert.notEqual(read('raid',{...partial,raidSmart:true}).tone,'good');
  assert.deepEqual(read('raid',{...base,raid:'degraded',raidSmart:true}),error);
});
