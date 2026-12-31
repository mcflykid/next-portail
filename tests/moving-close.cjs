'use strict';
// node tests/moving-close.cjs DEMO DOSSIER_NEUF [--compare RAPPORT]
// La commande tactile peut arriver une ou deux images après la visée.
// Conserver ses coordonnées initiales, sans réessai ni attente de stabilité.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const {parseArgs} = require('node:util');
const {prepare, localPage, origin, viewports, gestureRelay} = require('./measure.cjs');

// Playwright 1.65.1 fournit déjà ces fonctions dans un seul argument.
// Les conserver et demander à Chromium de mettre le toucher dans la file
// des gestes, sans attendre une présentation de plus avant de l’envoyer.
function inputOptions(engine,legacy=Boolean(process.env.PLAYWRIGHT_LEGACY_SCREENSHOT)) {
  if(engine!=='chromium') return {};
  const features=(legacy?'':'CDPScreenshotNewSurface,')+'SkipListAccountsWithoutGaiaCookies';
  const original='--enable-features='+features;
  return {ignoreDefaultArgs:[original],args:[original+',SyntheticPointerActions']};
}

function touchSequence(events,id,control='fermer') {
  if(!Array.isArray(events) || events.length!==6) return false;
  const types=['pointerdown','pointerup','click'];
  return events[0].pointerId!==events[3].pointerId && events.every((e,i)=>
    e.trusted===true && e.pointerType==='touch' && e.type===types[i%3] &&
    Number.isSafeInteger(e.pointerId) && e.pointerId>0 &&
    e.pointerId===events[i<3?0:3].pointerId && e.target===(i<3?id:control));
}

function instrument(auditTouch) {
  const dialog = document.querySelector('dialog');
  const close = dialog.querySelector('header button[aria-label="Fermer"]');
  if(auditTouch) {
    const record = e=>{
      const target=close.contains(e.target)?'fermer':e.target.closest('nav [aria-haspopup]')?.dataset.key;
      window.touchLog.push({type:e.type,pointerId:e.pointerId,pointerType:e.pointerType,trusted:e.isTrusted,target});
    };
    for(const type of ['pointerdown','pointerup','pointercancel','click'])
      document.addEventListener(type,record,true);
  }
  const contains = ({x,y}, node) => node.contains(document.elementFromPoint(x,y));
  function center(node) {
    const r = node.getBoundingClientRect();
    return {x:r.x+r.width/2,y:r.y+r.height/2};
  }
  const opening = () => dialog.getAnimations().some(a=>
    a.effect.getTiming().duration===240 && a.playState==='running');
  function progress() {
    // Lire aussi la transformation animée. WebKit peut fournir une variable
    // CSS de l’image précédente alors que le calque a déjà grandi.
    const style = getComputedStyle(dialog);
    const transform = style.transform;
    const arrival = style.getPropertyValue('--arrival').trim();
    return {transform,width:dialog.getBoundingClientRect().width,arrival:arrival ? Number(arrival) : null,
      willChange:style.willChange};
  }
  document.addEventListener('pointerdown', e=>{
    const s = window.attempt;
    if (!s?.point || s.down) return;
    s.eventMs=e.timeStamp-s.start;
    const p = center(close);
    s.down = {hit:e.isTrusted && close.contains(e.target),moving:opening(),
      ms:performance.now()-s.start, distance:Math.hypot(p.x-s.point.x,p.y-s.point.y), ...progress()};
  },true);
  document.addEventListener('click', e=>{
    const trigger = e.target.closest('nav [aria-haspopup]');
    if (trigger) {
      window.attempt = {id:trigger.dataset.key,start:performance.now()};
      return;
    }
    const s = window.attempt;
    if (!s?.down || s.clicked!=null) return;
    s.clicked = e.isTrusted && close.contains(e.target);
    if (e.target.closest('a')) e.preventDefault();
  },true);
  window.aim = latency => new Promise(resolve=>{
    const s = window.attempt;
    requestAnimationFrame(function tick() {
      if (performance.now()-s.start<100) return requestAnimationFrame(tick);
      s.aimMs = performance.now()-s.start;
      s.point = center(close);
      s.aim = progress();
      s.visible = opening() && contains(s.point,close);
      s.siblings = [...dialog.querySelectorAll('header a,header button:not([aria-label="Fermer"])')]
        .every(node=>contains(center(node),node));
      s.focus = dialog.contains(document.activeElement);
      // Deux rappels peuvent partager le même instant de la chronologie.
      // Compter les images distinctes sans consulter la position de la croix.
      s.framesSeen=[];
      let previous = s.aimTime = document.timeline.currentTime;
      requestAnimationFrame(function wait() {
        if (window.delayedOpening) {
          const {effect} = window.delayedOpening;
          s.initialDelay = effect.getTiming().delay;
          effect.updateTiming({delay:0});
          delete window.delayedOpening;
        }
        const time = document.timeline.currentTime;
        if (time > previous) {
          s.framesSeen.push({time,...progress()});
          previous = time;
          --latency;
        }
        // Au terme des 240 ms, l'appui tardif échoue toujours dans movingHit.
        if (latency && performance.now()-s.start < 240) return requestAnimationFrame(wait);
        s.dispatchTime = time;
        s.dispatchMs = performance.now()-s.start;
        resolve(s.point);
      });
    });
  });
}

