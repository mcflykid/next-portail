'use strict';
// node tests/measure-interactions.cjs DEMO SORTIE --suite updates|dismiss [--compare AVANT/report.json]
// Contrôles distincts des mesures de performance et de la série historique de 44 appuis.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const {createHash} = require('node:crypto');
const {parseArgs} = require('node:util');
const {prepare, provenance, origin, viewports, localPage, gestureRelay} = require('./measure.cjs');
const {atRest, holdClose, assessHold, coldSummary} = require('./early-close.cjs');
const {inputTiming,controlledMotion,transportGap,pairTrials}=require('./input-timing.cjs');
const {panelScale,touchSequence} = require('./moving-close.cjs');

// Durée de la trajectoire aller dans portal/core.js, depuis le clic d'ouverture.
const openingMs = 240;
const suites = {
  updates:[{id:'plex',from:2,to:1}, {id:'plex',from:1,to:2}, {id:'bookorbit'}, {id:'weather'}],
  dismiss:[{id:'cpu',mode:'escape',early:true}, {id:'plex',mode:'backdrop',early:true},
    {id:'bookorbit',mode:'escape',early:false}, {id:'weather',mode:'backdrop',early:false}]
};

// WebKit peut conserver exactement le même rectangle pendant tout le
// retour. Mesurer alors les pixels du calque avec la matrice calculée à
// chaque trame et la largeur hors transformation, jamais avec le temps
// écoulé ou les poses déclarées. Exiger aussi un fondu dans le même sens.
function layerShrinks({engine,closing,closingTimes,closingStyles}) {
  if(engine!=='webkit' || closing.length<3 || closingStyles?.length!==closing.length ||
      closingTimes?.length!==closing.length || !Number.isFinite(closing[0]) || closing[0]<=0 ||
      !closing.every(width=>width===closing[0])) return false;
  const width=closingStyles[0]?.width;
  if(!Number.isInteger(width) || width<=0) return false;
  let previous=Infinity, alpha=1, time=-Infinity, first;
  for(const [i,style] of closingStyles.entries()) {
    if(style?.width!==width || !Number.isFinite(closingTimes[i]) || closingTimes[i]<=time) return false;
    const pixels=width*panelScale(style.transform);
    if(!Number.isFinite(pixels) || pixels>previous || !Number.isFinite(style.opacity) ||
        style.opacity<0 || style.opacity>alpha) return false;
    first??=pixels;
    previous=pixels;
    alpha=style.opacity;
    time=closingTimes[i];
  }
  return Math.abs(first-closing[0])<=1 && first-previous>1 && closingStyles[0].opacity>alpha;
}

const phaseError='action hors de la phase attendue';
const lateError='délai de fermeture rapide absent ou hors ouverture';
function qualifyLate(s) {
  return s.early && s.engine==='chromium' && s.input==='touch' && s.action?.elapsedMs>=openingMs &&
    s.errors.includes(lateError) && s.errors.every(message=>message===phaseError || message===lateError) &&
    s.contacts?.[3]?.type==='pointerdown' && transportGap(s.timing,s.contacts[3]);
}

