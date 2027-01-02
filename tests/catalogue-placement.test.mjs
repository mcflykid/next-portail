import assert from 'node:assert/strict';
import test from 'node:test';
import {readFileSync} from 'node:fs';
import {runInNewContext} from 'node:vm';

const source=file=>readFileSync(new URL('../site/portal/'+file,import.meta.url),'utf8')
  .replace(/^import .*$/gm,'').replace(/^export /gm,'');
const code='(async()=>{const {initialise,detailView,enregistrer,grilleModifiee,grilleConfirmee}=(()=>{'+source('reglages.js')+
  '\nreturn {initialise,detailView,enregistrer,grilleModifiee,grilleConfirmee}})();'+
  source('modules.js')+'\n'+source('placement.js')+
  '\nreturn {deverrouiller,watchWidgets,checkModules,widgets,enregistrer}})()';

async function fixture(status=200,open=true,decor=null) {
  const reference=Array.from({length:37},(_,i)=>'module-'+i);
  const libres=[6,9,14,28,32];
  for(const i of libres)reference[i]=null;
  Object.assign(reference,{0:'cpu',1:'ram',3:'settings',12:'weather',18:'clock',20:'seerr',36:'alerts'});
  const el=()=>Object.assign(new EventTarget(),{dataset:{},attrs:new Map(),remove(){},focus(){document.activeElement=this},append(){},
    getBoundingClientRect(){return {top:0,bottom:0,left:0,right:0}},
    getAttribute(k){return this.attrs.get(k)??null},setAttribute(k,v){this.attrs.set(k,String(v))},
    removeAttribute(k){this.attrs.delete(k)},querySelector(){return null}});
  const tiles=reference.map((key,i)=>Object.assign(el(),{dataset:{position:String(i),key},closest(){return this}}));
  const select=i=>tiles[i];
  const nav=Object.assign(el(),{contains:t=>tiles.includes(t),querySelectorAll:()=>[],
    querySelector:s=>select(Number(s.match(/"(\d+)"/)?.[1]))});
  const body=Object.assign(el(),{hasAttribute:()=>Object.hasOwn(body.dataset,'placement')});
  const dialog=Object.assign(el(),{open:false,dataset:{module:'settings'},
    querySelector:()=>({click(){dialog.open=false}})});
  const cancel=el(),save=el(),window=el();
  const document=Object.assign(el(),{body,hidden:false,
    querySelectorAll:s=>s.startsWith('nav.ready')?tiles:[],
    querySelector(s){
      if(s==='nav.ready')return nav;
      if(s==='nav [data-key=settings]')return tiles.find(t=>t.dataset.key==='settings');
      if(s.includes('dialog[open]') && dialog.open)return dialog;
      if(s.includes('dialog[data-placement]') && dialog.dataset.placement)return dialog;
      if(s.includes('body[data-placement]') && body.dataset.placement)return body;
      return null;
    },
    createElement:()=>Object.assign(el(),{querySelector:s=>
      s==='.order-cancel'?cancel:s==='.order-save'?save:el()})
  });
  const state={reloads:0,removed:[],stops:0,version:0,ids:['clock','ram'],
    positions:reference.slice(),stamp:'a'.repeat(64),status,requests:[]};
  async function fetch(url,options){
    state.requests.push([url,options.method??'GET',options.credentials]);
    const stamp=state.stamp;
    if(url==='/api/reglages')return {status:200,headers:{get:()=>stamp},json:()=>({
      ...plan,themes:[],reste_ms:300000,valeurs:{matiere_fond:'plastique',couleur_lueur:'jaune',
      animation_fond:'pulse',animations:true,theme_decor:null}})};
    await state.wait;
    return {status:state.status,headers:{get:k=>k==='X-Portal-Grid'?stamp:k==='X-Portal-Decor'?decor:null},
      json:()=>({positions:state.positions})};
  }
  function readPortal(){
    const lines=state.ids.map(id=>{
      const spec={name:id,url:'https://example.invalid/',access:'web',icon:'test.svg'};
      if(id==='clock')spec.interface={apparence:{couleur_lueur:state.version?'bleu':'jaune',animation_fond:state.mode||'pulse'}};
      if(id==='clock' && Object.hasOwn(state,'theme'))spec.interface.apparence.theme_decor=state.theme;
      return id+' '+Buffer.from(JSON.stringify(spec)).toString('base64');
    });
    return {value:'catalog-v1\n'+lines.join('\n')};
  }
  window.addEventListener('portal-appearance',({detail})=>{
    if(Object.hasOwn(detail,'theme_decor'))state.decor=detail.theme_decor;
  });
  const api=await runInNewContext(code,{document,window,Event,CustomEvent,TextDecoder,atob,URL,AbortController,AbortSignal,
    location:{protocol:'https:',reload(){state.reloads++}},reference,readPortal,fetch,
    completer(){},configure(_,v){state.decor=v},reprendreDecors(){state.reprises=(state.reprises??0)+1},retryAssets(){},setInterval(){},setTimeout(){},clearTimeout(){},
    appliquerPositions(p){p.forEach((key,i)=>{tiles[i].dataset.key=key});return true}
  });
  dialog.open=open;
  api.watchWidgets(null,id=>state.removed.push(id));
  api.widgets.set('ram',{suspend(){state.stops++}});
  const session=new AbortController();
  const plan={positions:reference,libres,signal:session.signal,csrf:'x'.repeat(43),revision:'r'.repeat(43)};
  const unlock=(send=()=>assert.fail('Aucune sauvegarde attendue'))=>assert(api.deverrouiller(plan,send,dialog));
  // La capture du document précède l’écouteur du dialogue. Le retour de
  // dialog.close() et la distribution de son événement sont distincts.
  function close(){
    document.dispatchEvent(new Event('close'));
    dialog.dispatchEvent(new Event('close'));
  }
  function swap(){
    for(const i of [0,1]) {
      const e=new Event('keydown');
      Object.defineProperty(e,'target',{value:tiles[i]});
      window.dispatchEvent(Object.assign(e,{key:'Enter'}));
    }
    assert.equal(tiles[0].dataset.key,'ram');
  }
  return {state,body,dialog,document,apply:mode=>window.dispatchEvent(new CustomEvent('portal-appearance',{detail:{animation_fond:mode}})),session,unlock,close,swap,tiles,check:api.checkModules,
    confirm:()=>api.enregistrer(plan,plan),
    leave:()=>window.dispatchEvent(new Event('pagehide')),
    cancel:()=>cancel.dispatchEvent(new Event('click')),save:()=>save.dispatchEvent(new Event('click'))};
}

