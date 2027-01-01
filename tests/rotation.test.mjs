import assert from 'node:assert/strict';
import {spawnSync} from 'node:child_process';
import {createHash} from 'node:crypto';
import {readFileSync} from 'node:fs';
import test from 'node:test';
import {runInNewContext} from 'node:vm';

// Exercer le vérificateur de la recette sans accès au démon ni aux commandes
// de création, de lancement ou de nettoyage du conteneur.
const script = readFileSync(new URL('../scripts/rotation.sh',import.meta.url),'utf8');
const between = (start,end)=>{
  const first = script.indexOf(start), last = script.indexOf(end,first);
  assert(first >= 0 && last > first);
  return script.slice(first,last);
};
const {verify,probe,publicJSON} = runInNewContext(
  'let phase;\n'+between('function check(condition)', 'function docker(')+
  between('const scenarios = [','async function run()')+'\n({verify,probe,publicJSON})',
  {createHash}, {timeout:1000,codeGeneration:{strings:false,wasm:false}});

const rehearsal = readFileSync(new URL('../scripts/rehearse.sh',import.meta.url),'utf8');
for (const [name,source,entry] of [
  ['rotation',between('async function inspect(', 'async function owned('),'checkImage()'],
  ['restauration',rehearsal.slice(rehearsal.indexOf('function checkPlatform('),
    rehearsal.indexOf('async function checkImages(')),"image('candidate')"]
]) {
  for (const supports of [false,true]) {
    test(name+' · inspection avec sélection de plateforme '+(supports?'disponible':'indisponible'),async()=>{
      const expected=['image','inspect',...(supports ? ['--platform','linux/amd64'] : []),'candidate'];
      let architecture='amd64';
      const calls=[];
      const inspect = runInNewContext(source+'\nasync()=>'+entry,{
        platform:undefined,
        env:{DOCKER_DEFAULT_PLATFORM:'linux/amd64'},image:'candidate',candidate:'id',version:'0.4.0',
        check:assert.ok,digest:x=>x==='id',emptyMap:x=>!x,hash:x=>x,
        docker:async args=>{
          if (args.join(' ')==='image inspect --help') return supports?'  --platform string':'  --format string';
          calls.push([...args]);
          assert.deepEqual([...args],expected);
          return JSON.stringify([{Id:'id',Os:'linux',Architecture:architecture,
            Config:{Labels:{'org.opencontainers.image.version':'0.4.0'}}}]);
        }
      },{timeout:1000,codeGeneration:{strings:false,wasm:false}});
      await inspect();
      architecture='arm64';
      await assert.rejects(inspect());
      assert.deepEqual(calls,[expected,expected]);
    });
  }
}

// Témoins indépendants des tableaux de rotation et d'états du script.
const stages = [
  ['unconfigured',0], ['fresh',1], ['stale',1], ['fresh',1],
  ['unavailable',0], ['unavailable',0], ['fresh',2], ['fresh',1],
  ['unconfigured',0], ['fresh',2], ['unavailable',0], ['fresh',1],
  ['unconfigured',0], ['fresh',1],
];
const playing = {playing:true,paused:false,buffering:false};
const paused = {playing:false,paused:true,buffering:false};
const loading = {playing:false,paused:false,buffering:true};
const revision = sheet=>createHash('sha256').update(sheet).digest('hex').slice(0,20);
function evidence(phase, mutate) {
  const lines = [];
  for (const [index,[state,count]] of stages.entries()) {
    const timestamp = 100+10*index;
    const attempt = state==='unconfigured' ? null : timestamp;
    const lastSuccess = !count ? null : state==='stale' ? timestamp-10 : timestamp;
    const data = {timestamp,versions:{},observed:{},stale:{},failures:{},
      status:{plex:{state,attempt,lastSuccess},cpu:{state:'fresh',attempt:timestamp,lastSuccess:timestamp},
        ram:{state:'fresh',attempt:timestamp,lastSuccess:timestamp},storage:{state:'unavailable',attempt:timestamp,lastSuccess:null}},
      system:{cpu:0,ram:50,total:8,used:4,free:4,history:[[timestamp,0,50]],tones:{cpu:'good',ram:'good'}},
      storage:{shared:false,root:{percent:42,tone:'good'}}};
    data.observed.system=data.observed.storage=timestamp;
    const rows = Array.from({length:count},()=>({title:'Session Plex'}));
    if (count) {
      data.plex = structuredClone(count===1 ? [playing] : [paused,loading]);
      data.catalogScopes = {plex:'0123456789abcdef'};
      data[state==='stale' ? 'stale' : 'observed'].plex = lastSuccess;
    }
    if (index===phase) mutate(data,rows);
    const sheet = rows.length ? JSON.stringify(rows) : '-';
    // Recalculer l'empreinte après mutation pour tester le contenu lui-même.
    if (rows.length) data.versions.plex ??= revision(sheet);
    lines.push('phase '+index,JSON.stringify(data),sheet);
  }
  return [...lines,'termine'].join('\n');
}

test('Rotation Plex, les quatorze étapes anonymes passent et la sonde est syntaxiquement valide',()=>{
  verify(evidence());
  assert.deepEqual(probe.match(/^observe .*$/gm),stages.map(([state,count])=>'observe '+state+' '+(count||'-')));
  const syntax = spawnSync('/bin/sh',['-n'],{input:probe, encoding:'utf8'});
  assert.ifError(syntax.error);
  assert.equal(syntax.status,0,syntax.stderr);
});

