const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const {test} = require('node:test');
const {createHash} = require('node:crypto');
const {prepare, quantile, cls, differences, summarize, provenance, measurement, phases, defects, driverReadback} = require('./measure.cjs');
const {assessHold, clickTarget, coldSummary} = require('./early-close.cjs');

test('seul le message natif ReadPixels de Chromium passe en diagnostic de rendu',()=>{
  const text='[.WebGL-0x1234abc]GL Driver Message (OpenGL, Performance, GL_CLOSE_PATH_NV, High): GPU stall due to ReadPixels';
  const warning={type:()=>'warning',text:()=>text,args:()=>[],location:()=>({lineNumber:0})};
  assert.equal(driverReadback('chromium',warning),true);
  assert.equal(driverReadback('chromium',{...warning,text:()=>text+' (this message will no longer repeat)'}),true);
  assert.equal(driverReadback('webkit',warning),false);
  for(const other of [{type:()=>'error'},{args:()=>[text]},{location:()=>({lineNumber:1})},
    {text:()=>text+' autre alerte'},{text:()=>text.replace('ReadPixels','WebGL context lost')},
    {text:()=>text.replace('Performance','Security')},{text:()=>text.replace('0x1234abc','identifiant')}]) {
    assert.equal(driverReadback('chromium',{...warning,...other}),false);
  }
});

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
  assert.match(after.application.sha256,/^[a-f0-9]{64}$/);
  assert.notEqual(after.application.sha256,before.application.sha256);
  fs.writeFileSync(path.join(current,'index.html'),'original');
  const unchanged = prepare(current, path.join(tmp,'nouvelle-date'));
  assert.deepEqual(unchanged.application,before.application);
  assert.notEqual(unchanged.fixtures.sha256,before.fixtures.sha256);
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
  const normal = {phase:'first', contentMs:42, frames:[15,17], hitTest:true, downHit:true,
    closeHit:true, closed:true, focusReturned:true};
  const rapid = {...normal, phase:'early', contentMs:2, moving:true};
  const result = summarize({
    samples:[normal, {...rapid, closeHit:false}, {...rapid, moving:false}, {...rapid, closed:false}],
    requests:[], metrics:{}, errors:[]
  });
  assert.equal(result.firstContentP50Ms, 42);
  assert.equal(result.earlyMisses, 2);
  assert.equal(result.earlySamples, 3);
  assert.equal(result.stableSamples, 1);
  assert.equal(result.earlyLate, 1);
  assert.equal(result.reopenContentP50Ms, null);
  assert.equal(result.cpuThreadMs, null);
});

test('la fin du corps reçu en tactile est indépendante du retard de la notification Node', () => {
  const {touchReceipt, holdMs} = require('./early-close.cjs');
  assert.equal(holdMs, 120);
  const down = 500, up = down + holdMs;
  const timing = {startTime:performance.timeOrigin+150, responseStart:350, responseEnd:351};
  const observed = {timing, finishedAt:down+267, count:1, ok:true};
  assert.deepEqual(touchReceipt(observed, down, up), {received:true,responseAfterPressMs:1});
  assert.equal(touchReceipt({...observed, timing:{...timing, responseEnd:521}}, down, up).received, false);
  assert.equal(touchReceipt({...observed, timing:{...timing, responseEnd:471}}, down, up+5).received, false);
  assert.equal(touchReceipt(observed, down, down+0.5).received, false);
});

test('la réception tactile exige une unique réponse réussie et datée dans le créneau', () => {
  const {touchReceipt} = require('./early-close.cjs');
  const timing = {startTime:performance.timeOrigin+150, responseStart:350, responseEnd:351};
  const base = {timing, finishedAt:601, count:1, ok:true};
  const during = change => touchReceipt({...base,...change}, 500, 620).received;
  assert.equal(during({}), true);
  for (const change of [{finishedAt:undefined},{finishedAt:499},{count:0},{count:2},{ok:false},{timing:null}])
    assert.equal(during(change), false);
  for (const change of [{responseStart:349,responseEnd:349.9},{responseStart:355},{responseStart:-1},
      {responseEnd:NaN},{responseEnd:Infinity},{responseEnd:null},{responseEnd:-1},{startTime:undefined}])
    assert.equal(during({timing:{...timing,...change}}), false);
});

test('distingue la fermeture effective du clic perdu et du scénario non exercé', () => {
  const result = {pressed:true, clicked:true, released:true, received:true, closed:true, focusReturned:true,
    distancePx:1, peakDistancePx:1, frameSamples:4, events:[{type:'click', hit:true}]};
  assert.deepEqual(assessHold(result), []);
  assert(assessHold({...result, received:false}).length);
  assert(assessHold({...result, pressed:false}).length);
  assert(assessHold({...result, closed:false}).length);
  const outside = {...result, clicked:false, events:[{type:'click', hit:false}]};
  const absent = {...result, clicked:false, events:[]};
  assert(assessHold(outside).length);
  assert(assessHold(absent).length);
  assert(assessHold({...result, distancePx:1.01}).length);
  assert(assessHold({...result, distancePx:null}).length);
  assert.deepEqual([result,outside,absent].map(clickTarget), ['direct','outside','absent']);
  const summary = coldSummary([result,outside,absent,{errors:['interrompu']}]);
  assert.equal(summary.attempts, 4);
  assert.equal(summary.observed, 3);
  assert.equal(summary.directClicks, 1);
  assert.equal(summary.outsideClicks, 1);
  assert.equal(summary.missingClicks, 1);
});