// Reproduire une première pose encore à l'origine après 100 ms.
// Le moteur rattrape le trajet une fois les coordonnées de visée figées.
function delayOpening() {
  const panel = document.querySelector('dialog');
  const animate = panel.animate.bind(panel);
  panel.animate = (frames,options)=>{
    const animation = animate(frames,options);
    if (options.duration===240) {
      animation.effect.updateTiming({delay:140});
      window.delayedOpening = animation;
    }
    return animation;
  };
}

// La pose de core.js combine seulement une translation et une échelle
// uniforme de 0,16 à 1. Les translations ne prouvent aucune croissance.
function panelScale(transform) {
  const matrix = typeof transform==='string' && /^matrix\(([^()]*)\)$/.exec(transform);
  if (!matrix) return NaN;
  const values = matrix[1].split(',').map(value=>value.trim());
  const number = /^[+-]?(?:\d+|\d*\.\d+)(?:[eE][+-]?\d+)?$/;
  if (values.length!==6 || !values.every(v=>number.test(v) && Number.isFinite(Number(v)))) return NaN;
  const [a,b,c,d] = values.map(Number);
  return b===0 && c===0 && a===d && a>=.16 && a<=1 ? a : NaN;
}

function movingHit(result,id) {
  const {aimMs,aim,down} = result;
  // La croix peut rester au même endroit pendant que la fenêtre grandit.
  const wider = Number.isFinite(aim?.width) && aim.width > 0 &&
    Number.isFinite(down?.width) && down.width > aim.width;
  const advanced = Number.isFinite(aim?.arrival) && aim.arrival >= 0 &&
    Number.isFinite(down?.arrival) && down.arrival > aim.arrival && down.arrival <= 1;
  // WebKit peut figer ces deux lectures alors que le calque grandit.
  const scaled = result.engine==='webkit' &&
    Number.isFinite(aim?.width) && aim.width > 0 && down?.width===aim.width &&
    Number.isFinite(aim.arrival) && aim.arrival >= 0 && aim.arrival <= 1 && down.arrival===aim.arrival &&
    panelScale(down.transform) > panelScale(aim.transform);
  return Boolean(result.id===id && result.visible && result.siblings && result.focus &&
    down?.moving && down.hit && result.clicked && result.closed && result.returned===id &&
    Number.isFinite(aimMs) && aimMs >= 100 && Number.isFinite(down.ms) && down.ms > aimMs && down.ms < 240 &&
    (wider || advanced || scaled));
}

// Commencer sur le clic dans la page, après le gestionnaire d'ouverture.
// Attendre l'acquittement du pilote avant d'armer la visée peut faire
// perdre les premières images lorsque le navigateur est chargé.
function arm(button,frames) {
  window.aimed=null;
  window.touchLog=[];
  button.addEventListener('click',event=>{
    if(!event.isTrusted) return;
    window.aimed=window.aim(frames);
    window.aimed.then(window.pressTarget);
  },{once:true});
}

