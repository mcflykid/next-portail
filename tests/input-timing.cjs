'use strict';
const assert=require('node:assert/strict');
const {loadavg}=require('node:os');

// Cet observateur ne modifie rien pendant la mesure réelle. Dans la preuve
// fonctionnelle indépendante, la dernière partie de l’aller est lue à
// mi-vitesse. L'effet reste actif. Aucun arrêt ni saut de pose.
function observeInput(controlled) {
  const panel=document.querySelector('dialog');
  const opening=()=>panel.getAnimations().find(a=>a.effect.target===panel && a.effect.getTiming().duration===240);
  const position=a=>a ? {time:a.currentTime,rate:a.playbackRate,running:a.playState==='running',
    duration:a.effect.getTiming().duration} : null;
  let flight,trace,frame,observer;
  window.inputProbe={
    controlled,
    time:()=>opening()?.currentTime,
    begin(start) {
      flight=null;
      trace={controlled,start,frames:[],longTasks:null};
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
      flight=opening();
      const log=trace;
      for (const type of ['finish','cancel']) flight?.addEventListener(type,()=>{
        log[type+'Ms']=performance.now()-log.start;
      },{once:true});
      if (controlled && flight?.playState==='running' && flight.playbackRate===1) flight.playbackRate=.5;
    },
    signal() {
      trace.send=flight===opening()?position(flight):null;
      trace.signalMs=performance.now()-trace.start;
    },
    receive(e) {
      trace.receivedMs=performance.now()-trace.start;
      trace.eventMs=e.timeStamp-trace.start;
      trace.receipt=position(flight);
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

async function inputTiming(page,controlled) {
  await page.evaluate(observeInput,controlled);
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
  return sent(t) && t.controlled===true && Number.isFinite(t.receivedMs) &&
    Number.isFinite(t.signalMs) && t.receivedMs>=t.signalMs && t.receivedMs<240 && b?.duration===240 && b.rate===.5 && b.running===true &&
    Number.isFinite(b.time) && b.time>=t.send.time && b.time<240;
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
module.exports={inputTiming,controlledMotion,transportGap,pairTrials};