test('un retour à la cible avant le relâchement ne masque pas un déplacement intermédiaire', () => {
  const sample = {pressed:true, clicked:true, released:true, received:true, closed:true, focusReturned:true,
    distancePx:0, peakDistancePx:28, frameSamples:6, events:[{type:'click', hit:true}]};
  assert(assessHold(sample).length);
  assert(assessHold({...sample, peakDistancePx:0, frameSamples:0}).length);
  assert(assessHold({...sample, peakDistancePx:null}).length);
  const summary = coldSummary([sample]);
  assert.equal(summary.maxDriftPx,0);
  assert.equal(summary.peakDriftPx,28);
  assert.equal(summary.measuredPeaks,1);
  assert.equal(coldSummary([{events:[], distancePx:0}]).peakDriftPx,null);
  const interrupted = coldSummary([{...sample,frameSamples:0,peakDistancePx:0},{...sample,lostButton:true}]);
  assert.equal(interrupted.measuredPeaks,0);
  assert.equal(interrupted.peakDriftPx,null);
});

test('une réponse reçue pendant l’appui mais rendue à la réouverture est refusée', async t => {
  const {update} = require('./measure-interactions.cjs');
  const {tmp,demo} = sandbox(t);
  const fixture = prepare(demo('site',100),path.join(tmp,'mesures'));
  for (const deferred of [true,false]) {
    const sample = {id:'weather',input:'mouse',errors:[]};
    let opens=0, pressed=false, finished, reopened=false;
    const page = {
      route(){}, goto(){}, waitForFunction(){}, waitForTimeout(){},
      on(_,callback) {finished=callback},
      mouse:{move(){},down(){pressed=true},up(){pressed=false}},
      evaluate(_,arg) {
        if (pressed) return finished({url:()=> 'https://mock.test/meteo.json'});
        if (arg!=='weather') return {x:1,y:1};
        return {closed:true, focusReturned:true, frameSamples:4, distancePx:0, peakDistancePx:0,
          events:['pointerdown','pointerup','click'].map(type=>({type,hit:true}))};
      },
      locator(selector) {
        return {
          first(){return this}, filter(){return this}, click(){opens++},
          isVisible(){
            return selector.includes('dialog[open][data-module="weather"]') &&
              selector.includes('.weather-now') && (opens===2 || (pressed && !deferred));
          },
          waitFor(){if (selector.includes('.weather-now') && opens===2) reopened=true}
        };
      }
    };
    await update(page,fixture,sample);
    assert(sample.received && sample.closed && reopened && sample.updated);
    if (deferred) assert.match(sample.errors.join(' '),/rendu.*pendant l’appui/);
    else assert.deepEqual(sample.errors,[]);
    assert.equal(sample.renderedDuringPress,!deferred);
  }
});

test('seules les fermetures au repos attendent la fin du fondu de la grille avant l’ouverture', async () => {
  const {dismiss} = require('./measure-interactions.cjs');
  for (const early of [false,true]) for (const mode of ['escape','backdrop']) {
    const opened = new Error('début de l’ouverture');
    const start = () => { throw opened };
    let checks = 0;
    const page = {
      goto(){}, async evaluate(){}, exposeBinding(){},
      locator:()=>({waitFor(){}, focus(){}, click:start, tap:start}),
      keyboard:{press:key=>{assert.equal(key,'Enter'); start()}},
      waitForFunction(ready) {
        checks++;
        const grid = (...animations) => ({getAnimations:()=>animations});
        assert.equal(ready(null),false);
        assert.equal(ready(grid({playState:'running'})),false);
        assert.equal(ready(grid({playState:'finished'},{pending:true})),false);
        assert.equal(ready(grid({playState:'finished'})),true);
        assert.equal(ready(grid()),true);
      }
    };
    await assert.rejects(dismiss(page,{mode,early,input:'mouse'}), err => err === opened);
    assert.equal(checks,early ? 0 : 1);
  }
});

test('le relais exécute un geste du cadre principal et attend les deux commandes',async()=>{
  const {gestureRelay} = require('./measure.cjs');
  const frame={};
  let post;
  const page={
    mainFrame:()=>frame,
    exposeBinding:async (name,send)=>{assert.equal(name,'essai');post=send}
  };
  const events=[];
  const pair=await gestureRelay(page,'essai',target=>events.push(target));
  const open=Promise.withResolvers();
  let finished=false;
  const running=pair(()=>{
    events.push('ouvrir');
    assert.throws(()=>post({frame:{}},'hors cadre'));
    post({frame},'fermer');
    assert.throws(()=>post({frame},'doublon'));
    return open.promise;
  }).finally(()=>{finished=true});
  await new Promise(resolve=>setImmediate(resolve));
  assert.deepEqual(events,['ouvrir','fermer']);
  assert.equal(finished,false);
  open.resolve();
  await running;
  await assert.rejects(pair(async()=>{post({frame},'suite');throw Error('ouverture échouée')}),/ouverture échouée/);
  const fail=await gestureRelay(page,'essai',()=>{throw Error('geste échoué')});
  await assert.rejects(fail(()=>post({frame},1)),/geste échoué/);
});

