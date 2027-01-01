import assert from 'node:assert/strict';
import test from 'node:test';
import {setImmediate as settle} from 'node:timers/promises';
import {reference} from '../site/portal/grille.js';
import {detailView,enregistrer} from '../site/portal/reglages.js';

const session={
  valeurs:{matiere_fond:'carbone',couleur_lueur:'jaune',animation_fond:'pulse',animations:true,theme_decor:null},
  positions:reference,libres:[6,9,14,28,32],themes:[],
  revision:'r'.repeat(43),csrf:'c'.repeat(43),reste_ms:300000
};

function element(tag) {
  return {
    tag,children:[],style:{},isConnected:true,
    append(child){this.children.push(child)},
    replaceChildren(){this.children=[]},
    setAttribute(){},focus(){},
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
  const calls=[],list=element('div');
  const location=new URL(protocol+'//portail.invalid/');
  const window=Object.assign(new EventTarget(),{location});
  Object.assign(globalThis,{window,location,document:{createElement:element}});
  t.after(()=>{delete globalThis.window;delete globalThis.location;delete globalThis.document});
  t.mock.method(globalThis,'fetch',async(path,options)=>{
    const call={path,...options,read:false};
    calls.push(call);
    return {status:statuses.shift(),async json(){call.read=true;return session}};
  });
  const signal=new AbortController().signal;
  detailView({list,signal,content:{}});
  await settle();
  const find=tag=>list.all().find(n=>n.tag===tag);
  async function submit(){
    const event=new Event('submit',{cancelable:true});
    find('form').onsubmit(event);
    assert(event.defaultPrevented);
    await settle();
  }
  return {calls,list,find,submit,signal};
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
  const {calls,list,find,submit,signal}=await fixture(t,'https:',401,200,200,200,204);
  const fields=list.all().filter(n=>n.tag==='input');
  assert.deepEqual(fields.map(n=>n.type),['text','password']);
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
});
