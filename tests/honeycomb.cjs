'use strict';
// node tests/honeycomb.cjs DEMO_PUBLIQUE_AVEC_ALERTES [--compatibility|--reflection]
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const {createHash}=require('node:crypto');
const playwright = require('playwright');
const {localPage,origin,clockAlignment} = require('./measure.cjs');
const {windowTravel,checkReflection}=require('./input-timing.cjs');

const reflection=process.argv[3]==='--reflection';
const compatibility=process.argv[3]==='--compatibility';
assert(process.argv.length===(compatibility||reflection?4:3),'Arguments attendus pour honeycomb.cjs DEMO [--compatibility|--reflection]');
const root=fs.realpathSync(process.argv[2]);
const read=name=>fs.readFileSync(path.join(root,name),'utf8');
assert.equal(read('.next-portal-rust'),'isolated');
assert.equal(createHash('sha256').update(read('icons/next.svg')).digest('hex'),
  '2f1b338725ca220e5cf0d2cefdf51119f10800836d9dc518724c16fa0de00383','Favicon validé');
const files=new Map();
for(const entry of fs.readdirSync(root,{recursive:true,withFileTypes:true})) {
  if(!entry.isFile() || entry.name.startsWith('.')) continue;
  const file=path.join(entry.parentPath,entry.name);
  files.set('/'+path.relative(root,file),file);
}
const {timestamp}=JSON.parse(read('cadrans.json'));
const demo={fixtures:{timestamp},resolve(url) {
  const target=new URL(url);
  if(target.origin===origin) return files.get(target.pathname==='/'?'/index.html':target.pathname);
}};
const [header,...catalog]=read('portal/modules.txt').trimEnd().split('\n');
const published=catalog.map(line=>line.split(' ')[0]).filter(id=>id!=='additions').sort();
assert.equal(header,'catalog-v1');
assert.equal(published.length,31);
const expected=[...published,'settings','date'].sort();
assert.equal(new Set(expected).size,33);
assert(expected.includes('alerts') && expected.includes('clock') && expected.includes('bookorbit'));

// Mesurer les faces peintes. Les rectangles englobants de deux hexagones
// voisins peuvent se croiser dans leurs coins sans recouvrement des faces.
function geometry(compact) {
  const main=document.querySelector('main');
  const limit=main.getBoundingClientRect();
  const check=(ok,message)=>{if(!ok) throw Error(message)};
  const near=(a,b,label)=>check(Math.abs(a-b)<=1,label+' · '+a+' au lieu de '+b);
  const visible=node=>node?.checkVisibility({checkOpacity:true,checkVisibilityCSS:true});
  for(const area of [document.documentElement,document.body,main]) {
    check(area.scrollWidth<=area.clientWidth+1,'Défilement horizontal de '+area.tagName);
    if(area===main && compact && area.scrollHeight>area.clientHeight+1) {
      check(['auto','scroll'].includes(getComputedStyle(main).overflowY),'Grille inaccessible');
    } else check(area.scrollHeight<=area.clientHeight+1,'Défilement vertical de '+area.tagName);
  }
  const start=main.scrollTop;
  let captionY;
  const rows=[...document.querySelectorAll('nav > div:not([hidden])')].map(row=>{
    if(compact) row.querySelector('.bubble')?.scrollIntoView({block:'nearest',behavior:'instant'});
    return [...row.children].map(node=>{
      const id=node.dataset.key;
      const face=node.querySelector('.bubble');
      check(visible(node) && visible(face),id+' masqué');
      const r=face.getBoundingClientRect();
      const x=r.left+r.width/2, y=r.top+r.height/2;
      check(Math.abs(r.width/r.height-.895)<=.02,id+' · rapport largeur/hauteur '+r.width/r.height);
      check(r.left>=Math.max(0,limit.left)-1 && r.right<=Math.min(innerWidth,limit.right)+1 &&
        r.top>=Math.max(0,limit.top)-1 && r.bottom<=Math.min(innerHeight,limit.bottom)+1,id+' hors cadre');
      const tile={id,x,y:y+main.scrollTop,w:r.width,h:r.height,slot:+node.dataset.position};
      const orbit=node.querySelector('.orbit');
      if(!id) {
        check(node.matches('span.hex-decor[aria-hidden=true]') && node.tabIndex<0 &&
          getComputedStyle(node).pointerEvents==='none' && getComputedStyle(orbit).filter==='none' &&
          !node.matches(':hover,[data-modifiable],[role],[href]') &&
          !node.querySelector('a,button,[tabindex],.caption,.grid-glint,svg') &&
          !document.elementFromPoint(x,y)?.closest('[data-position]'),'Décor actif ou encadré');
        return tile;
      }
      check(document.elementFromPoint(x,y)?.closest('[data-key]')===node,id+' · centre inaccessible');
      const paths=node.querySelectorAll('.orbit svg path');
      check(paths[0]?.matches('path.orbit-edge'),id+' · contour sans classe dédiée');
      check(node.querySelectorAll('.orbit').length===1 && paths.length===1 &&
        getComputedStyle(orbit).opacity==='0' && paths[0].getTotalLength()>0 && getComputedStyle(paths[0]).stroke!=='none',
        id+' · contour unique absent');
      const color=['settings','clock','date','weather','alerts'].includes(id)?'rgb(255, 213, 74)':
        node.dataset.access==='server'||id==='releases'?'rgb(170, 114, 255)':
          node.dataset.access==='lan'?'rgb(250, 88, 97)':'rgb(81, 153, 251)';
      check(getComputedStyle(orbit).color===color,id+' · couleur du cadre');
      if(id==='clock' || id==='date'){
        check(node.matches('span[role=img][tabindex="0"]'),id+' · lecture au clavier');
        const matrix=node.querySelector('.dial-art .matrix');
        check(visible(matrix) && matrix.querySelectorAll('path').length===(id==='clock'?3:2),
          id+' · matrice absente');
        check(!visible(node.querySelector('.caption')),id+' · ancien titre visible');
        const voice=node.getAttribute('aria-label');
        const labels=[...node.querySelectorAll('.dial-art text')];
        if(id==='clock') {
          check(/^Horloge · \d{2}:\d{2}$/.test(voice) && !labels.length,'Heure française seule');
        }else{
          check(/^Date · [a-z]+ \d{1,2} [a-zéû]+ \d{4}$/u.test(voice),'Date française accessible');
          check(labels.length===2 && labels.every(n=>visible(n) && n.textContent.trim()),'Jour ou mois absent');
          const [top,bottom]=labels.map(n=>n.getBoundingClientRect());
          const value=matrix.getBoundingClientRect();
          check(r.top<top.top && top.bottom<value.top && value.bottom<bottom.top && bottom.bottom<r.bottom,
            'Date coupée ou superposée');
          for(const label of [top,bottom])near(label.left+label.width/2,x,'Date · libellé centré');
        }
        return tile;
      }
      check(node.matches('button:enabled,a[href]') && !node.closest('[inert]'),id+' · cible inactive');
      const title=node.querySelector('.caption');
      check(visible(title) && title.innerText.trim(),id+' · titre absent');
      const t=title.getBoundingClientRect();
      near(t.left+t.width/2,x,id+' · centrage du titre');
      const service=node.hasAttribute('data-access') && id!=='myelectricaldata' && !face.querySelector('.monogram');
      if(service){
        const value=face.querySelector('b:not(:empty)'),logo=face.querySelector('img');
        check(logo,id+' · image du service absente');
        near(t.top+t.height/2-r.top,r.height*(value ? .258 : .282),id+' · titre du service');
        if(visible(logo)){
          const icon=logo.getBoundingClientRect();
          near(icon.left+icon.width/2,x,id+' · centrage du logo');
          if(id==='agregarr' || id==='beszel')near(icon.width,r.width*42.5/104,id+' · taille du logo');
          near(icon.top+icon.height/2-r.top,r.height*(value ? .464 : .583),id+' · position du logo');
          check(t.bottom<=icon.top+1 && icon.bottom<=r.bottom,id+' · logo hors de sa ligne');
          if(value)check(icon.bottom<=value.getBoundingClientRect().top+1,id+' · logo sur la valeur');
        }
        if(value){
          const v=value.getBoundingClientRect();
          near(v.top+v.height/2-r.top,r.height*.681,id+' · indicateur du service');
          near(v.left+v.width/2,x,id+' · centrage de la valeur');
          check(visible(value) && value.scrollWidth<=value.clientWidth+1 &&
            v.height<=parseFloat(getComputedStyle(value).lineHeight)+1,id+' · valeur coupée ou sur deux lignes');
        }
      }else{
        check(t.top-r.top>=r.height*.665-1,id+' · titre trop haut');
        near(t.top-r.top,captionY??=t.top-r.top,id+' · alignement du titre');
      }
      check(t.left>=r.left-1 && t.right<=r.right+1 && t.top>=r.top-1 && t.bottom<=r.bottom+1 &&
        title.scrollWidth<=title.clientWidth+1 && title.scrollHeight<=title.clientHeight+1,id+' · titre coupé');
      const range=document.createRange();
      range.selectNodeContents(title);
      check(new Set([...range.getClientRects()].map(line=>line.top)).size<=(service?1:2),id+' · trop de lignes de titre');
      return tile;
    }).sort((a,b)=>a.x-b.x);
  });
  main.scrollTop=start;
  const tiles=rows.flat();
  const vertical=matchMedia('(max-width: 600px) and (orientation: portrait)').matches;
  const lengths=vertical?[3,4,5,4,5,4,5,4,3]:[4,5,6,7,6,5,4];
  check(rows.length===lengths.length && rows.every((r,i)=>r.length===lengths[i]),'Rangées incorrectes');
  check(tiles.length===37 && tiles.every((t,i)=>t.slot===i) && tiles[18].id==='clock','Centre et indices');
  check(tiles.filter(t=>!t.id).map(t=>t.slot).join(',')==='6,9,28,32' && tiles[14].id==='date','Cases libres de référence');
  const step=document.querySelector('nav [data-key=clock]').getBoundingClientRect().width;
  near(tiles[18].x,innerWidth/2,'Centre horizontal de l’horloge');
  near(tiles[18].y,innerHeight/2,'Centre vertical de l’horloge');
  // Facteurs calculés sur la référence radiale validée, arrondis au millionième.
  // La compression est commune à la couronne et non à toute la rangée.
  const scales=[1,.999940,.993349,.989501,.987339];
  for(const [i,row] of rows.entries()) {
    const dy=i-Math.floor(rows.length/2);
    for(const [j,tile] of row.entries()) {
      near(tile.w,tiles[0].w,tile.id+' · largeur');
      near(tile.h,tiles[0].h,tile.id+' · hauteur');
      const dx=j-(row.length-1)/2;
      const ring=Math.max(Math.abs(dy),Math.abs(dx)+Math.abs(dy)/2);
      near(tile.x-tiles[18].x,dx*step*scales[ring],tile.slot+' · pas horizontal');
      near(tile.y-tiles[18].y,dy*step*Math.sqrt(3)/2*scales[ring],tile.slot+' · pas vertical');
    }
  }
  for(const [i,a] of tiles.entries()) for(const b of tiles.slice(i+1)) {
    const dx=Math.abs(a.x-b.x),dy=Math.abs(a.y-b.y);
    const w=(a.w+b.w)/2,h=(a.h+b.h)/2;
    check(dx>=w-1 || dy>=h*(1-dx/(2*w))-1,a.id+' recouvre '+b.id);
  }
  return tiles.map(tile=>tile.id).filter(Boolean).sort();
}