function dismissErrors(s) {
  const errors = [];
  if (s.engine==='chromium' && s.input==='touch' && !touchSequence(s.contacts,s.id,'fond')) {
    errors.push('contacts tactiles incomplets ou incorrects');
  }
  if (!s.action?.trusted || !s.action.direct) errors.push('action absente ou mauvaise cible');
  if (s.action?.moving !== s.early) errors.push(phaseError);
  const elapsed = s.action?.elapsedMs;
  if (s.early && !(Number.isFinite(elapsed) && elapsed > 0 && elapsed < openingMs)) {
    errors.push(lateError);
  }
  if (s.timing?.controlled && !controlledMotion(s.timing)) errors.push('effet maîtrisé hors mouvement');
  if (s.opening.length<3) errors.push('moins de trois trames à l’ouverture');
  // La dernière trame en mouvement peut précéder un rebond. Exiger une
  // croissance animée et la vérifier encore à l'instant de l'action.
  if (!s.opening.some(width => width-s.opening[0] > 1) || !(s.action?.width-s.opening[0] > 1)) {
    errors.push('ouverture animée non observée');
  }
  if (!(s.closing[0]-s.closing.at(-1) > 1) && !layerShrinks(s)) errors.push('fermeture animée non observée');
  if (!s.closed) errors.push('fenêtre encore ouverte');
  if (!s.focusInside || !s.focusReturned) errors.push('focus perdu');
  return errors;
}
const {readyToDismiss,recordFrame}=trackDismiss();
module.exports = {dismiss, dismissErrors, readyToDismiss, recordFrame, update};

async function update(page, demo, sample) {
  const {id, from, to, input} = sample;
  const read = name => JSON.parse(fs.readFileSync(demo.resolve(origin+'/'+name)));
  const index = read('cadrans.json');
  const before = structuredClone(index);
  const resource = {plex:'details-plex.json',bookorbit:'nouveautes.json',weather:'meteo.json'}[id];
  let changed = false, delivered;
  if (id === 'plex') {
    const rows = read(resource);
    assert.equal(rows.length,2,'Deux lectures de démo requises');
    assert.equal(index.plex.length,2);
    for (const [state,n] of [[before,from],[index,to]]) {
      state.plex = state.plex.slice(0,n);
      if (n === 1) state.playback = rows[0].duration;
      else delete state.playback;
      state.versions.plex = createHash('sha256').update(JSON.stringify(rows.slice(0,n))).digest('hex').slice(0,20);
    }
    await page.route(origin+'/'+resource+'?*', route => route.fulfill({json:rows.slice(0,changed ? to : from)}));
  } else if (id === 'bookorbit') {
    delete before.versions.additions;
    delete before.additions;
    delete before.galleryStatus;
  } else delete before.weatherRevision;
  const headers = {Date:new Date(1000*index.timestamp).toUTCString()};
  await page.route(origin+'/cadrans.json', route => route.fulfill({json:changed ? index : before, headers}));
  page.on('requestfinished', request => {
    if (changed && new URL(request.url()).pathname === '/'+resource) delivered ??= performance.now();
  });
  await page.goto(origin+'/');
  const trigger = page.locator('nav.ready [aria-haspopup][data-key="'+id+'"]');
  const cdp = input === 'touch' ? await page.context().newCDPSession(page) : null;
  const open = () => cdp ? trigger.tap() : trigger.click();
  const view = n => page.locator('dialog[open][data-module="'+id+'"] section '+
    {plex:n===1 ? '.plex-single .player' : '.plex-carousel .player',
      weather:'.weather-now',bookorbit:'.slide'}[id]).first();
  const expected = view(to);
  await open();
  if (id === 'plex') await view(from).waitFor();
  else await page.locator('dialog section').filter({hasText:/indisponible/i}).waitFor();
  await page.waitForFunction(atRest,id);
  assert(!await expected.isVisible(),'rendu cible déjà présent avant l’appui');
  const {result,pressedAt,releasedAt} = await holdClose(page,cdp,id,async () => {
    changed = true;
    await page.evaluate(() => document.dispatchEvent(new Event('visibilitychange')));
    await page.waitForTimeout(200);
    // Observer sans prolonger l’appui jusqu’à l’arrivée éventuelle du contenu.
    sample.renderedDuringPress = await expected.isVisible();
  });
  Object.assign(sample,result,{received:delivered >= pressedAt && delivered <= releasedAt});
  sample.errors.push(...assessHold(sample));
  if (!sample.renderedDuringPress) sample.errors.push('rendu cible absent pendant l’appui');
  // La réouverture doit également montrer la nouvelle fiche.
  if (sample.closed) await open();
  await expected.waitFor();
  sample.updated = true;
}

