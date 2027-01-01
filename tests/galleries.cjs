'use strict';
// node tests/galleries.cjs DEMO DOSSIER_NEUF [--public]
const assert=require('node:assert/strict');
const fs=require('node:fs');
const path=require('node:path');
const {createHash}=require('node:crypto');
const {prepare,localPage,origin,viewports,readCatalog,gridService}=require('./measure.cjs');

const demo=prepare(process.argv[2],process.argv[3]);
const read=file=>JSON.parse(fs.readFileSync(demo.resolve(origin+'/'+file),'utf8'));
const revision=value=>createHash('sha256').update(JSON.stringify(value)).digest('hex').slice(0,20);
const books=['BD','Comics','Livres','Manga'];
const groups={radarr:['Films'],sonarr:['Séries'],deemix:['Albums'],bookorbit:books};
const names=Object.values(groups).flat();
const native=read('nouveautes.json');
const managed=process.argv[4]==='--public';
assert(process.argv.length===4 || (managed && process.argv.length===5));
if(managed) {
  const index=read('cadrans.json');
  assert.match(index.catalogScopes.additions,/^[0-9a-f]{16}$/);
  assert.equal(index.status.bookorbit.state,'fresh');
  assert(!Object.hasOwn(index,'incidents'));
}
assert.deepEqual(Object.keys(native).sort(),[...names].sort());
for(const name of names) {
  assert.deepEqual(native[name].map(e=>e.title),[0,1,2,3].map(i=>'Horizon '+i));
  assert.equal(new Set(native[name].map(e=>e.ref)).size,4);
  for(const entry of native[name]) {
    assert.match(entry.ref,/^[0-9a-f]{20}$/);
    assert(entry.cover?.length>0,'Illustration de démonstration absente · '+name);
  }
}

async function scene(browser,engine,viewport,run) {
  const errors=[];
  let fixture=demo,catalog;
  const file=origin+'/portal/modules.txt';
  if(run===withoutAdditions) {
    // Les positions et les rangs de décor suivent le même catalogue que la page.
    catalog=fs.readFileSync(demo.resolve(file),'utf8').split('\n')
      .filter(line=>!['additions',...Object.keys(groups)].includes(line.split(' ')[0])).join('\n');
    fixture={...demo,grid:gridService(readCatalog(catalog))};
  }
  const {page,context}=await localPage(browser,fixture,viewport,errors,()=>{});
  const resources=[];
  page.on('request',request=>{
    const file=new URL(request.url()).pathname;
    if(file.startsWith('/portal/carousel.') || file.startsWith('/modules/additions/')) resources.push(file);
  });
  const q=s=>page.locator(s);
  const card=name=>q('dialog article[aria-label="'+name+'"]');
  const index=read('cadrans.json');
  // Les simulations de changement de droits ont besoin du protocole
  // public initial, puis fournissent leurs propres versions successives.
  // Le jeu historique n’a ni ce jeton ni le statut. Le second passage,
  // obligatoire, exige les deux champs du collecteur sans adaptation.
  if(!managed && Array.isArray(index.catalogScopes.additions) &&
    [permissions,interrupted,configuredSubset,openingBudget].includes(run)) {
    assert.equal(index.status,undefined);
    index.catalogScopes.additions=revision(index.catalogScopes.additions).slice(0,16);
    index.status={bookorbit:{state:'fresh',attempt:index.timestamp,lastSuccess:index.timestamp}};
  }
  const items=structuredClone(native);
  const streams=read('details-plex.json');
  const refresh=async()=>{
    index.versions.additions=revision(items);
    index.versions.plex=revision(streams);
    await Promise.all([page.waitForResponse(origin+'/cadrans.json'),
      page.evaluate(()=>document.dispatchEvent(new Event('visibilitychange')))]);
  };
  const open=async id=>{
    await q('nav.ready [data-key='+id+']').click();
    await q(id==='plex'?'.player':'dialog .slide').first().waitFor();
    await q('dialog').evaluate(n=>Promise.allSettled(n.getAnimations().map(a=>a.finished)));
  };
  const close=async()=>{
    await page.keyboard.press('Escape');
    await q('dialog[open]').waitFor({state:'hidden'});
    assert.equal(await q('dialog .slide').count(),0);
  };
  const snap=async label=>{
    await q('dialog').evaluate(n=>Promise.allSettled(n.getAnimations({subtree:true})
      .filter(a=>a.effect.getComputedTiming().endTime<1000).map(a=>a.finished)));
    await page.screenshot({path:path.join(demo.destination,[engine,viewport,label].join('-')+'.png')});
  };
  try {
    if(run===withoutAdditions) await page.route(file,r=>r.fulfill({body:catalog,contentType:'text/plain'}));
    await page.route(origin+'/cadrans.json',r=>r.fulfill({json:index,headers:{Date:new Date(index.timestamp*1000).toUTCString()}}));
    await page.route(origin+'/nouveautes.json?*',r=>r.fulfill({json:items}));
    await page.route(origin+'/details-plex.json?*',r=>r.fulfill({json:streams}));
    await page.goto(origin+'/');
    await q('nav.ready').waitFor();
    await run({page,context,engine,viewport,q,card,index,items,streams,refresh,open,close,snap,resources,grid:fixture.grid});
    assert.deepEqual(errors,[]);
  } finally {await context.close()}
}

async function withoutAdditions({page,q,resources,grid}) {
  assert.equal(await q('nav [data-key=clock]').count(),1);
  for(const id of Object.keys(groups)) assert.equal(await q('nav [data-key='+id+']').count(),0);
  const slots=q('nav.ready > div:not([hidden]) > [data-position]');
  assert.deepEqual(await slots.evaluateAll(nodes=>nodes.map(n=>n.dataset.key??null)),grid.positions);
  const images=[...grid.files.keys()].filter(name=>name.startsWith('/decors/'));
  await page.waitForFunction(expected=>{
    const art=[...document.querySelectorAll('nav .hex-decor img')];
    return art.length===expected.length && art.every((img,i)=>img.getAttribute('src')===expected[i] &&
      img.complete && !img.hidden && img.naturalWidth>0);
  },images);
  assert.deepEqual(resources,[],'Aucun carrousel sans module utilisateur');
}

