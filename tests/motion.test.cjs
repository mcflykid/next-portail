'use strict';
const {test}=require('node:test');
const assert=require('node:assert/strict');
const {checkTravel,checkReflection,compatibilityMotion,controlledMotion,motionProfile,counts}=require('./input-timing.cjs');
const {controlledHit,compatibilityHit}=require('./moving-close.cjs');
const {dismissErrors}=require('./measure-interactions.cjs');
const {defects}=require('./measure.cjs');

test('Le reflet garde sa phase à moins de 0,5 px même si la cadence reste en diagnostic',()=>{
  const pose=(t,offset=0)=>{
    const a=2*Math.PI*t/2800+offset/52;
    return [t,52*Math.cos(a),52*Math.sin(a)];
  };
  const path=[163,562,1100,1970,2963].map(t=>pose(t));
  assert.doesNotThrow(()=>checkReflection(path,2800,true));
  assert.throws(()=>checkReflection(path,2800,false),/Plusieurs positions/);
  assert.throws(()=>checkReflection(path.with(2,pose(1100,.51)),2800,true),/Rotation continue/);
  assert.throws(()=>checkReflection(path.with(2,pose(1100,-90)),2800,true),/Rotation inversée/);
  assert.throws(()=>checkReflection(path.with(2,[1100,0,53]),2800,true),/Rayon constant/);
});

test('Le trajet réel du panneau est contrôlé séparément des instants d’appui',()=>{
  const pose=alpha=>({alpha,width:284,x:90*(1-alpha),y:-131*(1-alpha),
    scale:.16+.84*alpha});
  const reply={origin:[90,-131],opening:[0,.975,.98,.994,1].map(pose),
    closing:[1,.62,.22,.06,0].map(pose)};
  assert.doesNotThrow(()=>checkTravel(reply,'deemix'));
  for(const [leg,i,patch] of [
    ['opening',3,{...reply.opening[2]}],['closing',3,{scale:1}],
    ['closing',2,{x:999}],['closing',4,{alpha:.3}],['opening',1,{scale:NaN}],
    ['opening',4,{y:1}],['opening',0,{width:0}]
  ]) assert.throws(()=>checkTravel({...reply,[leg]:reply[leg].with(i,{...reply[leg][i],...patch})},'deemix'),/deemix/);
  assert.throws(()=>checkTravel({...reply,closing:[]},'deemix'),/deemix/);
});

const pose={duration:240,running:true,time:133,rate:.5};
const trace={controlled:true,compatibility:true,id:'deemix',trusted:true,visible:true,
  signalMs:266,eventMs:305,receivedMs:306,send:pose,receipt:{...pose,time:151}};
const cross={engine:'chromium',id:'deemix',visible:true,siblings:true,focus:true,clicked:true,
  closed:true,returned:'deemix',aimMs:202,aimEffectMs:101,aimTime:400,dispatchTime:432,dispatchMs:266,
  framesSeen:[{time:416},{time:432}],aim:{width:280,arrival:.98},
  down:{ms:306,moving:true,hit:true,width:282,arrival:.99},timing:trace};

test('Un effet vivant à 151 ms et un contact mural à 306 ms restent deux constats distincts',()=>{
  assert(compatibilityMotion(trace,'deemix'));
  assert(!controlledMotion(trace));
  assert(compatibilityHit(cross,'deemix',2));
  assert(!controlledHit(cross,'deemix'));
  assert.deepEqual(counts([cross],true),{attempts:1,wallLate:1,performancePassed:null});
  assert.equal(motionProfile(true).performanceMeasured,false);
  assert.equal(motionProfile(false).performanceMeasured,true);
  assert.equal(motionProfile(undefined).profile,'local');
  assert.throws(()=>motionProfile(true,{profile:'local'}));
  assert.throws(()=>motionProfile(false,{profile:'compatibility'}));
});

test('Refuser effet absent, expiré, immobile, remplacé, autre durée, cible ou cadence',()=>{
  for(const trouble of [{controlled:false},{compatibility:false},{visible:false},{trusted:false},
    {id:'autre'},{send:null},{receipt:null},{signalMs:307},{receivedMs:NaN},{eventMs:null}]){
    assert(!compatibilityMotion({...trace,...trouble},'deemix'));
  }
  for(const k of ['send','receipt'])for(const patch of [
    {duration:241},{running:false},{time:null},{time:NaN},{time:240},{time:241},{rate:1},{rate:0}]){
    assert(!compatibilityMotion({...trace,[k]:{...trace[k],...patch}},'deemix'));
  }
  assert(!compatibilityMotion({...trace,receipt:{...pose,time:132}},'deemix'));
});

