'use strict';
const test=require('node:test');
const assert=require('node:assert/strict');
const {dismissErrors,parseOptions,readyForAction}=require('./measure-interactions.cjs');

const key={id:'cpu',mode:'escape',engine:'webkit',input:'keyboard',early:true,
  entered:'cpu',openedBy:'cpu',visible:true,opening:[80],closing:[530],
  action:{trusted:true,direct:true,moving:false,width:530,elapsedMs:730},
  closed:true,clean:true,focusInside:true,focusReturned:true};
const errors=row=>dismissErrors(row,false,true);

test('Le profil actions est réservé aux fermetures sans comparaison ni effet piloté',()=>{
  const args=['DEMO','SORTIE','--suite','dismiss','--actions'];
  assert.equal(parseOptions(args).values.actions,true);
  for(const bad of [[...args,'--compatibility'],[...args,'--compare','AVANT'],
    ['DEMO','SORTIE','--suite','updates','--actions']]) assert.throws(()=>parseOptions(bad));
  assert.equal(parseOptions(args.slice(0,-1)).values.actions,false);
});

test('Dès la première apparition ou au repos, toujours sur la bonne fenêtre visible',()=>{
  const dialog={open:true,dataset:{module:'cpu'},classList:{contains:()=>false},
    getAnimations:()=>[{playState:'running'}],getBoundingClientRect:()=>({width:200,height:100})};
  const style={visibility:'visible',opacity:0.1};
  assert(readyForAction(key,dialog,style));
  assert(!readyForAction({...key,early:false},dialog,style));
  assert(!readyForAction(key,dialog,{...style,opacity:0}));
  assert(!readyForAction(key,dialog,{...style,visibility:'hidden'}));
  assert(!readyForAction(key,{...dialog,open:false},style));
  assert(!readyForAction({...key,id:'plex'},dialog,style));
  assert(readyForAction({...key,early:false},{...dialog,getAnimations:()=>[]},style));
});

test('Un geste tardif et une pose réelle par trajet valent seulement pour les actions',()=>{
  assert.deepEqual(errors(key),[]);
  assert.deepEqual(errors({...key,early:false}),[]);
  for(const compatibility of [false,true]) assert(dismissErrors(key,compatibility).length);
  for(const bad of [{entered:null},{openedBy:'plex'},{visible:false},{action:null},
    {opening:[]},{closing:[]},{opening:[0]},{closing:[NaN]},{closed:false},{clean:false},
    {focusInside:false},{focusReturned:false}]) assert(errors({...key,...bad}).length);
  for(const bad of [{trusted:false},{direct:false},{width:0},{elapsedMs:null}])
    assert(errors({...key,action:{...key.action,...bad}}).length);
});

test('Deux gestes complets et directs sur la tuile puis le fond, sans substitution',()=>{
  for(const [engine,input] of [['webkit','mouse'],['webkit','touch'],['chromium','touch'],['chromium','mouse']]){
    const contacts=['plex','fond'].flatMap((target,i)=>['pointerdown','pointerup','click'].map(type=>({
      trusted:true,type,target,...(engine==='webkit' && type==='click'?{}:{
        pointerType:input,pointerId:input==='touch'?i+1:1})})));
    const row={...key,id:'plex',entered:null,openedBy:'plex',mode:'backdrop',engine,input,contacts};
    assert.deepEqual(errors(row),[]);
    for(const i of contacts.keys()) {
      assert(errors({...row,contacts:contacts.filter((_,k)=>k!==i)}).length);
      for(const patch of [{trusted:false},{target:'autre'},{type:'pointercancel'}])
        assert(errors({...row,contacts:contacts.with(i,{...contacts[i],...patch})}).length);
    }
    for(const patch of [{pointerType:'pen'},{pointerId:5}])
      assert(errors({...row,contacts:contacts.with(4,{...contacts[4],...patch})}).length);
  }
});