test('Le décor public suit les positions dès la première lecture malgré un ancien catalogue',async()=>{
  for(const [header,expected] of [['nature','nature'],['atelier-2','atelier-2'],['-',null],
    ['../secret',undefined],['a,b',undefined],['a'.repeat(33),undefined],[null,undefined]]) {
    const {state}=await fixture(200,false,header);
    assert.equal(state.decor,expected);
    assert.deepEqual(state.requests,[['/api/positions','GET','omit']]);
    assert.equal(state.reloads,0);
  }
  assert.equal((await fixture(503,false,'nature')).state.decor,undefined);
});

test('sans service de placement, le profil historique conserve une seule lecture',async()=>{
  const f=await fixture(404,false);
  await f.check();
  await f.check();
  assert.deepEqual(f.state.requests,[['/api/positions','GET','omit']]);
  assert.equal(f.state.reloads,0);
});

test('un échec initial des positions est récupéré malgré un catalogue identique',async()=>{
  const f=await fixture(503,false);
  const {state}=f;
  state.status=200;
  [state.positions[0],state.positions[1]]=['ram','cpu'];
  await f.check();
  assert.equal(f.tiles[0].dataset.key,'ram');
  await f.check();
  assert.deepEqual(state.requests.map(r=>r[1]),['GET','GET','HEAD']);
  assert.equal(state.reprises,2);
  assert(state.requests.every(([url,,credentials])=>url==='/api/positions' && credentials==='omit'));
  assert.equal(state.reloads,0);
});

test('la reprise du premier GET applique aussi le décor autorisé sans recharger au rattrapage du catalogue',async()=>{
  for(const [header,expected] of [['nature','nature'],['-',null],['../autre',undefined],[null,undefined]]) {
    const {state,check}=await fixture(503,false,header);
    assert.equal(state.decor,undefined);
    state.status=200;
    await check();
    assert.equal(state.decor,expected);
    if(expected!==undefined)state.theme=expected;
    await check();
    assert.equal(state.reloads,0);
    assert.deepEqual(state.requests.map(r=>r[1]),['GET','GET','HEAD']);
  }
});

test('la reprise des décors ne remplace pas une sauvegarde plus récente',async()=>{
  const {state,check,confirm}=await fixture(503,false,'nature');
  let done;
  state.status=200;
  state.wait=new Promise(resolve=>{done=resolve});
  const first=check();
  await new Promise(resolve=>setImmediate(resolve));
  state.stamp='c'.repeat(64);
  await confirm();
  done();
  await first;
  assert.equal(state.decor,undefined);
  await check();
  assert.equal(state.reloads,0);
});