test('la fermeture exige trois instants distincts d’ouverture et une décroissance après le départ du retour',()=>{
  const {dismissErrors,recordFrame}=require('./measure-interactions.cjs');
  const sample={opening:[],closing:[],openingTimes:[],closingTimes:[],early:true,
    action:{width:455,moving:true,trusted:true,direct:true,elapsedMs:91},
    focusInside:true,focusReturned:true,closed:true};
  for(const width of [0,-1,NaN,Infinity]) recordFrame(sample,false,96,width);
  assert.deepEqual(sample.opening,[]);
  recordFrame(sample,false,100,94);
  recordFrame(sample,false,100,285);
  recordFrame(sample,false,116,430);
  assert.deepEqual(sample.opening,[94,430]);
  recordFrame(sample,true,152,455);
  recordFrame(sample,true,168,287);
  assert.match(dismissErrors(sample).join(' '),/trois/);
  recordFrame(sample,false,134,450);
  assert.deepEqual(dismissErrors(sample),[]);
  assert.deepEqual(sample.openingTimes,[100,116,134]);
  assert.match(dismissErrors({...sample,closing:[455,455]}).join(' '),/fermeture animée/);
  const stopped={...sample,opening:[94.4,94.4,94.4,579.3606],
    action:{...sample.action,width:579.3606,elapsedMs:90},
    closing:Array(9).fill(579.36047),closingTimes:[491,508,538,570,588,618,639,670,687]};
  assert.deepEqual(dismissErrors(stopped),['fermeture animée non observée']);
  const pose=(scale,opacity)=>({width:590,opacity,transform:'matrix('+scale+',0,0,'+scale+',-12.5,0)'});
  const styles=[pose(.982,.97857),pose(.832,.8),pose(.688,.62857),pose(.58,.5),
    pose(.436,.32857),pose(.32,.19048),pose(.25,.10714),pose(.18,.02381),pose(.16,0)];
  const stale={...stopped,engine:'webkit',closingStyles:styles};
  assert.deepEqual(dismissErrors(stale),[]);
  const refused=changes=>assert.deepEqual(dismissErrors({...stale,...changes}),['fermeture animée non observée']);
  refused({engine:'chromium'});
  refused({closing:stale.closing.with(1,580)});
  refused({closingStyles:styles.slice(1)});
  refused({closingTimes:stale.closingTimes.with(1,491)});
  refused({closingStyles:styles.map(()=>styles[0])});
  refused({closingStyles:styles.map((v,i)=>pose(.982-i/10000,.97857-i/8400))});
  refused({closingStyles:styles.map(v=>({...v,opacity:1}))});
  refused({closingStyles:styles.with(4,styles[2])});
  for (const defect of [{transform:'none'},{transform:'matrix(.5,0,0,.4,0,0)'},
    {width:592},{opacity:NaN},{opacity:1.02},{opacity:null}]) {
    refused({closingStyles:styles.with(4,{...styles[4],...defect})});
  }
});

test('trois trames identiques ne déclenchent pas une fermeture rapide', () => {
  const {readyToDismiss} = require('./measure-interactions.cjs');
  const initial = 147.20001220703125;
  const probe = {opening:[initial,initial,initial]};
  let width = 363.17, moving = true;
  const dialog = {open:true, getBoundingClientRect:()=>({width}),
    getAnimations:()=>moving ? [{playState:'running'}] : []};
  const ready = () => readyToDismiss(true,probe,dialog);
  // La géométrie peut déjà avoir changé sans trame de croissance enregistrée.
  assert.equal(ready(),false);
  probe.opening.push(initial+1);
  assert.equal(ready(),false);
  probe.opening.push(width);
  assert.equal(ready(),true);
  assert.equal(readyToDismiss(true,{opening:[initial,width]},dialog),false);
  assert.equal(readyToDismiss(false,probe,dialog),false);
  width = initial;
  assert.equal(ready(),false);
  width = 450;
  moving = false;
  assert.equal(ready(),false);
  assert.equal(readyToDismiss(false,probe,dialog),true);
});

test('le délai d’une action rapide reste inférieur à la durée d’ouverture', () => {
  const {dismissErrors} = require('./measure-interactions.cjs');
  const sample = {mode:'escape', early:true, closed:true, focusReturned:true, focusInside:true,
    action:{trusted:true,direct:true,moving:true,width:450}, opening:[200,250,440], closing:[450,270,120]};
  const check = elapsedMs => dismissErrors({...sample,action:{...sample.action,elapsedMs}});
  assert.deepEqual(check(239.9),[]);
  for (const elapsed of [undefined,null,NaN,0,-1,240,1000]) {
    assert.match(check(elapsed).join(' '),/délai/);
  }
});

test('une animation immobile ou un clic dans la fenêtre ne valide pas le fond', () => {
  const {dismissErrors} = require('./measure-interactions.cjs');
  const sample = {mode:'backdrop', early:true, closed:true, focusReturned:true, focusInside:true,
    action:{trusted:true, direct:true, moving:true,width:450,elapsedMs:50}, opening:[200,250,440], closing:[450,270,120]};
  assert.deepEqual(dismissErrors(sample),[]);
  assert(dismissErrors({...sample,action:{...sample.action,direct:false}}).length);
  // Le contact tactile sur le fond doit se terminer par le clic direct
  // pendant le trajet. Un pointerdown à temps ne suffit pas.
  const touch={...sample,id:'plex',engine:'chromium',input:'touch'};
  const contact=(pointerId,target)=>['pointerdown','pointerup','click'].map(type=>({
    type,pointerId,target,pointerType:'touch',trusted:true
  }));
  const contacts=[...contact(2,'plex'),...contact(3,'fond')];
  const check=(events,action=touch.action)=>dismissErrors({...touch,contacts:events,action});
  assert.deepEqual(check(contacts),[]);
  for(const sequence of [undefined,contacts.slice(1),[...contacts,contacts[5]],
    [...contact(2,'plex'),...contact(2,'fond')],[...contact(2,'plex'),...contact(3,'fermer')]]) {
    assert.match(check(sequence).join(' '),/contacts/);
  }
  for(const change of [{target:'plex'},{trusted:false},{type:'pointercancel'},{pointerType:'mouse'}]) {
    assert.match(check(contacts.with(3,{...contacts[3],...change})).join(' '),/contacts/);
  }
  const late=check(contacts,{...sample.action,moving:false,elapsedMs:285});
  assert.match(late.join(' '),/phase/);
  assert.match(late.join(' '),/délai/);
  assert(dismissErrors({...sample,closing:[450,450]}).length);
  assert(dismissErrors({...sample,early:false}).length);
  assert(dismissErrors({...sample,mode:'escape',action:null}).length);
  // WebKit peut signaler à nouveau la première largeur juste avant le repos.
  const settled = {...sample,early:false,action:{...sample.action,moving:false,width:590},
    opening:[94.4,120.5,211.9,607.7,596.1,94.4]};
  assert.deepEqual(dismissErrors(settled),[]);
  assert(dismissErrors({...settled,opening:[94.4,94.4]}).length);
  assert(dismissErrors({...settled,action:{...settled.action,width:94.4}}).length);
});