// Au repos le liseré est transparent. Mesurer ses pointes sur le tracé et
// l'encre réelle dans la capture, dans le même repère de pixels physiques.
async function clockRows(bytes) {
  const image=await createImageBitmap(new Blob([new Uint8Array(bytes)],{type:'image/png'}));
  const canvas=document.createElement('canvas');
  const w=canvas.width=image.width,h=canvas.height=image.height;
  const ctx=canvas.getContext('2d');
  ctx.drawImage(image,0,0);
  image.close();
  const pixels=ctx.getImageData(0,0,w,h).data;
  const digits=[];
  for(let y=0;y<h;y++) for(let x=0;x<w;x++) {
    const i=4*(y*w+x),r=pixels[i],g=pixels[i+1],b=pixels[i+2];
    // Points ivoire #f8f2df, sans le séparateur et les libellés dorés.
    if(x<w*.08 || x>w*.92 || y<h*.3 || y>h*.7 || r<80 || Math.abs(r-b)>26 || Math.abs(r-g)>15) continue;
    digits.push(y);
  }
  return {h,digits:[digits[0],digits.at(-1)]};
}

async function clockCenter(page) {
  const hour=page.locator('nav [data-key=clock]'),date=page.locator('nav [data-key=date]');
  const setTime=async time=>{
    await page.clock.setFixedTime(time);
    await page.evaluate(async()=>{
      const {widgets}=await import('/portal/modules.js');
      const clock=widgets.get('clock');
      clock.suspend();
      clock.resume();
    });
  };
  async function centered(node,label){
    const face=node.locator('.bubble');
    const bounds=await face.evaluate(node=>{
      const face=node.getBoundingClientRect(),edge=node.querySelector('.orbit path').getBoundingClientRect();
      return {edgeTop:edge.top-face.top,edgeBottom:edge.bottom-face.top,faceHeight:face.height};
    });
    const {h,digits}=await page.evaluate(clockRows,[...await face.screenshot()]);
    const {edgeTop,edgeBottom,faceHeight}=bounds;
    assert(edgeTop*h<(h*.08+.5)*faceHeight && edgeBottom*h>(h*.92+.5)*faceHeight &&
      digits[1]-digits[0]>h*.1,label+' · contour ou chiffres absents');
    const {withinPixel,delta}=clockAlignment(bounds,h,digits);
    assert(withinPixel,label+' · écart entre encre et médiane de '+delta+' px physiques');
  }
  try {
    let original;
    for(const time of ['15:47','11:11','00:00','23:59']) {
      await setTime(new Date('2026-12-30T'+time+':00+01:00'));
      assert.equal(await hour.getAttribute('aria-label'),'Horloge · '+time);
      await centered(hour,time);
      const points=await date.locator('.matrix path').last().getAttribute('d');
      assert.equal(points,original??=points,'Date modifiée au cours de la journée');
    }
    assert.deepEqual(await date.locator('.dial-art text').allTextContents(),['MER.','DÉC.']);
    await centered(date,'30 décembre');
    await setTime(new Date('2027-01-01T00:00:00+01:00'));
    assert.equal(await date.getAttribute('aria-label'),'Date · vendredi 1 janvier 2027');
    assert.notEqual(await date.locator('.matrix path').last().getAttribute('d'),original);
    await centered(date,'1 janvier');
  } finally {await setTime(new Date(timestamp*1000))}
}

function positions() {
  const offset=document.querySelector('main').scrollTop;
  return [...document.querySelectorAll('nav > div:not([hidden]) > [data-key] .bubble')].map(face=>{
    const r=face.getBoundingClientRect();
    return [r.left,r.top+offset,r.width,r.height];
  });
}

