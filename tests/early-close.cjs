'use strict';
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const {parseArgs} = require('node:util');
const {prepare, provenance, quantile, localPage, origin, viewports} = require('./measure.cjs');

// node tests/early-close.cjs DEMO SORTIE [--compare AVANT/report.json] [--compatibility]
// En local, la réponse arrive pendant un appui immobile de 120 ms après le zoom initial.
// En compatibilité, l’appui encadre la réception et le rendu, sans mesure de performance.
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
module.exports = {atRest, assessHold, clickTarget, coldSummary, holdClose, holdMs, touchReceipt, watchTarget};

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

// En compatibilité, l'ordre causal est exigé dans chaque horloge.
// Le réseau ne peut avancer qu'après le vrai pointerdown, et le pilote
// ne relâche qu'après la fin du GET attendu puis l'observation du rendu.
const guardMs = 4500;
function targetInPage({selector,image,arm}) {
  const track=window.closeTrack;
  const [down]=track.events;
  if(track.events.length!==1 || down.type!=='pointerdown' || !down.hit) throw Error('Appui absent');
  const node=document.querySelector(selector);
  if(arm) {
    // Conserver l’identité dans la page, sans sérialiser le nœud dans le rapport.
    Object.defineProperty(track,'candidate',{value:null,writable:true});
    track.targetFrames=[];
    if(image) {
      track.candidate=node;
      // La balise SVG existe avant la réponse. Sa seule présence ne suffit pas.
      node.addEventListener('load',event=>{
        if(event.isTrusted && document.querySelector(selector)===node && track.events.length===1)
          track.mapLoaded=true;
      },{once:true});
    } else if(node) throw Error('Vue déjà présente');
    track.armedAt=performance.now();
    return true;
  }
  // Le premier sondage de waitForFunction peut encore appartenir à la
  // trame de la réponse. Exiger deux trames suivantes avec le même nœud.
  const at=document.timeline.currentTime;
  if(!Number.isFinite(at)) return false;
  track.afterResponse??=at;
  if(at<=track.afterResponse) return false;
  const rect=node?.getBoundingClientRect();
  if(!node?.checkVisibility({checkOpacity:true,checkVisibilityCSS:true}) ||
      !(rect.width>0 && rect.height>0) || (image && (!track.mapLoaded || track.candidate!==node))) {
    track.targetFrames=[];
    return false;
  }
  if(track.candidate!==node) {
    track.candidate=node;
    track.targetFrames=[];
  }
  if(at<=track.targetFrames.at(-1)) return false;
  track.targetFrames.push(at);
  if(track.targetFrames.length!==2) return false;
  track.renderAt=performance.now();
  return true;
}

