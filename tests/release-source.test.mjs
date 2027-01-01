import assert from 'node:assert/strict';
import {spawnSync} from 'node:child_process';
import {createHash} from 'node:crypto';
import {mkdtempSync,rmSync,symlinkSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join,resolve} from 'node:path';
import test from 'node:test';
import {repository,releaseURL,source} from '../scripts/distribution.mjs';

const api='https://api.github.com/repos/'+repository;
const web='https://github.com/'+repository;
const version='0.2.0';
const sha='a'.repeat(40);
const tag='v'+version;
const ref='refs/tags/'+tag;
const tar=Buffer.from('sources publiques de la démo');
const hash=bytes=>createHash('sha256').update(bytes).digest('hex');
const bundle={...source,bytes:tar.length,sha256:hash(tar)};
const download=releaseURL(version);
const cdn=new URL('https://release-assets.githubusercontent.com/github-production-release-asset/42/x?arg=éphémère').href;
function fixture() {
  const descriptor = {type:'commit',sha};
  const reference = {ref,object:descriptor};
  const asset={id:202,name:bundle.name,digest:'sha256:'+bundle.sha256,size:bundle.bytes,
    state:'uploaded',browser_download_url:download};
  const release={id:101,tag_name:tag,draft:false,prerelease:true,html_url:web+'/releases/tag/'+tag,
    published_at:'2026-01-21T12:00:00Z',assets:[asset]};
  const env={GITHUB_REPOSITORY:repository,GITHUB_SHA:sha,GITHUB_REF:'refs/heads/main',
    VERSION:version,SOURCE_PIN:'101:202',TOKEN:'fictif'};
  const f={calls:[],tags:new Map(),reference,asset,release,env,tar,redirect:cdn,headers:{},status:200};
  f.request=async(url,options)=>{
    f.calls.push({url,options});
    assert.equal(options.redirect,'manual');
    assert.ok(options.signal instanceof AbortSignal);
    assert.ok(!options.signal.aborted);
    if(url.startsWith(api+'/')) {
      assert.equal(new Headers(options.headers).get('authorization'),'Bearer fictif');
      if(f.apiError) return f.apiError();
      if(url===api+'/git/ref/tags/'+tag) return Response.json(reference);
      if(url===api+'/releases/tags/'+tag) return Response.json(release);
      if(f.tags.has(url)) return Response.json(f.tags.get(url));
    }
    assert.equal(new Headers(options.headers).get('authorization'),null);
    if(url===download && f.redirect) return new Response(null,{status:302,headers:{location:f.redirect}});
    if(url===download || url===cdn) {
      f.during?.();
      return new Response(f.tar,{status:f.status,headers:f.headers});
    }
    throw Error('requête imprévue');
  };
  return f;
}

async function make(f) {
  const {createVerifier}=await import('../scripts/release-source.mjs');
  return createVerifier(f.env,f.request,[bundle]);
}

test('les deux archives de la même version sont indispensables et relues anonymement',async()=>{
  const {createVerifier}=await import('../scripts/release-source.mjs');
  const f=fixture(),body=Buffer.from('sources de la sonde');
  const name='alpine-3.24.4-sonde-sources.tar',url=download.replace(bundle.name,name);
  const probe={name,bytes:body.length,sha256:hash(body)};
  const asset={id:303,name,digest:'sha256:'+probe.sha256,size:probe.bytes,state:'uploaded',browser_download_url:url};
  f.release.assets.push(asset);
  f.env.SOURCE_PIN='101:202:303';
  let data=body,hits=0;
  const verifier=createVerifier(f.env,async(target,options)=>{
    if(target!==url)return f.request(target,options);
    assert.equal(new Headers(options.headers).get('authorization'),null);
    hits++;
    return new Response(data);
  },[bundle,probe]);
  assert.equal(await verifier.pin(),f.env.SOURCE_PIN);
  assert.equal(await verifier.check(),true);
  assert.equal(hits,2);
  data=Buffer.alloc(body.length);
  await assert.rejects(verifier.check());
  data=body;
  for(const other of [null,{...asset,id:202},{...asset,id:304},{...asset,browser_download_url:download}]){
    f.release.assets=other?[f.asset,other]:[f.asset];
    await assert.rejects(verifier.check());
  }
  assert.equal(hits,3);
});

