'use strict';
const assert=require('node:assert/strict');
const {test}=require('node:test');
const vm=require('node:vm');
const {actionHit,movingHit,compatibilityHit,instrument,parseMotionArgs}=require('./moving-close.cjs');

const id='deemix';
function witness(frames=2,delayed=true,input='mouse',engine='webkit') {
  const events=(target,pointerId)=>['pointerdown','pointerup','click'].map(type=>
    ({target,type,pointerId,trusted:true,pointerType:input}));
  return {id,engine,visible:true,siblings:true,neighbors:1,focus:true,clicked:true,closed:true,returned:id,
    opening:{id,duration:240,delay:delayed?140:0,moving:true,willChange:'transform, opacity'},
    initialDelay:delayed?140:undefined,afterChange:'auto',point:{x:12,y:14},aimTime:400,
    framesSeen:[{time:416},{time:430}].slice(0,frames),dispatchTime:frames===1?416:430,
    contacts:[...events(id,1),...events('fermer',input==='touch'?2:1)],
    down:{id,hit:true,pointHit:true,ms:810,moving:false}};
}

test('actions ne se combine ni avec les mesures ni avec une référence',()=>{
  const flags=(...options)=>parseMotionArgs(['demo','rapport',...options]).values;
  assert.equal(flags().actions,false);
  assert.equal(flags('--compatibility').compatibility,true);
  assert.equal(flags('--compare','avant').compare,'avant');
  assert.equal(flags('--actions').actions,true);
  assert.throws(()=>flags('--actions','--compatibility'));
  assert.throws(()=>flags('--compare','avant','--actions'));
});

test('la fermeture après animation prouve le geste seul, jamais sa phase',()=>{
  for(const engine of ['webkit','chromium']) for(const input of ['mouse','touch'])
    for(const frames of [1,2]) for(const delayed of [false,true]) {
      const row=witness(frames,delayed,input,engine);
      assert(actionHit(row,id,frames,delayed,input));
      assert(!movingHit(row,id));
      assert(!compatibilityHit(row,id,frames));
    }
});

test('la preuve exige ouverture, calque, délai demandé, trames distinctes, voisins, focus et retour',()=>{
  const row=witness(),valid=patch=>actionHit({...row,...patch},id,2,true,'mouse');
  for(const patch of [{opening:null},{initialDelay:0},{afterChange:'transform'},{point:null},{point:{x:1,y:NaN}},
    {visible:false},{neighbors:0},{siblings:false},{focus:false},{clicked:false},{down:null},{closed:false},
    {returned:'autre'},{framesSeen:[{time:416}]},{framesSeen:[{time:416},{time:416}]},{dispatchTime:431}])
    assert(!valid(patch));
  for(const patch of [{id:'autre'},{duration:200},{delay:0},{moving:false},{willChange:'auto'}])
    assert(!valid({opening:{...row.opening,...patch}}));
  for(const patch of [{hit:false},{id:'autre'},{pointHit:false}])
    assert(!valid({down:{...row.down,...patch}}));
});

test('un geste absent, non authentique ou reçu par un voisin ne vaut jamais fermeture',()=>{
  for(const input of ['mouse','touch']) {
    const row=witness(2,true,input);
    const valid=contacts=>actionHit({...row,contacts},id,2,true,input);
    for(let i=0;i<6;i++) {
      assert(!valid(row.contacts.filter((_,k)=>k!==i)));
      for(const patch of [{trusted:false},{type:'pointercancel'},{target:'voisin'}])
        assert(!valid(row.contacts.map((e,k)=>i===k?{...e,...patch}:e)));
    }
    assert(!valid([...row.contacts,...row.contacts]));
    assert(!valid(row.contacts.map(e=>({...e,pointerType:input==='touch'?'mouse':'touch'}))));
  }
});

test('la visée attend une croix visible, puis conserve son centre pendant deux trames distinctes',async()=>{
  let moving=true,visible=false,x=12,readings=0;
  const queue=[];
  const close={
    checkVisibility:()=>visible,
    contains:n=>n===close,
    getBoundingClientRect:()=>{readings++;return {x:x-2,y:12,width:4,height:4}}
  };
  const sibling={contains:n=>n===sibling,getBoundingClientRect:()=>({x:28,y:12,width:4,height:4})};
  const dialog={dataset:{module:id},open:true,querySelector:()=>close,querySelectorAll:()=>[sibling],
    contains:()=>true,classList:{contains:()=>moving},getBoundingClientRect:()=>({width:200}),
    getAnimations:()=>moving?[animation]:[]};
  const animation={effect:{target:dialog,getTiming:()=>({duration:240,delay:140})}};
  const document={querySelector:()=>dialog,addEventListener(){},timeline:{currentTime:0},
    elementFromPoint:left=>left===30?sibling:close};
  const window={attempt:{id,start:0},delayedOpening:animation};
  vm.runInNewContext('('+instrument.toString()+')("actions")',{
    document,window,requestAnimationFrame:fn=>queue.push(fn),performance:{now:()=>document.timeline.currentTime},
    getComputedStyle:()=>({willChange:moving?'transform, opacity':'auto',getPropertyValue:()=>''})
  });
  const point=window.aim(2);
  const tick=time=>{document.timeline.currentTime=time;queue.shift()()};
  tick(500);
  moving=false;
  tick(600);
  assert.equal(readings,0);
  visible=true;
  tick(700);
  x=80;
  for(const time of [700,701,701,702]) tick(time);
  const target=await point;
  assert.equal(readings,1);
  assert.equal(target.x,12);
  assert.equal(target.y,14);
  assert.equal(window.attempt.initialDelay,140);
  assert.equal(window.attempt.opening.willChange,'transform, opacity');
  assert.deepEqual(Array.from(window.attempt.framesSeen,f=>f.time),[701,702]);
});
