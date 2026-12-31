import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import os from 'node:os';
import {spawnSync} from 'node:child_process';
import {fileURLToPath} from 'node:url';

const cli=fileURLToPath(new URL('../scripts/browser-report.mjs',import.meta.url));
const marker='inconnu-prive';
const row={id:'bookorbit',viewport:'compact',engine:'chromium',version:'159.0.8154.6',
  aimMs:106,dispatchMs:149,frames:2,down:{ms:276,hit:true,moving:false},passed:false,
  timing:{signalMs:149,frames:[45,75,105,135],longTasks:[{at:50,ms:73,info:marker}],text:marker}};
function fixture(t,codes) {
  const root=fs.mkdtempSync(path.join(os.tmpdir(),'np-report-'));
  t.after(()=>fs.rmSync(root,{recursive:true,force:true}));
  fs.writeFileSync(path.join(root,'codes.tsv'),codes);
  return {
    root,
    put(folder,data) {
      const dir=path.join(root,folder);
      fs.mkdirSync(dir);
      const file=path.join(dir,'report.json');
      fs.writeFileSync(file,JSON.stringify(data));
      return file;
    },
    read(profile,expected=0) {
      const child=spawnSync(process.execPath,[cli,root,...(profile?[profile]:[])],{encoding:'utf8',timeout:5000});
      assert.equal(child.status,expected);
      assert.equal(child.stderr,'');
      assert(!child.stdout.includes(marker) && !child.stdout.includes(root));
      return child.stdout.trim().split('\n').map(line=>{
        assert(/^NP_(TRACE|TIMING) /.test(line));
        return JSON.parse(line.slice(line.indexOf(' ')+1));
      });
    }
  };
}

test('uniquement les tentatives en échec et des champs fermés',t=>{
  const f=fixture(t,'early\t0\nmoving\t1\ndismiss\t7\n');
  f.put('croix-rapide',{protocol:'motion/2',fixtures:marker,results:[
    {passed:true,real:row},{passed:false,real:row,functional:{...row,passed:true}},
    {passed:false,functional:{...row,id:marker}},{passed:false,confirmation:{...row,version:marker}}
  ],delayed:[]});
  f.put('animation',{protocol:'dismiss/7',results:[{...row,id:'cpu',passed:true}],
    proofs:[{index:0,check:{...row,id:'cpu',errors:[marker],action:{elapsedMs:91},closing:[579,579]}}]});
  const traces=f.read();
  assert.deepEqual(traces.map(x=>x.attempt),['real','confirmation','functional']);
  assert.equal(traces[0].timing.signalMs,149);
  assert.equal(traces[0].down.ms,276);
  assert.deepEqual(traces[0].timing.longTasks,[[50,73]]);
  assert.equal(traces[1].version,null);
  assert.equal(traces[2].action.elapsedMs,91);
  assert.equal(traces[2].code,7);
});

test('les horloges et le profil restent distincts et expurgés, y compris si un autre groupe échoue',t=>{
  const f=fixture(t,'early\t0\nmoving\t0\ndismiss\t7\n');
  const common={profile:'compatibility',performanceMeasured:false,fixtures:marker};
  f.put('fermeture',{...common,protocol:'early-close/compatibility-1',results:Array(44).fill({errors:[]}),
    summary:{attempts:44,repliesDuringPress:44,peakDriftPx:0,private:marker}});
  f.put('croix-rapide',{...common,protocol:'motion/2',results:Array(48).fill({passed:true}),
    delayed:Array(8).fill({passed:true}),counts:{attempts:56,real:0,controlled:56,wallLate:6,performancePassed:marker}});
  f.put('animation',{...common,protocol:'dismiss/7',results:[
    {...row,id:'cpu',early:true,returned:'cpu'}, {...row,id:'cpu',early:false,returned:marker}
  ]});
  const lines=f.read('compatibility');
  assert.deepEqual(lines.filter(x=>x.verdict==='diagnostic').map(x=>x.group),['early','moving','dismiss']);
  assert(lines.every(x=>x.profile==='compatibility' && x.performanceMeasured===false));
  assert.equal(lines[0].summary.repliesDuringPress,44);
  assert.equal(lines[1].counts.wallLate,6);
  assert.equal(lines[1].counts.performancePassed,undefined);
  const failed=lines.filter(x=>x.verdict==='failed');
  assert.deepEqual(failed.map(x=>x.attempt),['functional','rest']);
  assert.deepEqual(failed.map(x=>x.focusReturned),[true,false]);
  assert.equal(failed[0].down.moving,false);
});