// Installer la sonde avant les scripts du portail. Attendre nav.ready ici
// ferait disparaître le départ prématuré du fond et la première taille peinte.
function observeStart(compatibility) {
  let rescueCleared=false;
  window.gridEvents=[];
  window.addEventListener('portal-grid-ready',()=>window.gridEvents.push(
    document.querySelectorAll('nav.ready > div > [data-position]').length));
  // En compatibilité, retenir seulement le secours visuel de la grille.
  // Une dépendance au relevé bloqué empêche alors toute révélation.
  if(compatibility) {
    const schedule=window.setTimeout,cancel=window.clearTimeout;
    const held=-1;
    window.setTimeout=function(callback,delay,...args) {
      if(delay!==320 || !document.querySelector('nav.loading [data-key] .bubble'))
        return schedule.call(window,callback,delay,...args);
      window.setTimeout=schedule;
      window.clearTimeout=function(id) {
        if(id!==held) return cancel.call(window,id);
        window.clearTimeout=cancel;
        rescueCleared=true;
      };
      return held;
    };
  }
  const frames=window.startFrames=[];
  const visible=node=>node?.checkVisibility({checkOpacity:true,checkVisibilityCSS:true});
  requestAnimationFrame(function tick(at) {
    const layer=document.querySelector('#portal-backdrop');
    const faces=document.querySelectorAll('nav > div:not([hidden]) > [data-key] .bubble');
    if(layer || faces.length) {
      const moving=layer?.getAnimations({subtree:true}).some(a=>
        a.playState==='running' && !a.pending && a.currentTime>a.effect.getTiming().delay);
      // Une rangée SVG a la hauteur d'une alvéole, même avant les tuiles.
      const row=layer?.querySelector('#plate-mesh > use');
      const plate=visible(row)?row.getBoundingClientRect().height:0;
      const boxes={};
      for(const face of faces) {
        if(!visible(face)) continue;
        const {left,top,width,height}=face.getBoundingClientRect();
        if(width && height) boxes[face.closest('[data-key]').dataset.key]=[left,top,width,height];
      }
      const loaded=!!document.querySelector('nav [data-key=alerts][data-level=ok]');
      const memory=document.querySelector('nav [data-key=ram] b')?.textContent;
      const ready=!!document.querySelector('nav.ready');
      frames.push({at,mounted:faces.length>0,ready,rescueCleared,moving,plate,boxes,loaded,memory});
    }
    requestAnimationFrame(tick);
  });
}

async function startup(browser,viewport,absent) {
  const errors=[];
  const {page,context}=await localPage(browser,demo,viewport,errors,()=>{});
  const gate=Promise.withResolvers();
  let reads=0;
  try {
    await page.addInitScript(observeStart,compatibility);
    await page.route(origin+'/cadrans.json',async route=>{
      if(++reads===1) {
        if(absent) return route.fulfill({status:503,body:''});
        await gate.promise;
      }
      return route.fallback();
    });
    await Promise.all([
      absent?page.waitForResponse(origin+'/cadrans.json'):page.waitForRequest(origin+'/cadrans.json'),
      page.goto(origin+'/',{waitUntil:'domcontentloaded'})
    ]);
    await page.waitForFunction(()=>window.startFrames.filter(f=>Object.keys(f.boxes).length).length>=2);
    assert.equal(reads,1,'La grille doit paraître avant la réponse ou la deuxième lecture');
    if(absent) await page.evaluate(()=>document.dispatchEvent(new Event('visibilitychange')));
    else gate.resolve();
    await page.waitForFunction(()=>window.startFrames.filter(f=>f.loaded).length>=2 &&
      !document.querySelector('nav').getAnimations().some(a=>a.pending || a.playState==='running'));
    const frames=await page.evaluate(()=>window.startFrames);
    assert.deepEqual(await page.evaluate(()=>window.gridEvents),[37],'Accueil unique sur la grille prête');
    assert.equal(reads,absent?2:1);
    assert(errors.length<=Number(absent) && errors.every(e=>/^error Failed to load resource:.*503/.test(e)),
      'Erreur en dehors de la première lecture simulée');
    const mounted=frames.find(f=>f.mounted);
    const first=frames.findIndex(f=>Object.keys(f.boxes).length);
    const final=frames.at(-1);
    assert(frames[first].ready && final.ready,'Grille prête dès son apparition et après reprise');
    if(compatibility) assert(frames[first].rescueCleared,
      'La grille doit désarmer son secours sans attendre les données');
    assert(!frames[first].loaded && final.loaded && final.moving,'Révélation sans données puis reprise');
    assert.equal(frames[first].memory,'Inconnu');
    assert.equal(final.memory,'10 / 16 Go libres');
    const early=frames.slice(0,first).filter(f=>f.moving).length;
    assert.equal(early,0,'Fond en mouvement avant les tuiles');
    assert(final.plate>0,'Plaque du fond absente');
    for(const frame of frames) if(frame.plate) {
      assert(Math.abs(frame.plate-final.plate)<=1,
        'Hauteur des alvéoles du fond passée de '+frame.plate+' à '+final.plate+' px');
    }
    // Sur le banc local, mesurer l’apparition réelle avec le secours de 320 ms actif.
    if(!compatibility) {
      const wait=frames[first].at-mounted.at;
      assert(wait<=500,'Grille masquée pendant '+Math.round(wait)+' ms après insertion');
    }
    assert.deepEqual(Object.keys(final.boxes).sort(),expected);
    for(const frame of frames.slice(first)) for(const id of expected) {
      assert(frame.boxes[id]?.every((v,i)=>Math.abs(v-final.boxes[id][i])<=1),
        id+' déplacé, redimensionné ou masqué après apparition');
    }
  } finally {
    gate.resolve();
    await context.close();
  }
}

function signature() {
  const logo=document.querySelector('body > #signature');
  if(!logo || getComputedStyle(logo).visibility!=='visible') return 'Signature absente';
  const bounds=logo.getBoundingClientRect();
  const x=bounds.left+bounds.width/2,y=bounds.top+bounds.height/2;
  const mesh=document.querySelector('#plate-mesh'),m=mesh.getCTM();
  const slot=document.querySelector('nav [data-position]').getBoundingClientRect();
  if(Math.abs(bounds.width-slot.width)>1)return 'Pas de la signature distinct de la grille';
  if(bounds.left<0 || bounds.top<0 || bounds.right>innerWidth || bounds.bottom>innerHeight ||
     x>innerWidth/2 || y>innerHeight/2 || Math.abs(bounds.width-110*m.a)>.1 ||
     Math.abs(bounds.height-123*m.d)>.1) return 'Taille ou emplacement de la signature';
  if(![...mesh.children].some(node=>Math.hypot(x-m.e-m.a*node.x.baseVal.value,
     y-m.f-m.d*node.y.baseVal.value)<.1)) return 'Signature hors motif';
  if(getComputedStyle(logo).pointerEvents!=='none' || logo.tabIndex>=0 ||
     logo.closest('nav') || logo.querySelector('a,button,[tabindex]')) return 'Logo interactif';
  if(logo.querySelector('#np-vol,#np-perle,#np-miel-bord') ||
     !logo.querySelector('#decoupe-logo #forme-logo') || !logo.querySelector('#or-grain path') ||
     !logo.querySelector('#proprietaire use[href="#forme-logo"][stroke="url(#or-metal)"]'))
    return 'Ancienne signature ou découpe absente';
  const slots=[...document.querySelectorAll('nav [data-position]')];
  if(slots.length!==37)return 'Nombre de positions';
  for(const node of slots) {
    const b=node.getBoundingClientRect();
    const dx=Math.abs(b.left+b.width/2-x),dy=Math.abs(b.top+b.height/2-y);
    // Séparer les silhouettes convexes, y compris les coins obliques.
    if(Math.max(dx,dx/2+dy*Math.sqrt(3)/2)<=.5*b.width+bounds.width*50.1/110)
      return 'Signature sur la grille';
  }
  if(document.querySelector('link[rel=icon]')?.getAttribute('href')!=='/icons/next.svg')
    return 'Favicon absent';
  return 'ok';
}

