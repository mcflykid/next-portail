'use strict';
const assert=require('node:assert/strict');
const {loadavg}=require('node:os');

// Cet observateur ne modifie rien pendant la mesure réelle. Dans la preuve
// fonctionnelle indépendante, la dernière partie de l’aller est lue à
// mi-vitesse. L'effet reste actif. Aucun arrêt ni saut de pose.
function observeInput({controlled,compatibility}) {
  const panel=document.querySelector('dialog');
  const opening=()=>panel.getAnimations().find(a=>a.effect.target===panel && a.effect.getTiming().duration===240);
  const position=a=>a ? {time:a.currentTime,rate:a.playbackRate,running:a.playState==='running',
    duration:a.effect.getTiming().duration} : null;
  let flight,trace,frame,observer;
  function visible() {
    if(!panel.open || !panel.classList.contains('moving') || panel.classList.contains('closing'))return false;
    const r=panel.getBoundingClientRect(), style=getComputedStyle(panel);
    return style.visibility==='visible' && Number(style.opacity)>0 && r.width>0 && r.height>0 &&
      r.bottom>0 && r.top<innerHeight && r.right>0 && r.left<innerWidth;
  }
  function follow(animation) {
    flight=animation;
    const log=trace;
    for (const type of ['finish','cancel']) flight?.addEventListener(type,()=>{
      log[type+'Ms']=performance.now()-log.start;
    },{once:true});
    if (controlled && flight?.playState==='running' && flight.playbackRate===1) flight.playbackRate=.5;
  }
  window.inputProbe={
    controlled,compatibility,
    pose() {
      const style=getComputedStyle(panel),arrival=style.getPropertyValue('--arrival').trim();
      return {width:panel.getBoundingClientRect().width,arrival:arrival?Number(arrival):null,transform:style.transform};
    },
    time:()=>opening()?.currentTime,
    begin(start) {
      flight=null;
      trace={controlled,start,frames:[],longTasks:null};
      if(compatibility) trace.compatibility=true;
      frame=requestAnimationFrame(function tick() {
        trace.frames.push(performance.now()-trace.start);
        if (trace.frames.at(-1)<480) frame=requestAnimationFrame(tick);
      });
      if (PerformanceObserver.supportedEntryTypes.includes('longtask')) {
        trace.longTasks=[];
        observer=new PerformanceObserver(list=>{
          for(const t of list.getEntries()) trace.longTasks.push({at:t.startTime-start,ms:t.duration});
        });
        observer.observe({type:'longtask'});
      }
    },
    steer() {
      follow(opening());
    },
    signal() {
      if(compatibility) trace.visible=visible();
      trace.send=flight===opening()?position(flight):null;
      trace.signalMs=performance.now()-trace.start;
    },
    receive(e) {
      trace.receivedMs=performance.now()-trace.start;
      trace.eventMs=e.timeStamp-trace.start;
      trace.receipt=compatibility && flight!==opening()?null:position(flight);
      if(compatibility) {
        trace.visible=trace.visible && visible();
        trace.id=panel.dataset.module;
        trace.trusted=e.isTrusted;
      }
      cancelAnimationFrame(frame);
    },
    read() {
      cancelAnimationFrame(frame);
      observer?.disconnect();
      return trace;
    }
  };
}

// Encadrer le décalage entre les horloges monotones de la page et de Node.
// Ne pas confondre l’aller de la commande et son acquittement.
async function calibrate(page) {
  let lo=-Infinity,hi=Infinity;
  for(let i=0;i<4;i++) {
    const start=performance.now();
    const stamp=await page.evaluate(()=>performance.now());
    lo=Math.max(lo,stamp-performance.now()-1);
    hi=Math.min(hi,stamp-start+1);
  }
  return {lo,hi};
}