function watchTarget(page,id,index,updating) {
  const image=id==='airvpn';
  const suffix={airvpn:'.exit-map svg image[href="icons/vpn-map.svg"]',weather:'.weather-now',
    bookorbit:'.slide',plex:index.plex?.length===1?'.plex-single .player':'.plex-carousel .player'}[id];
  const selector='dialog[open][data-module="'+id+'"] section '+suffix;
  let url=origin+resources[id];
  if(id==='plex' || id==='bookorbit') {
    const version=index.versions[id==='plex'?'plex':'additions'];
    assert(/^[a-f0-9]{20}$/.test(version),'Révision de démonstration absente');
    url+='?v='+version;
  }
  const done=Promise.withResolvers();
  let request, responded=false, finishedAt, armed=false, invalid=false;
  const fail=()=>{invalid=true;done.resolve(false)};
  page.on('request',r=>{
    if(r.url()!==url) {
      if(armed && new URL(r.url()).pathname===resources[id]) fail();
      return;
    }
    if(request || r.method()!=='GET' || armed!==updating) return fail();
    request=r;
  });
  page.on('response',r=>{
    const q=r.request();
    if(q.url()!==url) return;
    if(!armed || request!==q || responded || r.status()!==200) return fail();
    responded=true;
  });
  page.on('requestfailed',q=>{if(q.url()===url) fail()});
  page.on('requestfinished',q=>{
    if(q.url()!==url) return;
    if(!armed || q!==request || !responded || finishedAt!=null) return fail();
    finishedAt=performance.now();
    done.resolve(true);
  });

  return async (cdp,sample,deliver)=>{
    let rendered=false;
    const {result,pressedAt,releasedAt}=await holdClose(page,cdp,id,async()=>{
      const limit=performance.now()+guardMs;
      // La même échéance couvre le déclenchement, le réseau et le rendu.
      const timeout=Promise.withResolvers();
      const timer=setTimeout(()=>timeout.reject(Error('Garde expirée')),guardMs);
      const wait=operation=>Promise.race([operation,timeout.promise]);
      try {
        await wait(page.evaluate(targetInPage,{selector,image,arm:true}));
        armed=true;
        await wait(deliver());
        if(!await wait(done.promise) || invalid || performance.now()>=limit) return;
        await wait(page.waitForFunction(targetInPage,{selector,image},{timeout:Math.max(1,limit-performance.now())}));
        rendered=performance.now()<=limit;
      } catch {
        sample.errors.push('Rendu sous appui non confirmé');
      } finally {
        clearTimeout(timer);
        armed=false;
      }
    });
    const [down,up,click]=result.events;
    const sequence=result.events.length===3 && down.type==='pointerdown' && down.hit &&
      up.type==='pointerup' && up.hit && click.type==='click' && click.hit &&
      down.time<=result.armedAt && result.armedAt<=up.time && up.time<=click.time;
    const received=sequence && !invalid && finishedAt>=pressedAt && finishedAt<=releasedAt;
    const [first,last]=result.targetFrames ?? [];
    const stable=[result.afterResponse,first,last].every(Number.isFinite) && result.afterResponse<first && first<last;
    Object.assign(sample,result,{received,responseClock:'requestfinished',
      responseAfterPressMs:finishedAt==null?null:finishedAt-pressedAt,
      renderedDuringPress:received && rendered && stable && result.armedAt<=result.renderAt && result.renderAt<=up.time});
    sample.errors.push(...assessHold(sample));
    if(!sample.renderedDuringPress) sample.errors.push('Rendu cible non confirmé pendant l’appui');
  };
}

async function exercise(browser, demo, sample, compatibility) {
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
    const observe=compatibility && watchTarget(page,id,JSON.parse(fs.readFileSync(demo.resolve(origin+'/cadrans.json'))),false);
    if (!compatibility) page.on('response', r => {
      if (new URL(r.url()).pathname === resources[id]) response = r;
    });
    if (!compatibility) page.on('requestfinished', request => {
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
    if (observe) {
      await observe(cdp,sample,()=>gate.resolve());
      return;
    }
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
  const {values, positionals} = parseArgs({allowPositionals:true, options:{compare:{type:'string'},compatibility:{type:'boolean',default:false}}});
  assert.equal(positionals.length, 2, 'node tests/early-close.cjs DEMO SORTIE [--compare AVANT/report.json] [--compatibility]');
  const playwright = require('playwright');
  const demo = prepare(...positionals, values.compare);
  const compatibility=values.compatibility;
  const report = {...provenance(demo,compatibility?'early-close/compatibility-1':'early-close/2',require('playwright/package.json').version),
    fixtures:demo.fixtures, resources, holdMs:compatibility?null:holdMs, results:[],
    profile:compatibility?'compatibility':'local', performanceMeasured:!compatibility,
    ...(compatibility?{guardMs}:{}),
    note:'Souris sur les deux moteurs, appui tactile séparé via CDP sur Chromium mobile. WebKit ne mesure pas Safari.'};
  if (demo.previous) {
    if (compatibility) assert.equal(demo.previous.guardMs,guardMs);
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
            await exercise(browser, demo, sample, compatibility);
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
  assert.equal(report.results.length,44);
}

if (require.main === module) main().catch(e => {
  console.error(e);
  process.exitCode = 1;
});