test('un rapport absent, incohérent ou d’un autre profil ne certifie pas la mesure locale',t=>{
  const f=fixture(t,'moving\t0\nearly\t0\nupdates\t0\ndismiss\t0\n');
  f.put('croix-rapide',{protocol:'motion/2',results:[],profile:'compatibility',performanceMeasured:false});
  f.put('fermeture',{protocol:'early-close/2',results:[],profile:'local',performanceMeasured:false});
  f.put('variations',{protocol:'updates/1',profile:'local',performanceMeasured:true,results:Array(44).fill({passed:true}),summary:{attempts:44}});
  const lines=f.read('local',1);
  assert.deepEqual(lines.map(x=>x.verdict),['invalid','invalid','diagnostic','missing']);
  assert.equal(lines[2].performanceMeasured,true);
});

test('un code zéro ne suffit pas si le rapport est vide, incohérent ou contient un refus',t=>{
  const f=fixture(t,'early\t0\nmoving\t0\nupdates\t0\nt8\t0\n');
  const common={profile:'local',performanceMeasured:true};
  f.put('fermeture',{...common,protocol:'early-close/2',results:[],summary:{attempts:44}});
  f.put('croix-rapide',{...common,protocol:'motion/2',results:[{passed:false,real:row}],counts:{attempts:1}});
  f.put('variations',{...common,protocol:'updates/1',results:[{passed:true}],summary:{attempts:44}});
  f.put('mesures-alertes',{...common,protocol:'alerts/2',results:[{errors:[marker],samples:[]}]});
  assert.deepEqual(f.read('local',1).map(x=>x.verdict),Array(4).fill('invalid'));
});

test('groupe sans rapport, fichier absent, corrompu ou surdimensionné',t=>{
  const f=fixture(t,'browser\t25\nearly\t1\nmoving\t58\nupdates\t30\n');
  fs.writeFileSync(f.put('croix-rapide',{}),marker);
  fs.truncateSync(f.put('variations',{}),4*1024*1024);
  assert.deepEqual(f.read().map(x=>x.verdict),['failed','missing','invalid','invalid']);
});

test('aucune ouverture par lien, aucun nom ou code arbitraire',t=>{
  const f=fixture(t,'early\t1\nmoving\t1\n');
  const file=f.put('externe',{protocol:'early-close/2',results:[row]});
  fs.symlinkSync(path.dirname(file),path.join(f.root,'fermeture'));
  fs.symlinkSync(file,path.join(path.dirname(f.put('croix-rapide',{})),'lien'));
  const dir=path.join(f.root,'croix-rapide');
  fs.renameSync(path.join(dir,'lien'),path.join(dir,'report.json'));
  assert.deepEqual(f.read().map(x=>x.verdict),['invalid','invalid']);
  for(const codes of [marker+'\t1\n','early\t256\n','early\t-1\n','early\t1\nearly\t0\n']){
    fs.writeFileSync(path.join(f.root,'codes.tsv'),codes);
    assert.deepEqual(f.read().map(x=>x.verdict),['invalid-codes']);
  }
});

test('un échec isolé exclut la série confirmée, les phases ambiguës et une adresse dans la version',t=>{
  const f=fixture(t,'moving-alerts\t59\nt8\t60\n');
  f.put('croix-alertes',{protocol:'motion/2',results:[
    {passed:true,real:row,functional:{...row,passed:true},confirmation:{...row,passed:true}}
  ]});
  f.put('mesures-alertes',{protocol:'alerts/2',results:[{
    engine:'chromium',version:'127.0.0.1',viewport:'portrait',
    samples:[{id:'cpu',phase:'early',closeDownMs:260},{id:'plex',phase:'first'},
      {id:'cpu',phase:'reopen'},{id:'cpu',phase:'reopen'}],
    errors:['early/cpu '+marker,'reopen/cpu '+marker]
  }]});
  const traces=f.read();
  assert.deepEqual(traces.map(x=>x.verdict),['no-detail','failed']);
  assert.equal(traces[1].version,null);
  assert.equal(traces[1].closeDownMs,260);
});

