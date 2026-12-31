'use strict';
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const {parseArgs} = require('node:util');
const {prepare, provenance, quantile, localPage, origin, viewports} = require('./measure.cjs');

// node tests/early-close.cjs DEMO SORTIE [--compare AVANT/report.json]
// La réponse arrive pendant un appui immobile de 120 ms, après le zoom initial.
// Chaque essai repart sans fiche en cache. AirVPN charge la carte au lieu d'une fiche.
const resources = {
  airvpn:'/icons/vpn-map.svg', plex:'/details-plex.json',
  bookorbit:'/nouveautes.json', weather:'/meteo.json'
};
const holdMs = 120;
const close = 'dialog[open] header button[aria-label="Fermer"]';

function clickTarget(s) {
  const click = s.events?.find(e => e.type === 'click');
  if (!click) return 'absent';
  return click.hit && s.clicked ? 'direct' : 'outside';
}

function coldSummary(results) {
  const observed = results.filter(s => Array.isArray(s.events));
  const peaks = observed.filter(s => s.frameSamples > 0 && !s.lostButton).map(s => s.peakDistancePx).filter(Number.isFinite);
  const count = test => observed.length ? observed.filter(test).length : null;
  return {
    attempts:results.length, observed:observed.length,
    directClicks:count(s => clickTarget(s) === 'direct'),
    outsideClicks:count(s => clickTarget(s) === 'outside'),
    missingClicks:count(s => clickTarget(s) === 'absent'),
    stillOpen:count(s => !s.closed), repliesDuringPress:count(s => s.received),
    measuredDrifts:observed.filter(s => Number.isFinite(s.distancePx)).length,
    maxDriftPx:quantile(observed.map(s => s.distancePx), 1),
    measuredPeaks:peaks.length,
    peakDriftPx:quantile(peaks, 1)
  };
}

function assessHold(s) {
  const errors = [];
  if (!s.received) errors.push('réponse absente pendant l’appui');
  if (!s.pressed) errors.push('appui hors croix');
  if (!s.released) errors.push('relâchement hors croix');
  const target = clickTarget(s);
  if (target !== 'direct') errors.push(target === 'absent' ? 'clic absent' : 'clic hors croix');
  if (!Number.isFinite(s.distancePx)) errors.push('déplacement non mesuré');
  else if (s.distancePx > 1) errors.push('déplacement de la croix supérieur à 1 px');
  if (!s.frameSamples || !Number.isFinite(s.peakDistancePx) || s.lostButton) {
    errors.push('suivi incomplet de la croix pendant l’appui');
  } else if (s.peakDistancePx > 1 && s.distancePx <= 1) errors.push('déplacement transitoire supérieur à 1 px');
  if (!s.closed) errors.push('fenêtre encore ouverte');
  if (s.closed && !s.focusReturned) errors.push('focus perdu');
  return errors;
}
// Le dernier octet et la notification de Playwright peuvent être séparés
// de plus de 100 ms sur Chromium tactile. requestfinished reste obligatoire.
// request.timing().startTime est en ms UTC, responseEnd est relatif à ce début.
function touchReceipt({timing, finishedAt, count, ok}, pressedAt, releasedAt) {
  const {startTime, responseStart, responseEnd} = timing ?? {};
  if (count !== 1 || !ok || !Number.isFinite(finishedAt) || finishedAt < pressedAt ||
      ![startTime, responseStart, responseEnd].every(Number.isFinite) ||
      startTime <= 0 || responseStart < 0 || responseEnd < responseStart)
    return {received:false, responseAfterPressMs:null};
  const end = startTime - performance.timeOrigin + responseEnd;
  const responseAfterPressMs = end - pressedAt;
  return {received:responseAfterPressMs >= 0 && responseAfterPressMs <= holdMs && end <= releasedAt,
    responseAfterPressMs};
}
// WebKit peut signaler la fin avant le retrait de l'effet par le cœur.
// La ressource reste bloquée pendant les trois poses de référence.
// Mesurer en pixels CSS, sans arrondir ni appliquer le facteur de densité.
function atRest(id) {
  const panel=document.querySelector('dialog');
  const button=panel?.querySelector('header button[aria-label="Fermer"]');
  const style=panel && getComputedStyle(panel);
  if (!button || !panel.open || panel.dataset.module!==id || panel.classList.contains('moving') ||
      panel.classList.contains('closing') || panel.getAnimations().some(a=>a.pending || a.playState==='running') ||
      style.transform!=='none' || style.opacity!=='1') {
    window.closeRest=null;
    return false;
  }
  const time=document.timeline.currentTime;
  const {x,y,width,height}=button.getBoundingClientRect();
  if (![time,x,y,width,height].every(Number.isFinite) || width<=0 || height<=0) return false;
  const rest=window.closeRest??={times:[],dpr:window.devicePixelRatio};
  if (time<=rest.times.at(-1)) return false;
  const transform=getComputedStyle(button).transform;
  if (x!==rest.x || y!==rest.y || width!==rest.width || height!==rest.height || transform!==rest.transform) {
    Object.assign(rest,{x,y,width,height,transform,times:[]});
  }
  rest.times.push(time);
  return rest.times.length===3;
}
module.exports = {atRest, assessHold, clickTarget, coldSummary, holdClose, holdMs, touchReceipt};

