'use strict';
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const {createHash} = require('node:crypto');
const {parseArgs} = require('node:util');
const {directGestures,inputTiming,compatibilityCross,counts,motionProfile}=require('./input-timing.cjs');

// node tests/measure.cjs SORTIE_DEMO DOSSIER_NEUF [--actions | --alerts [--compatibility] [--compare AVANT/report.json]]
// La comparaison reprend les JSON de la première passe, même si la démo a été régénérée.
const origin = 'https://mock.test';
const viewports = {desktop:[1440,910], portrait:[390,844], landscape:[844,390], compact:[320,568]};
const historicalPriority = Object.freeze(['cpu','plex','airvpn','bookorbit','radarr','deemix','sonarr']);
// Identifiants triés du protocole 2. La liste mesurée ne peut pas servir de référence à elle-même.
const historicalIds = [...historicalPriority,'c411','dockhand','dsm','freebox-delta','myelectricaldata',
  'raid','ram','releases','seerr','storage','tautulli','weather'].sort();
const marker = '.next-portal-rust';

// Contrat de la démo, indépendant du code de la grille mesurée.
const reference=['cpu','ram','raid','settings','storage','dockhand',null,'beszel','freebox-delta',
  null,'homebridge','myelectricaldata','weather','freetv',null,'dsm','tautulli','releases','clock',
  'plex','seerr','bookorbit','agregarr','freshrss','posterizarr','radarr','sonarr','c411',null,
  'prowlarr','deemix','github',null,'cloudflare','airvpn','c411-site','alerts'];
const natives=['clock','weather','alerts','settings'];
const positionsPath='/api/positions';

function readCatalog(text) {
  const [header,...lines]=text.trimEnd().split('\n');
  assert.equal(header,'catalog-v1');
  const catalog=new Map(lines.map(line=>{
    const [id,encoded]=line.split(' ');
    return [id,JSON.parse(Buffer.from(encoded,'base64'))];
  }));
  assert.equal(catalog.size,lines.length,'Module en double');
  return catalog;
}

function themeImage(name) {
  const file=path.join(__dirname,'..','site','themes',name);
  assert(fs.lstatSync(file).isFile() && fs.realpathSync(file)===file,'Décor de démo non régulier');
  return fs.readFileSync(file);
}

// Le rang public compte les null et la case libre occupée par la date. Le rang dans le manifeste réserve les
// cinq premières images aux cases libres, puis les suivantes aux absences.
function gridService(catalog,read=themeImage) {
  const positions=reference.map(id=>natives.includes(id) || catalog.has(id)?id:null).with(14,'date');
  const files=new Map([[positionsPath,Buffer.from(JSON.stringify({positions}))]]);
  const {theme_decor:theme='espace'}=catalog.get('clock')?.interface?.apparence ?? {};
  assert(theme===null || ['espace','nature'].includes(theme),'Collection de démo inconnue');
  if (theme) {
    let rank=0,free=0,reserved=5;
    const number=i=>String(i).padStart(2,'0')+'.webp';
    for (const [i,id] of positions.entries()) if (!id || id==='date') {
      const image=reference[i]===null?++free:++reserved;
      files.set('/decors/'+theme+'/'+number(++rank),read(theme+'/'+number(image)));
    }
  }
  return {positions,files,resolve(url) {
    const name=new URL(url).pathname;
    if (url===origin+name) return files.get(name);
  }};
}