test('le relevé Ubuntu refuse un rapport de performance utilisé à la place du geste direct',t=>{
  const f=fixture(t,'early\t0\nmoving\t0\ndismiss\t0\nmoving-alerts\t0\nt8\t0\n');
  const common={profile:'actions',performanceMeasured:false,fixtures:marker};
  f.put('fermeture',{...common,profile:'compatibility',protocol:'early-close/compatibility-1',
    results:Array(44).fill({errors:[]}),summary:{attempts:44}});
  const motion={...common,protocol:'motion/2',results:Array(48).fill({passed:true}),
    delayed:Array(8).fill({passed:true}),counts:{attempts:56,passed:56}};
  f.put('croix-rapide',motion);
  f.put('animation',{...common,protocol:'dismiss/7',results:Array(32).fill({passed:true}),summary:{attempts:32}});
  f.put('croix-alertes',{...motion,profile:'compatibility'});
  f.put('mesures-alertes',{...common,protocol:'alerts/2',results:Array(8).fill({errors:[],
    samples:[{phase:'early',passed:true}]}),counts:{attempts:8}});
  const lines=f.read('actions',1);
  assert.deepEqual(lines.map(x=>x.verdict),['diagnostic','diagnostic','diagnostic','invalid','diagnostic']);
  assert.deepEqual(lines[1].counts,{attempts:56,passed:56});
  assert.deepEqual(lines.filter(x=>x.verdict!=='invalid').map(x=>x.profile),['compatibility','actions','actions','actions']);
  assert(lines.filter(x=>x.verdict!=='invalid').every(x=>x.performanceMeasured===false));
});

const formats=['desktop','portrait','landscape','compact'];
const engines=['chromium','webkit'];
const status=(expected,observed=expected,failed=0,verdict=failed?'failed':'passed')=>
  ({expected,observed,failed,verdict});
const probe={profile:'compatibility',performanceMeasured:false};

function trajectory(engine,delayed) {
  return formats.slice(0,delayed?2:4).flatMap(viewport=>
    (delayed?['deemix']:['deemix','sonarr','bookorbit']).flatMap(id=>[1,2].map(frames=>({
      passed:true,functional:{engine,viewport,id,frames,delayed,passed:true,private:marker}
    }))));
}

test('les deux séries de croix distinguent le moteur en échec du moteur absent',t=>{
  const f=fixture(t,'moving\t1\nmoving-alerts\t1\n');
  const results=engines.flatMap(e=>trajectory(e,false)),delayed=engines.flatMap(e=>trajectory(e,true));
  delayed[0].passed=delayed[0].functional.passed=false;
  f.put('croix-rapide',{...probe,protocol:'motion/2',results,delayed});
  f.put('croix-alertes',{...probe,protocol:'motion/2',results:trajectory('webkit',false),delayed:trajectory('webkit',true)});
  const [first,second]=f.read('compatibility').filter(x=>x.verdict==='diagnostic');
  assert.deepEqual(first.engines,{chromium:status(28,28,1),webkit:status(28)});
  assert.deepEqual(second.engines,{chromium:status(28,0,0,'incomplete'),webkit:status(28)});
});