async function inputTiming(page,controlled,compatibility=false) {
  assert(!compatibility || controlled===true);
  await page.evaluate(observeInput,{controlled,compatibility});
  const before=await calibrate(page);
  let bridge,command,end,loop;
  return {
    async issue(fn) {
      bridge=performance.now();
      loop=performance.eventLoopUtilization();
      command=performance.now();
      try { await fn(); }
      finally { end=performance.now(); }
    },
    async read() {
      const elapsed=performance.eventLoopUtilization(loop);
      const data=await page.evaluate(()=>window.inputProbe.read());
      const after=await calibrate(page);
      const lo=Math.max(before.lo,after.lo),hi=Math.min(before.hi,after.hi);
      const local=n=>Number.isFinite(n) && hi>=lo ? n+(lo+hi)/2-data.start : null;
      return {...data,bridgeMs:local(bridge),commandMs:local(command),endMs:local(end),
        precisionMs:hi>=lo?(hi-lo)/2:null,driverBusy:elapsed.utilization,load1m:loadavg()[0]};
    }
  };
}

function sent(t) {
  const a=t?.send;
  return a?.duration===240 && a.running===true && a.rate===(t.controlled ? .5 : 1) && Number.isFinite(a.time) && a.time>=0 && a.time<240;
}
// Le pilote peut rendre le geste sur la trame d’envoi. La progression
// visible depuis la visée reste contrôlée séparément par chaque scénario.
function controlledMotion(t) {
  const b=t?.receipt;
  return sent(t) && !t.compatibility && t.controlled===true && Number.isFinite(t.receivedMs) &&
    Number.isFinite(t.signalMs) && t.receivedMs>=t.signalMs && t.receivedMs<240 && b?.duration===240 && b.rate===.5 && b.running===true &&
    Number.isFinite(b.time) && b.time>=t.send.time && b.time<240;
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

function growth(result) {
  const {aim,down}=result;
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
  return wider || advanced || scaled;
}

// Profil fonctionnel explicite. Les temps de transport sont conservés sans
// jamais être présentés comme une validation de performance à vitesse réelle.
function motionProfile(compatibility=false,previous) {
  const profile=compatibility?'compatibility':'local';
  if(previous)assert.equal(previous.profile??'local',profile,'Profil de référence incompatible');
  return {profile,performanceMeasured:!compatibility};
}
function counts(rows,compatibility=false) {
  const elapsed=s=>s.down?.ms??s.action?.elapsedMs??s.closeDownMs;
  return {attempts:rows.length,wallLate:rows.filter(s=>elapsed(s)>=240).length,
    performancePassed:compatibility?null:rows.filter(s=>s.passed && elapsed(s)>0 && elapsed(s)<240).length};
}
function compatibilityMotion(t,id) {
  const b=t?.receipt;
  return sent(t) && t.controlled===true && t.compatibility===true &&
    t.trusted===true && t.visible===true && t.id===id && typeof id==='string' &&
    [t.signalMs,t.eventMs,t.receivedMs].every(Number.isFinite) && t.signalMs>0 &&
    t.eventMs>=0 && t.receivedMs>=t.signalMs && t.send.time>=t.send.duration/3 &&
    b?.duration===240 && b.rate===.5 && b.running===true &&
    Number.isFinite(b.time) && b.time>=t.send.time && b.time<240;
}
function compatibilityCross(s,frames) {
  if(!compatibilityMotion(s.timing,s.id) || ![1,2].includes(frames) ||
     !Array.isArray(s.framesSeen) || s.framesSeen.length!==frames ||
     ![s.aimMs,s.aimEffectMs,s.aimTime,s.dispatchMs,s.dispatchTime].every(Number.isFinite) ||
     s.aimMs<100 || s.aimEffectMs<100 || s.timing.send.time<=s.aimEffectMs ||
     s.dispatchMs<s.aimMs || s.dispatchMs>s.timing.signalMs || !growth(s))return false;
  let previous=s.aimTime;
  for(const frame of s.framesSeen){
    if(!Number.isFinite(frame?.time) || frame.time<=previous)return false;
    previous=frame.time;
  }
  return previous===s.dispatchTime;
}

// Un événement déjà créé à temps mais traité en retard concerne le rendu.
// Une preuve ambiguë, une tâche longue ou une page bloquée restent bloquantes.
function transportGap(t,down) {
  if (!sent(t) || t.controlled!==false || !Array.isArray(t.longTasks) || !Array.isArray(t.frames)) return false;
  const {signalMs:s,bridgeMs:b,commandMs:c,precisionMs:u,eventMs:e,receivedMs:r,endMs:end}=t;
  // Pour le fond, la fin du geste est le clic. Le premier contact de
  // fermeture doit lui aussi avoir été créé et reçu après la limite.
  const event=down===undefined?e:down?.eventMs;
  const received=down===undefined?r:down?.elapsedMs;
  if (![s,b,c,u,e,r,end,event,received].every(Number.isFinite) || u<0 || u>5 || s<=0 ||
      b+u<s || c<b || c+u>=240-25 || end<c || end+u<e || e<240 || r<240 || r<e-1 || r-e>25 ||
      event<240 || received<240 || event>e || received>r || received<event-1 || received-event>25 ||
      event-(c+u)<50) return false;
  if (t.longTasks.some(task=>task.at<r && task.at+task.ms>0)) return false;
  // Du clic initial à l’événement, aucune interruption de rendu aussi
  // longue que le retard minimal de transmission. Sans trace, refus.
  const ticks=[0,...t.frames,e];
  return ticks.slice(1).every((v,i)=>Number.isFinite(v) && v>=ticks[i] && v-ticks[i]<50) &&
    t.frames.some(v=>v>s && v<240);
}

// La première mesure reste dans le rapport, y compris si elle est tardive.
// Seule une nouvelle observation à vitesse normale peut compléter sa preuve.
async function pairTrials(real,functional,qualify,confirm) {
  assert(real.timing.controlled===false && functional.timing.controlled===true);
  const pair={real,functional,passed:real.passed && functional.passed};
  if (!real.passed && functional.passed && qualify(real)) {
    const confirmation=await confirm();
    assert(confirmation!==real && confirmation.timing.controlled===false);
    pair.confirmation=confirmation;
    pair.passed=confirmation.passed;
  }
  return pair;
}
// Deux gestes de confiance sur les cibles attendues. Pour le dernier
// événement de chaque triplet seulement, WebKit livre parfois un MouseEvent
// ou un clic de compatibilité souris après les deux PointerEvent tactiles.
function directGestures(events,id,input,engine,control='fermer') {
  if(!Array.isArray(events) || events.length!==6 || !['touch','mouse'].includes(input)) return false;
  const types=['pointerdown','pointerup','click'];
  return [0,1,2,3,4,5].every(i=>{
    const e=events[i];
    if(e?.type!==types[i%3] || e.trusted!==true || e.target!==(i<3?id:control)) return false;
    if(engine==='webkit' && e.type==='click') {
      if(e.pointerType==null && e.pointerId==null) return true;
      if(input==='touch' && e.pointerType==='mouse' && e.pointerId===1) return true;
    }
    // WebKit macOS peut numéroter le contact tactile 0 avant le clic souris 1.
    // Le même identifiant reste obligatoire sur les deux temps de l'appui.
    const click=events[i<3?2:5];
    const zero=engine==='webkit' && input==='touch' && e.pointerId===0 &&
      click?.pointerType==='mouse' && click.pointerId===1;
    return e.pointerType===input && Number.isSafeInteger(e.pointerId) && (e.pointerId>0 || zero) &&
      e.pointerId===events[i<3?0:3].pointerId;
  });
}

// Preuve géométrique indépendante des gestes et des mesures de cadence.
// Chaque pose vient du style calculé sur la fenêtre, pas des clés déclarées.
function checkTravel({origin,opening,closing},id) {
  const [x,y]=origin;
  for(const [leg,poses] of [['aller',opening],['retour',closing]]) {
    const label=id+' · '+leg,forward=leg==='aller';
    assert.equal(poses?.length,5,label);
    const first=poses[0],last=poses.at(-1),sign=forward?1:-1;
    assert.equal(last.alpha,forward?1:0,label);
    assert.ok(forward ? first.alpha===0 || first.alpha===.975 : first.alpha===1,label);
    assert.ok(sign*(last.scale-first.scale)*first.width>1,label+' sans déplacement visible');
    for(const [i,p] of poses.entries()) {
      const t=p.alpha,previous=poses[i-1];
      assert.ok(t>=0 && t<=1 && p.width>0 && p.width===first.width &&
        Math.abs(p.scale-(.16+.84*t))*p.width<.5 &&
        Math.hypot(p.x-x*(1-t),p.y-y*(1-t))<.5,label+' · géométrie '+i);
      // Le cœur peut rattraper le premier tiers sur une page lente.
      if(i && !(forward && i===1 && first.alpha===.975)) {
        assert.ok(sign*(p.scale-previous.scale)>0 && sign*(t-previous.alpha)>0,label+' · inversion ou arrêt '+i);
      }
    }
  }
}

async function windowTravel(page,id) {
  const tile=page.locator('nav [aria-haspopup="dialog"][data-key="'+id+'"]');
  await tile.focus();
  await tile.evaluate(node=>{
    const panel=document.querySelector('dialog'),result=window.travel={};
    const observer=new MutationObserver(()=>{
      const back=panel.classList.contains('closing'),key=back?'closing':'opening';
      if(result[key] || !panel.open || !panel.classList.contains('moving')) return;
      const flight=panel.getAnimations().find(a=>a.effect.target===panel &&
        a.effect.getTiming().duration===(back?200:240));
      if(!flight)return;
      if(back) observer.disconnect();
      const rect=node.firstElementChild.getBoundingClientRect();
      result.origin??=[rect.x+rect.width/2-innerWidth/2,rect.y+rect.height/2-innerHeight/2];
      const time=flight.currentTime;
      flight.pause();
      try {
        result[key]=(back?[0,50,100,150,200]:[0,80,100,150,240]).map(ms=>{
          flight.currentTime=ms;
          const style=getComputedStyle(panel),matrix=new DOMMatrixReadOnly(style.transform);
          return {alpha:Number(style.opacity),width:panel.offsetWidth,x:matrix.e,y:matrix.f,
            scale:matrix.a===matrix.d && !matrix.b && !matrix.c ? matrix.a : NaN};
        });
      } finally {
        flight.currentTime=time;
        flight.play();
      }
    });
    observer.observe(panel,{attributes:true,attributeFilter:['class']});
  });
  await page.keyboard.press('Enter');
  await page.locator('dialog[open]:not(.moving)[data-module="'+id+'"]').waitFor();
  await page.keyboard.press('Escape');
  await page.locator('dialog[open]').waitFor({state:'hidden'});
  assert.ok(await tile.evaluate(n=>document.activeElement===n),id+' · retour clavier');
  checkTravel(await page.evaluate(()=>window.travel),id);
}

function checkReflection(samples,period,functional) {
  assert.ok(samples.every(([,x,y])=>Math.abs(Math.hypot(x,y)-52)<.01),'Rayon constant du reflet');
  // Une rotation doit être visible, dans le bon sens, sans cadence imposée.
  let advances=0;
  for(let i=1;i<samples.length;i++) {
    const [before,a,b]=samples[i-1],[now,x,y]=samples[i];
    // Au-delà d’un demi-tour, deux points ne suffisent plus à établir le sens.
    if(now-before>=period/2 || (a===x && b===y)) continue;
    assert.ok(a*y-b*x>0,'Rotation inversée du reflet');
    advances++;
  }
  assert.ok(advances>=2,'Reflet immobile ou rotation non observable');
  if(!functional) assert.ok(samples.length>=9,'Plusieurs positions du reflet sur un tour complet');
  const [[start,x,y]]=samples;
  for(const [time,cx,cy] of samples) {
    const angle=(time-start)*2*Math.PI/period;
    const dx=cx-(x*Math.cos(angle)-y*Math.sin(angle));
    const dy=cy-(x*Math.sin(angle)+y*Math.cos(angle));
    assert.ok(Math.hypot(dx,dy)<.5,'Rotation continue du reflet en 2,8 s');
  }
}

module.exports={checkTravel,windowTravel,checkReflection,directGestures,inputTiming,controlledMotion,transportGap,pairTrials,panelScale,growth,motionProfile,counts,
  compatibilityMotion,compatibilityCross};
