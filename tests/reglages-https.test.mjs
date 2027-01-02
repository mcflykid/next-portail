import assert from 'node:assert/strict';
import test from 'node:test';
import {setImmediate as settle} from 'node:timers/promises';
import {reference} from '../site/portal/grille.js';
import {detailView,enregistrer,forPatch,validate} from '../site/portal/reglages.js';

const session={
  valeurs:{matiere_fond:'carbone',couleur_lueur:'jaune',animation_fond:'pulse',animations:true,theme_decor:null},
  positions:reference,libres:[6,9,14,28,32],themes:[],
  revision:'r'.repeat(43),csrf:'c'.repeat(43),reste_ms:300000
};

test('Apparence conserve le titre et lit les anciens thèmes uniquement en sombre', () => {
  const values = {...session.valeurs,titre:'Mon portail',theme:'clair'};
  const data = {...session,valeurs:values};
  for(const theme of ['auto','clair','sombre']){
    const legacy=validate({...data,valeurs:{...values,theme}}).valeurs;
    assert.equal(legacy.theme,'sombre');
    assert(!Object.hasOwn(forPatch(legacy,true),'theme'));
  }
  assert.equal(forPatch(validate(data).valeurs,false).titre,'Mon portail');
  assert.equal(validate(session).valeurs.titre,undefined);
  assert.equal(validate({...data,raid_declare:true}).raidDeclare,true);
  assert.equal(validate({...data,raid_declare:false}).raidDeclare,false);
  assert.throws(() => validate({...data,raid_declare:'true'}));
  for (const patch of [{titre:''},{titre:'x'.repeat(121)},{theme:'inconnu'}]) {
    assert.throws(() => validate({...data,valeurs:{...values,...patch}}));
  }
});

function element(tag) {
  return {
    tag,children:[],style:{},isConnected:true,
    append(child){this.children.push(child)},
    replaceChildren(){this.children=[]},
    querySelectorAll(selector){
      assert.equal(selector,'input[type=text],input[type=password]');
      return this.all().filter(n=>n.tag==='input'&&['text','password'].includes(n.type));
    },
    setAttribute(){},focus(){},setCustomValidity(message){this.validationMessage=message;},
    get valueAsNumber(){return this.value===''?NaN:Number(this.value)},
    set valueAsNumber(n){this.value=String(n)},
    all(){return [this,...this.children.flatMap(n=>n.all())]},
    querySelector(selector){
      assert.equal(selector,'input:checked');
      return this.all().find(n=>n.checked);
    },
    reset(){for(const field of this.all())if(field.tag==='input')field.value=''}
  };
}

// Même hôte, réponses entièrement locales. Aucun appel n’atteint le réseau.
async function fixture(t,protocol,...statuses) {
  t.mock.timers.enable({apis:['setTimeout','Date'],now:1000});
  const calls=[],list=element('div');
  const location=new URL(protocol+'//portail.invalid/');
  let bus;
  const sent=[];
  const window=Object.assign(new EventTarget(),{location,BroadcastChannel:class {
    constructor(name){this.name=name;bus=this;}
    postMessage(data){sent.push(data);}
    close(){this.closed=true;}
  }});
  Object.assign(globalThis,{window,location,document:Object.assign(new EventTarget(),{createElement:element})});
  t.after(()=>{delete globalThis.window;delete globalThis.location;delete globalThis.document});
  t.mock.method(globalThis,'fetch',async(path,options)=>{
    const call={path,...options,read:false};
    calls.push(call);
    const entry=statuses.shift();
    const thisPayload=typeof entry==='object'?entry:session;
    return {status:typeof entry==='object'?200:entry,async json(){call.read=true;return thisPayload}};
  });
  const controller=new AbortController();
  const {signal}=controller;
  const pages=[];
  detailView({list,signal,content:{},paginate:rows=>pages.push(rows)});
  await settle();
  const find=tag=>list.all().find(n=>n.tag===tag);
  async function submit(){
    const event=new Event('submit',{cancelable:true});
    find('form').onsubmit(event);
    assert(event.defaultPrevented);
    await settle();
  }
  return {calls,list,find,submit,signal,pages,bus,sent,controller};
}

for(const status of [401,200,404])test('HTTP, diagnostic anonyme sans saisie après '+status,async t=>{
  const {calls,find,submit}=await fixture(t,'http:',status,403);
  // Reproduire la fuite si une demande de connexion est de nouveau proposée.
  if(find('form')){
    for(const n of find('form').all())if(n.tag==='input')n.value=n.type;
    await submit();
  }
  assert.deepEqual(calls.map(c=>[c.method,c.path]),[['GET','/api/reglages']]);
  for(const tag of ['form','input','button','select'])assert.equal(!!find(tag),false);
  assert.equal(find('h3').textContent,status===404?'Accès non configuré':'HTTPS requis');
  const [get]=calls;
  assert.equal(get.credentials,'omit');
  assert.equal(get.referrerPolicy,'no-referrer');
  assert.equal(get.body,undefined);
  assert.deepEqual(get.headers,{Accept:'application/json'});
  assert.equal(get.redirect,'error');
  assert.equal(get.cache,'no-store');
  assert.equal(get.read,false);
});