async function inputRelay(page,touch) {
  const pair=await gestureRelay(page,'pressTarget',({x,y})=>{
    assert(Number.isFinite(x) && Number.isFinite(y));
    return touch?page.touchscreen.tap(x,y):page.mouse.click(x,y);
  });
  return async (trigger,frames)=>{
    await trigger.evaluate(arm,frames);
    await pair(()=>touch?trigger.tap():trigger.click());
  };
}

async function exercise(page,start,id,frames,engine) {
  const trigger = page.locator('nav.ready [data-key="'+id+'"][aria-haspopup]');
  await start(trigger,frames);
  const dialog = page.locator('dialog[open]');
  try { await dialog.waitFor({state:'hidden',timeout:900}); }
  catch (error) { if (error.name!=='TimeoutError') throw error; }
  const result = await page.evaluate(()=>({...window.attempt,contacts:window.touchLog,
    closed:!document.querySelector('dialog[open]'),returned:document.activeElement?.dataset.key,
    afterChange:getComputedStyle(document.querySelector('dialog')).willChange}));
  const passed = movingHit({...result,engine},id) && result.framesSeen.length===frames;
  if (!result.closed) {
    await page.keyboard.press('Escape');
    await dialog.waitFor({state:'hidden'});
  }
  return {...result,frames,passed};
}

async function main() {
  const {values,positionals} = parseArgs({allowPositionals:true,options:{compare:{type:'string'}}});
  assert.equal(positionals.length,2,'node tests/moving-close.cjs DEMO DOSSIER_NEUF [--compare RAPPORT]');
  const demo = prepare(...positionals,values.compare);
  const report = {application:demo.application,fixtures:demo.fixtures,results:[],delayed:[],errors:[],
    chromiumTouch:'SyntheticPointerActions'};
  for (const engine of ['chromium','webkit']) {
    const browser = await require('playwright')[engine].launch(inputOptions(engine));
    try {
      for (const viewport of Object.keys(viewports)) {
        const {page,context,touch} = await localPage(browser,demo,viewport,report.errors,()=>{});
        try {
          await page.goto(origin+'/');
          await page.locator('nav.ready').waitFor();
          await page.evaluate(instrument,engine==='chromium' && touch);
          const start=await inputRelay(page,touch);
          for (const id of ['deemix','sonarr','bookorbit']) {
            for (const frames of [1,2]) {
              const sample = await exercise(page,start,id,frames,engine);
              report.results.push({engine,viewport,...sample});
              if (!sample.passed) console.error(engine,viewport,id,frames,sample);
            }
          }
          if (viewport==='desktop' || viewport==='portrait') {
            await page.evaluate(delayOpening);
            for (const frames of [1,2]) {
              const sample = await exercise(page,start,'deemix',frames,engine);
              report.delayed.push({engine,viewport,...sample});
              if (!sample.passed) console.error(engine,viewport,'retard',frames,sample);
            }
          }
        } finally { await context.close(); }
      }
    } finally { await browser.close(); }
  }
  fs.writeFileSync(path.join(demo.destination,'report.json'),JSON.stringify(report,null,2),{mode:0o600});
  const passed = report.results.filter(s=>s.passed).length;
  console.log(passed+'/'+report.results.length,'fermetures en mouvement');
  assert.deepEqual(report.errors,[]);
  assert.equal(report.results.length,48);
  assert.equal(passed,report.results.length);
  assert.equal(report.delayed.length,8);
  const delayed = report.delayed.filter(s=>s.initialDelay===140 && s.passed).length;
  console.log(delayed+'/'+report.delayed.length,'fermetures avec retard initial');
  assert.equal(delayed,report.delayed.length);
  for (const sample of [...report.results,...report.delayed]) {
    if(sample.engine==='chromium' && sample.viewport!=='desktop')
      assert(touchSequence(sample.contacts,sample.id),'Ouverture et fermeture par deux gestes tactiles distincts');
    assert(sample.aim.willChange.split(',').some(k=>k.trim()==='transform'),
      'Le calque doit être préparé pendant le trajet');
    assert.equal(sample.afterChange,'auto','Libérer le calque après la fermeture');
  }
}
if (require.main === module) main().catch(error=>{console.error(error);process.exitCode=1});
module.exports = {movingHit,instrument,arm,inputRelay,inputOptions,touchSequence,panelScale};