test('la garde lie le tag léger et la publication au téléchargement anonyme',async()=>{
  const f=fixture();
  delete f.env.SOURCE_PIN;
  const verifier=await make(f);
  assert.equal(await verifier.pin(),'101:202');
  assert.equal(f.calls.filter(c=>c.url===download).length,1);
  assert.equal(f.calls.filter(c=>c.url===cdn).length,1);
  assert.equal(f.calls.filter(c=>c.url===api+'/git/ref/tags/'+tag).length,2);
  assert.equal(f.calls.filter(c=>c.url===api+'/releases/tags/'+tag).length,2);
});

test('la source et ses octets sont relus avant chaque groupe de tags',async()=>{
  const f=fixture();
  f.redirect=null;
  f.headers={'content-length':String(tar.length)};
  const verifier=await make(f);
  assert.equal(await verifier.check(),true);
  assert.equal(await verifier.check(),true);
  assert.equal(f.calls.filter(c=>c.url===download).length,2);
  assert.equal(f.calls.filter(c=>c.url===api+'/git/ref/tags/'+tag).length,4);
  assert.equal(f.calls.filter(c=>c.url===api+'/releases/tags/'+tag).length,4);
  f.asset.id++;
  await assert.rejects(verifier.check());
});

for(const [reason,alter] of [
  ['perte de lecture anonyme',f=>{f.status=403;}],
  ['modification à taille constante',f=>{f.tar=Buffer.alloc(tar.length);}],
  ['promotion prématurée',f=>{f.release.prerelease=false;}],
]) {
  test('après un premier succès, refuser toute '+reason,async()=>{
    const f=fixture();
    const verifier=await make(f);
    assert.equal(await verifier.check(),true);
    alter(f);
    await assert.rejects(verifier.check(),/Source publique/);
  });
}

test('un tag annoté doit désigner la révision contrôlée',async()=>{
  const f=fixture();
  const annotated = 'c'.repeat(40);
  f.reference.object={type:'tag',sha:annotated};
  const detail={tag,sha:annotated,object:{type:'commit',sha}};
  f.tags.set(api+'/git/tags/'+annotated,detail);
  const verifier=await make(f);
  assert.equal(await verifier.check(),true);
  detail.object.sha='d'.repeat(40);
  await assert.rejects(verifier.check());
});

for(const [reason,alter] of [
  ['autre dépôt',f=>{f.env.GITHUB_REPOSITORY='copie/autre';}],
  ['autre branche',f=>{f.env.GITHUB_REF='refs/heads/develop';}],
  ['mauvaise révision',f=>{f.env.GITHUB_SHA='0';}],
  ['version non canonique',f=>{f.env.VERSION='v0.2.0';}],
  ['référence de source absente',f=>{delete f.env.SOURCE_PIN;}],
  ['référence de source non canonique',f=>{f.env.SOURCE_PIN='101:0202';}],
  ['autre publication',f=>{f.env.SOURCE_PIN='301:202';}],
  ['autre archive',f=>{f.env.SOURCE_PIN='101:302';}],
  ['branche à la place du tag',f=>{f.reference.ref='refs/heads/'+tag;}],
  ['objet Git inconnu',f=>{f.reference.object.type='blob';}],
  ['commit différent',f=>{f.reference.object.sha='b'.repeat(40);}],
  ['tag annoté sans fin',f=>{
    f.reference.object={type:'tag',sha};
    f.tags.set(api+'/git/tags/'+sha,{tag,sha,object:{type:'tag',sha}});
  }],
  ['nom du tag annoté incorrect',f=>{
    f.reference.object={type:'tag',sha};
    f.tags.set(api+'/git/tags/'+sha,{tag:'autre',sha,object:{type:'commit',sha}});
  }],
  ['brouillon',f=>{f.release.draft=true;}],
  ['état de brouillon inconnu',f=>{delete f.release.draft;}],
  ['publication déjà stable',f=>{f.release.prerelease=false;}],
  ['statut de préversion absent',f=>{delete f.release.prerelease;}],
  ['statut de préversion ambigu',f=>{f.release.prerelease='true';}],
  ['date absente',f=>{f.release.published_at=null;}],
  ['date incomplète',f=>{f.release.published_at='2026';}],
  ['jour impossible',f=>{f.release.published_at='2026-02-29T12:00:00Z';}],
  ['date non UTC',f=>{f.release.published_at='2026-01-21T12:00:00+02:00';}],
  ['mauvaise URL publique',f=>{f.release.html_url=web+'/other';}],
  ['identifiant ambigu',f=>{f.release.id=101.2;}],
  ['tag distant différent',f=>{f.release.tag_name='v0.1.0';}],
  ['aucune source',f=>{f.release.assets=[];}],
  ['sources dupliquées',f=>{f.release.assets.push({...f.asset});}],
  ['état incomplet',f=>{f.asset.state='starter';}],
  ['identifiant absent',f=>{delete f.asset.id;}],
  ['nom incorrect',f=>{f.asset.name='source.tar';}],
  ['mauvaise longueur',f=>{f.asset.size++;}],
  ['somme absente',f=>{delete f.asset.digest;}],
  ['mauvaise somme',f=>{f.asset.digest='sha256:'+hash('erroné');}],
  ['URL de dépôt tiers',f=>{f.asset.browser_download_url=download.replace(repository,'tiers/autre');}],
  ['API inaccessible',f=>{f.apiError=()=>new Response('inaccessible',{status:503});}],
  ['API redirigée',f=>{f.apiError=()=>new Response(null,{status:302,headers:{location:cdn}});}],
  ['API incomplète',f=>{f.apiError=()=>new Response('{');}],
]) {
  test('aucun téléchargement si ' + reason,async()=>{
    const f=fixture();
    alter(f);
    await assert.rejects(async()=> (await make(f)).check());
    assert(f.calls.every(c=>c.url.startsWith(api+'/')));
    assert(f.calls.length<10);
  });
}