test('des phases sans échantillons ne produisent pas de mesures rassurantes', () => {
  const empty = summarize({samples:[], errors:['échec'], requests:[], metrics:{}});
  assert.equal(empty.earlySamples, 0);
  assert.equal(empty.stableSamples, 0);
  for (const key of ['earlyMisses','stableMisses','focusFailures','framesOver33ms','bytes','reopenSheetRequests']) {
    assert.equal(empty[key],null,key);
  }
  const cold = coldSummary([{errors:['échec']}]);
  assert.equal(cold.observed,0);
  assert.equal(cold.directClicks,null);
  assert.equal(cold.maxDriftPx,null);
});

test('refuse une autre plateforme ou taille et signale les limites des rapports historiques', () => {
  const application = {sha256:'a'.repeat(64), files:1};
  const reference = provenance({application},'early-close/2','1.65.1');
  const compare = previous => provenance({previous,application},'early-close/2','1.65.1');
  assert.throws(() => compare({...reference,platform:'autre'}), /platform/);
  assert.throws(() => compare({...reference,viewports:{portrait:[390,800]}}), /viewports/);
  assert.throws(() => compare({...reference,application:null}), /empreinte/);
  const historical = compare({playwright:'1.65.1',protocol:'early-close/1'});
  assert.throws(() => provenance({previous:{playwright:'1.65.1',protocol:'early-close/1'},application},
    'updates/1','1.65.1'), /Protocole incompatible/);
  assert.deepEqual(historical.reference.unverified,['application','platform','viewports']);
  assert.equal(historical.reference.application,null);
  assert.deepEqual(compare(reference).reference.unverified,[]);
});

const priority = ['cpu','plex','airvpn','bookorbit','radarr','deemix','sonarr'];
const historicalIds = [...priority, 'c411','dockhand','dsm','freebox-delta','myelectricaldata',
  'raid','ram','releases','seerr','storage','tautulli','weather'].sort();

// Projection synthétique. Le même marqueur et les mêmes fichiers sont lus par la commande.
function alertsDemo(t, change = () => {}) {
  const {tmp,demo} = sandbox(t);
  const dir = demo('site',100);
  const files = {'widget.js':'export const slot=31;', 'style.css':'button {}'};
  const spec = {dial:['alerts','Alertes'], assets:Object.keys(files), placement:{order:31},
    revision:createHash('sha256').update(files['widget.js']).update(files['style.css']).digest('hex').slice(0,16)};
  const report = {updatedAt:100, validUntil:250, level:'ok', title:'Aucune anomalie détectée',
    summary:'Les services répondent.', verified:[{module:'plex'}], resources:[{module:'cpu'}], incidents:[], recoveries:[]};
  const keys = [...historicalIds,'clock',...Array.from({length:10},(_,i)=>'link'+i),'alerts'];
  const catalog = Object.fromEntries([...keys,'additions'].map(id=>[id,
    id==='alerts'?structuredClone(spec):{assets:id.startsWith('link')?[]:['widget.js']}]));
  change({files,spec,report,catalog});
  const write = (name,body) => {
    fs.mkdirSync(path.dirname(path.join(dir,name)), {recursive:true});
    fs.writeFileSync(path.join(dir,name), body);
  };
  write('cadrans.json', JSON.stringify({timestamp:100,alerts:report}));
  write('modules/alerts/module.json',JSON.stringify(spec));
  for (const [file,body] of Object.entries(files)) write('modules/alerts/'+file,body);
  const lines=Object.entries(catalog).map(([id,value])=>id+' '+Buffer.from(JSON.stringify(value)).toString('base64'));
  write('portal/modules.txt','catalog-v1\n'+lines.join('\n')+'\n');
  return {demo:prepare(dir,path.join(tmp,'mesures')),keys};
}

test('T1 garde par défaut le protocole 2, ses 19 fenêtres et ses deux tours dans le même ordre', t => {
  const {tmp,demo} = sandbox(t);
  const source = prepare(demo('site',100),path.join(tmp,'mesures'));
  const mode = measurement(source,'1.65.1');
  assert.equal(mode.metadata.protocol,2);
  assert.deepEqual(mode.priority,priority);
  const errors = [];
  const startup = {motion:true,dials:30,ids:historicalIds};
  const runs = phases(startup,mode,errors);
  assert.deepEqual(errors,[]);
  assert.deepEqual(runs.first,[...priority,...historicalIds.filter(id=>!priority.includes(id))]);
  assert.deepEqual(runs.reopen,[...priority,...priority]);
  assert.deepEqual(runs.early,priority);
  assert.throws(()=>phases({...startup,motion:false},mode,[]),/Animations/);
  phases({...startup,dials:31,ids:[...historicalIds,'alerts']},mode,errors);
  assert.deepEqual(errors,['Grille de démo incomplète']);
});

test('T1 vérifie les entrées et les 19, 14 et 7 ouvertures de chaque résultat de référence', t => {
  const {tmp,demo} = sandbox(t);
  const source = prepare(demo('site',100),path.join(tmp,'mesures'));
  const {metadata} = measurement(source,'1.65.1');
  const startup = {motion:true,dials:30,ids:historicalIds};
  const first = [...priority,...historicalIds.filter(id=>!priority.includes(id))];
  const samples = [...first.map(id=>({phase:'first',id})),
    ...[...priority,...priority].map(id=>({phase:'reopen',id})),...priority.map(id=>({phase:'early',id}))];
  const entry = {engine:'webkit',viewport:'desktop',startup,samples};
  const compare = results => measurement({...source,previous:{...metadata,priority,results}},'1.65.1');
  assert.equal(compare([entry]).metadata.reference.protocol,2);
  assert.throws(()=>compare([]),/référence/);
  assert.throws(()=>compare([entry,entry]),/double/);
  for (const change of [
    r=>{r.samples=[];},
    r=>{r.samples=r.samples.filter(s=>s.phase!=='early');},
    r=>{r.samples.splice(2,1);},
    r=>{r.samples.splice(23,1);},
    r=>{r.samples[39]=r.samples[38];},
    r=>{r.samples.reverse();},
    r=>{r.samples[19].phase='first';},
    r=>{r.startup.dials=31;},
    r=>{r.startup.ids.reverse();},
    r=>{r.startup.ids[5]=r.startup.ids[6];},
    r=>{r.startup.ids[18]='wrong';r.samples[18].id='wrong';}
  ]) {
    const changed = structuredClone(entry);
    changed.viewport='compact';
    change(changed);
    assert.throws(()=>compare([entry,changed]),assert.AssertionError);
  }
});