// La position finale seule masque un déplacement suivi d'un retour en place.
// Mesurer chaque rendu pendant l'appui et le dernier point au relâchement.
function trackButton(selector) {
  const {x,y,width,height} = document.querySelector(selector).getBoundingClientRect();
  const point = {x:x+width/2, y:y+height/2};
  const rest=window.closeRest;
  if (rest?.times.length!==3 || rest.x!==x || rest.y!==y || rest.width!==width || rest.height!==height)
    throw Error('Croix déplacée entre les poses de référence et la visée');
  const track = window.closeTrack = {rest, events:[], frameSamples:0, peakDistancePx:0};
  let frame;
  const measure = () => {
    const button = document.querySelector(selector);
    if (!button) {
      track.lostButton = true;
      return;
    }
    const r = button.getBoundingClientRect();
    track.distancePx = Math.hypot(point.x-r.x-r.width/2, point.y-r.y-r.height/2);
    track.peakDistancePx = Math.max(track.peakDistancePx,track.distancePx);
  };
  const tick = () => {
    track.frameSamples++;
    measure();
    frame = requestAnimationFrame(tick);
  };
  const signal = new AbortController();
  for (const type of ['pointerdown','pointerup','pointercancel','click']) {
    document.addEventListener(type, event => {
      track.events.push({type, time:performance.now(), stamp:event.timeStamp, pointer:event.pointerType,
        hit:event.isTrusted && !!event.target.closest(selector)});
      if (type === 'pointerdown') {
        measure();
        frame = requestAnimationFrame(tick);
      } else if (type === 'pointerup' || type === 'pointercancel') {
        cancelAnimationFrame(frame);
        measure();
        track.stillUnderPointer = !!document.querySelector(selector)?.contains(document.elementFromPoint(point.x,point.y));
      } else signal.abort();
    }, {capture:true, signal:signal.signal});
  }
  return point;
}

async function holdClose(page, cdp, id, duringPress) {
  const point = await page.evaluate(trackButton,close);
  if (cdp) await cdp.send('Input.dispatchTouchEvent', {type:'touchStart', touchPoints:[point]});
  else {
    await page.mouse.move(point.x, point.y);
    await page.mouse.down();
  }
  const pressedAt = performance.now();
  await duringPress();
  const releasedAt = performance.now();
  if (cdp) await cdp.send('Input.dispatchTouchEvent', {type:'touchEnd', touchPoints:[]});
  else await page.mouse.up();
  try {
    await page.locator('dialog[open]').waitFor({state:'hidden',timeout:900});
  } catch (e) {
    if (e.name !== 'TimeoutError') throw e;
  }
  const outcome = await page.evaluate(id => ({
    ...window.closeTrack, closed:!document.querySelector('dialog[open]'),
    focusReturned:document.activeElement?.dataset.key === id
  }),id);
  const hit = type => outcome.events.some(event => event.type === type && event.hit);
  const result = {...outcome, point, heldMs:releasedAt-pressedAt,
    pressed:hit('pointerdown'), released:hit('pointerup'), clicked:hit('click')};
  result.clickTarget = clickTarget(result);
  return {result, pressedAt, releasedAt};
}