for(const destination of ['http://release-assets.githubusercontent.com/x','https://github.com.evil.invalid/x',
   'https://user@release-assets.githubusercontent.com/x','https://release-assets.githubusercontent.com:8443/x',
   'https://example.invalid/x','http://127.0.0.1/',download,'/login']) {
  test('refuse la destination de téléchargement ' + destination.split('/')[2],async()=>{
    const f=fixture();
    f.redirect=destination;
    const verifier=await make(f);
    await assert.rejects(verifier.check());
    assert.equal(f.calls.at(-1).url,download);
    assert.equal(f.calls.filter(c=>c.url===download).length,1);
  });
}

for (const [label,edit] of [
  ['données remplacées à taille identique',f=>{f.tar=Buffer.alloc(tar.length);}],
  ['archive tronquée',f=>{f.tar=tar.subarray(2);}],
  ['octets en excès',f=>{f.tar=Buffer.concat([tar,tar]);}],
  ['réponse partielle',f=>{f.status=206;}],
  ['longueur différente annoncée',f=>{f.headers={'content-length':'8'};}],
  ['changement d’identité en cours de lecture',f=>{f.during=()=>{f.asset.id++;};}],
  ['tag déplacé durant la lecture',f=>{f.during=()=>{f.reference.object.sha='c'.repeat(40);};}],
  ['rupture de flux',f=>{f.tar=new ReadableStream({start(c){c.enqueue(tar);c.error(Error('fictif'));}});}],
]) {
  test('source publique refusée, '+label,async()=>{
    const f=fixture();
    edit(f);
    const verifier=await make(f);
    await assert.rejects(verifier.check());
    assert(f.calls.some(c=>c.url===cdn));
  });
}

test('le processus refuse un contexte incomplet sans exposer de valeur',t=>{
  const dir=mkdtempSync(join(tmpdir(),'next-source-'));
  t.after(()=>rmSync(dir,{force:true,recursive:true}));
  const cli=join(dir,'lien.mjs');
  symlinkSync(resolve('scripts/release-source.mjs'),cli);
  for(const args of [[],['pin'],['check'],['check','autre']]) {
    const child=spawnSync(process.execPath,[cli,...args],{env:{TOKEN:'valeur-non-publique'},encoding:'utf8'});
    assert.equal(child.status,1);
    assert.equal(child.stdout,'');
    assert.match(child.stderr,/Source publique/);
    assert(!child.stderr.includes('valeur-non-publique'));
  }
});