function alertStartup(keys) {
  return {motion:true,dials:31,ids:[...historicalIds,'alerts'].sort(),grid:{
    keys, center:['cpu','clock','plex'], clock:{x:195,y:402,size:50}, plex:{x:270,y:402,size:50},
    width:390, active:true
  }};
}

test('T8 distingue les deux protocoles et refuse les comparaisons croisées et les priorités modifiées', t => {
  const {demo,keys} = alertsDemo(t);
  const active = measurement(demo,'1.65.1',true);
  assert.equal(active.metadata.protocol,'alerts/2');
  assert.deepEqual(active.priority,[...priority,'alerts']);
  const startup=alertStartup(keys);
  const samples=Object.entries(phases(startup,active,[])).flatMap(([phase,ids])=>
    ids.map(id=>({phase,id,alertsRendered:id==='alerts'})));
  const reference = {...active.metadata,priority:active.priority,results:[{startup,samples}]};
  const compare = (previous,alerts) => measurement({...demo,previous},'1.65.1',alerts);
  assert.equal(compare(reference,true).metadata.reference.protocol,'alerts/2');
  assert.throws(()=>compare(reference,false),/Protocole incompatible/);
  for (const protocol of [1,2,'early-close/2']) {
    assert.throws(()=>compare({...reference,protocol},true),/Protocole incompatible/);
  }
  assert.throws(()=>compare({...reference,priority},true),/Séquence/);
  assert.throws(()=>compare({...reference,priority:[...active.priority].reverse()},true),/Séquence/);
  assert.throws(()=>compare({...reference,results:[{startup,samples:[...samples].reverse()}]},true),/échantillons/);
  assert.throws(()=>compare({...reference,results:[{startup,samples:samples.slice(0,-1)}]},true),/échantillons/);
  assert.throws(()=>compare({...reference,results:[{startup:{...startup,dials:30},samples}]},true),/Grille/);
});

test('T8 exige le cadran, ses deux ressources attestées, le placement et le bilan de la projection', t => {
  for (const change of [
    ({files})=>{files['widget.js']='export const allowEmpty=true;'},
    ({catalog})=>{delete catalog.alerts;},
    ({catalog})=>{catalog.alerts.dial[1]='Autre';},
    ({catalog,spec})=>{spec.placement.order=catalog.alerts.placement.order=17;},
    ({report})=>{report.updatedAt=99;},
    ({report})=>{report.validUntil=100;},
    ({report})=>{report.summary='';}
  ]) {
    const {demo}=alertsDemo(t,change);
    assert.throws(()=>measurement(demo,'1.65.1',true),assert.AssertionError);
  }
});

test('T8 contrôle le dernier cadran et Horloge puis Plex au centre avant les 20, 16 et 8 essais', t => {
  const {demo,keys} = alertsDemo(t);
  const mode=measurement(demo,'1.65.1',true);
  const startup=alertStartup(keys);
  const check = state => {
    const errors=[];
    const runs=phases(state,mode,errors);
    assert.deepEqual(errors,[]);
    return runs;
  };
  const runs=check(startup);
  assert.deepEqual(runs.first,[...mode.priority,...historicalIds.filter(id=>!priority.includes(id))]);
  assert.deepEqual(runs.reopen,[...mode.priority,...mode.priority]);
  assert.deepEqual(runs.early,mode.priority);
  assert.deepEqual(Object.values(runs).map(list=>list.length),[20,16,8]);
  const grid=startup.grid;
  check({...startup,grid:{...grid,width:1440,center:['cpu','ram','clock','plex','dsm','seerr'],
    clock:{x:660,y:441,size:80},plex:{x:780,y:441,size:80}}});
  check({...startup,grid:{...grid,plex:{x:254,y:402,size:70}}});
  for (const bad of [
    {keys:[...keys].reverse()}, {keys:[...keys.slice(1),'alerts']}, {active:false},
    {center:['clock','plex','cpu']}, {center:['cpu','plex','clock']},
    {clock:{...grid.clock,x:155}}, {plex:{...grid.plex,y:410}},
    {plex:{...grid.plex,x:160}}, {plex:{...grid.plex,x:365}},
    {plex:{...grid.plex,x:196}}, {plex:{x:253.99,y:402,size:70}},
    {plex:{...grid.plex,size:0}}
  ]) assert.throws(()=>check({...startup,grid:{...grid,...bad}}));
  for (const ids of [historicalIds,[...historicalIds,'cpu'],[...startup.ids.slice(1),'other']]) {
    assert.throws(()=>check({...startup,ids}));
  }
});

test('la croix rapide doit rester en mouvement et la fenêtre doit afficher le bilan attendu', () => {
  const normal={id:'alerts',phase:'first',hitTest:true,downHit:true,closeHit:true,closed:true,
    focusInside:true,focusReturned:true,alertsRendered:true};
  const early={...normal,phase:'early',moving:true};
  for (const sample of [normal,early]) {
    assert.deepEqual(defects(sample),[]);
    assert.match(defects({...sample,alertsRendered:false}).join(' '),/bilan/);
    assert.match(defects({...sample,id:'plex'},'alerts').join(' '),/cible/);
    assert.match(defects({...sample,closeHit:false}).join(' '),/croix/);
    assert.match(defects({...sample,focusReturned:false}).join(' '),/focus/);
  }
  assert.match(defects({...early,moving:false}).join(' '),/tardif/);
});

