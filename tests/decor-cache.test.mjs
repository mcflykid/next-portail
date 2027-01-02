import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import test from 'node:test';
import {setImmediate as settle} from 'node:timers/promises';
import {runInNewContext} from 'node:vm';

const source=file=>readFileSync('site/portal/'+file+'.js','utf8')
  .replace(/^import .*$/gm,'').replace(/^export /gm,'');
const code=source('grille')+'\n'+source('placement')+
  '\n;({reference,construire,appliquerPositions,appliquerDecor,reprendreDecors,edition})';
const routes=['06','09','12','13'].map(rank=>'/decors/nature/'+rank+'.webp');

function fixture(intercept=(_url,response)=>response) {
  const cells=[], cache=new Map(), blobs=new Map(), calls=[];
  // Un même src reprend les pixels décodés dans le document. Le serveur
  // réaffecte quatre URL après Météo 12→14 puis l’échange des décors 6 et 9.
  class Image {
    dataset={};
    getAttribute(name){return this[name]??null}
    get isConnected(){return this.parentElement?.firstElementChild===this && this.parentElement.isConnected}
    remove(){if(this.isConnected)this.parentElement.replaceChildren()}
    set src(url){
      this.url=url;
      if(!cache.has(url))cache.set(url,routes.indexOf(url));
      this.art=blobs.get(url)??cache.get(url);
      queueMicrotask(()=>this.art==='invalid'?this.onerror():this.onload());
    }
    get src(){return this.url}
  }
  let sequence=0;
  const urls={
    createObjectURL(blob){const url='blob:'+(++sequence);blobs.set(url,blob.art);return url},
    revokeObjectURL(url){blobs.delete(url)}
  };
  async function fetch(url,options){
    calls.push({url,options});
    const art=[1,0,3,2][routes.indexOf(url)];
    return intercept(url,{status:200,headers:new Headers({'Content-Type':'image/webp'}),
      blob:async()=>Object.assign(new Blob(['x'],{type:'image/webp'}),{art})});
  }
  const node=()=>({dataset:{},style:{},replaceWith(other){const at=cells.indexOf(this);assert(at>=0);cells[at]=other}});
  const document={
    createComment:node,
    createElement(){
      const frame={get isConnected(){return cells.includes(box)},replaceChildren(){this.firstElementChild=null},
        append(image){image.parentElement=this;this.firstElementChild=image}};
      const box={...node(),setAttribute(){},querySelector:()=>frame};
      return box;
    },
    querySelectorAll:s=>s.includes('.hex-decor')?cells.filter(n=>!n.dataset.key):cells
  };
  const grid=runInNewContext(code,{document,Image,URL:urls,fetch,AbortController,AbortSignal,setTimeout,clearTimeout});
  const visible=()=>cells.map(n=>n.dataset.key??null);
  const native=['clock','settings','alerts','weather'];
  grid.appliquerDecor('nature');
  assert(grid.appliquerPositions(grid.reference.map(k=>native.includes(k)?k:null)));
  const tiles=native.map(key=>({...node(),dataset:{key}}));
  cells.push(...grid.construire([],tiles).flatMap(group=>group.rows.flat()));
  const image=i=>cells[i].querySelector?.('.orbit').firstElementChild;
  const art=()=>[6,9,13,cells[12].dataset.key?14:12].map(i=>image(i)).map(img=>img?.hidden?undefined:img?.art);
  let model=grid.edition({positions:grid.reference,libres:[6,9,14,28,32]},visible());
  function paint({positions,ordre}){assert(grid.appliquerPositions(positions,ordre))}
  function swap(i,j){assert(model.accept(model.swap(i,j)));paint(model.project())}
  const cancel=()=>paint(model.restore());
  async function save(){
    swap(12,14);
    swap(6,9);
    await settle();
    assert.deepEqual(art(),[1,0,2,3]);
    assert.equal(calls.length,0);
    assert(grid.appliquerPositions(model.project().positions));
    model=grid.edition(model.current(),visible());
    await settle();
  }
  return {grid,art,save,swap,cancel,image,blobs,calls,created:()=>sequence};
}

