'use strict';
const {test}=require('node:test');
const assert=require('node:assert/strict');
const {parseOptions,defects,actionCounts,actionProfile,actionResult}=require('./measure.cjs');

const contact=(target,pointerId,pointerType='touch')=>['pointerdown','pointerup','click'].map(type=>
  ({type,target,pointerId,pointerType,trusted:true}));
const early={id:'alerts',phase:'early',hitTest:true,downHit:true,closeHit:true,closed:true,
  focusInside:true,focusReturned:true,retainedChildren:0,alertsRendered:true,
  module:'alerts',visible:true,content:true,unavailable:false,overflowPx:0,
  contacts:[...contact('alerts',2),...contact('fermer',3)]};
const problems=(s,touch=true)=>defects(s,'alerts',false,{touch,engine:'webkit'});

test('Le profil actions impose le bilan et exclut les deux usages de mesure',()=>{
  const flags=(...args)=>parseOptions(['DEMO','SORTIE',...args]).values;
  assert.equal(flags('--actions').alerts,true);
  assert.deepEqual(actionProfile(flags('--actions','--alerts')),{profile:'actions',performanceMeasured:false});
  assert.deepEqual(actionProfile(flags('--compatibility')),{profile:'compatibility',performanceMeasured:false});
  assert.deepEqual(actionProfile(flags()),{profile:'local',performanceMeasured:true});
  for(const args of [['--compatibility'],['--compare','reference'],['--compare=']])
    assert.throws(()=>flags('--actions',...args),/--actions/);
  assert.throws(()=>actionProfile(flags(),{profile:'actions'}),/incompatible/);
});

test('Deux vrais gestes au bon endroit, sans certifier une vitesse ni une cadence',()=>{
  const late={...early,moving:false,closeDownMs:420};
  assert.deepEqual(problems(late),[]);
  assert(defects(late,'alerts').length);
  assert(defects(late,'alerts',true).length);
  assert.deepEqual(problems({...early,contacts:[...contact('alerts',1,'mouse'),...contact('fermer',1,'mouse')]},false),[]);
  // WebKit peut émettre un MouseEvent pour click après les deux PointerEvent tactiles.
  assert.deepEqual(problems({...early,contacts:early.contacts.map(e=>e.type==='click'?
    {target:e.target,type:e.type,trusted:true}:e)}),[]);
});

test('Aucun appui absent, interverti, hors cible, annulé, artificiel ou doublé ne passe',()=>{
  const events=early.contacts;
  assert.deepEqual(problems(early),[]);
  for(let i=0;i<events.length;i++) {
    assert(problems({...early,contacts:events.toSpliced(i,1)}).length);
    for(const delta of [{trusted:false},{target:'cpu'},{type:'pointercancel'}])
      assert(problems({...early,contacts:events.with(i,{...events[i],...delta})}).length);
  }
  for(const contacts of [undefined,[],events.toReversed(),[...events,...events],
    events.with(4,{...events[4],pointerId:6}),events.with(0,{...events[0],pointerType:'mouse'})])
    assert(problems({...early,contacts}).length);
  assert(problems(early,false).length);
});

test('Les trois séries exigent bon module, visibilité, contenu, bilan, focus, fermeture et nettoyage',()=>{
  for(const phase of ['early','first','reopen']) {
    assert.deepEqual(problems({...early,phase}),[]);
    for(const delta of [{module:'plex'},{visible:false},{unavailable:true},{hitTest:false},{closeHit:false},
      {downHit:false},{focusInside:false},{closed:false},{focusReturned:false},{alertsRendered:false},
      {retainedChildren:1},{contacts:[]}])
      assert(problems({...early,phase,...delta}).length,JSON.stringify({phase,...delta}));
    assert(problems({...early,phase,content:false}).length);
    if(phase!=='early') assert(problems({...early,phase,overflowPx:2}).length);
  }
});

test('Le décompte repose sur les appuis de fermeture précoces effectivement reçus',()=>{
  const rows=[early,{...early,phase:'first'},{...early,phase:'reopen'}];
  assert.deepEqual(actionCounts(rows),{attempts:1,rest:2,performancePassed:null});
  for(const contacts of [undefined,[],early.contacts.slice(0,3),
    early.contacts.with(3,{...early.contacts[3],trusted:false})])
    assert.equal(actionCounts([{...early,contacts}]).attempts,0);
  assert.equal(actionCounts([{...early,contacts:[...early.contacts,...contact('fermer',4)]}]).attempts,2);
});

test('Le rapport fonctionnel garde les preuves de geste sans publier de mesures chronométrées',()=>{
  const result={startup:{motion:true,dials:31,ids:['alerts'],grid:{active:true},readyMs:95},
    samples:[{...early,frames:[45],closeDownMs:345,passed:true}],errors:[]};
  const {startup,samples}=actionResult(result);
  assert.deepEqual(startup,{motion:true,dials:31,ids:['alerts'],grid:{active:true}});
  assert.equal(samples[0].passed,true);
  assert.deepEqual(problems(samples[0]),[]);
  assert.equal(Object.hasOwn(samples[0],'closeDownMs'),false);
  assert.equal(Object.hasOwn(samples[0],'frames'),false);
});

test('WebKit sur écran tactile peut émettre un clic de compatibilité souris après les deux contacts tactiles',()=>{
  const contacts=['alerts','fermer'].flatMap(target=>contact(target,2).map(e=>
    e.type==='click'?{...e,pointerType:'mouse',pointerId:1}:e));
  const check=(events,engine='webkit')=>defects({...early,contacts:events},'alerts',false,{touch:true,engine});
  assert.deepEqual(check(contacts),[]);
  assert(check(contacts,'chromium').length);
  for(const i of [0,1,3,4]) assert(check(contacts.with(i,{...contacts[i],pointerType:'mouse'})).length);
  for(const i of [2,5]) for(const delta of [
    {target:'voisin'},{trusted:false},{pointerType:'pen'},{pointerId:7},{type:'pointercancel'}
  ]) assert(check(contacts.with(i,{...contacts[i],...delta})).length);
});

test('WebKit tactile admet l’identifiant zéro uniquement pour une paire suivie du clic souris 1',()=>{
  const contacts=['alerts','fermer'].flatMap(target=>contact(target,0).map(e=>
    e.type==='click'?{...e,pointerType:'mouse',pointerId:1}:e));
  const check=(events,engine='webkit')=>defects({...early,contacts:events},'alerts',false,{touch:true,engine});
  assert.deepEqual(check(contacts),[]);
  assert(check(contacts,'chromium').length);
  assert(problems({...early,contacts},false).length);
  for(const i of [0,1,3,4]) for(const delta of [
    {pointerType:'mouse'},{pointerId:1},{pointerId:'0'},{trusted:false},{target:'voisin'}
  ]) assert(check(contacts.with(i,{...contacts[i],...delta})).length);
  for(const i of [2,5]) for(const delta of [
    {pointerType:'touch',pointerId:0},{pointerId:0},{pointerType:undefined,pointerId:undefined},
    {trusted:false},{target:'voisin'}
  ]) assert(check(contacts.with(i,{...contacts[i],...delta})).length);
  for(const pointerId of [-1,null,undefined]) assert(check(contacts.map(e=>
    e.type==='click'?e:{...e,pointerId})).length);
});