test('la visée démarre sur le clic réel avant le retour de la commande de pilotage',async()=>{
  const {arm} = require('./moving-close.cjs');
  for(const trusted of [true,false]) {
    let handler;
    const calls=[];
    const button={addEventListener(type,callback,options) {
      assert.equal(type,'click');
      assert.equal(options.once,true);
      handler=callback;
    }};
    const window={aimed:Promise.resolve('ancienne visée'),aim:n=>{
      calls.push(n);
      return Promise.resolve('visée courante');
    }};
    const install=require('node:vm').runInNewContext('('+arm.toString()+')',{window});
    install(button,2);
    assert.equal(window.aimed,null);
    assert.deepEqual(calls,[]);
    handler({isTrusted:trusted});
    assert.deepEqual(calls,trusted?[2]:[]);
    assert.equal(await window.aimed,trusted?'visée courante':null);
  }
});

test('le geste part aux coordonnées figées même si le pilote tarde à confirmer l’ouverture', async () => {
  const {inputRelay} = require('./moving-close.cjs');
  for(const touch of [false,true]) {
    const opening=Promise.withResolvers(), pressed=Promise.withResolvers();
    const events=[];
    let send;
    const input=touch?'tap':'click';
    const frame={};
    const page={
      exposeBinding:async(name,fn)=>{assert.equal(name,'pressTarget');send=fn},
      mainFrame:()=>frame,
      [touch?'touchscreen':'mouse']:{
        [input](x,y) {events.push([input,x,y]); pressed.resolve()}
      }
    };
    const start=await inputRelay(page,touch);
    const trigger={
      async evaluate(fn,n) {assert.equal(n,2);events.push('armé')},
      [input]() {
        events.push('ouverture');
        send({frame},{x:31.25,y:42.5});
        return opening.promise;
      }
    };
    const complete=start(trigger,2);
    await pressed.promise;
    assert.deepEqual(events,['armé','ouverture',[input,31.25,42.5]]);
    opening.resolve();
    await complete;
    assert.equal(events.length,3);
  }
});

test('une ou deux images correspondent à des instants distincts sans déplacer la visée', async () => {
  const {instrument} = require('./moving-close.cjs');
  async function simulate(frames, ticks) {
    const queue = [], reads=[];
    let now = 0, aims = 0;
    const timeline = {currentTime:0};
    const close = {contains:node=>node===close,
      getBoundingClientRect:()=>({x:++aims,y:2,width:10,height:20})};
    const dialog = {querySelector:()=>close,querySelectorAll:()=>[],contains:()=>true,
      getBoundingClientRect:()=>({width:580}),
      getAnimations:()=>[{effect:{getTiming:()=>({duration:240})},playState:'running'}]};
    const window = {attempt:{start:0}};
    require('node:vm').runInNewContext('('+instrument.toString()+')()',{
      window, document:{timeline,querySelector:()=>dialog,addEventListener(){},elementFromPoint:()=>close},
      requestAnimationFrame:fn=>queue.push(fn),performance:{now:()=>now},
      getComputedStyle:()=>({
        get transform(){reads.push(timeline.currentTime);return 'matrix(0.98,0,0,0.98,0,0)'},
        getPropertyValue:()=>'.98'
      })
    });
    const point = window.aim(frames);
    for (const [ms,time] of ticks) {
      assert.equal(queue.length,1);
      now=ms;
      timeline.currentTime=time;
      queue.shift()(time);
    }
    assert.equal(queue.length,0);
    assert.equal(aims,1);
    const {x,y} = await point;
    assert.deepEqual([x,y],[6,12]);
    assert.deepEqual(reads,[...new Set(ticks.map(t=>t[1]))]);
    assert.equal(window.attempt.framesSeen.length,reads.length-1);
  }
  const first = [[114,270.898],[129,270.898],[131,287.6]];
  await simulate(1,first);
  await simulate(2,[...first,[145,287.6],[148,304.2]]);
  await simulate(1,[[110,50],[127,50],[241,50]]);
});

test('une animation déclarée en cours exige une croissance réelle du panneau entre visée et appui', () => {
  const {movingHit} = require('./moving-close.cjs');
  const sample = {id:'bookorbit',visible:true,siblings:true,focus:true,clicked:true,closed:true,returned:'bookorbit',
    aimMs:102,aim:{width:600,arrival:.975},down:{moving:true,hit:true,distance:0,ms:119,width:600,arrival:.975}};
  const check = (down,fields={}) => movingHit({...sample,...fields,down:{...sample.down,...down}},sample.id);
  assert.equal(check({}),false);
  assert.equal(check({width:599,arrival:.970}),false);
  assert.equal(check({width:600.01}),true);
  assert.equal(check({arrival:.9751}),true);
  assert.equal(check({width:610,ms:239.9}),true);
  for (const ms of [undefined,null,NaN,99,102,240,780]) assert.equal(check({width:610,ms}),false);
  for (const aimMs of [undefined,null,NaN,99,119,120]) assert.equal(check({width:610},{aimMs}),false);
  for (const value of [undefined,null,NaN,Infinity]) assert.equal(check({width:value,arrival:value}),false);
  for (const flag of ['visible','siblings','focus','clicked','closed','returned','id']) {
    assert.equal(check({width:610},{[flag]:false}),false);
  }
  assert.equal(check({width:610,moving:false}),false);
  assert.equal(check({width:610,hit:false}),false);
});

