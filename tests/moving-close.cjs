'use strict';
// node tests/moving-close.cjs DEMO DOSSIER_NEUF [--compare RAPPORT] [--compatibility] | --actions
// La commande tactile peut arriver une ou deux images après la visée.
// Conserver ses coordonnées initiales, sans réessai ni attente de stabilité.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const {parseArgs} = require('node:util');
const {directGestures,inputTiming,controlledMotion,transportGap,pairTrials,panelScale,growth,motionProfile,counts,compatibilityCross}=require('./input-timing.cjs');
const {prepare, localPage, origin, viewports, gestureRelay} = require('./measure.cjs');

// Playwright 1.65.1 fournit déjà ces fonctions dans un seul argument.
// Les conserver et demander à Chromium de mettre le toucher dans la file
// des gestes, sans attendre une présentation de plus avant de l’envoyer.
// Sur Ubuntu, cette option expérimentale retire le clic qui suit le toucher.
// Le pilote standard y livre le triplet complet sur les deux cibles.
function inputOptions(engine,legacy=Boolean(process.env.PLAYWRIGHT_LEGACY_SCREENSHOT),platform=process.platform) {
  if(engine!=='chromium' || platform!=='darwin') return {};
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
  const actions=auditTouch==='actions';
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
    if(actions) Object.assign(s.down,{id:dialog.dataset.module,pointHit:contains(s.point,close)});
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
    if(actions) {
      // Le clic vient d’installer l’effet natif. L’observer avant que le
      // premier rendu ou un acquittement tardif ne le laisse s’achever.
      const animation=dialog.getAnimations().find(a=>a.effect.target===dialog && a.effect.getTiming().duration===240);
      if(animation) {
        const {duration,delay}=animation.effect.getTiming();
        s.opening={id:dialog.dataset.module,duration,delay,willChange:getComputedStyle(dialog).willChange,
          moving:dialog.open && dialog.classList.contains('moving')};
      }
    }
    requestAnimationFrame(function tick() {
      const probe=window.inputProbe;
      const elapsed=performance.now()-s.start;
      const limit=probe?.compatibility ? 480 : 240;
      // Les actions vérifient la cible une fois le cadre en place. Les
      // deux mesures de mouvement gardent leur visée en cours de trajet.
      if(actions) {
        if(dialog.classList.contains('moving') || !dialog.open ||
           !close.checkVisibility({checkOpacity:true,checkVisibilityCSS:true})) return requestAnimationFrame(tick);
      } else if (elapsed<100 || (probe?.controlled && elapsed<limit && probe.time()<100))
        return requestAnimationFrame(tick);
      s.aimEffectMs=probe?.time();
      s.aimMs = performance.now()-s.start;
      s.point = center(close);
      s.aim = progress();
      s.visible = (actions ? dialog.dataset.module===s.id : opening()) && contains(s.point,close);
      const neighbors=[...dialog.querySelectorAll('header a,header button:not([aria-label="Fermer"])')];
      s.siblings=neighbors.every(node=>contains(center(node),node));
      if(actions) {
        Object.freeze(s.point);
        s.neighbors=neighbors.length;
      }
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
          if(!actions) effect.updateTiming({delay:0});
          delete window.delayedOpening;
        }
        const time = document.timeline.currentTime;
        if (time > previous) {
          s.framesSeen.push({time,...progress()});
          previous = time;
          --latency;
        }
        // Le plafond d'attente ne remplace jamais le contrôle de l'effet reçu.
        if (latency && (actions || performance.now()-s.start < limit)) return requestAnimationFrame(wait);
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

function onTarget(result,id) {
  const {aimMs,down} = result;
  return Boolean(result.id===id && result.visible && result.siblings && result.focus &&
    down?.hit && result.clicked && result.closed && result.returned===id &&
    Number.isFinite(aimMs) && aimMs >= 100 && Number.isFinite(down.ms) && down.ms > aimMs &&
    growth(result));
}

function movingHit(result,id) {
  return Boolean(onTarget(result,id) && result.down.moving && result.down.ms<240);
}

function controlledHit(result,id) {
  return Boolean(movingHit(result,id) && controlledMotion(result.timing) &&
    Number.isFinite(result.aimEffectMs) && result.aimEffectMs>=100 &&
    result.timing.send.time>result.aimEffectMs);
}

function compatibilityHit(result,id,frames) {
  return Boolean(onTarget(result,id) && result.down.moving && compatibilityCross(result,frames));
}

// Ce parcours prouve les deux gestes et la restitution, sans verdict de vitesse.
function actionHit(s,id,frames,delayed,input) {
  const {opening,contacts,point,down}=s;
  if(s.id!==id || opening?.id!==id || opening.duration!==240 || !opening.moving ||
      opening.delay!==(delayed?140:0) || (delayed && s.initialDelay!==140) ||
      !opening.willChange?.split(',').some(k=>k.trim()==='transform') || s.afterChange!=='auto' ||
      !s.visible || !(s.neighbors>0) || !s.siblings || !s.focus || !down?.hit || down.id!==id ||
      !down.pointHit || !s.clicked || !s.closed || s.returned!==id) return false;
  if(![point?.x,point?.y,s.aimTime].every(Number.isFinite) || ![1,2].includes(frames) ||
      !Array.isArray(s.framesSeen) || s.framesSeen.length!==frames) return false;
  let previous=s.aimTime;
  for(const frame of s.framesSeen) {
    if(!Number.isFinite(frame?.time) || frame.time<=previous) return false;
    previous=frame.time;
  }
  if(previous!==s.dispatchTime || !['touch','mouse'].includes(input)) return false;
  if(input==='touch' && s.engine==='chromium') return touchSequence(contacts,id);
  return directGestures(contacts,id,input,s.engine);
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

async function exercise(page,start,id,frames,engine,clock,compatibility,action) {
  const trigger = page.locator('nav.ready [data-key="'+id+'"][aria-haspopup]');
  await start(trigger,frames);
  const dialog = page.locator('dialog[open]');
  try { await dialog.waitFor({state:'hidden',timeout:900}); }
  catch (error) { if (error.name!=='TimeoutError') throw error; }
  const result = await page.evaluate(()=>({...window.attempt,contacts:window.touchLog,
    closed:!document.querySelector('dialog[open]'),returned:document.activeElement?.dataset.key,
    afterChange:getComputedStyle(document.querySelector('dialog')).willChange}));
  let passed;
  if(action) {
    result.input=action.input;
    passed=actionHit({...result,engine},id,frames,action.delayed,action.input);
  } else {
    result.timing=await clock.read();
    const proof=compatibility?compatibilityHit:result.timing.controlled?controlledHit:movingHit;
    passed=proof({...result,engine},id,frames) && result.framesSeen.length===frames;
  }
  if (!result.closed) {
    await page.keyboard.press('Escape');
    await dialog.waitFor({state:'hidden'});
  }
  return {...result,frames,passed};
}

async function series(browser,demo,engine,viewport,errors,controlled,only,compatibility,actions) {
  const {page,context,touch}=await localPage(browser,demo,viewport,errors,()=>{});
  const rows=[];
  try {
    await page.goto(origin+'/');
    await page.locator('nav.ready').waitFor();
    await page.evaluate(instrument,actions?'actions':engine==='chromium' && touch);
    const clock=actions?null:await inputTiming(page,controlled,compatibility);
    const start=await inputRelay(page,touch,clock);
    async function run(id,frames,delayed) {
      if (only && (id!==only.id || frames!==only.frames || delayed!==only.delayed)) return;
      const action=actions && {input:touch?'touch':'mouse',delayed};
      const sample=await exercise(page,start,id,frames,engine,clock,compatibility,action);
      if (!actions) {
        if (engine==='chromium' && touch) assert(touchSequence(sample.contacts,id),
          'Ouverture et fermeture par deux gestes tactiles distincts');
        assert(sample.aim.willChange.split(',').some(k=>k.trim()==='transform'),
          'Le calque doit être préparé pendant le trajet');
        assert.equal(sample.afterChange,'auto','Libérer le calque après la fermeture');
        if (delayed) assert.equal(sample.initialDelay,140);
      }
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

function parseMotionArgs(args) {
  const {values,positionals}=parseArgs({args,allowPositionals:true,options:{compare:{type:'string'},
    compatibility:{type:'boolean',default:false},actions:{type:'boolean',default:false}}});
  assert(!values.actions || (!values.compatibility && values.compare===undefined),
    '--actions exclut --compatibility et --compare');
  assert.equal(positionals.length,2,'node tests/moving-close.cjs DEMO DOSSIER_NEUF [--compare RAPPORT] [--compatibility] | --actions');
  return {values,positionals};
}

async function main() {
  const {values,positionals}=parseMotionArgs(process.argv.slice(2));
  const demo = prepare(...positionals,values.compare,!values.actions);
  const {compatibility,actions}=values;
  const profile=actions?{profile:'actions',performanceMeasured:false}:motionProfile(compatibility,demo.previous);
  const report = {...profile,nativeFrames:demo.nativeFrames,application:demo.application,fixtures:demo.fixtures,results:[],delayed:[],errors:[],
    chromiumTouch:inputOptions('chromium').args?'SyntheticPointerActions':'Playwright tap',protocol:'motion/2'};
  for (const engine of ['chromium','webkit']) {
    const browser = await require('playwright')[engine].launch(inputOptions(engine));
    try {
      for (const viewport of Object.keys(viewports)) {
        const capture=(controlled,only)=>series(browser,demo,engine,viewport,report.errors,controlled,only,compatibility,actions);
        if(compatibility || actions) {
          for(const functional of await capture(compatibility)) {
            const row={functional,passed:functional.passed};
            (functional.delayed?report.delayed:report.results).push(row);
            if(!row.passed) console.error(engine,viewport,functional.id,row);
          }
          continue;
        }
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
  const all=[...report.results,...report.delayed];
  report.counts=actions?{attempts:all.length,passed:all.filter(s=>s.passed).length,performancePassed:null}:
    {...counts(all.map(r=>compatibility?r.functional:r.real),compatibility),
    real:all.filter(r=>r.real).length,controlled:all.filter(r=>r.functional).length,
    controlledPassed:all.filter(r=>r.functional?.passed).length,
    confirmations:all.filter(r=>r.confirmation).length};
  fs.writeFileSync(path.join(demo.destination,'report.json'),JSON.stringify(report,null,2),{mode:0o600});
  console.log(report.profile,report.counts);
  if(actions) assert.equal(report.counts.attempts,56);
  else {
    assert.equal(report.counts.real,compatibility?0:56);
    assert.equal(report.counts.controlled,56);
  }
  assert.deepEqual(report.errors,[]);
  for (const [rows,size,label] of [[report.results,48,actions?'fermetures fonctionnelles':'fermetures en mouvement'],
      [report.delayed,8,'fermetures avec retard initial']]) {
    const passed=rows.filter(s=>s.passed).length;
    console.log(passed+'/'+rows.length,label);
    assert.equal(rows.length,size);
    assert.equal(passed,size);
  }
}
if (require.main === module) main().catch(error=>{console.error(error);process.exitCode=1});
module.exports = {actionHit,parseMotionArgs,movingHit,controlledHit,compatibilityHit,eligible,instrument,arm,inputRelay,inputOptions,touchSequence,panelScale};