function signatureMotion() {
  const logo=document.querySelector('#signature');
  const animations=logo.getAnimations({subtree:true});
  if(logo.dataset.style!=='maison') {
    if(animations.length || logo.dataset.style!=='neutre' ||
       logo.getAttribute('aria-label')!=='Votre logo ici') throw Error('Installation non neutre');
    return;
  }
  const visitor=logo.querySelector('#butineuse'),emblem=visitor.nextElementSibling;
  if(!visitor.querySelector('#pattes') || visitor.querySelector('use[href="#abeille-source"]') ||
     !emblem.querySelector('use[href="#abeille-source"]') || !emblem.nextElementSibling.querySelector('path'))
    throw Error('La petite abeille doit passer derrière le symbole et les lettres');
  const flight=visitor.getAnimations()[0];
  const timing=flight.effect.getTiming();
  if(animations.length!==4 || timing.iterations!==Infinity || timing.duration!==90000 ||
     flight.effect.getKeyframes().length<500)throw Error('Trajectoire non conforme');
  const start=flight.currentTime,box=logo.getBoundingClientRect();
  // Les six normales délimitent le bord intérieur du filet doré. L’enveloppe
  // du vol comprend les ailes déployées, indépendamment de leur angle.
  const inset=(x,y)=>96.2-Math.max(Math.abs(x),Math.abs(x)/2+Math.sqrt(3)*Math.abs(y)/2);
  const local=(x,y)=>inset((x-box.left)*220/box.width-110,(y-box.top)*246/box.height-123);
  for(const item of [emblem,...emblem.nextElementSibling.children]){
    const r=item.getBoundingClientRect();
    for(const x of [r.left,r.right])for(const y of [r.top,r.bottom]){
      if(local(x,y)<5)throw Error('Marge du logo insuffisante');
    }
  }
  for(let i=0;i<=200;i++){
    flight.currentTime=i*timing.duration/200;
    const b=visitor.getBoundingClientRect();
    const m=visitor.getScreenCTM();
    if(local(m.e,m.f)-.9*22<5)throw Error('Vol trop proche du filet doré');
    if(b.left<box.left-1 || b.right>box.right+1 || b.top<box.top-1 || b.bottom>box.bottom+1)
      throw Error('Trajectoire hors alvéole');
  }
  flight.currentTime=start;
}

async function proximity(page,settled) {
  const snapshot=async()=>{
    await page.evaluate(()=>new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r))));
    await settled();
    return page.evaluate(()=>Object.fromEntries(Array.from(document.querySelectorAll('nav [data-key]'),n=>{
      const rect=el=>{
        const {left,top,width,height}=el.getBoundingClientRect();
        return [left,top,width,height];
      };
      const path=n.querySelector('.orbit path');
      const logo=n.querySelector('.bubble :is(.dial,.face) > :is(img,svg)');
      const [x,y,w,h]=rect(n);
      return [n.dataset.key,{x:x+w/2,y:y+h/2,step:w,size:logo?.getBoundingClientRect().width,
        frame:[rect(n),rect(path),rect(n.querySelector('.caption')),getComputedStyle(path).strokeWidth],
        fill:getComputedStyle(path).fill,opacity:+getComputedStyle(path.closest('.orbit')).opacity}];
    })));
  };
  await page.mouse.move(1,1);
  const rest=await snapshot(),book=rest.bookorbit;
  await page.mouse.move(book.x,book.y);
  const center=await snapshot();
  const glint=page.locator('nav .grid-glint');
  assert.equal(await glint.count(),1,'Un seul reflet au survol');
  assert(await glint.evaluate(gradient=>{
    const face=gradient.closest('[data-key]');
    const edge=face.querySelector('.orbit path'),svg=edge.ownerSVGElement;
    if(face.dataset.key!=='bookorbit' || gradient.localName!=='radialGradient' ||
       gradient.ownerSVGElement!==svg || face.querySelectorAll('.orbit path').length!==1 ||
       face.querySelectorAll('.bubble > svg').length!==0 || getComputedStyle(gradient).pointerEvents!=='none')
      return false;
    const style=getComputedStyle(edge);
    if(!style.stroke.includes('#'+gradient.id) || style.strokeDasharray!=='none' ||
       edge.hasAttribute('transform') || +parseFloat(style.strokeWidth)!==2.55) return false;
    const stops=[...gradient.querySelectorAll('stop')].map(n=>getComputedStyle(n).stopColor);
    if(new Set(stops).size<4 || stops.at(-1)!==style.color) return false;
    return gradient.getAttribute('gradientUnits')==='userSpaceOnUse' && gradient.r.animVal.value===52;
  }),'Seule la couleur du contour unique doit évoluer, sans second trait');
  // Pointeur immobile, observer un tour réel. Comparer les positions aux
  // horodatages du moteur, sans supposer de cadence ni de phase au survol.
  const period=2800;
  const samples=await glint.evaluate(async(gradient,period)=>{
    const path=gradient.ownerSVGElement.querySelector('path');
    const frame=()=>JSON.stringify(path.getBoundingClientRect());
    const initial=frame(),points=[];
    do {
      const time=await new Promise(requestAnimationFrame);
      if(points.length && time-points[0][0]<period && time-points.at(-1)[0]<period/16) continue;
      if(!gradient.isConnected || gradient.ownerSVGElement!==path.ownerSVGElement ||
         !getComputedStyle(path).stroke.includes('#'+gradient.id) || frame()!==initial)
        throw Error('Reflet détaché du contour ou trait déplacé');
      points.push([time,gradient.cx.animVal.value,gradient.cy.animVal.value]);
    } while(points.at(-1)[0]-points[0][0]<period);
    return points;
  },period);
  if(reflection) console.log('NP_REFLET '+JSON.stringify({
    engine:page.context().browser().browserType().name(),period,samples
  }));
  checkReflection(samples,period,compatibility);
  if(reflection) return;
  assert.equal(await glint.evaluate(g=>g.gradientTransform.animVal.numberOfItems),0,'Aucune rotation superposée');
  assert.equal(center.bookorbit.fill,'rgba(0, 0, 0, 0)','Le survol ne recouvre pas la matière');
  assert.equal(book.opacity,0);
  assert.equal(center.bookorbit.opacity,1);
  const fixed=state=>{
    for(const id of expected) assert.deepEqual(state[id].frame,rest[id].frame,id+' · cadre déplacé');
  };
  fixed(center);
  assert.equal(center.bookorbit.size,book.size,'Le logo survolé reste à sa taille de repos');
  assert.equal(center.bookorbit.fill,book.fill);
  // BookOrbit termine le rayon de trois cases. Son voisin est sur le second anneau.
  const adjacent=book.step*(3*.989501-2*.993349);
  const side=Object.keys(rest).find(id=>rest[id].size>0 && Math.abs(rest[id].y-book.y)<1 &&
    Math.abs(Math.abs(rest[id].x-book.x)-adjacent)<1);
  assert(side && center[side].size===rest[side].size,'Le voisin garde sa taille de repos');
  await page.mouse.move(book.x+.38*(rest[side].x-book.x),book.y);
  const edge=await snapshot();
  fixed(edge);
  assert.equal(edge[side].size,rest[side].size);
  assert.equal(edge.bookorbit.size,book.size);
  for(const [id,p] of Object.entries(rest)) {
    if(Math.hypot(p.x-book.x,p.y-book.y)<=2.1*book.step) continue;
    assert.equal(edge[id].size,p.size);
    assert.equal(center[id].fill,p.fill,id+' · aucun fond de survol à distance');
    assert.equal(edge[id].fill,p.fill,id+' · aucune teinte à distance après déplacement');
    assert.equal(edge[id].opacity,0,id+' · aucun halo à distance après déplacement');
  }
  // Masquer l’onglet en pleine lecture annule volontairement les cadrans.
  // Tester le reflet entre deux relevés complets de la démo (période 5 s).
  const poll=await page.waitForResponse(origin+'/cadrans.json',{timeout:10_000});
  assert.equal(poll.status(),200);
  assert.equal(await poll.finished(),null);
  await page.evaluate(()=>{
    Object.defineProperty(document,'hidden',{value:true,configurable:true});
    document.dispatchEvent(new Event('visibilitychange'));
  });
  assert.equal(await glint.count(),0,'Reflet arrêté quand l’onglet est masqué');
  const [resumed]=await Promise.all([page.waitForResponse(origin+'/cadrans.json'),page.evaluate(()=>{
    delete document.hidden;
    document.dispatchEvent(new Event('visibilitychange'));
  })]);
  assert.equal(resumed.status(),200);
  assert.equal(await resumed.finished(),null);
  await page.mouse.move(book.x,book.y);
  await glint.waitFor({state:'attached'});
  // Le menu peut s'ouvrir et prendre le focus sans que la souris quitte la tuile.
  await page.locator('nav [data-key=bookorbit]').dispatchEvent('contextmenu',{clientX:12,clientY:9});
  await page.locator('#actions [role=menuitem]:focus').waitFor();
  assert.equal(await glint.count(),0,'Reflet arrêté pendant le menu contextuel');
  await page.keyboard.press('Escape');
  await page.locator('#actions').waitFor({state:'hidden'});
  assert.equal(await page.evaluate(()=>document.activeElement?.dataset.key),'bookorbit');
  await page.mouse.click(1,1);
  await glint.waitFor({state:'detached'});
  await page.mouse.move(rest.clock.x,rest.clock.y);
  const passive=await snapshot();
  assert.equal(await glint.count(),1,'Un seul reflet sur le contour natif de l’horloge');
  assert.equal(await glint.evaluate(g=>g.closest('[data-key]').dataset.key),'clock');
  assert.equal(passive.clock.opacity,1);
  assert.equal(passive.clock.size,rest.clock.size);
  assert.equal(passive.clock.fill,rest.clock.fill);
  const decor=page.locator('nav .hex-decor').first();
  const box=await decor.boundingBox();
  await page.mouse.move(box.x+box.width/2,box.y+box.height/2);
  await settled();
  assert.equal(await glint.count(),0,'Aucun reflet sur les cases décoratives');
  assert(await decor.evaluate(n=>!n.matches(':hover') && !n.querySelector('.orbit-edge') &&
    getComputedStyle(n.querySelector('.orbit')).filter==='none'));
  await page.emulateMedia({reducedMotion:'reduce'});
  await page.mouse.move(book.x,book.y);
  const reduced=await snapshot();
  assert.equal(await glint.count(),0,'Aucun reflet mobile en mouvement réduit');
  fixed(reduced);
  assert.equal(reduced.bookorbit.size,book.size);
  assert.equal(reduced[side].size,rest[side].size);
  assert.equal(reduced.bookorbit.fill,book.fill);
  assert.equal(reduced.bookorbit.opacity,1,'Le cadre reste visible en mouvement réduit');
  await page.mouse.move(1,1);
  await page.emulateMedia({reducedMotion:'no-preference'});
  assert.deepEqual(await snapshot(),rest);
}

