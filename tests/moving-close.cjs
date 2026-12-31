'use strict';
// node tests/moving-close.cjs DEMO DOSSIER_NEUF [--compare RAPPORT]
// La commande tactile peut arriver une ou deux images après la visée.
// Conserver ses coordonnées initiales, sans réessai ni attente de stabilité.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const {parseArgs} = require('node:util');
const {inputTiming,controlledMotion,transportGap,pairTrials}=require('./input-timing.cjs');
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
    window.inputProbe?.receive(e);
    const p = center(close);
    s.down = {hit:e.isTrusted && close.contains(e.target),moving:opening(),
      ms:performance.now()-s.start, distance:Math.hypot(p.x-s.point.x,p.y-s.point.y), ...progress()};
  },true);
  document.addEventListener('click', e=>{
    const trigger = e.target.closest('nav [aria-haspopup]');
    if (trigger) {
      window.attempt = {id:trigger.dataset.key,start:performance.now()};
      window.inputProbe?.begin(window.attempt.start);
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
      const probe=window.inputProbe;
      const elapsed=performance.now()-s.start;
      if (elapsed<100 || (probe?.controlled && elapsed<240 && probe.time()<100))
        return requestAnimationFrame(tick);
      s.aimEffectMs=probe?.time();
      s.aimMs = performance.now()-s.start;
      s.point = center(close);
      s.aim = progress();
      s.visible = opening() && contains(s.point,close);
      s.siblings = [...dialog.querySelectorAll('header a,header button:not([aria-label="Fermer"])')]
        .every(node=>contains(center(node),node));
      s.focus = dialog.contains(document.activeElement);
      probe?.steer();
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
        probe?.signal();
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

function onTarget(result,id) {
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
    down?.hit && result.clicked && result.closed && result.returned===id &&
    Number.isFinite(aimMs) && aimMs >= 100 && Number.isFinite(down.ms) && down.ms > aimMs &&
    (wider || advanced || scaled));
}

function movingHit(result,id) {
  return Boolean(onTarget(result,id) && result.down.moving && result.down.ms<240);
}

function controlledHit(result,id) {
  return Boolean(movingHit(result,id) && controlledMotion(result.timing) &&
    Number.isFinite(result.aimEffectMs) && result.aimEffectMs>=100 &&
    result.timing.send.time>result.aimEffectMs);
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

async function inputRelay(page,touch,clock) {
  const pair=await gestureRelay(page,'pressTarget',({x,y})=>{
    assert(Number.isFinite(x) && Number.isFinite(y));
    const press=()=>touch?page.touchscreen.tap(x,y):page.mouse.click(x,y);
    return clock?clock.issue(press):press();
  });
  return async (trigger,frames)=>{
    await trigger.evaluate(arm,frames);
    await pair(()=>touch?trigger.tap():trigger.click());
  };
}

async function exercise(page,start,id,frames,engine,clock) {
  const trigger = page.locator('nav.ready [data-key="'+id+'"][aria-haspopup]');
  await start(trigger,frames);
  const dialog = page.locator('dialog[open]');
  try { await dialog.waitFor({state:'hidden',timeout:900}); }
  catch (error) { if (error.name!=='TimeoutError') throw error; }
  const result = await page.evaluate(()=>({...window.attempt,contacts:window.touchLog,
    closed:!document.querySelector('dialog[open]'),returned:document.activeElement?.dataset.key,
    afterChange:getComputedStyle(document.querySelector('dialog')).willChange}));
  result.timing=await clock.read();
  const proof=result.timing.controlled?controlledHit:movingHit;
  const passed=proof({...result,engine},id) && result.framesSeen.length===frames;
  if (!result.closed) {
    await page.keyboard.press('Escape');
    await dialog.waitFor({state:'hidden'});
  }
  return {...result,frames,passed};
}

async function series(browser,demo,engine,viewport,errors,controlled,only) {
  const {page,context,touch}=await localPage(browser,demo,viewport,errors,()=>{});
  const rows=[];
  try {
    await page.goto(origin+'/');
    await page.locator('nav.ready').waitFor();
    await page.evaluate(instrument,engine==='chromium' && touch);
    const clock=await inputTiming(page,controlled);
    const start=await inputRelay(page,touch,clock);
    async function run(id,frames,delayed) {
      if (only && (id!==only.id || frames!==only.frames || delayed!==only.delayed)) return;
      const sample=await exercise(page,start,id,frames,engine,clock);
      if (engine==='chromium' && touch) assert(touchSequence(sample.contacts,id),
        'Ouverture et fermeture par deux gestes tactiles distincts');
      assert(sample.aim.willChange.split(',').some(k=>k.trim()==='transform'),
        'Le calque doit être préparé pendant le trajet');
      assert.equal(sample.afterChange,'auto','Libérer le calque après la fermeture');
      if (delayed) assert.equal(sample.initialDelay,140);
      rows.push({engine,version:browser.version(),viewport,delayed,...sample});
    }
    for (const id of ['deemix','sonarr','bookorbit'])
      for (const frames of [1,2]) await run(id,frames,false);
    if (viewport==='desktop' || viewport==='portrait') {
      await page.evaluate(delayOpening);
      for (const frames of [1,2]) await run('deemix',frames,true);
    }
    return rows;
  } finally { await context.close(); }
}

function eligible(s) {
  return s.engine==='chromium' && s.viewport!=='desktop' && s.down?.ms>=240 &&
    s.framesSeen.length===s.frames && onTarget(s,s.id) && transportGap(s.timing);
}

async function main() {
  const {values,positionals} = parseArgs({allowPositionals:true,options:{compare:{type:'string'}}});
  assert.equal(positionals.length,2,'node tests/moving-close.cjs DEMO DOSSIER_NEUF [--compare RAPPORT]');
  const demo = prepare(...positionals,values.compare);
  const report = {application:demo.application,fixtures:demo.fixtures,results:[],delayed:[],errors:[],
    chromiumTouch:'SyntheticPointerActions',protocol:'motion/2'};
  for (const engine of ['chromium','webkit']) {
    const browser = await require('playwright')[engine].launch(inputOptions(engine));
    try {
      for (const viewport of Object.keys(viewports)) {
        const capture=(controlled,only)=>series(browser,demo,engine,viewport,report.errors,controlled,only);
        const first=await capture(false);
        const checks=await capture(true);
        assert.equal(first.length,checks.length);
        for (const [i,s] of first.entries()) {
          const key=r=>[r.id,r.frames,r.delayed];
          assert.deepEqual(key(s),key(checks[i]));
          const pair=await pairTrials(s,checks[i],eligible,async ()=>{
            const [confirmation]=await capture(false,s);
            assert.deepEqual(key(confirmation),key(s));
            return confirmation;
          });
          (s.delayed?report.delayed:report.results).push(pair);
          if (!s.passed || !pair.passed) console.error(engine,viewport,key(s),pair);
        }
      }
    } finally { await browser.close(); }
  }
  fs.writeFileSync(path.join(demo.destination,'report.json'),JSON.stringify(report,null,2),{mode:0o600});
  const all=[...report.results,...report.delayed];
  console.log('Temps réel initial et fonctionnel',all.filter(r=>r.real.passed).length,
    all.filter(r=>r.functional.passed).length,'sur',all.length,
    'confirmations distinctes',all.filter(r=>r.confirmation).length);
  assert.deepEqual(report.errors,[]);
  for (const [rows,size,label] of [[report.results,48,'fermetures en mouvement'],
      [report.delayed,8,'fermetures avec retard initial']]) {
    const passed=rows.filter(s=>s.passed).length;
    console.log(passed+'/'+rows.length,label);
    assert.equal(rows.length,size);
    assert.equal(passed,size);
  }
}
if (require.main === module) main().catch(error=>{console.error(error);process.exitCode=1});
module.exports = {movingHit,controlledHit,eligible,instrument,arm,inputRelay,inputOptions,touchSequence,panelScale};