async function exercise(browser, demo, sample) {
  const {id, viewport, input, errors} = sample;
  const gate = Promise.withResolvers();
  let requestedAt, finishedAt, timing, response;
  let count = 0;
  const {page, context} = await localPage(browser, demo, viewport, errors, pathname => {
    if (pathname !== resources[id]) return;
    requestedAt ??= performance.now();
    return gate.promise;
  });
  try {
    page.on('response', r => {
      if (new URL(r.url()).pathname === resources[id]) response = r;
    });
    page.on('requestfinished', request => {
      if (new URL(request.url()).pathname !== resources[id]) return;
      finishedAt ??= performance.now();
      count++;
      if (input === 'touch' && response?.request() === request && response.status() === 200)
        timing = request.timing();
    });
    await page.goto(origin + '/', {waitUntil:'domcontentloaded'});
    const trigger = page.locator('nav.ready [aria-haspopup][data-key="' + id + '"]');
    const cdp = input === 'touch' ? await context.newCDPSession(page) : null;
    if (cdp) await trigger.tap();
    else await trigger.click();
    await page.locator(close).waitFor();
    await page.waitForFunction(atRest,id);
    assert(requestedAt != null, 'La ressource attendue n’a pas été demandée');
    const {result, pressedAt, releasedAt} = await holdClose(page,cdp,id,async () => {
      gate.resolve();
      await page.waitForTimeout(holdMs);
    });
    const notificationAfterPressMs = finishedAt == null ? null : finishedAt-pressedAt;
    const receipt = cdp
      ? touchReceipt({timing, finishedAt, count, ok:response?.ok()}, pressedAt, releasedAt)
      : {received:finishedAt >= pressedAt && finishedAt <= releasedAt,
        responseAfterPressMs:notificationAfterPressMs};
    Object.assign(sample, result, receipt, {delayMs:pressedAt-requestedAt, notificationAfterPressMs,
      responseClock:cdp ? 'responseEnd' : 'requestfinished'});
    errors.push(...assessHold(sample));
  } finally {
    gate.resolve();
    await context.close();
  }
}

async function main() {
  const {values, positionals} = parseArgs({allowPositionals:true, options:{compare:{type:'string'}}});
  assert.equal(positionals.length, 2, 'node tests/early-close.cjs DEMO SORTIE [--compare AVANT/report.json]');
  const playwright = require('playwright');
  const demo = prepare(...positionals, values.compare);
  const report = {...provenance(demo,'early-close/2',require('playwright/package.json').version),
    fixtures:demo.fixtures, resources, holdMs, results:[],
    note:'Souris sur les deux moteurs, appui tactile séparé via CDP sur Chromium mobile. WebKit ne mesure pas Safari.'};
  if (demo.previous) {
    for (const key of ['holdMs','resources']) assert.deepEqual(report[key], demo.previous[key]);
    report.reference.summary = coldSummary(demo.previous.results);
  }
  for (const engine of ['webkit','chromium']) {
    const browser = await playwright[engine].launch();
    try {
      for (const viewport of Object.keys(viewports)) {
        // Playwright WebKit propose tap(), sans séparer le début et la fin d'un contact.
        const inputs = engine === 'chromium' && viewport !== 'desktop' ? ['mouse','touch'] : ['mouse'];
        for (const input of inputs) for (const id of Object.keys(resources)) {
          const sample = {engine, version:browser.version(), viewport, input, id, errors:[]};
          const previous = demo.previous?.results.find(r =>
            r.engine === engine && r.viewport === viewport && r.input === input && r.id === id);
          if (demo.previous) assert.equal(previous?.version, sample.version, 'Moteur de référence incompatible');
          try {
            await exercise(browser, demo, sample);
          } catch (e) {
            sample.errors.push(e.message);
          }
          if (previous) sample.before = {distancePx:previous.distancePx, peakDistancePx:previous.peakDistancePx ?? null,
            closed:previous.closed,
            clickTarget:previous.events ? clickTarget(previous) : null, errors:previous.errors};
          report.results.push(sample);
          console.log(engine, viewport, input, id, sample.distancePx ?? '?', 'px', sample.errors);
          if (sample.errors.length) process.exitCode = 1;
        }
        report.summary = coldSummary(report.results);
        fs.writeFileSync(path.join(demo.destination, 'report.json'), JSON.stringify(report, null, 2), {mode:0o600});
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