async function singleView(c,name,entry=native[name][0]) {
  const layout=await c.evaluate(node=>{
    const panel=node.closest('dialog').getBoundingClientRect();
    const rect=selector=>node.querySelector(selector).getBoundingClientRect();
    const art=rect('.shell'),title=rect('.slide strong'),stamp=rect('.slide time'),controls=rect('footer');
    const center=r=>r.left+r.width/2;
    const stacked=innerWidth<=560;
    return {
      width:panel.width,height:panel.height,
      expectedWidth:Math.min(590,innerWidth-36),expectedHeight:Math.min(stacked?596:640,innerHeight*.92),
      flat:getComputedStyle(node).borderTopWidth==='0px' && !node.querySelector('details'),
      placement:stacked ? art.bottom<title.top && Math.abs(center(title)-center(panel))<1 :
        art.right<title.left && art.top<title.top && art.bottom>stamp.bottom,
      controls:Math.abs(center(controls)-center(panel))<1 && controls.top>Math.max(art.bottom,stamp.bottom)
    };
  });
  assert(Math.abs(layout.width-layout.expectedWidth)<1 && Math.abs(layout.height-layout.expectedHeight)<1 &&
    layout.flat && layout.placement && layout.controls,name+' · composition '+JSON.stringify(layout));
  assert.equal(await c.locator('h3 small').textContent(),'4 ajouts aujourd’hui');
  const kind={Films:'Film',Séries:'Série',Albums:'Album'}[name];
  assert.equal(await c.locator('.slide .kind').textContent(),[kind,entry.year].filter(Boolean).join(' · '));
  if(entry.subtitle===kind) assert.equal(await c.locator('.slide p').count(),1,'Type en double');
}

async function geometry(q,desktop,expected) {
  const visible=q('dialog article:visible');
  assert.equal(await visible.count(),desktop?expected.length:1);
  const layout=await visible.evaluateAll(nodes=>nodes.map(node=>{
    const r=node.getBoundingClientRect();
    const section=node.closest('section');
    const all=[...node.querySelectorAll('button,.poster,.cover,.slide strong,.slide time,h3,h3 small,:scope > div:first-child > span')];
    return {x:r.x,y:r.y,fit:section.scrollWidth<=section.clientWidth+1 && section.scrollHeight<=section.clientHeight+1,
      inside:all.every(n=>{
        const b=n.getBoundingClientRect();
        return b.width>=1 && b.height>=1 && b.top>=r.top-1 && b.left>=r.left-1 &&
          b.bottom<=r.bottom+1 && b.right<=r.right+1 && b.bottom<=innerHeight+1;
      }),
      hits:all.filter(n=>n.matches('button')).every(n=>{
        const b=n.getBoundingClientRect();
        return n.contains(document.elementFromPoint(b.x+b.width/2,b.y+b.height/2));
      })};
  }));
  for(const box of layout) assert(box.fit && box.inside && box.hits,JSON.stringify(box));
  if(layout.length===4) {
    const [a,b,c,d]=layout;
    assert(a.x<b.x && a.y<c.y && a.x===c.x && b.x===d.x && a.y===b.y && c.y===d.y,'Disposition 2 × 2');
  }
}

// Dimensions en pixels CSS avant changement des coques, du dialogue à la carte.
// Les lignes correspondent aux galeries simples puis à BookOrbit.
const frames={
  desktop:[[590,640,532,490,532,490],[836,792,778,642,383,315]],
  portrait:[[354,596,320,476,320,476],[354,739,320,619,320,565]],
  compact:[[284,523,258,427,258,427],[284,420,258,324,258,270]],
  landscape:[[590,359,564,263,564,263],[620,300,594,206,594,161]]
};

