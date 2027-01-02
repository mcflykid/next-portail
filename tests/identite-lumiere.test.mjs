import assert from 'node:assert/strict';
import test from 'node:test';
import {readFileSync} from 'node:fs';
import {apparence,installer} from '../site/portal/lumiere.js';
import {identite} from '../site/portal/identite.js';

test('matières et quatre lueurs existantes, intensités fixes sans entrée de réglage',()=>{
  const gains={plastique:1,metal_texture:.79,metal_brosse:.84,carbone:1.13};
  for(const [color,light] of Object.entries({jaune:[255,168,55],bleu:[62,165,255],vert:[55,236,163],rouge:[255,83,60]})){
    for(const [material,gain] of Object.entries(gains)){
      const s=apparence('nature',{material,glow:color,bevel:0,dust:0,hover:0,metal:1,clock:1,volume:true});
      assert.deepEqual(s,{light,shade:[9,39,35],gain:.81*gain,bevel:55/65,dust:100/65,hover:35/65});
    }
  }
  assert.deepEqual(apparence('inconnu',{glow:'constructor',material:'__proto__'}),
    apparence('espace',{glow:'jaune',material:'plastique'}));
  const code=readFileSync('site/portal/lumiere.js','utf8');
  assert.doesNotMatch(code,/shaft\(|\.volume\b|\.metal\b|\.clock\b|location\.|localStorage/);
  assert.match(code,/getContext\('2d'\)/);
});

test('la plaque éclairée et le logo suivent la géométrie dans la même image, même en pause',t=>{
  const events=new EventTarget(), frames=new Map(),layers=[];
  let next=0,panel=false;
  let reduced=true,timer;
  const contexts=new Set(), sources=[];
  class Texture {
    set src(url){sources.push(url);this.complete=true;this.naturalWidth=256;this.naturalHeight=792}
  }
  const host={dataset:{mode:'fixe',glow:'rouge'},append:n=>layers.push(n)};
  const surfaces={},logo={style:{},toggleAttribute(){}};
  const paint={setTransform(){},clearRect(){},translate(){},scale(){},stroke(){},drawImage(){},
    createImageData(w,h){return {data:new Uint8ClampedArray(4*w*h)}},putImageData(){},
    createRadialGradient(){return {addColorStop(){}}},fillRect(){surfaces.width=globalThis.innerWidth}};
  const mesh={getCTM:()=>({a:1,d:1,e:0,f:0}),childElementCount:1,
    children:[{getAttribute:()=>'#plate-grain-0',x:{baseVal:{value:100}},y:{baseVal:{value:100}}}]};
  const dom=Object.assign(new EventTarget(),{
    hidden:false,body:{hasAttribute:()=>false},documentElement:{dataset:{}},
    getElementById:()=>host,createElement:()=>({dataset:{},style:{},setAttribute(){},addEventListener(){},getContext:kind=>{contexts.add(kind);return paint}}),
    querySelectorAll:()=>[],
    querySelector:selector=>{
      if(selector==='#signature')return logo;
      if(selector==='#plate-mesh')return mesh;
      if(selector==='#portal-backdrop')return host;
      if(selector==='#plate-cell')return {getAttribute:()=>''};
      if(selector==='main')return events;
      if(selector==='dialog[open]')return panel;
      return {getBoundingClientRect:()=>({x:0,y:0,width:80,height:80})};
    }
  });
  const globals={document:dom,Image:Texture,innerWidth:700,innerHeight:500,Path2D:class{},
    MutationObserver:class{observe(){}},addEventListener:events.addEventListener.bind(events),
    setTimeout:fn=>{timer=fn;return 1},clearTimeout:()=>{timer=undefined},
    matchMedia:query=>({get matches(){return reduced&&query.includes('reduce')},addEventListener(){}}),
    requestAnimationFrame:fn=>{frames.set(++next,fn);return next},cancelAnimationFrame:id=>frames.delete(id)};
  const saved=Object.getOwnPropertyDescriptors(globalThis);
  Object.assign(globalThis,globals);
  t.after(()=>{for(const key of Object.keys(globals)){
    if(saved[key])Object.defineProperty(globalThis,key,saved[key]);else delete globalThis[key];
  }});
  installer(()=> 'espace');
  identite();
  for(const frame of [...frames.values()])frame(0);
  assert.equal(layers[0].width,700);
  for(const width of [840,930,700]){
    panel=width===930;
    globalThis.innerWidth=width;
    mesh.children[0].x.baseVal.value=width/5;
    events.dispatchEvent(new Event('resize'));
    events.dispatchEvent(new Event('portal-geometry'));
    assert.equal(parseFloat(logo.style.left)+55,width/5);
    assert.equal(surfaces.width,width);
    assert.equal(layers[0].width,width);
    assert.equal(layers.length,1);
    assert.equal(frames.size,0);
  }
  assert.deepEqual(sources,[], 'aucun chargement en mouvement réduit');
  reduced=false;
  for(const name of ['rouge','rouge','constructor']){
    host.dataset.glow=name;
    events.dispatchEvent(new Event('portal-geometry'));
    assert.equal(frames.size,0, 'Fixe au repos');
  }
  assert.deepEqual(sources,['/portal/relief-rouge.png','/portal/relief-jaune.png']);
  assert.deepEqual([...contexts],['2d']);
  assert.equal(layers.length,1, 'une surface pour tous les modes');

  // Le prochain dessin peut voir la préférence avant sa notification.
  host.dataset.mode='circuit';
  events.dispatchEvent(new Event('portal-geometry'));
  assert.equal(layers[0].dataset.renderer,'texture2d');
  timer();
  timer=undefined;
  const [[id,paintNext]]=frames;
  frames.delete(id);
  reduced=true;
  paintNext(80);
  assert.equal(layers[0].dataset.renderer,'canvas');
  assert.equal(timer,undefined);
  assert.equal(frames.size,0);
  reduced=false;
  host.dataset.mode='fixe';
  events.dispatchEvent(new Event('portal-geometry'));
  assert.equal(layers[0].dataset.renderer,'texture2d');
  assert.equal(frames.size,0);
});

test('aucune source arbitraire et aucune animation implicite pour une image personnelle',async()=>{
  const {sourceLogo}=await import('../site/portal/identite.js');
  const id='logo-0123456789abcdef.png';
  assert.equal(sourceLogo(id),'/modules/clock/'+id);
  for(const name of ['next','logo.webp','../'+id,'https://example.invalid/'+id,id+'?secret',id+'\n',
    id+'.svg','logo-ABCDEF0123456789.png',[id],undefined,null])assert.equal(sourceLogo(name),null);
  const html=readFileSync('site/index.html','utf8');
  assert.match(html,/<svg id="signature"[^>]+data-style="neutre"/);
  assert.match(html,/Votre logo<\/text>[\s\S]*?>ici<\/text>/);
  assert.doesNotMatch(html,/np-perle|np-goutte|np-vol|np-miel-bord|np-coulee|maquette/i);
  assert.match(html,/id="butineuse"[\s\S]+id="pattes"[\s\S]+href="#abeille-source"[\s\S]+paint-order="stroke fill"/);
});

test('la signature noire et or et le favicon statique partagent le même emblème',()=>{
  const html=readFileSync('site/index.html','utf8');
  const icon=readFileSync('site/icons/next.svg','utf8');
  const logo=html.match(/<svg id="signature"[\s\S]*?<\/svg>/)[0];
  const emblem=svg=>svg.match(/<g id="abeille-source">[\s\S]*?<\/defs>/)?.[0].replace(/\s+/g,' ');
  for(const image of [logo,icon]){
    assert.ok(image.includes('id="or-metal"'),'Dégradé or');
    assert.match(image,/#080a0f[\s\S]*stroke="url\(#or-metal\)"[\s\S]*href="#abeille-source"/);
    assert.ok(emblem(image));
    const ids=[...image.matchAll(/\bid="([^"]+)"/g)].map(m=>m[1]);
    assert.equal(new Set(ids).size,ids.length);
    for(const [,key] of image.matchAll(/(?:href="#|url\(#)([\w-]+)/g))assert(ids.includes(key),key);
  }
  assert.equal(emblem(icon),emblem(logo));
  assert.doesNotMatch(icon,/butineuse|<script|<image|<animate|<text/);
  assert.match(logo,/id="or-grain"/);
  assert(logo.includes('id="marque" transform="translate(110 123) scale(.9) translate(-110 -123)"'));
  assert.doesNotMatch(logo,/id="(?:np-cavite|fond-cire|cire)"/);
});

test('la trajectoire irrégulière reste dans la découpe et se referme à 90 secondes',async()=>{
  const {flight}=await import('../site/portal/identite.js');
  const points=[...flight().matchAll(/([\d.]+)%\{transform:translate\(([\d.]+)px,([\d.]+)px\) rotate\(([-\d.]+)deg/g)]
    .map(m=>m.slice(1).map(Number));
  assert.ok(points.length>500);
  assert.equal(points[0][0],0);
  assert.equal(points.at(-1)[0],100);
  assert.deepEqual(points.at(-1).slice(1,3),points[0].slice(1,3));
  assert.equal(Math.abs(points.at(-1)[3]-points[0][3])%360,0);
  for(const [i,[t,x,y]] of points.entries()){
    if(i>0)assert.ok(t>points[i-1][0]);
    assert.ok(Math.max(Math.abs(x-110),.5*Math.abs(x-110)+.8660254*Math.abs(y-123))<79);
  }
});