test('Une origine sans transport HTTP ne propose aucun accès',async t=>{
  const {calls,find}=await fixture(t,'file:',401);
  assert.equal(calls.length,0);
  assert.equal(find('form'),undefined);
  assert.equal(find('h3').textContent,'HTTPS requis');
});

test('HTTP, la sauvegarde directe est refusée avant le transport',async t=>{
  const {calls,signal}=await fixture(t,'http:',404,200);
  await assert.rejects(enregistrer(session,{csrf:session.csrf,signal}));
  assert.equal(calls.length,1);
});

test('HTTPS, le GET retrouve la session existante sans nouvelle connexion',async t=>{
  const {calls,find}=await fixture(t,'https:',200);
  assert.equal(calls.length,1);
  assert.equal(calls[0].credentials,'same-origin');
  assert.equal(calls[0].read,true);
  assert.equal(find('form').className,'reg-appearance');
});

test('HTTPS, connexion, apparence, disposition puis déconnexion',async t=>{
  const {calls,list,find,submit,signal,sent}=await fixture(t,'https:',401,200,200,200,204);
  const fields=list.all().filter(n=>n.tag==='input');
  assert.deepEqual(fields.map(n=>n.type),['text','password','checkbox']);
  assert(!fields[2].checked);
  for(const n of fields)n.value=n.type;
  await submit();
  assert(fields.every(n=>n.value===''));
  assert.deepEqual(JSON.parse(calls[1].body),{utilisateur:'text',mot_de_passe:'password'});
  list.all().find(n=>n.value==='bleu').onchange();
  find('form').onchange();
  await submit();
  assert.equal(JSON.parse(calls[2].body).valeurs.couleur_lueur,'bleu');
  await enregistrer(session,{csrf:session.csrf,signal});
  list.all().find(n=>n.textContent==='Se déconnecter').onclick();
  await settle();
  assert.deepEqual(calls.map(c=>[c.method,c.path]),[
    ['GET','/api/reglages'],['POST','/api/reglages/login'],['PATCH','/api/reglages'],
    ['PATCH','/api/reglages'],['POST','/api/reglages/logout']
  ]);
  assert(calls.every(c=>c.credentials==='same-origin' && c.redirect==='error' && c.cache==='no-store'));
  assert(calls.slice(2).every(c=>c.headers['X-CSRF-Token']===session.csrf));
  assert.equal(find('form').className,'reg-login');
  assert.deepEqual(sent,['logout']);
});

test('Une déconnexion confirmée dans une autre fenêtre prime sur une réponse tardive',async t=>{
  const {list,find,bus,sent,controller,submit,calls}=await fixture(t,'https:',200,200);
  assert.equal(bus.name,'next-portail:session');
  bus.onmessage({data:'inconnu'});
  assert.equal(find('form').className,'reg-appearance');
  list.all().find(n=>n.value==='bleu').onchange();
  find('form').onchange();
  const saving=submit();
  bus.onmessage({data:'logout'});
  await saving;
  assert.equal(calls.at(-1).method,'PATCH');
  assert.equal(find('form').className,'reg-login');
  assert.deepEqual(sent,[]);
  controller.abort();
  assert.equal(bus.closed,true);
});

test('La durée de sept jours ne part que sur choix explicite à la connexion HTTPS',async t=>{
  const {calls,list,submit}=await fixture(t,'https:',401,200);
  const fields=list.all().filter(n=>n.tag==='input');
  assert.equal(fields[2]?.type,'checkbox');
  assert(!fields[2].required);
  assert(fields.every(n=>n.autocomplete==='off'));
  fields[0].value='utilisateur';
  fields[1].value='exemple de test';
  fields[2].checked=true;
  await submit();
  assert.equal(calls.length,2);
  assert.equal(calls[1].path,'/api/reglages/login');
  assert.equal(JSON.parse(calls[1].body).appareil_prive,true);
  assert.equal(fields[1].value,'');
});

