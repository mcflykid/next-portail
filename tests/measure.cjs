'use strict';
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const {createHash} = require('node:crypto');
const {parseArgs} = require('node:util');

// node tests/measure.cjs SORTIE_DEMO DOSSIER_NEUF [--compare AVANT/report.json]
// La comparaison reprend les JSON de la première passe, même si la démo a été régénérée.
const origin = 'https://mock.test';
const viewports = {desktop:[1440,910], portrait:[390,844], landscape:[844,390], compact:[320,568]};
const priority = ['cpu','plex','airvpn','bookorbit','radarr','deemix','sonarr'];
const marker = '.next-portal-rust';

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
  const assets = createHash('sha256');
  for (const name of [...files.keys()].sort()) {
    const bytes = fs.readFileSync(files.get(name));
    files.set(name,bytes);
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
    if (target.origin === origin) return files.get(target.pathname === '/' ? '/index.html' : target.pathname);
  }
  return {resolve, fixtures, application, destination, previous};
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

module.exports = {prepare, provenance, quantile, differences, cls, summarize, origin, viewports, localPage};

// Exécuté dans le navigateur. Les dates de navigation, de clic et de rendu utilisent
// la même horloge monotone, indépendante des allers-retours avec Playwright.
function instrument() {
  const probe = window.measure = {startup:{}};
  for (const [type, key] of [['layout-shift','shifts'], ['longtask','longTasks']]) {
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
  let down;
  document.addEventListener('pointerdown', e => {
    down = performance.now();
    const sample = probe.current;
    if (!sample?.point) return;
    sample.closeDownMs = down-sample.start;
    sample.moving = moving(document.querySelector('dialog'));
    sample.downHit = button()?.contains(e.target);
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
      if (sample.contentMs != null) {
        sample.contentFrameMs ??= now-start;
        if (sample.frames.length && !moving(dialog)) {
          sample.stableMs = now-start;
          return;
        }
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
    // Les décors de fond peuvent déborder de la boîte rognée du dialogue.
    // Signaler séparément le débordement des éléments manipulables.
    const header = dialog.querySelector('header');
    sample.overflowPx = Math.max(section.scrollWidth-section.clientWidth, header.scrollWidth-header.clientWidth);
    sample.dialogOverflowPx = dialog.scrollWidth-dialog.clientWidth;
    sample.unavailable = /impossible|(?:détails|données) indisponibles|relevé expiré/i.test(section.textContent);
    return sample.point;
  };
}

async function exercise(page, id, phase, touch, screenshot) {
  const early = phase === 'early';
  const trigger = page.locator('nav [aria-haspopup][data-key="' + id + '"]');
  if (touch) await trigger.tap();
  else await trigger.click();
  // Ne pas utiliser locator.click() sur la croix. Il attendrait la fin du mouvement
  // et réessaierait les clics manqués, ce qui ferait disparaître le défaut recherché.
  await page.waitForFunction(early => {
    const sample = window.measure.current;
    return sample?.openMs != null && (early ? performance.now()-sample.start >= 100 : sample.stableMs != null);
  }, early);
  if (phase === 'first') await screenshot(id);
  const {x,y} = await page.evaluate(() => window.measure.aim());
  if (touch) await page.touchscreen.tap(x,y);
  else await page.mouse.click(x,y);
  const dialog = page.locator('dialog[open]');
  try {
    await dialog.waitFor({state:'hidden', timeout:900});
  } catch (e) {
    if (e.name !== 'TimeoutError') throw e;
  }
  const sample = await page.evaluate(() => {
    const s = window.measure.current;
    window.measure.current = null;
    s.closed = !document.querySelector('dialog[open]');
    s.focusReturned = document.activeElement?.dataset.key === s.id;
    s.retainedChildren = document.querySelector('dialog section').childElementCount;
    return s;
  });
  return {...sample, phase};
}

function defects(s) {
  const errors = [];
  if (!s.hitTest || !s.downHit || !s.closeHit) errors.push('clic hors croix');
  if (!s.closed) errors.push('fenêtre encore ouverte');
  if (!s.focusInside || (s.closed && !s.focusReturned)) errors.push('focus perdu');
  if (s.closed && s.retainedChildren) errors.push('contenu conservé après fermeture');
  if (s.phase === 'early') {
    if (!s.moving) errors.push('clic rapide tardif');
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

async function localPage(browser, demo, viewport, errors, requestStarted) {
  const [width,height] = viewports[viewport];
  const touch = viewport !== 'desktop';
  const context = await browser.newContext({
    viewport:{width,height}, hasTouch:touch, isMobile:touch, deviceScaleFactor:1,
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
      const file = request.method() === 'GET' && demo.resolve(request.url());
      if (!file) {
        errors.push('Requête bloquée ou fichier absent');
        return route.abort();
      }
      const delay = requestStarted(new URL(request.url()).pathname, fs.statSync(file).size);
      if (delay) await delay;
      return route.fulfill({path:file, headers:{Date:clock.toUTCString()}});
    });
    const page = await context.newPage();
    page.setDefaultTimeout(4500);
    page.on('pageerror', e => errors.push('JavaScript ' + e.message));
    page.on('console', message => {
      if (['error','warning'].includes(message.type())) errors.push(message.type() + ' ' + message.text());
    });
    page.on('requestfailed', request => errors.push('Échec ' + request.resourceType() + ' ' + request.failure()?.errorText));
    await page.clock.setFixedTime(clock);
    return {page, context, touch};
  } catch (e) {
    await context.close();
    throw e;
  }
}

async function run(browser, demo, result) {
  const {engine, viewport, errors, requests, metrics, samples} = result;
  const directory = path.join(demo.destination, engine, viewport);
  fs.mkdirSync(directory, {recursive:true, mode:0o700});
  let phase = 'startup', active;
  const {page, context, touch} = await localPage(browser, demo, viewport, errors, (path, bytes) => {
    requests.push({phase, active, path, bytes});
  });
  try {
    const screenshot = async id => {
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
    const cdp = engine === 'chromium' ? await context.newCDPSession(page) : null;
    if (cdp) await cdp.send('Performance.enable');
    await page.addInitScript(instrument);
    await page.goto(origin + '/', {timeout:15000});
    await page.waitForFunction(() => window.measure.startup.stableMs != null);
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
    await screenshot('initial');
    const {motion, dials, ids} = result.startup;
    assert(motion, 'Animations désactivées');
    if (dials !== 30 || ids.length !== 19) errors.push('Grille de démo incomplète');
    assert(ids.every(id => /^[a-z0-9-]+$/.test(id)), 'Identifiant de fenêtre invalide');
    const all = [...new Set([...priority, ...ids])];
    metrics.startup = await snapshot(cdp);
    for (phase of ['first', 'reopen', 'early']) {
      const sequence = phase === 'first' ? all : phase === 'reopen' ? [...priority,...priority] : priority;
      for (active of sequence) {
        const label = phase + '/' + active + ' ';
        try {
          const sample = await exercise(page, active, phase, touch, screenshot);
          samples.push(sample);
          errors.push(...defects(sample).map(error => label + error));
        } catch (e) {
          errors.push(label + e.message);
          await page.evaluate(() => { window.measure.current = null; });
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
  } finally {
    await context.close();
  }
}

async function main() {
  const {values, positionals} = parseArgs({allowPositionals:true, options:{
    compare:{type:'string'}, engine:{type:'string'}, viewport:{type:'string'}
  }});
  const engines = values.engine ? [values.engine] : ['webkit','chromium'];
  const sizes = values.viewport ? [values.viewport] : Object.keys(viewports);
  assert(positionals.length === 2 && engines.every(e => ['webkit','chromium'].includes(e)) &&
    sizes.every(v => Object.hasOwn(viewports, v)),
  'node tests/measure.cjs DEMO SORTIE [--compare RAPPORT] [--engine webkit|chromium] [--viewport desktop|portrait|landscape|compact]');
  const playwright = require('playwright');
  const demo = prepare(...positionals, values.compare);
  const report = {
    ...provenance(demo,2,require('playwright/package.json').version),
    fixtures:demo.fixtures, priority, results:[],
    notes:[
      'Playwright WebKit ne mesure pas Safari. Les formats mobiles émulent le tactile à DPR 1.',
      'Démo locale interceptée, cache HTTP désactivé, octets des corps de fichiers sans compression.',
      'Les durées partent du clic. Le premier rAF précède la peinture. Les délais réseau réels sont exclus.',
      'Deux tours de réouverture puis un clic vers 100 ms. Les échecs sont relevés avant toute récupération.',
      'Les écarts sont après moins avant. Les métriques indisponibles valent null.',
      'Chromium mesure le temps CPU du thread principal et le tas après GC pendant les deux tours de réouverture.'
    ]
  };
  if (demo.previous) assert.deepEqual(priority, demo.previous.priority, 'Séquence de fenêtres incompatible');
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
          await run(browser, demo, result);
        } catch (e) {
          result.errors.push(e.message);
        }
        result.summary = summarize(result);
        if (previous) result.delta = differences(summarize(previous), result.summary);
        report.results.push(result);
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
}

if (require.main === module) main().catch(e => {
  console.error(e);
  process.exitCode = 1;
});