// Playwright installe cette fonction dans la page. Sans paramètre, les
// tests unitaires emploient exactement les mêmes règles de mesure.
function trackDismiss(options) {
  function recordFrame(probe,back,time,width) {
    const times=back?probe.closingTimes:probe.openingTimes;
    if (!Number.isFinite(width) || width<=0 || !Number.isFinite(time)) return;
    if (times.length && time<=times.at(-1)) return;
    times.push(time);
    (back?probe.closing:probe.opening).push(width);
    return true;
  }
  function readyToDismiss(early, probe = window.dismissProbe, dialog = document.querySelector('dialog')) {
    const widths = probe.opening;
    if (!dialog.open || widths.length < 3) return false;
    const moving = dialog.getAnimations().some(a => a.pending || a.playState === 'running');
    if (!early) return !moving;
    // Plusieurs trames identiques peuvent précéder le premier changement visible.
    return moving && widths.at(-1)-widths[0] > 1 && dialog.getBoundingClientRect().width-widths[0] > 1;
  }
  if (!options) return {recordFrame,readyToDismiss};
  const {mode,early,openingMs}=options;
  const dialog = document.querySelector('dialog');
  const result = window.dismissProbe = {opening:[],closing:[],openingTimes:[],closingTimes:[],closingStyles:[]};
  const moving = duration => dialog.getAnimations().some(a => a.effect.target===dialog &&
    a.effect.getTiming().duration===duration && (a.playState==='running' || a.pending));
  let started, deadline, sent=false;
  if (options.auditTouch) {
    result.contacts=[];
    const record=e=>{
      const target=e.target===dialog?'fond':e.target.closest('nav [aria-haspopup]')?.dataset.key;
      result.contacts.push({target,type:e.type,trusted:e.isTrusted,pointerType:e.pointerType,
        pointerId:e.pointerId,eventMs:started==null?null:e.timeStamp-started,
        elapsedMs:started==null?null:performance.now()-started});
    };
    for (const type of ['pointerdown','pointerup','pointercancel','click']) {
      document.addEventListener(type,record,true);
    }
  }
  function notify(ready) {
    if (sent) return;
    sent=true;
    clearTimeout(deadline);
    window.inputProbe?.steer();
    window.inputProbe?.signal();
    result.signalMs=performance.now()-started;
    window.dismissReady(ready);
  }
  document.addEventListener('click', e => {
    if (!e.isTrusted || dialog.open || !e.target.closest('nav [aria-haspopup="dialog"]')) return;
    started=performance.now();
    window.inputProbe?.begin(started);
    if (early) deadline=setTimeout(()=>notify(false),openingMs);
  },{capture:true,once:true});
  document.addEventListener(mode === 'escape' ? 'keydown' : 'click', e => {
    if (!dialog.open || result.action) return;
    const elapsedMs = started == null ? null : performance.now()-started;
    window.inputProbe?.receive(e);
    result.focusInside = dialog.contains(document.activeElement);
    const r = dialog.getBoundingClientRect();
    const outside = e.clientX < r.left || e.clientX > r.right || e.clientY < r.top || e.clientY > r.bottom;
    result.action = {trusted:e.isTrusted, moving:moving(openingMs), width:r.width, elapsedMs,
      direct:mode === 'escape' ? e.key === 'Escape' : e.target === dialog && outside};
  },true);
  // Relever la pose initiale de chaque effet dès son installation. Un
  // rappel au même instant ne compte jamais pour une deuxième trame.
  function readFrame() {
    if (!dialog.open) return;
    const back=dialog.classList.contains('closing');
    if (back!==!!result.action || !moving(back?200:openingMs)) return;
    // Sur WebKit, synchroniser la transformation avant de lire la largeur.
    const style=getComputedStyle(dialog);
    const transform=style.transform;
    if (!transform || transform==='none') return;
    if (recordFrame(result,back,document.timeline.currentTime,dialog.getBoundingClientRect().width) && back) {
      result.closingStyles.push({transform,opacity:Number(style.opacity),width:dialog.offsetWidth});
    }
    if (early && !sent && !back && readyToDismiss(true,result,dialog)) {
      notify(performance.now()-started<openingMs);
    }
  }
  const install=new MutationObserver(()=>{
    const samples=dialog.classList.contains('closing')?result.closing:result.opening;
    if (!samples.length) readFrame();
  });
  install.observe(dialog,{attributes:true,attributeFilter:['class']});
  requestAnimationFrame(function tick() {
    readFrame();
    if (!result.action || dialog.open) requestAnimationFrame(tick);
    else install.disconnect();
  });
}