test('un rapport absent, une série dupliquée ou un refus global ne certifie pas les moteurs',t=>{
  const f=fixture(t,'moving\t0\nmoving-alerts\t2\ndismiss\t1\n');
  const results=engines.flatMap(e=>trajectory(e,false)),delayed=engines.flatMap(e=>trajectory(e,true));
  const packet={...probe,protocol:'motion/2',results,delayed,counts:{attempts:56}};
  f.put('croix-alertes',{...packet,errors:[marker]});
  results[1]=results[0];
  f.put('croix-rapide',packet);
  const [first,second,missing]=f.read('compatibility',1).filter(x=>x.engines);
  assert.deepEqual(first.engines,{chromium:status(28,28,0,'incomplete'),webkit:status(28)});
  assert.deepEqual(second.engines, Object.fromEntries(engines.map(e=>[e,status(28,28,0,'incomplete')])));
  assert.equal(missing.verdict,'missing');
  assert.deepEqual(missing.engines,Object.fromEntries(engines.map(e=>[e,status(16,0,0,'incomplete')])));
});

test('T8 distingue les quatre formats complets d’une interruption et des erreurs sans message publiable',t=>{
  const f=fixture(t,'t8\t1\n');
  const samples=['first','reopen','early'].flatMap((phase,i)=>Array([20,16,8][i]).fill({phase,passed:true}));
  const results=engines.flatMap(engine=>formats.map(viewport=>({engine,viewport,errors:[],samples})));
  results[1].errors=[marker];
  results[4].samples=samples.slice(0,-1);
  f.put('mesures-alertes',{...probe,protocol:'alerts/2',results});
  assert.deepEqual(f.read('compatibility')[0].engines,
    {chromium:status(4,4,1),webkit:status(4,4,0,'incomplete')});
});

test('la confirmation locale complète un seul essai, la contre-épreuve refusée reste attribuée',t=>{
  const f=fixture(t,'dismiss\t1\n');
  const results=engines.flatMap(engine=>formats.flatMap(viewport=>
    ['cpu','plex','bookorbit','weather'].map((id,i)=>({engine,viewport,id,early:i<2,passed:true,errors:[]}))));
  const proofs=results.flatMap((r,index)=>r.early?[{index,check:{...r}}]:[]);
  proofs[0].confirmation={...results[0]};
  results[0].passed=false;
  results[0].errors=[marker];
  proofs[8].check.passed=false;
  f.put('animation',{protocol:'dismiss/7',profile:'local',performanceMeasured:true,results,proofs});
  assert.deepEqual(f.read('local')[0].engines,{chromium:status(16),webkit:status(16,16,1)});
});

test('les appuis maintenus couvrent les apports tactiles propres à Chromium et les deux transitions Plex',t=>{
  const f=fixture(t,'early\t0\nupdates\t1\n');
  const index=(cases)=>engines.flatMap(engine=>formats.flatMap(viewport=>
    (engine==='chromium' && viewport!=='desktop'?['mouse','touch']:['mouse']).flatMap(input=>
      cases.map(extra=>({engine,viewport,input,errors:[],...extra})))));
  const cold=index(['airvpn','plex','bookorbit','weather'].map(id=>({id})));
  const changes=index([{id:'plex',from:2},{id:'plex',from:1},{id:'bookorbit'},{id:'weather'}]);
  changes.at(-1).errors=[marker];
  f.put('fermeture',{...probe,protocol:'early-close/compatibility-1',results:cold,summary:{attempts:44}});
  f.put('variations',{...probe,protocol:'updates/1',results:changes,summary:{attempts:44}});
  const [early,updates]=f.read('actions');
  assert.deepEqual(early.engines,{chromium:status(28),webkit:status(16)});
  assert.deepEqual(updates.engines,{chromium:status(28),webkit:status(16,16,1)});
});

test('la preuve locale de croix conserve son couple et ne confond pas deux moteurs',t=>{
  const f=fixture(t,'moving\t1\n');
  const results=engines.flatMap(e=>trajectory(e,false)),delayed=engines.flatMap(e=>trajectory(e,true));
  for (const pair of [...results,...delayed]) pair.real={...pair.functional};
  results[0].real.passed=false;
  results[0].confirmation={...results[0].functional};
  delayed.at(-1).real.engine=marker;
  f.put('croix-rapide',{profile:'local',performanceMeasured:true,protocol:'motion/2',results,delayed});
  assert.deepEqual(f.read('local')[0].engines,
    {chromium:status(28),webkit:status(28,28,0,'incomplete')});
});