test('quatre dessins gardent leur identité après validation puis annulation de la permutation suivante',async()=>{
  const f=fixture();
  await settle();
  assert.deepEqual(f.art(),[0,1,2,3]);
  await f.save();
  assert.deepEqual(f.art(),[1,0,2,3]);
  assert.deepEqual(f.calls.map(c=>c.url).sort(),routes);
  for(const [j,i] of [6,9,12,13].entries())assert.equal(f.image(i).dataset.decor,routes[j]);
  f.swap(6,9);
  await settle();
  assert.deepEqual(f.art(),[0,1,2,3]);
  f.cancel();
  await settle();
  assert.deepEqual(f.art(),[1,0,2,3]);
  for(const {url,options} of f.calls){
    assert(routes.includes(url));
    assert.deepEqual([options.method??'GET',options.cache,options.credentials,options.redirect],
      ['GET','no-store','omit','error']);
  }
  assert.equal(f.blobs.size,0);
});

test('une seule reprise relit le rang manquant sans toucher aux autres dessins',async()=>{
  for(const failure of ['503','réseau','persistante','nouvel écran']) {
    let n=0;
    const f=fixture((url,r)=>{
      if(url!==routes[0])return r;
      n++;
      if(failure==='réseau' && n===1)throw Error();
      return n===1 || failure==='persistante'?{...r,status:503}:r;
    });
    await f.save();
    assert.deepEqual(f.art(),[undefined,0,2,3]);
    if(failure==='nouvel écran')f.grid.appliquerDecor(null);
    f.grid.reprendreDecors();
    f.grid.reprendreDecors();
    await settle();
    f.grid.reprendreDecors();
    await settle();
    const removed=failure==='nouvel écran';
    assert.deepEqual(f.calls.map(c=>c.url).sort(),[...routes,...(removed?[]:[routes[0]])].sort());
    assert.deepEqual(f.art(),removed?Array(4).fill(undefined):[failure==='persistante'?undefined:1,0,2,3]);
    assert.equal(f.blobs.size,0);
  }
});

test('la 404 d’un rang réaffecté ne réaffiche pas son ancien dessin',async()=>{
  const f=fixture((url,r)=>url===routes[0]?{...r,status:404}:r);
  await f.save();
  f.grid.reprendreDecors();
  await settle();
  assert.equal(f.calls.length,4);
  assert.deepEqual(f.art(),[undefined,0,2,3]);
  assert.equal(f.blobs.size,0);
});

test('une réponse tardive ne recrée pas le décor retiré',async()=>{
  const gate=Promise.withResolvers();
  const f=fixture((url,r)=>url===routes[0]?gate.promise.then(()=>r):r);
  await f.save();
  assert.equal(f.calls.length,4);
  f.swap(6,14); // La première image attend hors grille et la seconde est encore en place.
  assert.equal(f.calls.length,5);
  f.grid.appliquerDecor(null);
  gate.resolve();
  await settle();
  assert.deepEqual(f.art(),Array(4).fill(undefined));
  assert.equal(f.created(),3,'Aucune URL créée pour les réponses obsolètes');
  assert.equal(f.blobs.size,0);
});

test('un type inattendu, un corps vide, un dépassement ou un échec de décodage laissent la matière seule',async()=>{
  const f=fixture((url,r)=>{
    if(url===routes[0])return {...r,headers:new Headers({'Content-Type':'text/plain'})};
    const size=url===routes[1]?0:url===routes[2]?600*1024+1:600*1024;
    return {...r,blob:async()=>({size,art:'invalid'})};
  });
  await f.save();
  assert.deepEqual(f.art(),Array(4).fill(undefined));
  assert.equal(f.created(),1,'Seul le corps à la limite doit atteindre le décodeur');
  assert.equal(f.blobs.size,0);
});