test('Rotation Plex, la socket privée appartient au collecteur arrêté avant sa suppression',()=>{
  const start = probe.slice(probe.indexOf('start() {'),probe.indexOf('stop() {'));
  const stop = probe.slice(probe.indexOf('stop() {'),probe.indexOf('absent() {'));
  assert.match(start,/test ! -e "\$socket"[\s\S]*test ! -L "\$socket"[\s\S]*next-portal --network/);
  assert.match(probe,/socket=\/tmp\/next-portail\.sock\ncheck_socket\(\) \{[\s\S]*test -S "\$socket"[\s\S]*test ! -L "\$socket"[\s\S]*1000:1000:700/);
  assert.match(stop,/kill "\$app"\n  wait "\$app".*\n  check_socket\n  rm "\$socket"/);
  assert.equal(probe.match(/rm "\$socket"/g)?.length,1);
  assert.match(probe,/observe\(\) \{[\s\S]*\n  check_socket\n/);
});

for (const [name,phase,mutate] of [
  ['titre de la première source',1,(d,r)=>{r[0].title='Film-Jonquille';}],
  ['titre de la seconde source',6,(d,r)=>{r[1].title='Film-Iris';}],
  ['titre étranger',1,(d,r)=>{r[0].title='Autre film';}],
  ['illustration dans la seconde entrée',6,(d,r)=>{r[1].cover='image';}],
  ['identifiant de flux',1,d=>{d.plex[0].streamRef='0123456789abcdef';}],
  ['position',1,d=>{d.plex[0].position=2;}],
  ['durée',1,d=>{d.playback=100;}],
  ['donnée supplémentaire dans la seconde entrée',6,d=>{d.plex[1].user='autre';}],
  ['ancien instantané après la rotation',6,(d,r)=>{d.plex=[playing];r.pop();}],
  ['inversion des états',6,d=>{d.plex.reverse();}],
  ['état de chargement manquant',6,d=>{delete d.plex[1].buffering;}],
  ['état contradictoire',6,d=>{d.plex[1].playing=true;}],
  ['booléen sous forme de nombre',1,d=>{d.plex[0].paused=0;}],
  ['révision de fiche étrangère',6,d=>{d.versions.plex='0'.repeat(20);}],
  ['fiche tronquée',6,(d,r)=>{r.pop();}],
  ['réussite périmée après retour',3,d=>{d.status.plex.lastSuccess=d.observed.plex=110;}],
  ['relevé âgé d’une heure',13,d=>{d.timestamp=d.status.plex.attempt=d.observed.plex+3600;}],
  ['date renouvelée pendant la panne',2,d=>{d.status.plex.lastSuccess=d.stale.plex=119;}],
  ['horodatage futur',1,d=>{d.status.plex.attempt=111;}],
  ['fuite de provenance',6,d=>{d._origins={};}],
  ['nom privé de conteneur',6,d=>{d.system.containers=['privé'];}],
  ['identifiant de disque',6,d=>{d.storage.home={device:'privé'};}],
  ['niveau système privé',6,d=>{d.system.tones.user='privé';}],
  ['niveau inconnu du contrat',6,d=>{d.system.tones.cpu='secret';}],
  ['niveau sans mesure',6,d=>{d.system.tones.temp='good';}],
  ['niveau de stockage sans mesure',6,d=>{delete d.storage.root.percent;}],
  ['niveau de stockage privé',6,d=>{d.storage.root.tone='privé';}],
  ['volume sans champs autorisés',6,d=>{d.storage.home=42;}],
  ['texte au lieu de température',6,d=>{d.system.temp='privé';}],
  ['colonne privée de la série',6,d=>{d.system.history[0].push(1);}],
  ['identifiant dans un statut natif',6,d=>{d.status.cpu.user='privé';}],
  ['RAID sans déclaration',6,d=>{d.raid='healthy';}],
  ['donnée étrangère à la racine',6,d=>{d.unlisted='autre';}],
  ['révision étrangère',6,d=>{d.versions.other='1'.repeat(20);}],
  ['donnée privée dans le statut',6,d=>{d.status.plex.user='autre';}],
  ['autorisation résiduelle après retrait',8,d=>{d.catalogScopes={plex:'0123456789abcdef'};}],
  ['ancienne observation après retrait',8,d=>{d.observed.plex=170;}],
  ['fiche après perte de la clé',12,(d,r)=>{r.push({title:'Session Plex'});}],
  ['index résiduel au redémarrage',5,d=>{d.plex=[playing];}],
  ['clé factice dans une valeur supplémentaire',6,d=>{d.other='fictif-2';}],
]) {
  test('Rotation Plex refuse '+name,()=>{
    const raw = evidence(phase,mutate);
    assert.throws(()=>verify(raw));
  });
}

test('Rotation Plex refuse les titres et les indicateurs privés échappés hors des sessions',()=>{
  for (const marker of ['Film-Jonquille','Film-Iris','position','playback','_sourceScope','rotation-user-1','rotation-session-2']) {
    const raw = evidence(1,d=>{d[marker]='x';});
    const escaped = raw.replace('"'+marker+'"','"\\u'+marker.charCodeAt(0).toString(16).padStart(4,'0')+marker.slice(1)+'"');
    assert.notEqual(raw,escaped);
    assert.throws(()=>publicJSON(escaped.split('\n')[4]));
    assert.throws(()=>verify(escaped));
  }
});