async function exercise(browser,width,height) {
  const errors=[];
  // Le reflet et le relevé doivent partager l’horodatage natif du navigateur.
  // clockCenter installe ensuite l’horloge simulée pour changer l’heure affichée.
  const scene=width===1344 ? {...demo,nativeFrames:true} : demo;
  const {page,context}=await localPage(browser,scene,width>=1344?'desktop':'portrait',errors,()=>{});
  const settled=()=>page.waitForFunction(()=>!document.querySelector('nav').getAnimations({subtree:true})
    .some(a=>Number.isFinite(a.effect.getComputedTiming().endTime) && (a.pending || a.playState==='running')));
  try {
    await page.setViewportSize({width,height});
    await page.goto(origin+'/');
    await page.locator('nav.ready').waitFor();
    await settled();
    assert.deepEqual(await page.evaluate(()=>[innerWidth,innerHeight]),[width,height]);
    if(width===1344) await proximity(page,settled);
    if(reflection) {
      assert.deepEqual(errors,[]);
      return;
    }
    assert.deepEqual(await page.evaluate(geometry,width===320 && height===568),expected);
    await clockCenter(page);
    await page.locator('#signature[data-placed]').waitFor();
    assert.equal(await page.evaluate(signature),'ok');
    await page.evaluate(signatureMotion);
    if(width===1344) {
      const electricity=page.locator('nav [data-key=myelectricaldata]');
      // Même si WebKit restaure le focus, le pointeur ne doit pas laisser
      // d'encadrement. Une fermeture au clavier reste repérable.
      for(const key of ['Escape',null,'Enter',' ']) {
        if(key==='Enter' || key===' ') await electricity.click();
        else {
          await electricity.focus();
          await page.keyboard.press('Enter');
        }
        const close=page.locator('dialog[open]:not(.moving) button[aria-label=Fermer]');
        await close.waitFor();
        if(key) {
          if(key!=='Escape') await close.focus();
          await page.keyboard.press(key);
        }
        else await close.click();
        await page.locator('dialog[open]').waitFor({state:'hidden'});
        await page.mouse.move(1,1);
        await settled();
        const focus=await electricity.evaluate(n=>{
          const border=getComputedStyle(n.querySelector('.orbit path'));
          const caption=getComputedStyle(n.querySelector('.caption'));
          return {active:n===document.activeElement,stroke:border.stroke,category:border.color,
            glint:!!n.querySelector('.grid-glint'),opacity:getComputedStyle(n.querySelector('.orbit')).opacity,
            mark:caption.textDecorationLine,outline:getComputedStyle(n).outlineStyle};
        });
        assert(focus.active && focus.outline==='none');
        assert.equal(focus.opacity,key?'1':'0','Le retour clavier seul conserve le cadre');
        if(focus.glint && key) assert(focus.stroke.includes('#grid-reflection') && focus.stroke.endsWith(focus.category),
          'Reflet du focus dans la couleur du cadre');
        else assert.equal(focus.stroke,focus.category,'Couleur du cadre sans reflet');
        assert.equal(focus.mark,key?'underline':'none','Retour par '+(key??'pointeur'));
      }
    }
    const electrical=page.locator('nav [data-key=myelectricaldata]');
    assert.equal(await electrical.locator('.caption').textContent(),'MyElectricalData');
    assert.equal(await electrical.locator('b').count(),0);
    assert.doesNotMatch(await electrical.getAttribute('aria-label'),/kWh|Hier/);
    if(width===390) {
      // WebKit peut restaurer :focus-visible après une fermeture au toucher.
      const cpu=page.locator('nav [data-key=cpu]');
      const size=()=>cpu.evaluate(n=>n.querySelector('.dial svg').getBoundingClientRect().width);
      const initial=await size();
      assert(initial>0);
      await cpu.tap();
      await page.locator('dialog[open][data-module=cpu]:not(.moving) button[aria-label=Fermer]').tap();
      await page.locator('dialog[open]').waitFor({state:'hidden'});
      await page.evaluate(()=>new Promise(requestAnimationFrame));
      await settled();
      assert(await cpu.evaluate(n=>n===document.activeElement));
      assert.equal(await size(),initial,'Aucun agrandissement après fermeture au toucher');
      assert.equal(await page.locator('nav .grid-glint').count(),0,'Aucun reflet mobile au toucher');
    }
    const before=await page.evaluate(positions);
    const book=page.locator('nav [data-key=bookorbit]');
    for(const target of [page.locator('nav [data-key=alerts]'),book]) {
      await target.hover();
      await page.evaluate(()=>new Promise(requestAnimationFrame));
      assert.deepEqual(await page.evaluate(positions),before,'Glissement au survol');
      await settled();
      assert.deepEqual(await page.evaluate(positions),before,'Déplacement après survol');
    }
    await book.focus();
    assert(await book.evaluate(n=>document.activeElement===n),'Focus initial BookOrbit');
    await page.keyboard.press('Enter');
    const dialog=page.locator('dialog[open][data-module=bookorbit]');
    await dialog.locator('.slide').first().waitFor();
    assert.equal(await page.locator('nav .grid-glint').count(),0,'Reflet arrêté sous la fenêtre');
    assert(!await page.locator('#signature').isVisible(),'Signature visible sur la fenêtre');
    assert.deepEqual(await page.locator('#signature').evaluate(el=>
      el.getAnimations({subtree:true}).map(a=>a.playState)),Array(4).fill('paused'),'Vol suspendu sous la fenêtre');
    assert(await dialog.evaluate(n=>n.contains(document.activeElement)),'Focus dans la fenêtre');
    await page.keyboard.press('Escape');
    await page.locator('dialog[open]').waitFor({state:'hidden'});
    assert.equal(await page.evaluate(signature),'ok');
    assert(await book.evaluate(n=>document.activeElement===n),'Retour du focus BookOrbit');
    // Série géométrique séparée des vrais gestes mesurés dans les autres groupes.
    if([1440,390,844,320].includes(width)) {
      for(const id of ['cpu','bookorbit','weather','deemix']) await windowTravel(page,id);
    }
    assert.deepEqual(errors,[]);
  } finally {await context.close()}
}