test('WebKit peut agrandir le calque de BookOrbit malgré deux lectures figées de largeur et de progression', () => {
  const {movingHit} = require('./moving-close.cjs');
  const frozen = {width:610.87890625,arrival:.982486};
  const aim = {...frozen,transform:'matrix(0.985289, 0, 0, 0.985289, 5.06911, -0.000137)'};
  const down = {...frozen,transform:'matrix(0.995241, 0, 0, 0.995241, 1.639936, -0.000044)',
    moving:true,hit:true,ms:164};
  const sample = {engine:'webkit',id:'bookorbit',visible:true,siblings:true,focus:true,
    clicked:true,closed:true,returned:'bookorbit',aimMs:110,aim,down};
  const check = (before={},after={},fields={}) =>
    movingHit({...sample,...fields,aim:{...aim,...before},down:{...down,...after}},'bookorbit');
  assert.equal(check(),true);
  for (const fields of [{engine:'chromium'},{engine:undefined},{aimMs:99},{visible:false},
    {siblings:false},{clicked:false},{focus:false},{closed:false},{returned:'deemix'}])
    assert.equal(check({},{},fields),false);
  for (const after of [{ms:240},{ms:110},{moving:false},{hit:false},{width:610},{arrival:.98}])
    assert.equal(check({},after),false);
  for (const missing of [{width:null},{width:0},{width:Infinity},{arrival:undefined},{arrival:NaN},
    {arrival:-1},{arrival:1.01}]) assert.equal(check(missing,missing),false);
  for (const transform of [undefined,null,'none','matrix(0.99,0,0,0.99,0)',
    'matrix(0.99,0,0,0.99,0,0,0)','matrix(0.99,,0,0.99,0,0)','matrix(0.99,0,0,0.99,NaN,0)',
    'matrix(0.99,0,0,0.99,0,1e999)','matrix(0.99,0,0,0.99,0,0) rotate(5deg)',
    'matrix(0.99,0.01,-0.01,0.99,0,0)','matrix(0.99,0,0.001,0.99,0,0)',
    'matrix(0.99,0,0,0.991,0,0)','matrix(1.001,0,0,1.001,0,0)','matrix(0.15,0,0,0.15,0,0)']) {
    assert.equal(check({transform}),false,transform);
    assert.equal(check({},{transform}),false,transform);
  }
  assert.equal(check({},{transform:aim.transform}),false);
  assert.equal(check({},{transform:'matrix(0.985289,0,0,0.985289,2,1)'}),false);
  assert.equal(check({transform:down.transform},{transform:aim.transform}),false);
});

test('le pilote tactile Chromium conserve les clics natifs sous Linux et le surensemble testé sur Mac', () => {
  const {inputOptions} = require('./moving-close.cjs');
  for(const legacy of [false,true]) {
    const features=(legacy?'':'CDPScreenshotNewSurface,')+'SkipListAccountsWithoutGaiaCookies';
    const original='--enable-features='+features;
    for(const platform of ['darwin','linux']) assert.deepEqual(inputOptions('webkit',legacy,platform),{});
    assert.deepEqual(inputOptions('chromium',legacy,'linux'),{});
    assert.deepEqual(inputOptions('chromium',legacy,'darwin'),{
      ignoreDefaultArgs:[original],args:[original+',SyntheticPointerActions']
    });
  }
});

test('la fermeture mobile exige deux contacts tactiles distincts, complets et authentiques', () => {
  const {touchSequence} = require('./moving-close.cjs');
  const contact=(pointerId,target)=>['pointerdown','pointerup','click'].map(type=>({
    type,pointerId,target,pointerType:'touch',trusted:true
  }));
  const events=[...contact(2,'deemix'),...contact(3,'fermer')];
  const check=seq=>touchSequence(seq,'deemix');
  assert.equal(check(events),true);
  assert.equal(check(undefined),false);
  assert.equal(check(events.concat(events[5])),false);
  assert.equal(check(events.slice(1)),false);
  assert.equal(check([...contact(2,'deemix'),...contact(2,'fermer')]),false);
  for(let n=0;n<events.length;n++) {
    for(const patch of [{type:'pointercancel'},{trusted:false},{pointerType:'mouse'},
      {pointerId:0},{pointerId:8},{target:'sonarr'}]) {
      assert.equal(check(events.with(n,{...events[n],...patch})),false);
    }
  }
});

test('le repos exige trois instants distincts et les coordonnées CSS sans arrondi',()=>{
  const {atRest}=require('./early-close.cjs');
  const dialog={dataset:{module:'airvpn'},open:true,classList:{contains:()=>false},
    getAnimations:()=>[{playState:'finished',pending:false}]};
  const idle={opacity:'1',transform:'none'};
  const probe=(patch={},css={})=>{
    const window={devicePixelRatio:2};
    const timeline={};
    const panel={...dialog,querySelector:()=>({getBoundingClientRect:()=>rect}),...patch};
    const rect={x:22.25,y:10,width:32,height:32};
    const check=require('node:vm').runInNewContext('('+atRest.toString()+')',{
      window,document:{timeline,querySelector:()=>panel},getComputedStyle:()=>({...idle,...css})
    });
    return (at,x=22.25)=>{
      timeline.currentTime=at;
      rect.x=x;
      return check('airvpn');
    };
  };
  const check=probe();
  assert.equal(check(1),false);
  assert.equal(check(1),false);
  assert.equal(check(2),false);
  assert.equal(check(3,22.26),false);
  assert.equal(check(4,22.26),false);
  assert.equal(check(5,22.26),true);
  const refused=(...args)=>{
    const call=probe(...args);
    assert.deepEqual([call(1),call(2),call(3)],[false,false,false]);
  };
  for(const name of ['moving','closing']) refused({classList:{contains:n=>n===name}});
  for(const a of [{pending:true},{playState:'running'}]) refused({getAnimations:()=>[a]});
  refused({}, {transform:'matrix(1,0,0,1,1.25,0)'});
  refused({}, {opacity:'.99'});
  refused({open:false});
  refused({dataset:{module:'plex'}});
});