test('La croix exige la vraie cible, la visée après 100 ms et une ou deux trames distinctes',()=>{
  assert(compatibilityHit({...cross,framesSeen:[{time:432}]},'deemix',1));
  assert(!compatibilityHit(cross,'deemix',1));
  for(const patch of [{focus:false},{closed:false},{clicked:false},{visible:false},{siblings:false},{returned:'cpu'},
    {aimMs:99},{aimEffectMs:99},{aimEffectMs:133},{framesSeen:[{time:400},{time:432}]},
    {framesSeen:[{time:432},{time:432}]},{dispatchTime:416}])
    assert(!compatibilityHit({...cross,...patch},'deemix',2));
  for(const patch of [{moving:false},{hit:false},cross.aim])
    assert(!compatibilityHit({...cross,down:{...cross.down,...patch}},'deemix',2));
});

test('Échap et fond exigent trois poses, plus de 1 px et retour du focus',()=>{
  const s={id:'deemix',early:true,opening:[50,91,120],openingTimes:[101,121,137],closing:[130,115,91],
    action:{width:130,moving:true,trusted:true,direct:true,elapsedMs:306},
    closed:true,focusInside:true,focusReturned:true,timing:trace};
  for(const mode of ['escape','backdrop']){
    const row={...s,mode};
    assert.deepEqual(dismissErrors(row,true),[]);
    assert(dismissErrors(row).length);
    for(const patch of [{opening:[50,120]},{opening:[50,50,51]},{closing:[130,129]},
      {openingTimes:[101,121,121]},{focusReturned:false},{closed:false},{timing:null},
      {action:{...s.action,direct:false}},{timing:{...trace,receipt:{...pose,time:240}}}])
      assert(dismissErrors({...row,...patch},true).length);
  }
});

test('T8 rapide distingue retard mural, absence de progression et geste hors effet',()=>{
  const s={...cross,phase:'early',hitTest:true,downHit:true,closeHit:true,focusInside:true,
    focusReturned:true,moving:true,closeDownMs:306,framesSeen:[{time:432}]};
  assert.deepEqual(defects(s,'deemix',true),[]);
  assert(defects(s,'deemix',false).length);
  for(const patch of [{timing:null},{moving:false},{downHit:false},{closeHit:false},{focusReturned:false},
    {hitTest:false},{framesSeen:[]},{aimEffectMs:70},{down:{...s.down,...s.aim}},
    {timing:{...trace,receipt:{...pose,time:240}}}])
    assert(defects({...s,...patch},'deemix',true).length);
});

test('Le témoin conserve la vitesse du premier tiers et refuse le remplacement du trajet visé',async()=>{
  const {inputTiming}=require('./input-timing.cjs');
  const vm=require('node:vm');
  async function observe(controlled,compatibility,mutation){
    let elapsed=0, signal, opacity='1';
    const panel={open:true,dataset:{module:'deemix'},classList:{contains:k=>k==='moving'},
      getBoundingClientRect:()=>({width:200,height:200,top:15,left:15,bottom:215,right:215})};
    const effect=duration=>({effect:{target:panel,getTiming:()=>({duration})},
      get currentTime(){return elapsed/2},playbackRate:1,playState:'running',addEventListener(){}});
    const back=effect(200),flight=effect(240);
    let shown=flight;
    panel.getAnimations=()=>[back,shown];
    const context={window:{},document:{querySelector:()=>panel},performance:{now:()=>elapsed},
      getComputedStyle:()=>({visibility:'visible',opacity}),innerHeight:500,innerWidth:500,
      requestAnimationFrame:()=>1,cancelAnimationFrame(){},PerformanceObserver:{supportedEntryTypes:[]},
      MutationObserver:class {constructor(fn){signal=fn}observe(){}disconnect(){}}};
    const page={evaluate:(fn,arg)=>vm.runInNewContext('('+fn.toString()+')(arg)',{...context,arg})};
    await inputTiming(page,controlled,compatibility);
    const probe=context.window.inputProbe;
    probe.begin(0);
    signal?.();
    // Le cœur examine la position du premier tiers à 80 ms réelles.
    elapsed=80;
    assert.equal(flight.playbackRate,1);
    elapsed=205;
    probe.steer();
    assert.equal(flight.playbackRate,controlled ? .5 : 1);
    assert.equal(back.playbackRate,1);
    elapsed=266;
    probe.signal();
    if(mutation==='autre')shown=effect(240);
    if(mutation==='masque')opacity='0';
    if(mutation==='pause')flight.playState='paused';
    if(mutation==='ferme')panel.open=false;
    elapsed=306;
    probe.receive({timeStamp:305,isTrusted:true});
    return probe.read();
  }
  assert(!compatibilityMotion(await observe(false,false),'deemix'));
  assert(!compatibilityMotion(await observe(true,false),'deemix'));
  assert(compatibilityMotion(await observe(true,true),'deemix'));
  for(const faute of ['autre','masque','pause','ferme'])
    assert(!compatibilityMotion(await observe(true,true,faute),'deemix'));
});