function prepare(input, output, compare) {
  const root = fs.realpathSync(input);
  const destination = path.join(fs.realpathSync(path.dirname(path.resolve(output))), path.basename(path.resolve(output)));
  const previous = compare && JSON.parse(fs.readFileSync(compare, 'utf8'));
  const source = compare ? fs.realpathSync(path.join(path.dirname(compare), 'fixtures')) : root;
  for (const dir of new Set([root, source])) {
    assert.equal(fs.readFileSync(path.join(dir, marker), 'utf8'), 'isolated');
    assert(!destination.startsWith(dir + path.sep), 'Choisir un dossier extérieur à la démo');
  }
  for (let dir = path.dirname(destination); dir !== path.dirname(dir); dir = path.dirname(dir)) {
    assert(!fs.existsSync(path.join(dir, '.git')), 'Choisir un dossier extérieur au dépôt');
  }
  const files = new Map();
  function collect(dir, prefix = '/') {
    for (const entry of fs.readdirSync(dir, {withFileTypes:true})) {
      if (entry.name.startsWith('.')) continue;
      const file = path.join(dir, entry.name);
      if (entry.isDirectory()) collect(file, prefix + entry.name + '/');
      else if (entry.isFile() && !(prefix === '/' && entry.name.endsWith('.json'))) {
        files.set(prefix + entry.name, file);
      }
    }
  }
  collect(root);
  // Séparer le code, les styles et les ressources des relevés JSON rejoués.
  for (const [name,file] of files) {
    assert(!/^\/(?:api|decors|themes)\//.test(name),'Ressource hors projection');
    files.set(name,fs.readFileSync(file));
  }
  const grid=files.has('/portal/grille.js') && gridService(readCatalog(files.get('/portal/modules.txt').toString()));
  if (grid) for (const [name,bytes] of grid.files) files.set(name,bytes);
  const assets = createHash('sha256');
  for (const name of [...files.keys()].sort()) {
    const bytes = files.get(name);
    assets.update(name + '\0' + bytes.length + '\0').update(bytes);
  }
  const application = {files:files.size, sha256:assets.digest('hex')};
  const data = new Map();
  const hash = createHash('sha256');
  for (const name of fs.readdirSync(source).sort()) {
    const file = path.join(source, name);
    if (!name.endsWith('.json') || !fs.lstatSync(file).isFile()) continue;
    const bytes = fs.readFileSync(file);
    data.set(name, bytes);
    hash.update(name + '\0' + bytes.length + '\0').update(bytes);
  }
  const {timestamp} = JSON.parse(data.get('cadrans.json'));
  assert(Number.isSafeInteger(timestamp) && timestamp > 0, 'Horodatage de démo absent');
  const fixtures = {timestamp, sha256:hash.digest('hex')};
  if (previous) assert.deepEqual(fixtures, previous.fixtures, 'Données de référence modifiées');
  fs.mkdirSync(destination, {mode:0o700});
  // Servir exactement les octets qui ont été mesurés, même si la sortie
  // d'origine est régénérée pendant la passe.
  for (const [name,bytes] of files) {
    const file = path.join(destination, 'application', name.slice(1));
    fs.mkdirSync(path.dirname(file), {recursive:true, mode:0o700});
    fs.writeFileSync(file, bytes, {mode:0o600});
    files.set(name,file);
  }
  const snapshots = path.join(destination, 'fixtures');
  fs.mkdirSync(snapshots, {mode:0o700});
  fs.writeFileSync(path.join(snapshots, marker), 'isolated', {mode:0o600});
  for (const [name, bytes] of data) {
    const file = path.join(snapshots, name);
    fs.writeFileSync(file, bytes, {mode:0o600});
    files.set('/' + name, file);
  }
  function resolve(url) {
    const target = new URL(url);
    if (grid && grid.files.has(target.pathname) && !grid.resolve(url)) return;
    if (target.origin === origin) return files.get(target.pathname === '/' ? '/index.html' : target.pathname);
  }
  return {resolve, fixtures, application, destination, previous, grid};
}

function provenance({application, previous}, protocol, playwright) {
  const metadata = {protocol, playwright, platform:process.platform + '-' + process.arch, viewports, application};
  if (!previous) return metadata;
  // Les premiers rapports ne consignaient pas le site mesuré. La sonde froide
  // d'origine omettait aussi les dimensions et la plateforme. Ne rien inférer.
  const historical = (protocol === 2 && previous.protocol === 1) ||
    (protocol === 'early-close/2' && previous.protocol === 'early-close/1');
  assert(historical || previous.protocol === protocol, 'Protocole incompatible');
  const unverified = [];
  if (historical && !previous.application) unverified.push('application');
  else assert(/^[a-f0-9]{64}$/.test(previous.application?.sha256), 'Rapport sans empreinte applicative');
  for (const key of ['playwright','platform','viewports']) {
    if (previous.protocol === 'early-close/1' && key !== 'playwright' && previous[key] == null) {
      unverified.push(key);
    } else assert.deepEqual(metadata[key], previous[key], 'Comparaison incompatible, vérifier ' + key);
  }
  metadata.reference = {protocol:previous.protocol, application:previous.application ?? null, unverified};
  if (unverified.length) {
    metadata.reference.note = 'Rapport historique. Champs absents de la référence et non vérifiables — ' + unverified.join(', ');
    console.warn(metadata.reference.note);
  }
  return metadata;
}

// T8 utilise la projection publique du collecteur. Contrôler les copies figées
// par prepare, y compris les JSON de la référence lors d’une comparaison.
function alertProjection(demo) {
  const read = name => {
    const file = demo.resolve(origin + '/' + name);
    assert(file,'Projection Alertes incomplète');
    return fs.readFileSync(file,'utf8');
  };
  const spec = JSON.parse(read('modules/alerts/module.json'));
  assert.deepEqual(spec.dial.slice(0,2),['alerts','Alertes']);
  assert.deepEqual(spec.assets,['widget.js','style.css']);
  assert(!spec.url && spec.placement?.order === 31,'Activation du cadran Alertes incorrecte');
  const hash = createHash('sha256');
  for (const name of spec.assets) hash.update(read('modules/alerts/' + name));
  assert.equal(spec.revision,hash.digest('hex').slice(0,16),'Ressources Alertes incohérentes');
  const catalog = readCatalog(read('portal/modules.txt'));
  assert.deepEqual(catalog.get('alerts'),spec,'Manifeste Alertes incohérent');
  // Le module commun des ajouts ne crée pas de cadran. L’horloge ne s’ouvre pas.
  const keys = [...catalog.keys()].filter(id => id !== 'additions').sort();
  const ids = keys.filter(id => id !== 'clock' && catalog.get(id).assets.includes('widget.js'));
  if (demo.grid) {
    keys.push('settings','date');
    keys.sort();
    assert.deepEqual(keys,demo.grid.positions.filter(Boolean).sort(),'Catalogue et cases actives incohérents');
  } else assert.equal(keys.length,31);
  assert.equal(ids.length,20);
  assert.deepEqual(ids,[...historicalIds,'alerts'].sort(),'Fenêtres natives inattendues');
  const {alerts} = JSON.parse(read('cadrans.json'));
  const start = demo.fixtures.timestamp;
  assert(alerts?.summary && alerts.title && alerts.updatedAt === start,'Rapport de démo absent');
  assert(Number.isSafeInteger(alerts.validUntil) && alerts.validUntil > start && alerts.validUntil <= start + 180);
  assert.equal(alerts.level,'ok');
  assert.equal(alerts.title,'Aucune anomalie détectée');
  for (const key of ['verified','resources','incidents','recoveries']) assert(Array.isArray(alerts[key]));
  assert(alerts.verified.length && alerts.resources.length && !alerts.incidents.length && !alerts.recoveries.length);
  return {keys, ids, title:alerts.title, summary:alerts.summary};
}

function checkSamples(samples, sequences) {
  const order = Object.entries(sequences).flatMap(([phase,ids]) => ids.map(id => [phase,id]));
  assert(Array.isArray(samples),'Tableau des échantillons absent');
  assert.deepEqual(samples.map(s => [s.phase,s.id]),order,'Ordre des échantillons incompatible');
}

function measurement(demo, version, alerts = false) {
  const metadata = provenance(demo, alerts ? 'alerts/2' : 2, version);
  const priority = alerts ? [...historicalPriority,'alerts'] : historicalPriority;
  if (demo.previous) assert.deepEqual(priority, demo.previous.priority, 'Séquence de fenêtres incompatible');
  const mode = {metadata, priority, expected:alerts ? alertProjection(demo) : null, positions:demo.grid?.positions};
  if (demo.previous) {
    // Un profil identique ne garantit pas que la passe a parcouru toutes les fenêtres.
    const {results} = demo.previous;
    assert(Array.isArray(results) && results.length,'Résultats de référence absents');
    const seen = new Set();
    for (const {engine,viewport,startup,samples} of results) {
      const key = engine + '/' + viewport;
      assert(!seen.has(key),'Résultat de référence en double');
      seen.add(key);
      const errors = [];
      const sequences = phases(startup,mode,errors);
      assert.equal(errors.length,0,'Grille de référence incompatible');
      checkSamples(samples,sequences);
      assert(samples.every(s => s.id !== 'alerts' || s.alertsRendered),'Bilan de référence absent');
    }
  }
  return mode;
}

// Observer les positions peintes une fois la grille stabilisée, avant tout survol.
function alertGrid(modern) {
  const rows = [...document.querySelectorAll('nav > div:not([hidden])')];
  const keys = row => [...row.children].map(node => node.dataset.key ?? null);
  const position = id => {
    const box = document.querySelector('nav [data-key="' + id + '"] .bubble').getBoundingClientRect();
    return {x:box.x+box.width/2, y:box.y+box.height/2, size:box.width};
  };
  const dial = document.querySelector('nav button[data-key=alerts][aria-haspopup=dialog]');
  const positions=rows.flatMap(keys);
  return {
    keys:modern?positions.filter(Boolean):positions, center:keys(rows[Math.floor(rows.length/2)]),
    ...(modern && {positions,height:innerHeight,
      inert:rows.flatMap(row=>[...row.children]).every((n,i)=>n.dataset.position===String(i) && (n.dataset.key ||
        (n.matches('span.hex-decor[aria-hidden=true]') && n.tabIndex<0 && getComputedStyle(n).pointerEvents==='none' &&
          !n.querySelector('a,button,[tabindex],.caption,.orbit-edge,.grid-glint'))))}),
    clock:position('clock'), plex:position('plex'), width:innerWidth,
    active:document.documentElement.dataset.motion !== 'off' && dial?.dataset.level === 'ok' &&
      dial.querySelector('.caption')?.innerText === 'Alertes' && !dial.hasAttribute('href')
  };
}

function phases({motion, dials, ids, grid}, {expected, priority, positions}, errors) {
  assert(motion, 'Animations désactivées');
  if (positions) {
    assert.equal(dials,37,'Grille de démo incomplète');
    assert.deepEqual(ids,[...historicalIds,'alerts','settings'].sort(),'Fenêtres de démo inattendues');
    assert.deepEqual(positions,(positions.includes('github')?reference:reference.with(31,null)).with(14,'date'),'Réservations de démo incorrectes');
    assert.deepEqual(grid.positions,positions,'Ordre des 37 cases incorrect');
    assert.deepEqual(grid.keys,positions.filter(Boolean),'Cadrans visibles incorrects');
    assert(grid.inert,'Décor actif ou case déplacée');
    assert(Math.abs(grid.clock.y-grid.height/2)<=1,'Horloge décentrée');
    // Conserver les séries comparables. L’accès privé de Réglages n’est
    // jamais sollicité, ni le repli Alertes sans bilan dans la série T1.
    ids=ids.filter(id=>id!=='settings' && (expected || id!=='alerts'));
  }
  if ((!positions && dials !== (expected ? 31 : 30)) || ids.length !== (expected ? 20 : 19)) errors.push('Grille de démo incomplète');
  else if (!expected) assert.deepEqual(ids,historicalIds,'Fenêtres historiques incompatibles');
  assert(ids.every(id => /^[a-z0-9-]+$/.test(id)), 'Identifiant de fenêtre invalide');
  if (expected) {
    assert.deepEqual(ids,expected.ids,'Fenêtres de la projection Alertes incorrectes');
    assert.deepEqual([...grid.keys].sort(),expected.keys,'Cadrans visibles incorrects');
    assert(grid.active && grid.keys.at(-1) === 'alerts','Alertes doit être actif en dernière position');
  }
  if (expected || positions) {
    const {center,clock,plex,width} = grid;
    const index = Math.floor((center.length-1)/2);
    assert.deepEqual(center.slice(index,index+2),['clock','plex'],'Couple central déplacé');
    // En portrait l’horloge occupe le milieu d’une rangée impaire.
    const x = center.length % 2 ? clock.x : (clock.x+plex.x)/2;
    assert(Math.abs(x-width/2) <= 1 && Math.abs(clock.y-plex.y) < 1 &&
      plex.x > clock.x && plex.x-clock.x < clock.size*2.7,'Couple central désaligné');
    assert(clock.size > 0 && plex.size > 0 &&
      Math.hypot(plex.x-clock.x,plex.y-clock.y) >= (clock.size+plex.size)/2-1,'Chevauchement du couple central');
  }
  return {first:[...new Set([...priority,...ids])], reopen:[...priority,...priority], early:priority};
}

function quantile(values, q) {
  const sorted = values.filter(Number.isFinite).sort((a,b) => a-b);
  return sorted[Math.ceil(sorted.length*q)-1] ?? null;
}

function differences(before, after) {
  return Object.fromEntries(Object.entries(after).map(([key, value]) => [key,
    Number.isFinite(before[key]) && Number.isFinite(value) ? value-before[key] : null]));
}

function cls(entries) {
  if (!entries) return null;
  let start, last, score = 0, worst = 0;
  for (const {startTime, value, hadRecentInput} of entries) {
    if (hadRecentInput) continue;
    if (start == null || startTime-last >= 1000 || startTime-start >= 5000) {
      start = startTime;
      score = 0;
    }
    last = startTime;
    score += value;
    worst = Math.max(worst, score);
  }
  return worst;
}

function summarize({samples, requests, metrics, errors, startup, shifts, longTasks}) {
  const first = samples.filter(s => s.phase === 'first');
  const early = samples.filter(s => s.phase === 'early');
  const repeat = samples.filter(s => s.phase === 'reopen');
  const stable = [...first, ...repeat];
  const frames = stable.flatMap(s => s.frames ?? []);
  const failed = s => !s.hitTest || !s.downHit || !s.closeHit || !s.closed;
  const focus = samples.filter(s => s.closed);
  const change = key => {
    const a = metrics.first?.[key], b = metrics.reopen?.[key];
    return repeat.length && Number.isFinite(a) && Number.isFinite(b) ? b-a : null;
  };
  const count = (values, predicate) => values.length ? values.filter(predicate).length : null;
  return {
    firstSamples:first.length, reopenSamples:repeat.length, earlySamples:early.length,
    stableSamples:stable.length, frameIntervals:frames.length, focusChecks:focus.length,
    readyMs:startup?.readyMs ?? null, stableMs:startup?.stableMs ?? null,
    firstContentP50Ms:quantile(first.map(s => s.contentMs), .5),
    firstContentP95Ms:quantile(first.map(s => s.contentMs), .95),
    reopenContentP50Ms:quantile(repeat.map(s => s.contentMs), .5),
    firstFrameP95Ms:quantile(stable.map(s => s.firstFrameMs), .95),
    openStableP50Ms:quantile(stable.map(s => s.stableMs), .5),
    closeP95Ms:quantile(stable.map(s => s.closeMs), .95),
    frameP95Ms:quantile(frames, .95), frameMaxMs:quantile(frames, 1),
    framesOver33ms:count(frames, ms => ms > 33.33),
    maxLayoutDriftPx:quantile(stable.map(s => s.layoutDriftPx), 1),
    cls:cls(shifts), longTasks:longTasks?.length ?? null,
    earlyMisses:count(early,failed), earlyLate:count(early,s => !s.moving),
    stableMisses:count(stable,failed), focusFailures:count(focus,s => !s.focusReturned),
    startupRequests:count(requests,r => r.phase === 'startup'),
    requests:requests.length || null, bytes:requests.length ? requests.reduce((n,r) => n+r.bytes, 0) : null,
    reopenSheetRequests:repeat.length ? count(requests,r =>
      r.phase === 'reopen' && /^\/(?:details-|nouveautes\.)/.test(r.path)) : null,
    cpuThreadMs:change('ThreadTime') == null ? null : change('ThreadTime')*1000,
    reopenHeapDeltaBytes:change('JSHeapUsedSize'), reopenNodeDelta:change('Nodes'),
    reopenListenerDelta:change('JSEventListeners'), errors:errors.length
  };
}

// Les lignes d'encre représentent les centres des pixels, d'où les deux
// demi-pixels. Décider avant de diviser, puis convertir pour le diagnostic.
function clockAlignment({edgeTop,edgeBottom,faceHeight},h,[first,last]) {
  const offset=(first+last+1)*faceHeight-(edgeTop+edgeBottom)*h;
  const scale=2*faceHeight;
  return {withinPixel:scale>0 && Math.abs(offset)<=scale,delta:offset/scale};
}

module.exports = {driverReadback, prepare, provenance, quantile, differences, cls, summarize, origin, viewports, localPage, gridService, readCatalog,
  clockAlignment,
  measurement, phases, defects, gestureRelay, parseOptions, actionProfile, actionCounts, actionResult};

// Exécuté dans le navigateur. Les dates de navigation, de clic et de rendu utilisent
// la même horloge monotone, indépendante des allers-retours avec Playwright.
function instrument(expected) {
  const probe = window.measure = {startup:{}};
  const actions=expected?.actions;
  if (expected) {
    // Conserver les commandes du bilan sans solliciter de voix ni de permission système.
    const blocked = () => { console.error('Action externe inattendue'); throw Error('Action bloquée'); };
    for (const key of ['speechSynthesis','SpeechSynthesisUtterance'])
      Object.defineProperty(window,key,{get:blocked});
    Object.defineProperty(window,'Notification',{value:class {
      static permission = 'default';
      static requestPermission = blocked;
      constructor() { blocked(); }
    }});
    Object.defineProperty(navigator,'mediaDevices',{value:undefined});
  }
  if (!actions) for (const [type, key] of [['layout-shift','shifts'], ['longtask','longTasks']]) {
    probe[key] = null;
    if (!PerformanceObserver.supportedEntryTypes.includes(type)) continue;
    probe[key] = [];
    new PerformanceObserver(list => {
      for (const {startTime, value, hadRecentInput, duration} of list.getEntries()) {
        probe[key].push({startTime, value, hadRecentInput, duration});
      }
    }).observe({type, buffered:true});
  }
  const grid = new MutationObserver(() => {
    const nav = document.querySelector('nav.ready');
    if (!nav) return;
    grid.disconnect();
    probe.startup.readyMs = performance.now();
    requestAnimationFrame(function finish() {
      if (moving(nav)) requestAnimationFrame(finish);
      else probe.startup.stableMs = performance.now();
    });
  });
  grid.observe(document, {subtree:true, attributes:true, attributeFilter:['class']});

  const moving = node => node.getAnimations().some(a => a.playState === 'running' || a.pending);
  const button = () => document.querySelector('dialog header button[aria-label="Fermer"]');
  if (actions) {
    probe.contacts=[];
    const record = e => {
      const target=button()?.contains(e.target)?'fermer':e.target.closest('nav [aria-haspopup]')?.dataset.key;
      probe.contacts.push({target,type:e.type,trusted:e.isTrusted,pointerType:e.pointerType,pointerId:e.pointerId});
    };
    for (const type of ['pointerdown','pointerup','pointercancel','click'])
      document.addEventListener(type,record,true);
  }
  let down;
  document.addEventListener('pointerdown', e => {
    down = performance.now();
    const sample = probe.current;
    if (!sample?.point) return;
    sample.closeDownMs = down-sample.start;
    if(probe.compatibility) {
      window.inputProbe.receive(e);
      sample.down=window.inputProbe.pose();
    }
    sample.moving = moving(document.querySelector('dialog'));
    sample.downHit = e.isTrusted && button()?.contains(e.target);
    const r = button().getBoundingClientRect();
    sample.distancePx = Math.hypot(e.clientX-r.x-r.width/2, e.clientY-r.y-r.height/2);
  }, true);
  document.addEventListener('click', e => {
    const start = performance.now();
    if (probe.current?.point) {
      probe.current.closeHit = e.isTrusted && button()?.contains(e.target);
      probe.current.closeClick = start;
      return;
    }
    const trigger = e.target.closest('nav [aria-haspopup]');
    if (!trigger) return;
    const sample = probe.current = {
      start, id:trigger.dataset.key, downToClickMs:start-down, frames:[], layoutDriftPx:0
    };
    if(probe.compatibility) {
      if(!e.isTrusted) throw Error('Départ sans geste authentique');
      window.inputProbe.begin(start);
    }
    const dialog = document.querySelector('dialog');
    const section = dialog.querySelector('section');
    const changes = new MutationObserver(() => {
      const now = performance.now();
      if (!dialog.open) {
        changes.disconnect();
        if (sample.closeClick != null) sample.closeMs = now-sample.closeClick;
        return;
      }
      sample.openMs ??= now-start;
      if (section.childElementCount || /impossible|indisponibles/i.test(section.textContent)) {
        sample.contentMs ??= now-start;
      }
    });
    changes.observe(dialog, {subtree:true, childList:true, attributes:true, attributeFilter:['open']});
    let last, anchor;
    requestAnimationFrame(function frame() {
      if (probe.current !== sample || !dialog.open || sample.point) return;
      const now = performance.now();
      if (last == null) sample.firstFrameMs = now-start;
      else sample.frames.push(now-last);
      last = now;
      // Les offsets ignorent la transformation de zoom volontaire. Ils permettent
      // aussi de déceler le décalage d'un en-tête quand WebKit n'expose pas le CLS.
      const close = button();
      const x = dialog.offsetLeft+close.offsetLeft, y = dialog.offsetTop+close.offsetTop;
      anchor ??= {x,y};
      sample.layoutDriftPx = Math.max(sample.layoutDriftPx, Math.hypot(x-anchor.x, y-anchor.y));
      if (sample.contentMs != null) sample.contentFrameMs ??= now-start;
      if (probe.early && sample.openMs != null && now-start>=100) {
        // Même départ précoce en T8 fonctionnel. Attendre la croix visible,
        // sans exiger une cadence ni corriger la visée après son émission.
        if (actions && !close.checkVisibility({opacityProperty:true,visibilityProperty:true}))
          return requestAnimationFrame(frame);
        if(!probe.compatibility) {
          window.earlyTarget(probe.aim());
          return;
        }
        // Garder les coordonnées figées après 100 ms de l'effet. Une image
        // distincte doit précéder le geste, comme dans la série à une trame.
        const clock=window.inputProbe;
        if(now-start<480 && clock.time()<100) return requestAnimationFrame(frame);
        sample.aimMs=performance.now()-start;
        sample.aimEffectMs=clock.time();
        sample.aimTime=document.timeline.currentTime;
        const point=probe.aim();
        sample.aim=clock.pose();
        sample.framesSeen=[];
        clock.steer();
        requestAnimationFrame(function next() {
          const time=document.timeline.currentTime;
          if(time>sample.aimTime)sample.framesSeen.push({time});
          else if(performance.now()-start<480)return requestAnimationFrame(next);
          sample.dispatchTime=time;
          sample.dispatchMs=performance.now()-start;
          clock.signal();
          window.earlyTarget(point);
        });
        return;
      }
      if (!probe.early && sample.contentMs != null && sample.frames.length && !moving(dialog)) {
        sample.stableMs = now-start;
        return;
      }
      requestAnimationFrame(frame);
    });
  }, true);
  probe.aim = () => {
    const sample = probe.current;
    const dialog = document.querySelector('dialog');
    const section = dialog.querySelector('section');
    const close = button();
    const {x,y,width,height} = close.getBoundingClientRect();
    sample.point = {x:x+width/2, y:y+height/2, width, height};
    sample.hitTest = close.contains(document.elementFromPoint(sample.point.x, sample.point.y));
    sample.focusInside = dialog.contains(document.activeElement);
    sample.focusClose = document.activeElement === close;
    if (actions) {
      sample.module=dialog.dataset.module;
      sample.visible=dialog.open && !document.hidden && width>0 && height>0 &&
        close.checkVisibility({opacityProperty:true,visibilityProperty:true});
      sample.content=section.childElementCount>0;
      sample.loading=dialog.hasAttribute('data-sheet') && section.textContent==='Chargement…';
    }
    // Les décors de fond peuvent déborder de la boîte rognée du dialogue.
    // Signaler séparément le débordement des éléments manipulables.
    const header = dialog.querySelector('header');
    sample.overflowPx = Math.max(section.scrollWidth-section.clientWidth, header.scrollWidth-header.clientWidth);
    sample.dialogOverflowPx = dialog.scrollWidth-dialog.clientWidth;
    sample.unavailable = /impossible|(?:détails|données) indisponibles|relevé expiré/i.test(section.textContent);
    if (expected && sample.id === 'alerts') {
      const intro = section.querySelector('.alerts-intro[data-level=ok]');
      sample.alertsRendered = dialog.dataset.module === 'alerts' &&
        intro?.querySelector('h3')?.textContent === expected.title &&
        intro?.querySelector('p')?.textContent === expected.summary;
    }
    return sample.point;
  };
}

// Une commande d’ouverture peut être encore en attente côté pilote quand
// la page est prête pour le second geste. Armer une seule réponse du cadre
// principal et exiger le succès des deux commandes Playwright.
async function gestureRelay(page,name,gesture) {
  let pending;
  await page.exposeBinding(name,({frame},value)=>{
    assert.equal(frame,page.mainFrame());
    assert(pending,'Signal de geste inattendu');
    pending.resolve(value);
    pending=null;
  });
  return async open=>{
    assert(!pending);
    const signal=pending=Promise.withResolvers();
    const timer=setTimeout(()=>signal.reject(new Error('Signal de geste absent')),4500);
    try {
      await Promise.all([signal.promise.then(gesture),open()]);
    } finally {
      clearTimeout(timer);
      pending=null;
    }
  };
}

async function earlyMeasureRelay(page,touch,clock) {
  const pair=await gestureRelay(page,'earlyTarget',({x,y})=>{
    assert(Number.isFinite(x) && Number.isFinite(y));
    const close=()=>touch?page.touchscreen.tap(x,y):page.mouse.click(x,y);
    return clock?clock.issue(close):close();
  });
  // Uniquement les ouvertures rapides, après les mesures au repos.
  await page.evaluate(compatibility=>{
    window.measure.early=true;
    window.measure.compatibility=compatibility;
  },Boolean(clock));
  return pair;
}

async function exercise(page, id, phase, touch, screenshot, pair, actions) {
  const trigger = page.locator('nav [aria-haspopup][data-key="' + id + '"]');
  const open=()=>touch?trigger.tap():trigger.click();
  // La visée appartient à la page. Fermer aux coordonnées initiales, sans
  // locator.click() qui pourrait attendre la fin de la trajectoire.
  if (phase === 'early') await pair(open);
  else {
    await open();
    await page.waitForFunction(()=>window.measure.current?.stableMs != null);
    if (phase === 'first') await screenshot(id);
    const {x,y} = await page.evaluate(() => window.measure.aim());
    if (touch) await page.touchscreen.tap(x,y);
    else await page.mouse.click(x,y);
  }
  const dialog = page.locator('dialog[open]');
  try {
    await dialog.waitFor({state:'hidden', timeout:actions?4500:900});
  } catch (e) {
    if (e.name !== 'TimeoutError') throw e;
  }
  const sample = await page.evaluate(() => {
    const s = window.measure.current;
    window.measure.current = null;
    if (window.measure.contacts) s.contacts=window.measure.contacts.splice(0);
    s.closed = !document.querySelector('dialog[open]');
    s.focusReturned = document.activeElement?.dataset.key === s.id;
    const section=document.querySelector('dialog section');
    s.retainedChildren = section.childElementCount;
    if (s.contacts) {
      s.focusReturned &&= document.activeElement.matches('nav [aria-haspopup]');
      s.retainedChildren=section.childNodes.length;
    }
    return s;
  });
  return {...sample, phase};
}

function actionCounts(samples) {
  let attempts=0, rest=0;
  for (const s of samples) {
    if (s.phase!=='early') rest++;
    else attempts+=s.contacts?.filter(e=>e.type==='pointerdown' && e.trusted && e.target==='fermer').length ?? 0;
  }
  return {attempts,rest,performancePassed:null};
}

function defects(s, target, compatibility=false, actions=null) {
  const errors = [];
  if (target && s.id !== target) errors.push('fenêtre différente de la cible');
  if (!s.hitTest || !s.downHit || !s.closeHit) errors.push('clic hors croix');
  if (!s.closed) errors.push('fenêtre encore ouverte');
  if (!s.focusInside || (s.closed && !s.focusReturned)) errors.push('focus perdu');
  if (s.closed && s.retainedChildren) errors.push('contenu conservé après fermeture');
  if (s.id === 'alerts' && !s.alertsRendered) errors.push('bilan attendu absent');
  if (actions) {
    if (!directGestures(s.contacts,target,actions.touch?'touch':'mouse',actions.engine)) errors.push('gestes absents ou hors cible');
    if (!s.visible || s.module!==target) errors.push('cadre ou croix absent');
    // Une fiche peut encore être en cours de chargement lors de la fermeture précoce.
    if (!s.content && !(s.phase==='early' && s.loading)) errors.push('fiche vide');
    if (s.phase==='early' && s.unavailable) errors.push('contenu indisponible');
  }
  if (s.phase === 'early') {
    if (actions) return errors;
    if (!s.moving || (!compatibility && s.closeDownMs!==undefined &&
        !(Number.isFinite(s.closeDownMs) && s.closeDownMs>0 && s.closeDownMs<240)))
      errors.push('clic rapide tardif');
    if(compatibility && (!compatibilityCross(s,1) || !(s.closeDownMs>s.aimMs)))
      errors.push('croix hors mouvement maîtrisé');
  } else {
    if (s.overflowPx > 1) errors.push('débordement horizontal');
    if (s.unavailable) errors.push('contenu indisponible');
  }
  return errors;
}

async function snapshot(cdp) {
  if (!cdp) return null;
  await cdp.send('HeapProfiler.collectGarbage');
  const {metrics} = await cdp.send('Performance.getMetrics');
  const names = ['Nodes','Documents','JSHeapUsedSize','JSEventListeners','ThreadTime',
    'TaskDuration','ScriptDuration','LayoutDuration','RecalcStyleDuration'];
  return Object.fromEntries(metrics.filter(m => names.includes(m.name)).map(m => [m.name,m.value]));
}

// Le compositeur de Chromium peut lire la surface dès un simple gl.clear().
// Un avertissement JavaScript, même de texte identique, a des arguments.
function driverReadback(engine,message) {
  return engine==='chromium' && message.type()==='warning' &&
    message.args().length===0 && message.location().lineNumber===0 &&
    /^\[\.WebGL-0x[\da-fA-F]+\]GL Driver Message \(OpenGL, Performance, GL_CLOSE_PATH_NV, High\): GPU stall due to ReadPixels(?: \(this message will no longer repeat\))?$/.test(message.text());
}

async function localPage(browser, demo, viewport, errors, requestStarted, deviceScaleFactor=1) {
  // Les essais grille et fenêtres emploient directement la démo, sans
  // répertoire de mesures. Seules les mêmes routes publiques sont ouvertes.
  const service=demo.grid ?? (demo.resolve(origin+'/portal/grille.js') &&
    gridService(readCatalog(fs.readFileSync(demo.resolve(origin+'/portal/modules.txt'),'utf8'))));
  const [width,height] = viewports[viewport];
  const touch = viewport !== 'desktop';
  const context = await browser.newContext({
    viewport:{width,height}, hasTouch:touch, isMobile:touch, deviceScaleFactor,
    locale:'fr-FR', timezoneId:'UTC', reducedMotion:'no-preference', serviceWorkers:'block'
  });
  try {
    await context.routeWebSocket('**/*', socket => {
      errors.push('WebSocket bloqué');
      return socket.close();
    });
    const clock = new Date(demo.fixtures.timestamp*1000);
    await context.route('**/*', async route => {
      const request = route.request();
      const url=request.url(),name=new URL(url).pathname;
      const get=request.method()==='GET';
      const publicRoute=/^\/(?:api|decors|themes)\//.test(name);
      const body=get && publicRoute && service && service.resolve(url);
      const file=get && !publicRoute && demo.resolve(url);
      if (!file && !body) {
        errors.push('Requête bloquée ou fichier absent');
        return route.abort();
      }
      const delay = requestStarted(name,body?body.length:fs.statSync(file).size);
      if (delay) await delay;
      const headers={Date:clock.toUTCString()};
      if (body) return route.fulfill({body,contentType:name===positionsPath?'application/json':'image/webp',
        headers:{...headers,'Cache-Control':'no-store'}});
      return route.fulfill({path:file,headers});
    });
    const page = await context.newPage();
    page.setDefaultTimeout(4500);
    page.on('pageerror', e => errors.push('JavaScript ' + e.message));
    const engine=browser.browserType().name();
    let readbacks=0;
    page.on('console', message => {
      if (driverReadback(engine,message)) readbacks++;
      else if (['error','warning'].includes(message.type())) errors.push(message.type() + ' ' + message.text());
    });
    page.once('close',()=>{
      if (readbacks) console.log('NP_WEBGL '+JSON.stringify({engine,viewport,readbacks}));
    });
    page.on('requestfailed', request => errors.push('Échec ' + request.resourceType() + ' ' + request.failure()?.errorText));
    // L’horloge Playwright remplace aussi requestAnimationFrame par un minuteur.
    // Les diagnostics de trajectoire exigent la chronologie native du rendu.
    if(demo.nativeFrames) {
      await page.addInitScript(at=>{
        const now=()=>at;
        globalThis.Date=new Proxy(Date,{
          apply:DateClass=>new DateClass(at).toString(),
          construct:(target,args,ctor)=>Reflect.construct(target,args.length?args:[at],ctor),
          get:(target,key,receiver)=>key==='now'?now:Reflect.get(target,key,receiver)
        });
      },clock.getTime());
    } else await page.clock.setFixedTime(clock);
    return {page, context, touch};
  } catch (e) {
    await context.close();
    throw e;
  }
}

async function run(browser, demo, result, mode) {
  const {engine, viewport, errors, requests, metrics, samples} = result;
  const directory = path.join(demo.destination, engine, viewport);
  fs.mkdirSync(directory, {recursive:true, mode:0o700});
  let phase = 'startup', active;
  const {page, context, touch} = await localPage(browser, demo, viewport, errors, (path, bytes) => {
    requests.push({phase, active, path, bytes});
  });
  try {
    const screenshot = async id => {
      if (mode.actions) return;
      // Laisser notamment la courbe météo se tracer sans bloquer sur les décors en boucle.
      await page.evaluate(() => {
        const node = document.querySelector('dialog[open]') ?? document.querySelector('nav');
        const finite = node.getAnimations({subtree:true}).filter(a =>
          a.playState === 'running' && a.effect?.getComputedTiming().endTime <= 1500);
        return Promise.allSettled(finite.map(a => a.finished)).then(() => undefined);
      });
      const image = await page.screenshot({animations:'allow'});
      fs.writeFileSync(path.join(directory, id + '.png'), image, {mode:0o600});
      result.screenshots++;
    };
    const cdp = !mode.actions && engine === 'chromium' ? await context.newCDPSession(page) : null;
    if (cdp) await cdp.send('Performance.enable');
    if (mode.expected) {
      const {title,summary} = mode.expected;
      await page.addInitScript(instrument,{title,summary,actions:mode.actions});
    } else await page.addInitScript(instrument);
    await page.goto(origin + '/', {timeout:15000});
    await page.waitForFunction(() => window.measure.startup.stableMs != null);
    // nav.ready signale la géométrie. Le premier index est lu séparément.
    // Attendre son rendu, puis contrôler le niveau exact dans alertGrid.
    if (mode.expected) await page.waitForFunction(() =>
      Boolean(document.querySelector('nav.ready button[data-key=alerts][data-level]:not([data-level=unknown])')));
    result.startup = await page.evaluate(() => {
      const navigation = performance.getEntriesByType('navigation')[0];
      return {
        ...window.measure.startup,
        domMs:navigation?.domContentLoadedEventEnd,
        loadMs:navigation?.loadEventEnd,
        fcpMs:performance.getEntriesByName('first-contentful-paint')[0]?.startTime ?? null,
        motion:matchMedia('(prefers-reduced-motion:no-preference)').matches,
        dials:document.querySelectorAll('nav .bubble').length,
        ids:[...document.querySelectorAll('nav [aria-haspopup]')].map(e => e.dataset.key).sort()
      };
    });
    if (mode.expected || mode.positions) result.startup.grid = await page.evaluate(alertGrid,!!mode.positions);
    await screenshot('initial');
    const sequences = phases(result.startup,mode,errors);
    metrics.startup = await snapshot(cdp);
    for (phase of ['first', 'reopen', 'early']) {
      const clock=phase==='early' && mode.compatibility?await inputTiming(page,true,true):null;
      const pair=phase==='early'?await earlyMeasureRelay(page,touch,clock):null;
      for (active of sequences[phase]) {
        const label = phase + '/' + active + ' ';
        try {
          const sample = await exercise(page, active, phase, touch, screenshot, pair, mode.actions);
          if(clock) {
            sample.engine=engine;
            sample.timing=await clock.read();
          }
          samples.push(sample);
          const problems=defects(sample,active,mode.compatibility,mode.actions?{touch,engine}:null);
          sample.passed=!problems.length;
          errors.push(...problems.map(error => label + error));
        } catch (e) {
          errors.push(label + e.message);
          await page.evaluate(() => {
            window.measure.current = null;
            window.measure.contacts?.splice(0);
          });
        }
        // Le résultat est enregistré avant toute récupération.
        if (await page.locator('dialog[open]').count()) {
          await page.keyboard.press('Escape');
          await page.locator('dialog[open]').waitFor({state:'hidden'});
        }
      }
      metrics[phase] = await snapshot(cdp);
    }
    Object.assign(result, await page.evaluate(() => ({
      shifts:window.measure.shifts, longTasks:window.measure.longTasks
    })));
    if (cdp) await cdp.detach();
    checkSamples(samples,sequences);
  } finally {
    await context.close();
  }
}

// Un passage fonctionnel n'est jamais un rapport chronométré de référence.
function actionResult(result) {
  const pick=(row,keys)=>Object.fromEntries(keys.filter(k=>Object.hasOwn(row,k)).map(k=>[k,row[k]]));
  const startup=result.startup && pick(result.startup,['motion','dials','ids','grid']);
  const samples=result.samples.map(s=>pick(s,['id','phase','point','hitTest','downHit','closeHit',
    'contacts','module','visible','content','loading','unavailable','alertsRendered','overflowPx',
    'focusInside','focusClose','focusReturned','closed','retainedChildren','passed']));
  return {...result,startup,samples};
}

function parseOptions(args) {
  const {values, positionals} = parseArgs({args,allowPositionals:true, options:{
    actions:{type:'boolean',default:false},
    compare:{type:'string'}, engine:{type:'string'}, viewport:{type:'string'}, alerts:{type:'boolean'},
    compatibility:{type:'boolean',default:false}
  }});
  if (values.actions) {
    assert(!values.compatibility && values.compare===undefined,'--actions exclut --compatibility et --compare');
    values.alerts=true;
  }
  return {values,positionals};
}

function actionProfile(values,previous) {
  return values.actions?{profile:'actions',performanceMeasured:false}:motionProfile(values.compatibility,previous);
}

async function main() {
  const {values, positionals} = parseOptions(process.argv.slice(2));
  const engines = values.engine ? [values.engine] : ['webkit','chromium'];
  const sizes = values.viewport ? [values.viewport] : Object.keys(viewports);
  assert(positionals.length === 2 && engines.every(e => ['webkit','chromium'].includes(e)) &&
    sizes.every(v => Object.hasOwn(viewports, v)),
  'node tests/measure.cjs DEMO SORTIE [--actions | --alerts [--compatibility] [--compare RAPPORT]] [--engine webkit|chromium] [--viewport desktop|portrait|landscape|compact]');
  const playwright = require('playwright');
  const demo = prepare(...positionals, values.compare);
  const mode = measurement(demo,require('playwright/package.json').version,values.alerts);
  mode.compatibility=values.compatibility;
  mode.actions=values.actions;
  const report = {
    ...mode.metadata,...actionProfile(values,demo.previous),
    fixtures:demo.fixtures, priority:mode.priority, results:[],
    notes:mode.actions?[
      'T8 fonctionnel sur démo locale. Deux réouvertures puis fermeture précoce à coordonnées fixes.',
      'Aucune conclusion sur la cadence, la vitesse du geste ou les délais. WebKit ne mesure pas Safari.'
    ]:[
      'Playwright WebKit ne mesure pas Safari. Les formats mobiles émulent le tactile à DPR 1.',
      'Démo locale interceptée, cache HTTP désactivé, octets des corps de fichiers sans compression.',
      'Les durées partent du clic. Le premier rAF précède la peinture. Les délais réseau réels sont exclus.',
      mode.compatibility
        ? 'Deux tours de réouverture puis une visée après 100 ms d’effet et un appui pendant le mouvement.'
        : 'Deux tours de réouverture puis un clic vers 100 ms. Les échecs sont relevés avant toute récupération.',
      'Les écarts sont après moins avant. Les métriques indisponibles valent null.',
      'Chromium mesure le temps CPU du thread principal et le tas après GC pendant les deux tours de réouverture.'
    ]
  };
  if(mode.compatibility)report.notes.push('Les appuis rapides suivent le mouvement à mi-vitesse. Les durées murales sont diagnostiques.');
  if (mode.expected) report.notes.push('Projection de '+mode.expected.keys.length+
    ' cadrans avec Alertes. Voix et notifications système neutralisées.');
  for (const engine of engines) {
    const browser = await playwright[engine].launch();
    try {
      for (const viewport of sizes) {
        const result = {engine, version:browser.version(), viewport, errors:[], screenshots:0,
          requests:[], metrics:{}, samples:[]};
        const previous = demo.previous?.results.find(r => r.engine === engine && r.viewport === viewport);
        if (demo.previous) assert.equal(result.version, previous?.version, 'Moteur ou format de référence incompatible');
        console.log(engine, viewport, 'en cours');
        try {
          await run(browser, demo, result, mode);
        } catch (e) {
          result.errors.push(e.message);
        }
        result.summary = mode.actions ?
          {samples:result.samples.length,errors:result.errors.length} : summarize(result);
        if (previous) result.delta = differences(summarize(previous), result.summary);
        report.results.push(mode.actions?actionResult(result):result);
        const rapid=report.results.flatMap(r=>r.samples.filter(s=>s.phase==='early'));
        report.counts=mode.actions?actionCounts(report.results.flatMap(r=>r.samples)):
          {...counts(rapid,mode.compatibility),real:mode.compatibility?0:rapid.length,
          controlled:mode.compatibility?rapid.length:0,
          rest:report.results.reduce((n,r)=>n+r.samples.length,0)-rapid.length};
        fs.writeFileSync(path.join(demo.destination, 'report.json'), JSON.stringify(report, null, 2), {mode:0o600});
        console.log(engine, viewport, JSON.stringify(result.summary));
        if (result.errors.length) {
          console.error(result.errors);
          process.exitCode = 1;
        }
      }
    } finally {
      await browser.close();
    }
  }
  assert.equal(report.counts.attempts,engines.length*sizes.length*mode.priority.length);
  console.log(report.profile,report.counts);
}

if (require.main === module) main().catch(e => {
  console.error(e);
  process.exitCode = 1;
});