test('la grille reste accessible et les seuils ne modifient jamais la visibilité du fichier',async t=>{
  const data={...session,raid_declare:true,affichage:[{id:'plex',afficher:true}],
    seuils_alertes:[{mesure:'cpu',avertissement:80,critique:95}]};
  const {list,calls,find,submit}=await fixture(t,'https:',data,data);
  assert.deepEqual(list.all().filter(n=>n.tag==='h3').map(n=>n.textContent),['Apparence','Alertes']);
  assert(!list.all().some(n=>n.name==='module-plex'));
  assert.equal(list.all().filter(n=>n.textContent==='Déverrouiller la grille').length,1);
  const critical=list.all().find(n=>n.name==='cpu-critique');
  critical.valueAsNumber=80;
  find('form').onchange();
  assert.equal(list.all().find(n=>n.textContent==='Enregistrer').disabled,true);
  await submit();
  assert.equal(calls.length,1);
  critical.valueAsNumber=90;
  find('form').onchange();
  await submit();
  assert.equal(calls.length,2);
  assert.equal(calls[1].headers['X-CSRF-Token'],data.csrf);
  assert.deepEqual(JSON.parse(calls[1].body),{revision:data.revision,
    seuils_alertes:[{mesure:'cpu',avertissement:80,critique:90}]});
});

test('Le titre validé passe à chaud, un logo extérieur et les champs secrets restent exclus',async t=>{
  const data={...session,valeurs:{...session.valeurs,titre:'Mon portail',theme:'clair'}};
  const next={...data,valeurs:{...data.valeurs,titre:'Mon réseau'}};
  const {list,calls,submit}=await fixture(t,'https:',401,data,next);
  let src='https://invalide.example/logo-aaaaaaaaaaaaaaaa.png',displayed;
  document.getElementById=id=>id==='signature'?{
    dataset:{style:'perso'},querySelector:()=>({getAttribute:()=>src})}:null;
  window.addEventListener('portal-appearance',e=>displayed=e.detail);
  await submit();
  assert(!list.all().some(n=>n.tag==='img'));
  assert(!list.all().some(n=>/logo/i.test(n.textContent)));
  const save=list.all().find(n=>n.textContent==='Enregistrer');
  const title=list.all().find(n=>n.name==='titre');
  title.value='  ';
  title.oninput();
  assert.equal(save.disabled,true);
  await submit();
  assert.equal(calls.length,2);
  src='/modules/clock/logo-aaaaaaaaaaaaaaaa.png';
  title.value='Mon réseau';
  title.oninput();
  assert.equal(save.disabled,false);
  await submit();
  assert.equal(calls[2].headers['X-CSRF-Token'],data.csrf);
  assert.deepEqual(JSON.parse(calls[2].body),{revision:data.revision,valeurs:forPatch(next.valeurs,false)});
  assert.equal(displayed.titre,'Mon réseau');
  assert(!Object.hasOwn(displayed,'theme'));
  assert(!list.all().some(n=>n.name==='theme'||n.textContent==='Thème du portail'));
  assert(!list.all().some(n=>n.tag==='img'||n.className==='reg-brand'));
  assert(!list.all().some(n=>n.type==='file'));
});

test('les pages réutilisent les mêmes champs et disparaissent à la déconnexion',async t=>{
  const data={...session,seuils_alertes:[{mesure:'cpu',avertissement:75,critique:95}]};
  const {list,pages}=await fixture(t,'https:',data,204);
  const rows=pages.at(-1);
  assert.equal(rows?.className,'reg-rows');
  assert(rows.children.length>3);
  assert.equal(rows.all().find(n=>n.name==='cpu-critique'),list.all().find(n=>n.name==='cpu-critique'));
  for(const name of ['Annuler','Enregistrer','Se déconnecter']){
    const button=list.all().find(n=>n.textContent===name);
    assert(button);
    assert(!rows.all().includes(button));
  }
  list.all().find(n=>n.textContent==='Se déconnecter').onclick();
  await settle();
  assert.equal(pages.at(-1),undefined);
  assert(!list.all().includes(rows));
});

for(const event of ['focus','pointerdown','keydown','click','submit']){
  test('Le formulaire privé périmé est masqué sans envoi à la reprise par '+event,async t=>{
    const data={...session,reste_ms:3000,seuils_alertes:[{mesure:'cpu',avertissement:75,critique:95}]};
    const {list,calls,find,submit}=await fixture(t,'https:',data,data);
    const field=list.all().find(n=>n.name==='cpu-critique');
    field.value='96';
    const old=find('form');
    old.oninput();
    t.mock.timers.setTime(Date.now()+3200);
    if(event==='submit')await submit();
    else (event==='focus'?window:document).dispatchEvent(new Event(event));
    assert(!find('form'));
    old.onsubmit(new Event('submit',{cancelable:true}));
    assert.deepEqual(calls.map(c=>c.method),['GET']);
    list.all().find(n=>n.textContent==='Vérifier la session').onclick();
    await settle();
    assert.equal(find('form'),old);
    assert.equal(field.value,'96');
    assert.deepEqual(calls.map(c=>c.method),['GET','GET']);
  });
}