test('aucune réception tardive ne devient une fermeture valide, même à mi-vitesse',()=>{
  const {controlledMotion,transportGap}=require('./input-timing.cjs');
  const real={controlled:false,signalMs:168,eventMs:250,receivedMs:250,commandMs:170,bridgeMs:169,
    endMs:285,precisionMs:1,frames:[12,29,46,63,80,97,114,131,147,164,173,190,206,222,239],longTasks:[],
    send:{duration:240,running:true,time:165,rate:1},receipt:null};
  const action={...real,controlled:true,send:{...real.send,rate:.5,time:132},
    receipt:{duration:240,running:true,time:174,rate:.5}};
  assert.equal(transportGap(real),true);
  assert.equal(controlledMotion(real),false);
  assert.equal(controlledMotion(action),false);
  for(const ms of [null,NaN,167,240,250]) assert(!controlledMotion({...action,receivedMs:ms}));
  const good={...action,receivedMs:197,eventMs:196};
  assert.equal(controlledMotion(good),true);
  assert.equal(transportGap(good),false);
  assert(controlledMotion({...good,receivedMs:168,eventMs:168}));
  for(const field of [{duration:241},{running:false},{time:131},{time:240},{time:NaN},{rate:0},{rate:1}])
    assert.equal(controlledMotion({...good,receipt:{...good.receipt,...field}}),false);
  for(const patch of [{signalMs:240},{eventMs:230},{precisionMs:NaN},{bridgeMs:null},{longTasks:[{at:169,ms:128}]},
    {frames:[]},{frames:[171,172,236]},{frames:[168,168]},{commandMs:159},{send:null},{receivedMs:283},{endMs:200},{commandMs:239},{longTasks:[{at:250,ms:69}],receivedMs:251}])
    assert.equal(transportGap({...real,...patch}),false);
});

test('la confirmation exige une preuve neuve en temps réel sur le même scénario',async()=>{
  const {pairTrials}=require('./input-timing.cjs');
  const run=async(flags,qualify)=>{
    const calls=[];
    const next=controlled=>{
      calls.push(controlled);
      return {passed:flags.shift(),timing:{controlled}};
    };
    const result=await pairTrials(next(false),next(true),()=>qualify,()=>next(false));
    return {calls,result};
  };
  const ok=await run([true,true],false);
  assert.deepEqual(ok.calls,[false,true]);
  assert(ok.result.passed && !ok.result.confirmation);
  const late=await run([false,true,true],true);
  assert.deepEqual(late.calls,[false,true,false]);
  assert(!late.result.real.passed && late.result.functional.passed && late.result.confirmation.passed);
  assert(late.result.passed);
  for(const [flags,eligible] of [[[false,true],false],[[true,false],false],[[false,false],true],[[false,true,false],true]]){
    const failure=await run(flags,eligible);
    assert(!failure.result.passed);
    assert(failure.calls.length<=3);
  }
});

test('la pose à la réception peut être celle de l’envoi mais doit dépasser celle de la visée',()=>{
  const {controlledHit,eligible}=require('./moving-close.cjs');
  const pose={duration:240,running:true,time:133,rate:.5};
  const sample={engine:'chromium',viewport:'compact',id:'deemix',visible:true,siblings:true,focus:true,
    down:{ms:149,hit:true,moving:true,width:282,arrival:.989},clicked:true,closed:true,returned:'deemix',
    aimMs:103,aimEffectMs:100,aim:{width:280,arrival:.98},
    timing:{controlled:true,signalMs:129,receivedMs:149,eventMs:149,send:pose,receipt:{...pose,rate:.5}}};
  const check=(patch={},down={})=>controlledHit({...sample,...patch,down:{...sample.down,...down}},'deemix');
  assert.equal(check(),true);
  assert(!check({},{width:280,arrival:.98}));
  assert(!check({},{moving:false}));
  assert(!check({},{ms:240}));
  assert(!check({},{hit:false}));
  for(const field of [{aimEffectMs:133},{aimEffectMs:99},{returned:'plex'},{visible:false},{focus:false},
    {closed:false},{clicked:false},{timing:{...sample.timing,receipt:{...pose,rate:.5,time:240}}}])
    assert(!check(field));
  assert(!eligible({...sample,frames:1,framesSeen:[{}]}));
});

test('le fond à cadence maîtrisée conserve les deux bornes et le contrôle de croissance',()=>{
  const {dismissErrors}=require('./measure-interactions.cjs');
  const pose={duration:240,running:true,time:65,rate:.5};
  const sample={opening:[60,172,251],closing:[253,182,50],early:true,
    action:{width:253,moving:true,trusted:true,direct:true,elapsedMs:91},
    focusInside:true,focusReturned:true,closed:true,timing:{controlled:true,
      send:pose,receipt:{...pose,time:70},signalMs:70,receivedMs:91}};
  assert.deepEqual(dismissErrors(sample),[]);
  for(const patch of [{receivedMs:240},{receipt:null},{receipt:{...pose,running:false}},
    {receipt:{...pose,rate:1}},{receipt:{...pose,time:240}}]) {
    assert(dismissErrors({...sample,timing:{...sample.timing,...patch}}).length);
  }
  for(const patch of [{elapsedMs:240},{moving:false},{trusted:false},{direct:false},{width:60}])
    assert(dismissErrors({...sample,action:{...sample.action,...patch}}).length);
});

test('une ouverture saccadée ou un contact déjà reçu à temps excluent une confirmation',()=>{
  const {transportGap}=require('./input-timing.cjs');
  const times=[12,29,46,63,80,97,114,131,148,165,182,199,216,233,249,266];
  const timing={controlled:false,send:{duration:240,running:true,time:166,rate:1},
    signalMs:167,bridgeMs:169,commandMs:170,precisionMs:1,eventMs:272,receivedMs:273,
    endMs:275,frames:times,longTasks:[]};
  const down={eventMs:251,elapsedMs:252};
  assert(transportGap(timing,down));
  assert(!transportGap({...timing,frames:times.slice(6)},down));
  assert(!transportGap({...timing,longTasks:[{at:4,ms:86}]},down));
  assert(!transportGap({...timing,frames:times.filter(t=>t<45 || t>117)},down));
  assert(!transportGap({...timing,signalMs:228,bridgeMs:229,commandMs:230,eventMs:242,
    receivedMs:242,frames:[230,239],longTasks:[{at:2,ms:205}]}));
  assert(!transportGap({...timing,signalMs:228,bridgeMs:229,commandMs:230,eventMs:242,
    receivedMs:242,frames:times.slice(0,-2)}));
  for (const contact of [{eventMs:210,elapsedMs:210},{eventMs:236,elapsedMs:244},
      {eventMs:250,elapsedMs:210},{eventMs:251,elapsedMs:270+25},{eventMs:300,elapsedMs:300},{}])
    assert(!transportGap(timing,contact));
});