async function material(c,name,viewport) {
  const metrics=await c.evaluate(node=>{
    const front=node.querySelector('canvas.cover');
    const model=node.querySelector('.support');
    const shell=model.querySelector('.shell');
    const image=getComputedStyle(shell,'::before');
    const face=front.getBoundingClientRect();
    const layers=document.elementsFromPoint(face.x+face.width/2,face.y+face.height/2);
    const skew=new DOMMatrixReadOnly(getComputedStyle(front).transform);
    const spine=node.querySelector('.manga-spine');
    const disc=node.querySelector('.disc');
    const poster=node.querySelector('.poster').getBoundingClientRect();
    const r=disc?.getBoundingClientRect();
    const gloss=disc && getComputedStyle(disc);
    const inset=gloss?.clipPath.match(/^inset\(0px 0px 0px ([\d.]+)%\)$/);
    return {
      format:node.dataset.support,
      frame:[node.closest('dialog'),node.closest('.galleries'),node].flatMap(el=>{
        const {width,height}=el.getBoundingClientRect();
        return [width,height];
      }),
      shared:front.matches('.poster.disc-case > .support > .shell + canvas.cover'),
      caseImage:image.backgroundImage,
      projected:layers.indexOf(front)>=0 && layers.indexOf(shell)>layers.indexOf(front) &&
        Number(getComputedStyle(shell).opacity)>0 && image.backgroundSize==='100% 100%' &&
        image.content!=='none' && image.display!=='none' && image.visibility==='visible' && Number(image.opacity)>0 &&
        parseFloat(image.width)>=face.width-1 && parseFloat(image.height)>=face.height-1,
      skew:skew.a===1 && skew.c===0 && skew.d===1 ? skew.b : 0,
      tilt:getComputedStyle(model).transform,
      reflection:getComputedStyle(model,'::after').backgroundImage,
      shadow:getComputedStyle(model).filter,
      fit:getComputedStyle(front).objectFit,
      ratio:front.width/front.height,
      rendered:front.clientWidth/front.clientHeight,
      spine:spine && spine.width>0 && spine.clientWidth>0,
      disc:disc && r.x+r.width/2>face.right && r.right<=poster.right+1 &&
        Math.abs(r.width-r.height)<1 && gloss.borderTopLeftRadius==='50%' &&
        gloss.backgroundImage.includes('conic-gradient') &&
        /radial-gradient\([^)]*(transparent|rgba\([^)]*,\s*0\))/.test(gloss.maskImage) &&
        inset && Number(inset[1])>0 && Number(inset[1])<50 && r.left+r.width*Number(inset[1])/100>=face.right-1
    };
  });
  const expected=frames[viewport][books.includes(name)?1:0];
  assert(metrics.frame.every((v,i)=>Math.abs(v-expected[i])<1),name+' · cadre '+JSON.stringify(metrics.frame));
  assert.equal(metrics.format,['bluray','box','album','bd','comics','book','manga'][names.indexOf(name)]);
  const kind={Films:'bluray',Séries:'dvd',Albums:'cd',Livres:'livre'}[name];
  assert.equal(metrics.shared,!!kind,name+' · structure du support');
  if(kind) {
    const asset='/portal/boitier-'+kind+'.webp';
    assert.equal(metrics.caseImage.match(/^url\(["']?(.*?)["']?\)$/)?.[1],origin+asset,'Boîtier non distribué pour '+name);
    assert.ok(metrics.projected,name+' · projection du boîtier sous la jaquette');
    assert.ok(name==='Livres'?metrics.skew>0:metrics.skew<0,name+' · inclinaison de la face');
    assert(await c.evaluate(async(_,src)=>{
      const test=new Image();test.src=src;
      await test.decode();
      return test.naturalWidth>=512 && test.naturalHeight>=512;
    },asset),'Rendu en haute définition');
  } else assert.ok(!metrics.caseImage.includes('boitier-'));
  assert.notEqual(metrics.tilt,'none');
  assert.match(metrics.reflection,/gradient/);
  assert.match(metrics.shadow,/drop-shadow/);
  assert.equal(metrics.fit,'contain');
  assert(Math.abs(metrics.ratio-metrics.rendered)<.025,name+' · proportions '+JSON.stringify(metrics));
  if(name==='Manga') assert(metrics.spine);
  if(name==='Albums') assert(metrics.disc,'CD rond et reflet irisé réservé à la zone visible hors du noyau');
}

const play=c=>c.locator('footer button').nth(1);
const next=c=>c.locator('footer button').last();
const title=c=>c.locator('.slide strong').innerText();
const waitCount=(c,count)=>c.getByText(count,{exact:true}).waitFor();
function insert(items,name,title) {
  const row=items[name][0];
  items[name].unshift({...row,ref:revision([title,name]),stamp:row.stamp+1,title});
}

async function selection({q,card,items,open,close,refresh,snap,resources,viewport}) {
  for(const [id,names] of Object.entries(groups)) {
    await open(id);
    assert.deepEqual(await q('dialog article').evaluateAll(nodes=>nodes.map(n=>n.getAttribute('aria-label'))),names);
    for(const name of names) {
      const c=card(name);
      await c.locator('canvas.cover:not([hidden])').waitFor();
      await material(c,name,viewport);
      if(names.length===1) await singleView(c,name);
      assert.equal(await title(c),'Horizon 0');
    }
    await geometry(q,true,names);
    await snap(id);
    for(const name of names) {
      const c=card(name);
      await next(c).click();
      await next(c).click();
      assert.equal(await title(c),'Horizon 2','Deux avances · '+name);
      insert(items,name,'Première nouveauté');
    }
    await refresh();
    for(const name of names) {
      const c=card(name);
      await c.getByText('/ 5').waitFor();
      assert.equal(await title(c),'Horizon 2','Actualisation sans pause · '+name);
      await waitCount(c,'4 / 5');
      assert.match(await play(c).getAttribute('aria-label'),/^Pause/);
      await play(c).click();
      insert(items,name,'Deuxième nouveauté');
    }
    await refresh();
    for(const name of names) {
      const c=card(name);
      await waitCount(c,'5 / 6');
      assert.equal(await title(c),'Horizon 2');
      await next(c).click();
      await next(c).press('ArrowLeft');
      assert.equal(await title(c),'Horizon 2');
      assert.match(await play(c).getAttribute('aria-label'),/^Reprendre/);
      items[name][4].title='Titre renommé';
    }
    const focused=await next(card(names.at(-1))).elementHandle();
    await refresh();
    for(const name of names) {
      await card(name).getByText('Titre renommé',{exact:true}).waitFor();
      assert.match(await play(card(name)).getAttribute('aria-label'),/^Reprendre/);
    }
    assert(await focused.evaluate(node=>node===document.activeElement));
    await close();
    await open(id);
    for(const name of names) {
      assert.equal(await title(card(name)),'Deuxième nouveauté');
      assert.match(await play(card(name)).getAttribute('aria-label'),/^Pause/);
    }
    await close();
  }
  assert.deepEqual(resources.sort(),['/modules/additions/widget.js','/portal/carousel.css','/portal/carousel.js'],
    'Un seul composant partagé et une seule feuille, sans ancien chemin');
}

async function inventory({q,open,close,snap,viewport,page,card}) {
  await page.emulateMedia({reducedMotion:'reduce'});
  for(const [id,names] of Object.entries(groups)) {
    await open(id);
    if(id==='bookorbit') assert.deepEqual(await q('.gallery-picker:visible button').allTextContents(),books);
    for(const name of names) {
      if(id==='bookorbit') await q('.gallery-picker button').filter({hasText:name}).click();
      const c=card(name);
      await c.locator('canvas.cover:not([hidden])').waitFor();
      await material(c,name,viewport);
      if(names.length===1) await singleView(c,name);
      await geometry(q,false,names);
      assert.equal(await c.evaluate(n=>n.getAnimations({subtree:true}).length),0);
      assert(await play(c).isDisabled(),'Mouvement réduit · '+name);
      const rect=await c.locator('.poster').boundingBox();
      await c.locator('.poster').click();
      assert.deepEqual(await c.locator('.poster').boundingBox(),rect);
      assert.equal(await title(c),'Horizon 0');
      await snap(name);
    }
    await close();
  }
}

async function status({page}) {
  assert.deepEqual(await page.evaluate(async books=>{
    const {cards}=await import('/modules/additions/widget.js');
    const gallery=cards(...books);
    const fresh={at:4000},expired={at:100,expired:true};
    const sample=(galleryStatus,limitedGroups)=>gallery.sample({consultedAt:4002,galleryStatus,additions:{limitedGroups}});
    const freshAll=Object.fromEntries(books.map(name=>[name,fresh]));
    return [sample({...freshAll,Comics:expired}).partial,
      sample({BD:fresh}).partial,sample(freshAll,['Livres']).partial,
      !!sample(freshAll,['Albums']).partial,sample({Livres:expired}).expired];
  },books),[true,true,true,false,true]);
}

async function sizes({page,q,items,index,open,close,refresh,snap}) {
  await page.emulateMedia({reducedMotion:'reduce'});
  for(const name of books) {
    Object.assign(items[name][0],{title:'La traversée des hautes terres '.repeat(5),
      subtitle:'Les trois itinéraires et le retour · Tome 1',pages:1342,year:2026});
    index.additions.counts[name]=12654;
  }
  index.additions.limitedGroups=books;
  await refresh();
  await open('bookorbit');
  for(const size of ['S','M','L','XL']) {
    await q('dialog').evaluate((n,s)=>n.dataset.size=s,size);
    await q('article:visible canvas.cover:not([hidden])').first().waitFor();
    await geometry(q,true,books);
    await snap('taille-'+size);
  }
  const label=q('.slide strong').first();
  assert(await label.evaluate(n=>n.scrollWidth>n.clientWidth &&
    n.dispatchEvent(new WheelEvent('wheel',{deltaX:56,bubbles:true,cancelable:true}))));
  await close();
}

async function rotation({page,open,close,card,q}) {
  const jump=()=>page.clock.fastForward(11000);
  for(const [id,names] of Object.entries(groups)) {
    await open(id);
    await page.mouse.move(1,1);
    const first=card(names[0]);
    await first.hover();
    await jump();
    assert.equal(await title(first),'Horizon 0','Survol · '+id);
    for(const name of names.slice(1)) assert.equal(await title(card(name)),'Horizon 1','Rotation indépendante · '+name);
    await page.mouse.move(1,1);
    await jump();
    assert.equal(await title(first),'Horizon 1','Rotation · '+id);
    const finger={pointerId:1,isPrimary:true,pointerType:'touch',button:0};
    await next(first).dispatchEvent('pointerdown',finger);
    await jump();
    assert.equal(await title(first),'Horizon 1','Appui en cours · '+id);
    await next(first).dispatchEvent('pointercancel',finger);
    await play(first).click();
    await page.mouse.move(1,1);
    await jump();
    assert.equal(await title(first),'Horizon 1','Pause · '+id);
    await play(first).click();
    await page.mouse.move(1,1);
    await jump();
    assert.equal(await title(first),'Horizon 2','Reprise · '+id);
    await page.evaluate(()=>{
      Object.defineProperty(document,'hidden',{value:true,configurable:true});
      document.dispatchEvent(new Event('visibilitychange'));
    });
    await jump();
    assert.equal(await title(first),'Horizon 2','Page masquée · '+id);
    await page.evaluate(()=>{
      delete document.hidden;
      document.dispatchEvent(new Event('visibilitychange'));
    });
    await page.emulateMedia({reducedMotion:'reduce'});
    // Le retour de l’émulation WebKit peut précéder l’événement du média.
    // Exiger le changement effectif avant d’avancer l’horloge de 11 s.
    await page.waitForFunction(()=>matchMedia('(prefers-reduced-motion: reduce)').matches &&
      !!document.querySelector('dialog article footer button:disabled'),null,{timeout:1500});
    assert(await play(first).isDisabled(),'Mouvement réduit pris en compte · '+id);
    assert.equal(await title(first),'Horizon 2','Changement de préférence · '+id);
    await jump();
    assert.equal(await title(first),'Horizon 2','Animation désactivée · '+id);
    await page.emulateMedia({reducedMotion:'no-preference'});
    await page.waitForFunction(()=>matchMedia('(prefers-reduced-motion: no-preference)').matches &&
      !document.querySelector('dialog article footer button:disabled'),null,{timeout:1500});
    assert(await play(first).isEnabled(),'Animation à nouveau disponible · '+id);
    await close();
  }
  await q('html').evaluate(n=>n.dataset.motion='off');
  await open('radarr');
  await page.mouse.move(1,1);
  await jump();
  assert.equal(await title(card('Films')),'Horizon 0','Personnalisation sans animation');
  await close();
}

// Le navigateur tactile de WebKit expose le toucher ponctuel. Les séquences
// multipoints y sont rejouées avec des événements PointerEvent. Chromium
// reçoit également les appuis et déplacements réels du périphérique émulé.
async function touches({context,page,engine}) {
  const cdp=engine==='chromium'?await context.newCDPSession(page):null;
  const kind={start:'touchStart',move:'touchMove',end:'touchEnd',cancel:'touchCancel'};
  const send=async (type,...points)=>{
    if(cdp) return cdp.send('Input.dispatchTouchEvent',{type:kind[type],touchPoints:points});
    await page.evaluate(({type,points})=>{
      const event={start:'pointerdown',move:'pointermove',end:'pointerup',cancel:'pointercancel'}[type];
      if(!points.length) points=window.contacts;
      const previous=window.contacts||[];
      for(const {x,y,id} of points) {
        if(type==='start' && previous.some(p=>p.id===id)) continue;
        // À la rotation, l’ancienne coordonnée peut sortir de la fenêtre.
        const target=document.elementFromPoint(x,y) || (type==='end' && document);
        target.dispatchEvent(new PointerEvent(event,{
          bubbles:true,cancelable:true,pointerType:'touch',pointerId:id,isPrimary:id===1,
          clientX:x,clientY:y,buttons:type==='start'||type==='move'?1:0
        }));
      }
      window.contacts=['start','move'].includes(type)?points:[];
    },{type,points});
  };
  return async (where,action,across)=>{
    const rect=await where.boundingBox();
    const x=rect.x+rect.width*.77, y=rect.y+rect.height*.44;
    await send('start',{x,y,id:1});
    await send('move',{x:x-54,y,id:1});
    await page.evaluate(()=>new Promise(resolve=>requestAnimationFrame(resolve)));
    if(across) {
      const other=await across.boundingBox();
      await send('move',{x:x-89,y:other.y+other.height/2,id:1});
    }
    if(action==='pinch') {
      await send('start',{x:x-54,y,id:1},{x,y,id:2});
      await send('move',{x:x-74,y,id:1},{x:x+12,y,id:2});
    } else if(typeof action==='function') await action();
    await send(action==='cancel'?'cancel':'end');
  };
}

async function gestures(scene) {
  const {q,card,open,close,page,items,refresh}=scene;
  const swipe=await touches(scene);
  Object.assign(items.Films[0],{title:'Horizon',subtitle:'Le Lac',year:2026});
  await refresh();
  await open('radarr');
  const film=card('Films');
  await film.locator('canvas.cover:not([hidden])').waitFor();
  await singleView(film,'Films',items.Films[0]);
  assert.equal(await film.locator('.slide p').first().textContent(),'Le Lac');
  await play(film).click();
  await swipe(film.locator('.poster'));
  assert.equal(await title(film),'Horizon 1');
  await film.locator('footer button').first().click();
  assert.equal(await title(film),'Horizon');
  assert.match(await play(film).getAttribute('aria-label'),/^Reprendre/);
  await close();

  const c=card('BD');
  const cover=c.locator('.poster');
  const tabs=q('.gallery-picker');
  const selected=()=>tabs.locator('[aria-selected=true]').innerText();
  await open('bookorbit');
  await tabs.waitFor();
  await play(c).click();
  const start=(await cover.boundingBox()).x;
  await swipe(cover,async()=>{
    assert((await cover.boundingBox()).x<start-20,'Suivi du doigt sur la couverture');
  },tabs);
  assert.equal(await selected(),'BD');
  assert.equal(await title(c),'Horizon 1');
  await swipe(cover,async()=>{
    insert(items,'BD','Avant');
    await refresh();
    await waitCount(c,'3 / 5');
    assert((await cover.boundingBox()).x<start-20,'Suivi maintenu pendant le relevé');
  });
  assert.equal(await title(c),'Horizon 2');
  await swipe(cover,'cancel');
  assert.equal(await title(c),'Horizon 2');
  await swipe(tabs,async()=>{
    assert((await c.boundingBox()).x<start-20,'Suivi de la catégorie');
  },cover);
  assert.equal(await selected(),'Comics');
  await card('Comics').getByText('Horizon 0',{exact:true}).waitFor();
  await next(card('Comics')).click();
  await tabs.locator('button').nth(1).press('ArrowRight');
  assert.equal(await selected(),'Livres');
  await tabs.locator('button').nth(2).press('End');
  assert.equal(await selected(),'Manga');
  await tabs.locator('button').last().press('Home');
  assert.equal(await selected(),'BD');
  assert.equal(await title(c),'Horizon 2');
  assert.match(await play(c).getAttribute('aria-label'),/^Reprendre/);
  const wheel=(node,properties)=>node.evaluate((n,p)=>n.dispatchEvent(new WheelEvent('wheel',{...p,cancelable:true,bubbles:true})),properties);
  assert(await wheel(cover,{deltaX:56,ctrlKey:true}));
  assert(await wheel(cover,{deltaY:61}));
  assert.equal(await title(c),'Horizon 2');
  assert(!await wheel(tabs,{deltaX:65}));
  assert.equal(await selected(),'Comics');
  assert.equal(await title(card('Comics')),'Horizon 1');
  assert(!await wheel(card('Comics').locator('.poster'),{deltaX:65}));
  assert.equal(await title(card('Comics')),'Horizon 2');
  await tabs.locator('button').first().click();
  await swipe(cover,async()=>{
    const [width,height]=viewports.landscape;
    await page.setViewportSize({width,height});
    await page.waitForFunction(()=>innerWidth>innerHeight);
  });
  assert.equal(await selected(),'BD');
  assert.equal(await title(c),'Horizon 2');
  assert.match(await play(c).getAttribute('aria-label'),/^Reprendre/);
  await geometry(q,false,books);
  await swipe(cover,'pinch');
  assert.equal(await title(c),'Horizon 2');
  await close();
}

async function cancelTabs({q,page,card,open,close}) {
  await open('bookorbit');
  const first=q('.gallery-picker button').first();
  await first.focus();
  const pointer={pointerType:'touch',pointerId:1,isPrimary:true,clientY:120,button:0};
  await first.dispatchEvent('pointerdown',{...pointer,clientX:240});
  await first.dispatchEvent('pointermove',{...pointer,clientX:160});
  const offset=()=>card('BD').evaluate(node=>node.style.translate);
  assert.match(await offset(),/-80px/);
  await page.keyboard.press('ArrowRight');
  await first.dispatchEvent('pointercancel',pointer);
  await page.keyboard.press('Home');
  assert.equal(await first.getAttribute('aria-selected'),'true');
  assert(await first.evaluate(node=>node===document.activeElement));
  assert.equal(await offset(),'','Un geste annulé doit replacer sa carte de départ');
  // La carte réapparaît sous le pointeur. Chromium peut lui envoyer une
  // entrée de souris tardive même sur un écran sans survol.
  assert(!await page.evaluate(()=>matchMedia('(hover:hover)').matches));
  await page.clock.fastForward(5500);
  assert.equal(await title(card('BD')),'Horizon 0','Aucune avance avant la première échéance');
  await card('BD').dispatchEvent('pointerenter',{pointerType:'mouse',pointerId:1,isPrimary:true});
  await page.clock.fastForward(5500);
  assert.equal(await title(card('BD')),'Horizon 1','La rotation doit reprendre');
  await close();
}

async function filtering({index,page,q,card,items,refresh,open,close}) {
  for(const group of ['Mangas','Livres audio','Cartes']) {
    items[group]=[{...native.BD[0],title:'Collection exclue',cover:'image-exclue'}];
    index.additions.counts[group]=849;
    index.galleryStatus[group]=index.galleryStatus.BD;
  }
  delete items.Manga;
  delete index.galleryStatus.Manga;
  delete index.additions.counts.Manga;
  await page.evaluate(()=>{
    const atob=window.atob;
    window.atob=code=>{
      if(code==='image-exclue') window.excluded=true;
      return atob(code);
    };
  });
  await refresh();
  await open('bookorbit');
  assert.deepEqual(await q('dialog article').evaluateAll(nodes=>nodes.map(n=>n.getAttribute('aria-label'))),books);
  assert.doesNotMatch(await q('dialog section').textContent(),/Collection exclue|849/);
  assert.equal(await card('Manga').locator('canvas').count(),0);
  assert.equal(await page.evaluate(()=>!!window.excluded),false);
  index.galleryStatus.BD.expired=true;
  await refresh();
  await card('BD').getByText('Relevé expiré').waitFor();
  assert.equal(await card('BD').locator('canvas,footer button').count(),0);
  assert.equal(await card('BD').locator('small').innerText(),'');
  assert.equal(await title(card('Livres')),'Horizon 0');
  await close();
}

async function configuredSubset({page,q,card,index,items,refresh,open,close}) {
  for(const name of books.slice(1)) {
    delete items[name];
    delete index.galleryStatus[name];
    delete index.additions.counts[name];
  }
  const app=q('nav [data-key=bookorbit]');
  for(const [state,label] of [['fresh','À jour'],['partial','Données partielles']]) {
    index.status.bookorbit={state,attempt:index.timestamp,lastSuccess:index.timestamp};
    await refresh();
    await app.focus();
    await page.keyboard.press('Shift+F10');
    await q('[role=menu]').getByText('Informations').click();
    assert(await q('[role=menu]').getByText(label,{exact:true}).isVisible(),state+' · menu');
    await page.keyboard.press('Escape');
    await open('bookorbit');
    assert.equal(await q('dialog .freshness').textContent(),state==='fresh'?'':label);
    assert.equal(await title(card('BD')),'Horizon 0');
    assert.equal(await q('dialog .slide').count(),1);
    await close();
  }
}

// Ne garder ni les titres ni les commandes de l’ancienne génération en
// attendant la fiche commune. Seul un repère encore autorisé peut survivre.
async function permissions({page,q,card,index,items,refresh,open,close}) {
  const tabs=q('.gallery-picker');
  const select=name=>tabs.getByRole('tab',{name,exact:true}).click();
  const selected=()=>tabs.locator('[aria-selected=true]').innerText();
  const held=async (name,position)=>{
    await select(name);
    for(let i=1;i<position;i++) await next(card(name)).click();
    await play(card(name)).click();
  };
  await open('bookorbit');
  await held('Livres',2);
  await held('Comics',2);
  await held('BD',3);
  const old=await card('BD').elementHandle();
  const detached=async()=>{
    assert(await old.evaluate(n=>!n.isConnected));
    assert.equal(await q('dialog .galleries,dialog article,dialog canvas,dialog [style*="--gallery-tint"]').count(),0);
    assert.doesNotMatch(await q('dialog').textContent(),/Horizon/);
  };
  const path=origin+'/nouveautes.json?*';
  const gate=Promise.withResolvers();
  let outage=true;
  await page.route(path,async route=>{
    await gate.promise;
    // Un index et une fiche de générations différentes font échouer les
    // relances bornées, sans accès réseau ni erreur HTTP parasite.
    return route.fulfill({json:outage?native:items});
  });
  const status=index.galleryStatus.Comics;
  try {
    index.catalogScopes.additions='aabbccddeeff1122';
    index.galleryStatus.Comics={...status,expired:true};
    delete items.Comics;
    delete index.additions.counts.Comics;
    items.BD[2].title='Même référence, nouveau titre';
    items.BD[2].cover=items.BD[1].cover;
    await Promise.all([page.waitForRequest(path),refresh()]);
    await detached();
    gate.resolve();
    await page.getByText(/Chargement impossible/).waitFor();
    await detached();
    outage=false;
    await refresh();
    await tabs.waitFor();
    assert.equal(await selected(),'BD');
    assert.equal(await title(card('BD')),'Même référence, nouveau titre');
    await waitCount(card('BD'),'3 / 4');
    assert.match(await play(card('BD')).getAttribute('aria-label'),/^Reprendre/);
    await select('Comics');
    await card('Comics').getByText('Relevé expiré').waitFor();
    await select('Livres');
    await waitCount(card('Livres'),'2 / 4');
    assert.match(await play(card('Livres')).getAttribute('aria-label'),/^Reprendre/);

    // L’onglet actif ne doit pas revenir à BD lorsque seuls les films expirent.
    index.catalogScopes.additions='bbccddee11223344';
    index.galleryStatus.Films.expired=true;
    delete items.Films;
    delete index.additions.counts.Films;
    index.galleryStatus.Comics=status;
    items.Comics=native.Comics;
    index.additions.counts.Comics=items.Comics.length;
    items.Livres[1].title='Livre actualisé';
    await refresh();
    await card('Livres').getByText('Livre actualisé').waitFor();
    assert.equal(await selected(),'Livres');
    await select('Comics');
    await waitCount(card('Comics'),'1 / 4');
    assert.match(await play(card('Comics')).getAttribute('aria-label'),/^Pause/);
    await select('BD');
    await waitCount(card('BD'),'3 / 4');
    assert.match(await play(card('BD')).getAttribute('aria-label'),/^Reprendre/);
    await close();
    await open('bookorbit');
    await waitCount(card('BD'),'1 / 4');
    assert.match(await play(card('BD')).getAttribute('aria-label'),/^Pause/);
    await close();
  } finally {gate.resolve()}
}

async function interrupted({page,q,card,index,open,refresh,close}) {
  await open('bookorbit');
  const bd=card('BD');
  await next(bd).click();
  await play(bd).click();
  const path=origin+'/nouveautes.json?*';
  // Le transfert est fini, mais l’ancienne réponse est toujours en cours
  // de lecture par l’application au moment où son autorisation disparaît.
  await page.evaluate(()=>{
    const text=Response.prototype.text;
    const held=new Promise(resolve=>window.releaseSheet=resolve);
    window.reads=0;
    Response.prototype.text=async function(...args) {
      const body=await text.apply(this,args);
      if(this.url.includes('/nouveautes.json?') && ++window.reads<3) await held;
      return body;
    };
  });
  try {
    // Une portée peut changer sans changer un seul octet de la fiche.
    index.catalogScopes.additions='aabbccdd00112233';
    await Promise.all([page.waitForRequest(path),refresh()]);
    await page.waitForFunction(()=>window.reads===1);
    assert.equal(await q('dialog canvas').count(),0);
    const status=index.galleryStatus.BD;
    delete index.galleryStatus.BD;
    index.catalogScopes.additions='bbccddee00112233';
    await refresh();
    await page.waitForFunction(()=>window.reads===2);
    index.galleryStatus.BD=status;
    index.catalogScopes.additions='ccddeeaa00112233';
    await refresh();
    await page.waitForFunction(()=>window.reads===3);
    await page.evaluate(()=>window.releaseSheet());
    await waitCount(bd,'1 / 4');
    assert.match(await play(bd).getAttribute('aria-label'),/^Pause/);
    await close();
  } finally {await page.evaluate(()=>window.releaseSheet())}
}

async function malformed({items,refresh,q,card,close},field) {
  items.BD[0]=field==='title'?{subtitle:'Saga',stamp:1800000000}:{title:'OK',stamp:1000000000000000};
  await refresh();
  await q('nav.ready [data-key=bookorbit]').click();
  await q('dialog section :is(.slide strong,article>strong)').first().waitFor();
  assert.equal(await q('dialog .slide').count(),4,'Une donnée écartée interrompt les autres rubriques');
  const bd=card('BD');
  if(field==='title') {
    assert.equal(await title(bd),'Titre indisponible');
    assert.match(await bd.innerText(),/Saga/);
  } else {
    assert.equal(await title(bd),'OK');
    assert.equal(await bd.locator('time').count(),0);
  }
  items.BD[0]=native.BD[0];
  await refresh();
  await bd.getByText('Horizon 0',{exact:true}).waitFor();
  await bd.locator('canvas.cover:not([hidden])').waitFor();
  await q('dialog .galleries').evaluate(n=>n.remove());
  await refresh();
  await bd.getByText('Horizon 0',{exact:true}).waitFor();
  await close();
}
const missingTitle=scene=>malformed(scene,'title');
const invalidStamp=scene=>malformed(scene,'stamp');

// Simuler le coût synchrone de l’ouverture dans cette seule scène. Garder la
// notification de fin en attente pour séparer arrivée des octets et montage.
async function openingBudget({page,q,card,index,items,close}) {
  await page.evaluate(()=>{
    const schedule=window.setTimeout;
    window.setTimeout=(fn,ms,...args)=>{
      if(fn.name==='refresh' && ms>=5000) {
        window.nextPoll=fn;
        return;
      }
      return schedule(fn,ms,...args);
    };
    document.dispatchEvent(new Event('visibilitychange'));
  });
  await page.waitForFunction(()=>window.nextPoll);
  const trigger=q('nav.ready [data-key=bookorbit]');
  async function start(cost) {
    await trigger.evaluate((button,cost)=>{
      const click=button.onclick;
      button.onclick=function(event) {
        button.onclick=click;
        const dialog=document.querySelector('dialog');
        const animate=dialog.animate.bind(dialog);
        const arrived=new Promise(resolve=>window.releaseOpening=resolve);
        const schedule=window.setTimeout, now=performance.now, start=performance.now();
        let elapsed=0;
        try {
          performance.now=()=>start+elapsed;
          window.setTimeout=(fn,ms,...args)=>ms===480?
            schedule(()=>arrived.then(fn),ms):schedule(fn,ms,...args);
          dialog.animate=(frames,options)=>{
            const animation=animate(frames,options);
            if(options.duration===240) {
              elapsed=cost;
              const finished=Promise.all([animation.finished,arrived]);
              Object.defineProperty(animation,'finished',{value:finished});
            }
            return animation;
          };
          click.call(this,event);
        } finally {
          performance.now=now;
          window.setTimeout=schedule;
          delete dialog.animate;
        }
      };
    },cost);
    await trigger.click();
  }
  const moving=q('dialog[open].moving');
  const release=async()=>{
    await page.evaluate(()=>window.releaseOpening());
    await q('dialog[open]:not(.moving)').waitFor();
  };
  const path=origin+'/nouveautes.json?*';
  await Promise.all([page.waitForRequest(path),start(32)]);
  await page.evaluate(async version=>{
    const {readSheet}=await import('/portal/cache.js');
    await readSheet('additions',version,'nouveautes');
  },index.versions.additions);
  assert.equal(await moving.count(),1);
  assert.equal(await q('dialog .galleries').count(),0,'Montage lourd pendant une ouverture lente');
  // Une même fiche perd son autorisation avant l’arrivée de la fenêtre.
  // Déclencher le relevé normal, sans cacher la page ni annuler sa lecture.
  delete index.galleryStatus.BD;
  index.catalogScopes.additions='778899aabbccddff';
  const gate=Promise.withResolvers();
  await page.route(path,async route=>{await gate.promise;await route.fulfill({json:items})});
  try {
    await Promise.all([page.waitForRequest(path),page.evaluate(()=>window.nextPoll())]);
    await release();
    assert.equal(await q('dialog .galleries').count(),0,'Ancienne autorisation réutilisée');
  } finally {gate.resolve()}
  const visible=card('Livres').getByText('Horizon 0',{exact:true});
  await visible.waitFor();
  assert.equal(await card('BD').locator('.slide').count(),0);
  await close();
  // Une ouverture de 17 ms peut encore présenter la fiche en cache sans
  // attendre la fin du trajet. Vérifier ce cas courant sur WebKit.
  await start(17);
  await visible.waitFor();
  assert.equal(await moving.count(),1);
  await release();
  await close();
}

async function firstRender({page,viewport,q,close}) {
  await page.evaluate(hold=>{
    if(hold) {
      // Même perte de notification WebKit que le test de fiabilité.
      const dialog=document.querySelector('dialog');
      const animate=dialog.animate.bind(dialog);
      dialog.animate=(frames,options)=>{
        delete dialog.animate;
        const animation=animate(frames,options);
        animation.finished.catch(()=>{});
        Object.defineProperty(animation,'finished',{value:new Promise(()=>{})});
        return animation;
      };
    }
    const read=CanvasRenderingContext2D.prototype.getImageData;
    window.samples={opening:0,colors:0};
    CanvasRenderingContext2D.prototype.getImageData=function(...args) {
      if(this.canvas.width===12 && this.canvas.height===12) {
        window.samples.colors++;
        const panel=document.querySelector('dialog');
        if(panel.getAnimations().some(a=>a.effect.target===panel && !a.effect.pseudoElement &&
          a.playState==='running' && a.effect.getTiming().duration===240)) window.samples.opening++;
      }
      return read.apply(this,args);
    };
  },viewport==='portrait');
  await q('nav.ready [data-key=bookorbit]').click();
  await q('dialog[open]:not(.moving)').waitFor();
  const expected=viewport==='desktop'?4:1;
  const ready=n=>page.waitForFunction(count=>document.querySelectorAll(
    'dialog article canvas.cover:not([hidden])').length>=count && window.samples.colors>=count,n);
  await ready(expected);
  assert.equal(await q('dialog article[hidden] canvas.cover').count(),0,'Illustration cachée décodée');
  assert.deepEqual(await page.evaluate(()=>window.samples),{opening:0,colors:expected});
  if(expected===1) {
    for(let i=1;i<books.length;i++) {
      await q('.gallery-picker button').nth(i).click();
      await ready(i+1);
      assert.equal(await q('dialog article:visible canvas.cover:not([hidden])').count(),1);
    }
  }
  assert.deepEqual(await page.evaluate(()=>window.samples),{opening:0,colors:4});
  await close();
}

async function palette({page}) {
  const values=await page.evaluate(async()=>{
    const {artworkColor}=await import('/portal/artwork.js');
    const original=document.createElement('canvas');
    const ctx=original.getContext('2d');
    const sample=(color,key)=>{
      ctx.fillStyle=color;
      ctx.fillRect(0,0,original.width,original.height);
      return artworkColor(original,key);
    };
    const read=CanvasRenderingContext2D.prototype.getImageData;
    let reads=0;
    CanvasRenderingContext2D.prototype.getImageData=function(...args) {
      if(this.canvas.width===12 && this.canvas.height===12) reads++;
      return read.apply(this,args);
    };
    try {
      const colors=['#fff','#000','#838383','#ff0000','#002a00','#afdfff'].map(c=>sample(c));
      sample('#5599cc','identique');
      const before=reads;
      sample('#5599cc','identique');
      const hit=reads===before;
      for(let i=0;i<64;i++) sample('#5599cc','clé-'+i);
      const full=reads;
      sample('#5599cc','identique');
      return {colors,hit,evicted:reads===full+1};
    } finally {CanvasRenderingContext2D.prototype.getImageData=read}
  });
  assert.deepEqual(values,{colors:[null,null,null,'rgb(255 95 95)','rgb(95 121 95)','rgb(205 235 255)'],hit:true,evicted:true});
}

async function replacement({page,items,streams,q,card,open,close,refresh,snap}) {
  const [red,blue,grey]=await page.evaluate(()=>{
    return [['#cf3030',420,88],['#3068ec',90,454],['#666',110,170]].map(([color,width,height])=>{
      const c=document.createElement('canvas');
      c.width=width;c.height=height;
      const ctx=c.getContext('2d');
      ctx.fillStyle=color;
      ctx.fillRect(0,0,width,height);
      return c.toDataURL('image/jpeg').split(',')[1];
    });
  });
  const hold=()=>page.evaluate(()=>{
    const original=window.createImageBitmap;
    window.createImageBitmap=async(...args)=>{
      window.createImageBitmap=original;
      const image=await original(...args);
      await new Promise(resolve=>window.releaseCover=resolve);
      return image;
    };
  });
  const release=()=>page.evaluate(async()=>{
    window.releaseCover();
    delete window.releaseCover;
    await new Promise(resolve=>requestAnimationFrame(resolve));
  });
  items.Films.forEach((entry,i)=>entry.cover=[red,blue,grey,null][i]);
  assert.deepEqual(streams,[{title:'Session Plex'},{title:'Session Plex'}]);
  // Seul ce test simule deux anciennes fiches de film avec affiche.
  streams[0]={title:'Film rouge',movie:true,cover:red,art:null};
  streams[1]={title:'Film bleu',movie:true,cover:blue,art:null};
  await refresh();
  await hold();
  await open('radarr');
  await page.waitForFunction(()=>window.releaseCover);
  const c=card('Films');
  const cover=c.locator('canvas.cover:not([hidden])');
  const tint=()=>c.evaluate(n=>n.style.getPropertyValue('--gallery-tint'));
  await next(c).click();
  await cover.waitFor();
  const color=await tint();
  assert.match(color,/^rgb/);
  await release();
  assert.equal(await tint(),color,'Une ancienne image ne doit pas recolorer le panneau');
  await snap('etroit');
  await next(c).click();
  await cover.waitFor();
  assert.equal(await tint(),'','Repli gris');
  await next(c).click();
  assert.equal(await c.locator('canvas.cover').count(),0);
  assert.equal(await tint(),'','Repli sans visuel');
  await snap('absent');
  await next(c).click();
  await cover.waitFor();
  assert.notEqual(await tint(),color);
  await snap('large');
  await close();
  await hold();
  await open('plex');
  await page.waitForFunction(()=>window.releaseCover);
  await q('.plex-controls button').last().click();
  await q('.player canvas.cover:not([hidden])').waitFor();
  const plex=()=>q('dialog').evaluate(n=>n.style.getPropertyValue('--plex-color'));
  assert.equal(await plex(),color,'Même teinte Plex sur le même original');
  await release();
  assert.equal(await plex(),color);
  await close();
}

(async()=>{
  const playwright=require('playwright');
  const failures=[];
  for(const engine of ['webkit','chromium']) {
    const browser=await playwright[engine].launch();
    try {
      for(const [viewport,run] of [['desktop',withoutAdditions],['desktop',status],['desktop',palette],['desktop',replacement],['desktop',selection],
        ['desktop',rotation],['desktop',filtering],['desktop',sizes],['portrait',gestures],
        ['portrait',permissions],['desktop',interrupted],['desktop',missingTitle],['desktop',invalidStamp],['portrait',cancelTabs],
        ['desktop',configuredSubset],['desktop',firstRender],['portrait',firstRender],['desktop',openingBudget],
        ...['portrait','compact','landscape'].map(v=>[v,inventory])]) {
        try {
          await scene(browser,engine,viewport,run);
          console.log(engine,viewport,run.name,'OK');
        } catch(e) {failures.push([engine,viewport,run.name,e.message])}
      }
    } finally {await browser.close()}
  }
  assert.deepEqual(failures,[]);
})().catch(error=>{console.error(error);process.exitCode=1});