test('La durée privée masque les réglages sans perdre le brouillon de la même session',async t=>{
  const data={...session,reste_ms:3000,seuils_alertes:[{mesure:'cpu',avertissement:75,critique:95}]};
  const {list,pages,calls,find,submit}=await fixture(t,'https:',data,data,data,401);
  const action=label=>list.all().find(n=>n.textContent===label);
  const field=list.all().find(n=>n.name==='cpu-critique');
  field.value='96';
  find('form').oninput();
  t.mock.timers.tick(2500);
  assert(list.all().includes(field));
  t.mock.timers.tick(500);
  assert(!list.all().includes(field));
  assert.equal(pages.at(-1),undefined);
  assert.equal(calls.length,1);
  action('Vérifier la session').onclick();
  await settle();
  assert.equal(calls[1].method,'GET');
  assert.equal(pages.at(-1).all().find(n=>n.name==='cpu-critique'),field);
  assert.equal(field.value,'96');
  await submit();
  assert.equal(JSON.parse(calls[2].body).seuils_alertes[0].critique,96);
  t.mock.timers.setTime(Date.now()+3200);
  document.dispatchEvent(new Event('visibilitychange'));
  assert.equal(find('form'),undefined);
  action('Vérifier la session').onclick();
  await settle();
  assert.equal(find('form').className,'reg-login');
  assert(!list.all().includes(field));
});

for(const key of ['revision','csrf'])test('La vérification de la session abandonne le brouillon après changement de '+key,async t=>{
  const data={...session,reste_ms:5000};
  const {list,find,calls}=await fixture(t,'https:',data,{...data,[key]:'x'.repeat(43)});
  const form=find('form');
  t.mock.timers.tick(5000);
  assert.equal(find('form'),undefined);
  list.all().find(n=>n.textContent==='Vérifier la session').onclick();
  await settle();
  assert.notEqual(find('form'),form);
  assert.equal(find('form').className,'reg-appearance');
  assert.deepEqual(calls.map(c=>c.method),['GET','GET']);
});

test('les couleurs et les dimensions du YAML sont bornées et appliquées en une seule fois',async t=>{
  const valeurs={...session.valeurs,titre:'Portail',theme:'sombre',
    fond:'#abcdef',accent:'#123ABC',flou_px:10,espacement_px:8};
  const data={...session,valeurs};
  for(const bad of [{accent:'#fff'},{fond:'transparent'},{flou_px:65},{flou_px:null},
      {espacement_px:-1},{espacement_px:1.2},{espacement_px:'20'},{image_fond:'image.png'}]){
    assert.throws(()=>validate({...data,valeurs:{...valeurs,...bad}}));
  }
  const styles={fond:'#102938',accent:'#bcdeac',flou_px:0,espacement_px:64};
  const after={...data,valeurs:{...valeurs,...styles}};
  const {list,calls,submit}=await fixture(t,'https:',data,after);
  const fields=key=>list.all().find(n=>n.name===key);
  let emitted;
  window.addEventListener('portal-appearance',e=>emitted=e.detail);
  assert.equal(fields('fond')?.type,'color');
  for(const value of ['','1.25','-1','65']){
    const field=fields('espacement_px');
    field.value=value;
    field.oninput();
    await submit();
    assert.equal(calls.length,1);
  }
  for(const [key,value] of Object.entries(styles)){
    const input=fields(key);
    input.value=String(value);
    input.oninput();
  }
  await submit();
  assert.equal(calls.length,2);
  assert.deepEqual(JSON.parse(calls[1].body),{revision:data.revision,valeurs:forPatch(after.valeurs,false)});
  for(const [key,value] of Object.entries(styles))assert.equal(emitted[key],value);
});

test('Deux éclairages successifs gardent le formulaire et les nouvelles preuves de session',async t=>{
  const first={...session,valeurs:{...session.valeurs,animation_fond:'balayage'},
    revision:'z'.repeat(43),csrf:'e'.repeat(43)};
  const second={...first,valeurs:{...first.valeurs,animation_fond:'circuit'}};
  const {list,calls,find,submit}=await fixture(t,'https:',session,first,second);
  const form=find('form');
  for(const next of [first,second]){
    const mode=next.valeurs.animation_fond;
    const radio=list.all().find(n=>n.name==='animation_fond' && n.value===mode);
    radio.checked=true;
    radio.onchange();
    form.onchange();
    await submit();
    assert.equal(JSON.parse(calls.at(-1).body).valeurs.animation_fond,mode);
    assert(find('form')===form);
    assert(list.all().find(n=>n.textContent==='Enregistrer').disabled);
  }
  assert.equal(calls.length,3);
  assert.equal(JSON.parse(calls[2].body).revision,first.revision);
  assert.equal(calls[2].headers['X-CSRF-Token'],first.csrf);
});