// Une texture appartient à une position dans la plaque. La ranger hors
// champ lors du redimensionnement ne doit pas échanger le grain des voisines.
async function stableMaterial(page) {
  const anchors=async (width,height)=>{
    // Lors de deux redimensionnements rapprochés, Chromium peut encore
    // présenter l’ancienne plaque plusieurs trames après le nouveau viewport.
    await page.evaluate(([w,h])=>{
      window.plateAligned=false;
      function updated({detail}) {
        // Ces quatre tailles franchissent un pas de 154 px. La première
        // notification peut encore annoncer le pas du format précédent.
        if(innerWidth!==w || innerHeight!==h || Math.abs(detail.step-154)>.01) return;
        window.removeEventListener('portal-geometry',updated);
        window.plateAligned=true;
      }
      window.addEventListener('portal-geometry',updated);
    },[width,height]);
    await page.setViewportSize({width,height});
    await page.waitForFunction(()=>window.plateAligned);
    return page.evaluate(()=>{
      delete window.plateAligned;
      const row=document.querySelector('nav > div:not([hidden])');
      const box=row.firstElementChild.getBoundingClientRect();
      const mesh=document.querySelector('#plate-mesh');
      const transform=mesh.getScreenCTM();
      const points={};
      // La projection radiale aplatit les anciennes rangées en cellules.
      for(const cell of mesh.children) {
        const x=transform.e+transform.a*cell.x.baseVal.value;
        const y=transform.f+transform.d*cell.y.baseVal.value;
        if(x<0||y<0||x>innerWidth||y>innerHeight) continue;
        const i=Math.round((x-box.left-box.width/2)*2/box.width);
        const j=Math.round((y-box.top-box.height/2)/row.getBoundingClientRect().height);
        const grain=cell.getAttribute('href');
        const finish=cell.getAttribute('fill');
        if(!document.querySelector(grain) || !document.querySelector(finish.slice(4,-1)))
          throw Error('Échantillon ou reflet manquant');
        points[i+','+j]=[grain,finish];
      }
      return points;
    });
  };
  const old=page.viewportSize();
  try {
    for(const [w,h,dw,dh] of [[1231,1100,2,0],[1233,1332,0,4]]) {
      const before=await anchors(w,h);
      const after=await anchors(w+dw,h+dh);
      const both=Object.keys(before).filter(key=>Object.hasOwn(after,key));
      assert(both.length>=20);
      assert.equal(new Set(both.map(key=>before[key][0])).size,4,'Quatre grains');
      assert.equal(new Set(both.map(key=>before[key][1])).size,12,'Douze reflets');
      assert(new Set(both.map(key=>before[key].join('/'))).size>=24,'Variété des associations');
      for(const key of both) assert.deepEqual(after[key],before[key],'Déplacement de la matière en '+key);
    }
  } finally {await page.setViewportSize(old)}
}

// Des carrés unis rendent le contour mesurable sans reprendre d’icône personnelle.
async function roundLogos(browser) {
  const errors=[];
  const {page,context}=await localPage(browser,demo,'desktop',errors,()=>{},2);
  const png=Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAgAAAAICAYAAADED76LAAAAIUlEQVR4AYXBAQEAMAyDMI5/z52Dk7yx8SFBggQJEiRIOBZlAw06NgicAAAAAElFTkSuQmCC','base64');
  const svg='<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><rect width="8" height="8" fill="#f0f"/></svg>';
  const round={dsm:'png',cloudflare:'svg'};
  const other={dsm:'svg',cloudflare:'png',github:'svg'};
  const filename=ext=>'custom-0011223344556677.'+ext;
  const logo=id=>page.locator('nav [data-key='+id+'] img');
  try {
    await page.emulateMedia({reducedMotion:'reduce'});
    let body;
    await page.route(origin+'/portal/modules.txt',route=>route.fulfill({body,contentType:'text/plain'}));
    for(const [id,ext] of [...Object.entries(round),...Object.entries(other)]) {
      await page.route(origin+'/modules/'+id+'/'+filename(ext),route=>route.fulfill({
        contentType:ext==='svg'?'image/svg+xml':'image/png',body:ext==='svg'?svg:png
      }));
    }
    for(const images of [{},other,round]) {
      const rows=catalog.map(line=>{
        const [id,encoded]=line.split(' ');
        if(!Object.hasOwn(other,id)) return line;
        const spec=JSON.parse(Buffer.from(encoded,'base64'));
        if(images[id]) spec.customIcon=filename(images[id]);
        else delete spec.customIcon;
        return id+' '+Buffer.from(JSON.stringify(spec)).toString('base64');
      });
      body=[header,...rows,''].join('\n');
      await page.goto(origin+'/');
      await page.locator('nav.ready').waitFor();
      for(const id of Object.keys(other)) {
        const image=logo(id);
        await image.waitFor();
        assert.equal(await image.evaluate(n=>n.currentSrc.includes('/custom-')),!!images[id]);
        if(images!==round || !images[id]) {
          assert.equal(await image.evaluate(n=>getComputedStyle(n).clipPath),'none',id+' · image intacte');
          continue;
        }
        const {width,height}=await image.boundingBox();
        const face=await image.evaluate(n=>n.parentElement.getBoundingClientRect().width);
        assert(Math.abs(width-height)<1 && width/face>.38 && width/face<.43,id+' · diamètre du logo');
        const shape=await page.evaluate(async bytes=>{
          const bitmap=await createImageBitmap(new Blob([new Uint8Array(bytes)],{type:'image/png'}));
          const canvas=document.createElement('canvas');
          const w=canvas.width=bitmap.width,h=canvas.height=bitmap.height;
          const ctx=canvas.getContext('2d');
          ctx.drawImage(bitmap,0,0);
          bitmap.close();
          const pixels=ctx.getImageData(0,0,w,h).data;
          // Écarter la frange anticrénelée et les arrondis de la capture.
          for(let y=0;y<h;y++) for(let x=0;x<w;x++) {
            const r=Math.hypot((x+.5)/w-.5,(y+.5)/h-.5);
            const i=4*(w*y+x);
            const ink=pixels[i]>200 && pixels[i+1]<45 && pixels[i+2]>200;
            if(r<.44 && !ink) return 'intérieur manquant';
            if(r>.54 && ink) return 'angle visible';
          }
          return 'disque';
        },[...await image.screenshot()]);
        assert.equal(shape,'disque',id+' · logo personnel');
      }
    }
    assert.deepEqual(errors,[]);
  } finally {await context.close()}
}

