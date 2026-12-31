'use strict';
// node tests/moving-close.cjs DEMO DOSSIER_NEUF [--compare RAPPORT]
// La commande tactile peut arriver une ou deux images après la visée.
// Conserver ses coordonnées initiales, sans réessai ni attente de stabilité.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const {parseArgs} = require('node:util');
const {prepare, localPage, origin, viewports} = require('./measure.cjs');

function instrument() {
  const dialog = document.querySelector('dialog');
  const close = dialog.querySelector('header button[aria-label="Fermer"]');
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
    return {transform,width:dialog.getBoundingClientRect().width,arrival:arrival ? Number(arrival) : null};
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

function movingHit(result,id) {
  const {aimMs,aim,down} = result;
  // La croix peut rester au même endroit pendant que la fenêtre grandit.
  const wider = Number.isFinite(aim?.width) && aim.width > 0 &&
    Number.isFinite(down?.width) && down.width > aim.width;
  const advanced = Number.isFinite(aim?.arrival) && aim.arrival >= 0 &&
    Number.isFinite(down?.arrival) && down.arrival > aim.arrival && down.arrival <= 1;
  return Boolean(result.id===id && result.visible && result.siblings && result.focus &&
    down?.moving && down.hit && result.clicked && result.closed && result.returned===id &&
    Number.isFinite(aimMs) && aimMs >= 100 && Number.isFinite(down.ms) && down.ms > aimMs && down.ms < 240 &&
    (wider || advanced));
}

// Commencer sur le clic dans la page, après le gestionnaire d'ouverture.
// Attendre l'acquittement du pilote avant d'armer la visée peut faire
// perdre les premières images lorsque le navigateur est chargé.
function arm(button,frames) {
  window.aimed=null;
  button.addEventListener('click',event=>{
    if(!event.isTrusted) return;
    window.aimed=window.aim(frames);
    window.aimed.then(window.pressTarget);
  },{once:true});
}

// La réponse à la première commande peut rester en attente côté pilote
// après le clic réel. Transmettre le point depuis la page dès la dernière
// trame demandée. Les deux commandes Playwright doivent aboutir.
async function inputRelay(page,touch) {
  let pending;
  await page.exposeBinding('pressTarget',({frame},point)=>{
    assert.equal(frame,page.mainFrame());
    assert(pending && Number.isFinite(point.x) && Number.isFinite(point.y));
    pending.resolve(point);
    pending=null;
  });
  return async (trigger,frames)=>{
    await trigger.evaluate(arm,frames);
    const target=pending=Promise.withResolvers();
    const timer=setTimeout(()=>target.reject(new Error('Visée absente')),4500);
    try {
      await Promise.all([
        target.promise.then(({x,y})=>touch?page.touchscreen.tap(x,y):page.mouse.click(x,y)),
        touch?trigger.tap():trigger.click()
      ]);
    } finally {
      clearTimeout(timer);
      pending=null;
    }
  };
}

async function exercise(page,start,id,frames) {
  const trigger = page.locator('nav.ready [data-key="'+id+'"][aria-haspopup]');
  await start(trigger,frames);
  const dialog = page.locator('dialog[open]');
  try { await dialog.waitFor({state:'hidden',timeout:900}); }
  catch (error) { if (error.name!=='TimeoutError') throw error; }
  const result = await page.evaluate(()=>({...window.attempt,
    closed:!document.querySelector('dialog[open]'),returned:document.activeElement?.dataset.key}));
  const passed = movingHit(result,id) && result.framesSeen.length===frames;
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
  const report = {application:demo.application,fixtures:demo.fixtures,results:[],delayed:[],errors:[]};
  for (const engine of ['chromium','webkit']) {
    const browser = await require('playwright')[engine].launch();
    try {
      for (const viewport of Object.keys(viewports)) {
        const {page,context,touch} = await localPage(browser,demo,viewport,report.errors,()=>{});
        try {
          await page.goto(origin+'/');
          await page.locator('nav.ready').waitFor();
          await page.evaluate(instrument);
          const start=await inputRelay(page,touch);
          for (const id of ['deemix','sonarr','bookorbit']) {
            for (const frames of [1,2]) {
              const sample = await exercise(page,start,id,frames);
              report.results.push({engine,viewport,...sample});
              if (!sample.passed) console.error(engine,viewport,id,frames,sample);
            }
          }
          if (viewport==='desktop' || viewport==='portrait') {
            await page.evaluate(delayOpening);
            for (const frames of [1,2]) {
              const sample = await exercise(page,start,'deemix',frames);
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
}
if (require.main === module) main().catch(error=>{console.error(error);process.exitCode=1});
module.exports = {movingHit,instrument,arm,inputRelay};