test('la permutation distante seule, y compris deux images, attend la fermeture du dialogue',async()=>{
  for(const image of [true,false]){
    const f=await fixture(200,false);
    const {state}=f;
    if(!image)[state.positions[0],state.positions[1]]=['ram','cpu'];
    state.stamp='b'.repeat(64);
    state.status=503;
    await f.check();
    assert.equal(state.reloads,0);
    state.status=200;
    f.dialog.open=true;
    await f.check();
    assert.equal(state.reloads,0);
    f.dialog.open=false;
    f.close();
    assert.equal(state.reloads,1);
  }
});

test('le HEAD vu avant l’accusé local ne recharge que si sa grille reste différente',async()=>{
  for(const matches of [true,false]){
    const f=await fixture();
    f.state.stamp='b'.repeat(64);
    await f.check();
    assert.equal(f.state.requests.at(-1)[1],'HEAD');
    assert.equal(f.state.reloads,0);
    if(!matches)f.state.stamp='c'.repeat(64);
    await f.confirm();
    f.dialog.open=false;
    f.close();
    assert.equal(f.state.reloads,matches?0:1);
    assert.deepEqual(f.state.requests.map(([,method])=>method),['GET','HEAD','PATCH']);
  }
});

test('une réponse antérieure à la sauvegarde locale ne recharge pas le document',async()=>{
  const f=await fixture(200,false);
  const {state}=f;
  let release;
  state.wait=new Promise(resolve=>{release=resolve});
  state.stamp='b'.repeat(64);
  const checking=f.check();
  await new Promise(resolve=>setImmediate(resolve));
  assert.equal(state.requests.at(-1)[1],'HEAD');
  state.stamp='c'.repeat(64);
  await f.confirm();
  release();
  await checking;
  await f.check();
  assert.equal(state.reloads,0);
  state.stamp='invalide';
  await f.check();
  assert.equal(state.reloads,0);
  state.stamp='d'.repeat(64);
  await f.check();
  assert.equal(state.reloads,1);
});

test('apparence enregistrée avant le déverrouillage, aucun rechargement pendant la fermeture',async()=>{
  const f=await fixture();
  f.state.version++;
  await f.check();
  f.unlock();
  assert.equal(f.body.dataset.placement,undefined);
  f.close();
  assert.equal(f.state.reloads,0);
  assert.equal(f.body.dataset.placement,'editing');
  f.cancel();
  assert.equal(f.state.reloads,1);
});

test('la lecture du catalogue entre la fermeture et son événement conserve le brouillon',async()=>{
  const f=await fixture();
  f.unlock();
  f.state.version++;
  await f.check();
  assert.equal(f.state.reloads,0);
  f.close();
  f.swap();
  f.cancel();
  assert.equal(f.tiles[0].dataset.key,'cpu');
  assert.equal(f.state.reloads,1);
});

for(const end of ['annulation','sauvegarde','conflit','expiration','confirmation tardive'])
test('La grille garde le nom vocal actualisé après '+end,async()=>{
  const f=await fixture();
  const service=f.tiles[20],decor=f.tiles[6];
  service.setAttribute('aria-label','Seerr · 1 demande');
  service.setAttribute('aria-haspopup','dialog');
  decor.setAttribute('aria-hidden','true');
  let requests=0,confirm;
  f.unlock(plan=>{
    requests++;
    if(end==='conflit')throw Error('Conflit de révision');
    return new Promise(resolve=>{confirm=()=>resolve(plan)});
  });
  f.close();
  assert.equal(decor.getAttribute('aria-label'),'Case libre 7');
  assert.equal(service.getAttribute('aria-haspopup'),null);
  assert.equal(service.getAttribute('aria-pressed'),'false');
  f.swap();
  // Le relevé suivant modifie le nom du service pendant l'édition.
  service.setAttribute('aria-label','Seerr · 2 demandes');
  if(end==='annulation')f.cancel();
  else if(end==='expiration')f.session.abort();
  else {
    f.save();
    if(end==='confirmation tardive')f.session.abort();
    confirm?.();
    await new Promise(resolve=>setImmediate(resolve));
  }
  assert.equal(requests,end==='annulation'||end==='expiration'?0:1);
  assert.equal(f.body.dataset.placement,undefined);
  assert.equal(f.tiles[0].dataset.key,end==='sauvegarde'?'ram':'cpu');
  assert.equal(f.document.activeElement,f.tiles[3]);
  assert.equal(service.getAttribute('aria-haspopup'),'dialog');
  assert.equal(service.getAttribute('aria-pressed'),null);
  assert.equal(decor.getAttribute('aria-hidden'),'true');
  assert.equal(decor.getAttribute('aria-label'),null);
  assert.equal(service.getAttribute('aria-label'),'Seerr · 2 demandes');
});