async function dismiss(page, sample, controlled=false) {
  const {id,mode,early,input} = sample;
  await page.goto(origin+'/');
  const trigger = page.locator('nav.ready [aria-haspopup][data-key="'+id+'"]');
  await trigger.waitFor();
  // Pour une fermeture au repos, isoler la trajectoire de la fenêtre du
  // fondu initial de la grille. Les ouvertures rapides restent à froid.
  if (!early) await page.waitForFunction((grid = document.querySelector('nav.ready')) =>
    !!grid && !grid.getAnimations().some(a => a.pending || a.playState === 'running'));
  const close=()=>mode==='escape'?page.keyboard.press('Escape'):
    input==='touch'?page.touchscreen.tap(3,3):page.mouse.click(3,3);
  const clock=early && await inputTiming(page,controlled);
  const pair=early && await gestureRelay(page,'dismissReady',ready=>{
    assert.equal(ready,true,'Aucune croissance sur trois trames pendant l’ouverture');
    return clock.issue(close);
  });
  await page.evaluate(trackDismiss,{mode,early,openingMs,auditTouch:sample.engine==='chromium' && input==='touch'});
  if (mode==='escape') await trigger.focus();
  const open=()=>mode==='escape'?page.keyboard.press('Enter'):
    input==='touch'?trigger.tap():trigger.click();
  try {
    if (early) await pair(open);
    else {
      await open();
      await page.waitForFunction(readyToDismiss,false);
      await close();
    }
  } catch (error) {
    const state = await page.evaluate(id => {
      const dialog = document.querySelector('dialog');
      const p=window.dismissProbe;
      return {open:dialog.open, expected:dialog.dataset.module === id,
        focus:dialog.contains(document.activeElement), frames:p.opening.length,
        times:p.openingTimes, widths:p.opening,
        animations:dialog.getAnimations().map(a => a.pending ? 'pending' : a.playState)};
    },id).catch(()=>null);
    if (state) sample.errors.push('avant la fermeture '+JSON.stringify(state));
    throw error;
  }
  try {
    await page.locator('dialog[open]').waitFor({state:'hidden',timeout:900});
  } catch (e) {
    if (e.name !== 'TimeoutError') throw e;
  }
  Object.assign(sample,await page.evaluate(id => ({
    ...window.dismissProbe, closed:!document.querySelector('dialog[open]'),
    focusReturned:document.activeElement?.dataset.key === id
  }),id));
  if (early) sample.timing=await clock.read();
  sample.errors.push(...dismissErrors(sample));
}