// Une zone de contenu peut changer de taille après le traitement des rAF,
// avant la peinture. Mesurer à la notification, sans attendre la trame suivante.
async function contentResize(page) {
  const offset=await page.evaluate(()=>new Promise(resolve=>{
    const main=document.querySelector('main'),width=main.clientWidth;
    const original=main.style.marginRight;
    const observer=new ResizeObserver(()=>{
      if(main.clientWidth===width)return;
      observer.disconnect();
      const mesh=document.querySelector('#plate-mesh'),m=mesh.getScreenCTM();
      const box=document.querySelector('nav [data-key=clock]').getBoundingClientRect();
      let error=Infinity;
      for(const cell of mesh.children){
        const x=m.e+m.a*cell.x.baseVal.value,y=m.f+m.d*cell.y.baseVal.value;
        error=Math.min(error,Math.hypot(x-box.left-box.width/2,y-box.top-box.height/2));
      }
      requestAnimationFrame(()=>{
        main.style.marginRight=original;
        requestAnimationFrame(()=>resolve(error));
      });
    });
    observer.observe(main);
    requestAnimationFrame(()=>{main.style.marginRight='42px'});
  }));
  assert(offset<=.5,'Décalage de la plaque avant peinture de '+offset+' px');
}

// Seules les réponses de la démo en mémoire changent. Les noms simulés
// respectent le format versionné des deux ressources publiées par Rust.
async function appearance(browser) {
  const errors=[],missing=[];
  const {page,context}=await localPage(browser,demo,'desktop',errors,()=>{});
  const icon='custom-0011223344556677.svg',background='background-0123456789abcdef.png';
  const brandName='logo-0123456789abcdef.png';
  const brandURL=origin+'/modules/clock/'+brandName;
  const logoURL=origin+'/modules/github/'+icon,photoURL=origin+'/modules/clock/'+background;
  const builtin=origin+'/modules/github/'+JSON.parse(read('modules/github/module.json')).icon;
  const logo=page.locator('nav [data-key=github] img');
  const layer=page.locator('#portal-backdrop');
  const plate=layer.locator('svg');
  const photo=layer.locator('img');
  let body,absent=false;
  async function visit(mode,material,customIcon,wallpaper,preview=false,brand='next') {
    body=[header,...catalog.map(line=>{
      const [id,encoded]=line.split(' ');
      if(id!=='clock' && id!=='github') return line;
      const spec=JSON.parse(Buffer.from(encoded,'base64'));
      if(id==='clock') {
        if(!preview) delete spec.interface.apercu_matieres;
        spec.interface.apparence.animation_fond=mode;
        spec.interface.apparence.matiere_fond=material;
        spec.background=wallpaper;
        spec.brand=brand;
      } else spec.customIcon=customIcon;
      return id+' '+Buffer.from(JSON.stringify(spec)).toString('base64');
    })].join('\n')+'\n';
    await page.goto(origin+'/');
    await page.locator('nav.ready').waitFor();
    const variant=brand==='next'?'maison':brand===brandName&&!absent?'perso':'neutre';
    await page.locator('#signature[data-placed][data-style='+variant+']').waitFor();
    if(variant!=='maison')await badge();
  }
  const motion=async (names,state='running')=>{
    const active=await layer.evaluate(n=>{
      const all=n.getAnimations({subtree:true});
      const waves=all.filter(a=>a.effect.target?.classList.contains('opening-wave'));
      if(waves.length>1 || waves.some(a=>a.effect.getTiming().duration!==1040 ||
         a.effect.getTiming().iterations!==1)) throw Error('Onde d’accueil multiple ou persistante');
      return all.filter(a=>!waves.includes(a)).map(a=>a.animationName+' '+a.playState).sort();
    });
    assert.deepEqual(active,names.map(name=>name+' '+state));
  };
  const sweep=['portal-east','portal-south'];
  const badge=async state=>{
    const active=await page.locator('#signature').evaluate(el=>
      el.getAnimations({subtree:true}).map(a=>a.playState));
    assert.deepEqual(active,state?Array(4).fill(state):[],'Vol de la petite abeille');
  };
  const modes={pulse:['portal-pulse'],balayage:sweep,balayage_libre:sweep,fixe:[]};
  const native=async (mode,material)=>{
    assert.equal(await layer.getAttribute('data-mode'),mode);
    assert.equal(await layer.getAttribute('data-material'),material);
    assert(await plate.isVisible());
    assert.equal(await photo.count(),0);
    await motion(modes[mode]);
  };
  const picture=async (image,url)=>{
    await image.waitFor();
    assert.equal(await image.evaluate(n=>n.complete && n.naturalWidth>0 && n.currentSrc),url);
  };
  try {
    await page.route(origin+'/portal/modules.txt',r=>r.fulfill({body,contentType:'text/plain'}));
    const assets=new Map([
      [logoURL,{contentType:'image/svg+xml',body:'<svg xmlns="http://www.w3.org/2000/svg" width="7" height="7"><rect width="7" height="7" fill="#fd0"/></svg>'}],
      [photoURL,{contentType:'image/png',body:Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAYAAAD0In+KAAAAEUlEQVR4AWOUU9L8z8PNygAACDwBhgF9YwoAAAAASUVORK5CYII=','base64')}]
    ]);
    assets.set(brandURL,assets.get(photoURL));
    for(const [url,response] of assets) await page.route(url,r=>{
      if(!absent) return r.fulfill(response);
      missing.push(url);
      return r.fulfill({status:404,body:''});
    });
    async function fragment(hash) {
      await page.evaluate(hash=>new Promise(resolve=>{
        window.addEventListener('hashchange',()=>resolve(),{once:true});
        location.hash=hash;
      }),hash);
      await page.evaluate(async()=>{await (await import('/portal/backdrop.js')).backdropReady});
    }
    await visit('fixe','plastique',null,null,false,'https://fixture.invalid/'+brandName);
    assert.equal(await page.locator('#image-locale').getAttribute('href'),null);
    await visit('fixe','plastique',null,null,false,brandName);
    assert.equal(await page.locator('#image-locale').getAttribute('href'),'/modules/clock/'+brandName);
    assert.equal(await page.evaluate(signature),'ok');
    await visit('fixe');
    await native('fixe','plastique');
    const surface=layer.locator('canvas[data-renderer=texture2d]:not([hidden])');
    await surface.waitFor();
    assert.equal(await layer.locator('canvas').count(),1);
    // Attendre la fin de l'entrée avant de compter les dessins à géométrie fixe.
    await page.evaluate(async()=>{
      await Promise.allSettled(document.querySelector('nav').getAnimations()
        .filter(a=>Number.isFinite(a.effect.getComputedTiming().endTime)).map(a=>a.finished));
    });
    const idle=await surface.evaluate(async canvas=>{
      const view=canvas.getContext('2d'),draw=view.drawImage;
      let calls=0;
      view.drawImage=function(...args){calls++;return draw.apply(this,args)};
      try {await new Promise(r=>setTimeout(r,200));return calls}
      finally {delete view.drawImage}
    });
    assert.equal(idle,0,'Le mode Fixe reste au repos sans survol');
    await page.emulateMedia({reducedMotion:'reduce'});
    await layer.locator('canvas[data-renderer=canvas]:not([hidden])').waitFor();
    await badge();
    await page.emulateMedia({reducedMotion:'no-preference'});
    await surface.waitFor();
    assert.equal(await layer.locator('canvas').count(),1);
    await badge('running');
    await page.evaluate(signatureMotion);
    const inks=await page.locator('#proprietaire').evaluate(group=>[
      getComputedStyle(group.querySelector('[paint-order]')).fill,
      getComputedStyle(group.querySelector('use[stroke="url(#or-metal)"]')).display!=='none',
      getComputedStyle(group.querySelector('rect')).fill
    ]);
    assert.deepEqual(inks,['rgb(255, 248, 219)',true,'rgb(8, 10, 15)']);
    await fragment('metal_brosse/balayage');
    await native('fixe','plastique');
    await fragment('carbone/balayage_libre');
    await native('fixe','plastique');
    await fragment('');
    await visit('pulse','plastique',undefined,undefined,true);
    await fragment('metal_texture');
    await native('pulse','metal_texture');
    await fragment('metal_brosse/balayage');
    await native('balayage','metal_brosse');
    await stableMaterial(page);
    await fragment('plastique');
    await native('pulse','plastique');
    await stableMaterial(page);
    await fragment('carbone');
    await native('pulse','carbone');
    await fragment('carbone/balayage_libre');
    await native('balayage_libre','carbone');
    const axes=await layer.evaluate(n=>n.getAnimations({subtree:true}).map(a=>{
      const {duration,direction,iterations}=a.effect.getTiming();
      return {duration,direction,continuous:iterations===Infinity};
    }));
    assert(axes.every(a=>a.continuous && a.direction==='alternate' && a.duration>0));
    assert.notEqual(axes[0].duration,axes[1].duration,'Le balayage libre varie sa trajectoire');
    await page.evaluate(()=>{document.documentElement.dataset.motion='off'});
    await motion([]);
    await badge();
    await page.evaluate(()=>{delete document.documentElement.dataset.motion});
    await native('balayage_libre','carbone');
    await fragment('inconnu');
    await native('pulse','plastique');
    await fragment('');
    // Circuit ajoute son propre SVG devant la plaque. Après enregistrement,
    // l’échantillon doit appartenir à la plaque et survivre au retrait des pistes.
    await visit('circuit','plastique');
    await layer.locator('#pistes').waitFor({state:'attached'});
    await contentResize(page);
    for(const animation_fond of ['circuit','pulse']) {
      const current=await page.evaluate(async animation_fond=>{
        const backdrop=await import('/portal/backdrop.js');
        dispatchEvent(new CustomEvent('portal-appearance',{
          detail:{animation_fond,matiere_fond:'metal_texture'}
        }));
        const sample=document.querySelector('#plate-sample');
        if(!sample || sample.ownerSVGElement!==document.querySelector('#plate-cell').ownerSVGElement)
          throw Error('La matière ne suit pas la plaque');
        await backdrop.backdropReady;
        return document.querySelector('#portal-backdrop').dataset.material;
      },animation_fond);
      assert.equal(current,'metal_texture');
    }
    await visit('pulse','metal_brosse',icon,background,true);
    await fragment('metal_texture/balayage');
    await picture(photo,photoURL);
    assert.equal(await page.evaluate(signature),'ok','Signature sur le fond personnel');
    await motion([]);
    await badge('running');
    await fragment('carbone/balayage_libre');
    await picture(photo,photoURL);
    await motion([]);
    await fragment('');
    await visit('balayage','https://fixture.invalid/matiere');
    await native('balayage','plastique');
    await visit('inconnu','inconnue','https://fixture.invalid/'+icon,'//fixture.invalid/'+background);
    await native('pulse','plastique');
    await picture(logo,builtin);
    assert.deepEqual(errors,[]);
    for(const material of ['plastique','metal_brosse','metal_texture','carbone']) {
      for(const [mode,names] of Object.entries(modes)) {
        await visit(mode,material);
        await native(mode,material);
        if(names.length) {
          await page.evaluate(()=>{
            Object.defineProperty(document,'hidden',{value:true,configurable:true});
            document.dispatchEvent(new Event('visibilitychange'));
          });
          await motion(names,'paused');
          await badge('paused');
          await Promise.all([page.waitForResponse(origin+'/portal/modules.txt'),page.evaluate(()=>{
            delete document.hidden;
            document.dispatchEvent(new Event('visibilitychange'));
          })]);
          await motion(names);
          await page.emulateMedia({reducedMotion:'reduce'});
          await motion([]);
          await badge();
          await page.emulateMedia({reducedMotion:'no-preference'});
          await motion(names);
          await badge('running');
        }
        await visit(mode,material,icon,background);
        await picture(logo,logoURL);
        await picture(photo,photoURL);
        assert.equal(await layer.getAttribute('data-mode'),'image');
        assert.equal(await plate.count(),1);
        assert(await plate.isHidden());
        await motion([]);
      }
    }
    assert.deepEqual(errors,[]);
    absent=true;
    const rejected=page.waitForResponse(r=>r.url()===brandURL&&r.status()===404);
    await visit('balayage','metal_texture',icon,background,false,brandName);
    await rejected;
    await page.locator('#signature[data-style=neutre]').waitFor();
    await picture(logo,builtin);
    await photo.waitFor({state:'detached'});
    await native('balayage','metal_texture');
    assert.deepEqual(missing.sort(),[...assets.keys()].sort());
    // Les moteurs peuvent signaler les trois 404 simulées dans la console.
    assert(errors.length<=missing.length && errors.every(e=>/^error Failed to load resource:.*404/.test(e)),
      'Erreur en dehors des trois images manquantes');
  } finally {await context.close()}
}

(async()=>{
  for(const engine of ['chromium','webkit']) {
    const browser=await playwright[engine].launch();
    try {
      if(reflection) {
        try { await exercise(browser,1344,756) }
        catch(error) { console.error(engine,error);process.exitCode=1 }
        continue;
      }
      await roundLogos(browser);
      for(const viewport of ['desktop','portrait']) for(const absent of [false,true]) {
        console.log(engine,viewport,'· premier relevé',absent?'indisponible':'retardé');
        await startup(browser,viewport,absent);
      }
      console.log(engine,'· mouvements et images personnelles');
      await appearance(browser);
      for(const [width,height] of [[1344,756],[1440,900],[820,1180],[1180,820],[390,844],[320,568],[844,390]]) {
        console.log(engine,width+'×'+height,'· 37 alvéoles et BookOrbit');
        await exercise(browser,width,height);
      }
    } finally {await browser.close()}
  }
})().catch(error=>{console.error(error);process.exitCode=1});