test('un retrait agit immédiatement et le conflit de révision rétablit le plan sans réessai',async()=>{
  const f=await fixture();
  const sent=[];
  f.unlock(plan=>{sent.push(plan.revision);throw Error('Conflit')});
  f.close();
  f.swap();
  f.state.ids=['clock'];
  await f.check();
  assert.deepEqual(f.state.removed,['ram']);
  assert.equal(f.state.stops,1);
  assert.equal(f.state.reloads,0);
  f.save();
  assert.deepEqual(sent,['r'.repeat(43)]);
  assert.equal(f.tiles[0].dataset.key,'cpu');
  assert.equal(f.state.reloads,1);
});

test('une expiration avant la fin de la fermeture ne laisse aucun verrou',async()=>{
  const f=await fixture();
  f.state.version++;
  await f.check();
  f.unlock();
  f.session.abort();
  f.close();
  assert.equal(f.body.dataset.placement,undefined);
  assert.equal(f.state.reloads,1);
});

test('une fermeture ordinaire applique toujours le catalogue en attente',async()=>{
  const f=await fixture();
  f.state.version++;
  await f.check();
  f.dialog.open=false;
  f.close();
  assert.equal(f.state.reloads,1);
});

test('le rechargement attend la confirmation de la révision, même pendant le PATCH',async()=>{
  const f=await fixture(),sent=[];
  let confirm;
  f.unlock(plan=>new Promise(resolve=>{
    sent.push(plan.revision);
    confirm=()=>resolve(plan);
  }));
  f.close();
  f.swap();
  f.save();
  f.state.version++;
  await f.check();
  assert.equal(f.state.reloads,0);
  assert.deepEqual(sent,['r'.repeat(43)]);
  confirm();
  await new Promise(resolve=>setImmediate(resolve));
  assert.equal(f.state.reloads,1);
  assert.equal(f.tiles[0].dataset.key,'ram');
  assert.equal(f.body.dataset.placement,undefined);
});

test('aucun rechargement sans changement ou en quittant la page',async()=>{
  for(const leaving of [false,true]){
    const f=await fixture();
    f.unlock();
    f.close();
    if(leaving)f.state.version++;
    await f.check();
    if(leaving)f.leave();
    else f.session.abort();
    assert.equal(f.state.reloads,0);
    assert.equal(f.body.dataset.placement,undefined);
  }
});

test('Seedbox et le lien C411 conservent leurs icônes et leurs destinations propres',()=>{
  const builtin='/modules/c411/c411.svg';
  const site={id:'c411-site',icon:'c411-site.svg',customIcon:'custom-0123456789abcdef.svg'};
  const service={id:'c411',icon:'c411.svg',url:'https://seedbox.example.invalid/'};
  const image=(modules,seed=service)=>{
    const add=runInNewContext(source('catalog.js').split('const links =')[0]+';addLogo',{
      modules,shortcuts:[],Image:class {},document:{createTextNode:()=>({remove(){}})}
    });
    const face={append(img){this.logo=img}};
    add(face,seed);
    return face.logo;
  };
  assert.equal(image([service]).src,builtin);
  assert.equal(image([service,{...site,customIcon:undefined}]).src,builtin);
  assert.equal(image([site,service]).src,builtin);
  assert.equal(image([service,site],site).src,'/modules/c411-site/'+site.customIcon);
  const own=image([service,site],{...service,customIcon:'custom-fedcba9876543210.png'});
  own.onerror();
  assert.equal(own.src,builtin);
  assert.equal(image([service,site],{...service,customIcon:'custom-fedcba9876543210.png'}).src,
    '/modules/c411/custom-fedcba9876543210.png');
  assert.equal(service.url,'https://seedbox.example.invalid/');
  assert.equal(service.customIcon,undefined);
});

test('Le catalogue confirme le seul éclairage enregistré sans recharger au retour',async()=>{
  for(const early of [false,true]){
    const f=await fixture();
    f.state.mode='circuit';
    if(early)await f.check();
    f.apply('circuit');
    if(!early)await f.check();
    f.dialog.open=false;
    f.close();
    assert.equal(f.state.reloads,0);
    f.state.version++;
    await f.check();
    assert.equal(f.state.reloads,1);
  }
});
test('Une publication tardive ne remplace pas le dernier éclairage confirmé',async()=>{
  const f=await fixture(200,false);
  f.apply('balayage');
  await f.check();
  f.state.mode='balayage';
  f.apply('circuit');
  await f.check();
  f.state.mode='circuit';
  await f.check();
  assert.equal(f.state.reloads,0);
  f.state.mode='pulse';
  await f.check();
  assert.equal(f.state.reloads,1);
});