async function main() {
  const {values,positionals} = parseArgs({allowPositionals:true, options:{suite:{type:'string'},compare:{type:'string'}}});
  const {suite} = values;
  assert(positionals.length === 2 && Object.hasOwn(suites,suite),
    'node tests/measure-interactions.cjs DEMO SORTIE --suite updates|dismiss [--compare AVANT/report.json]');
  const playwright = require('playwright');
  const demo = prepare(...positionals,values.compare);
  const protocol = suite === 'dismiss' ? 'dismiss/7' : 'updates/1';
  const report = {...provenance(demo,protocol,require('playwright/package.json').version),
    fixtures:demo.fixtures, scenarios:suites[suite], results:[]};
  if (suite === 'dismiss') {
    report.proofs=[];
    report.openingMs = openingMs;
    report.chromiumTouch='Playwright tap';
    if (demo.previous) assert.equal(demo.previous.openingMs,openingMs,'Durée d’ouverture incompatible');
  }
  if (demo.previous) assert.deepEqual(report.scenarios,demo.previous.scenarios);
  for (const engine of ['webkit','chromium']) {
    const browser = await playwright[engine].launch();
    try {
      for (const viewport of Object.keys(viewports)) {
        const mobile = viewport !== 'desktop';
        for (const scenario of report.scenarios) {
          const inputs = suite === 'updates' ? (mobile && engine === 'chromium' ? ['mouse','touch'] : ['mouse'])
            : [scenario.mode === 'escape' ? 'keyboard' : mobile ? 'touch' : 'mouse'];
          for (const input of inputs) {
            const sample = {...scenario,engine,version:browser.version(),viewport,input,errors:[]};
            const previous = demo.previous?.results[report.results.length];
            if (demo.previous) {
              for (const key of ['version','engine','viewport','input','id','from','to','mode','early']) {
                assert.equal(sample[key],previous?.[key], 'Comparaison incompatible, vérifier '+key);
              }
              sample.before = {peakDistancePx:previous.peakDistancePx, closed:previous.closed, errors:previous.errors};
            }
            async function capture(controlled) {
              const row={...sample,errors:[]};
              const {page,context}=await localPage(browser,demo,viewport,row.errors,()=>{});
              try {
                if (suite==='updates') await update(page,demo,row);
                else await dismiss(page,row,controlled);
              } catch (e) {
                row.errors.push(e.message);
              } finally { await context.close(); }
              row.passed=row.errors.length===0;
              return row;
            }
            const real=await capture(false);
            report.results.push(real);
            if (sample.early) {
              const check=await capture(true);
              if (!real.timing || !check.timing) {
                console.error('Observation de fermeture absente',real,check);
                throw Error('Chronométrage incomplet');
              }
              const pair=await pairTrials(real,check,qualifyLate,()=>capture(false));
              report.proofs.push({index:report.results.length-1,check,confirmation:pair.confirmation});
              if (!pair.passed) process.exitCode=1;
              if (!real.passed || !pair.passed) console.error(engine,viewport,input,scenario,pair);
            } else if (!real.passed) {
              process.exitCode=1;
              console.error(engine,viewport,input,scenario,real);
            }
          }
        }
        report.summary = suite === 'updates' ? coldSummary(report.results) : {attempts:report.results.length};
        if (suite === 'updates') {
          const checked = report.results.filter(s => typeof s.renderedDuringPress === 'boolean');
          report.summary.renderedDuringPress = checked.length ? checked.filter(s => s.renderedDuringPress).length : null;
        }
        report.summary.passed = report.results.filter(s => !s.errors.length).length;
        if (suite==='dismiss') {
          report.summary.initial=report.summary.passed;
          report.summary.controlled=report.proofs.filter(p=>p.check.passed).length;
          report.summary.confirmed=report.proofs.filter(p=>p.confirmation?.passed).length;
          report.summary.passed+=report.summary.confirmed;
        }
        fs.writeFileSync(path.join(demo.destination,'report.json'),JSON.stringify(report,null,2),{mode:0o600});
      }
    } finally { await browser.close(); }
  }
  if (suite==='dismiss') {
    assert.equal(report.results.length,32);
    assert.equal(report.proofs.length,16);
    assert.equal(report.summary.controlled,16);
    assert.equal(report.summary.passed,32);
  }
  console.log(suite,report.summary);
}

if (require.main === module) main().catch(e => {
  console.error(e);
  process.exitCode = 1;
});
