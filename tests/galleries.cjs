'use strict';
// node tests/galleries.cjs DEMO DOSSIER_NEUF
const assert=require('node:assert/strict');
const fs=require('node:fs');
const path=require('node:path');
const {createHash}=require('node:crypto');
const {prepare,localPage,origin,viewports}=require('./measure.cjs');

const demo=prepare(process.argv[2],process.argv[3]);
const read=file=>JSON.parse(fs.readFileSync(demo.resolve(origin+'/'+file),'utf8'));
const revision=value=>createHash('sha256').update(JSON.stringify(value)).digest('hex').slice(0,20);
const books=['BD','Comics','Livres','Manga'];
const groups={radarr:['Films'],sonarr:['Séries'],deemix:['Albums'],bookorbit:books};
const names=Object.values(groups).flat();
const native=read('nouveautes.json');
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
  const {page,context}=await localPage(browser,demo,viewport,errors,()=>{});
  const q=s=>page.locator(s);
  const card=name=>q('dialog article[aria-label="'+name+'"]');
  const index=read('cadrans.json');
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
    await page.route(origin+'/cadrans.json',r=>r.fulfill({json:index,headers:{Date:new Date(index.timestamp*1000).toUTCString()}}));
    await page.route(origin+'/nouveautes.json?*',r=>r.fulfill({json:items}));
    await page.route(origin+'/details-plex.json?*',r=>r.fulfill({json:streams}));
    await page.goto(origin+'/');
    await q('nav.ready').waitFor();
    await run({page,context,engine,viewport,q,card,index,items,streams,refresh,open,close,snap});
    assert.deepEqual(errors,[]);
  } finally {await context.close()}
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

async function material(c,name) {
  const metrics=await c.evaluate(node=>{
    const front=node.querySelector('canvas.cover');
    const model=node.querySelector('.support');
    const spine=node.querySelector('.manga-spine');
    const disc=node.querySelector('.disc');
    const poster=node.querySelector('.poster').getBoundingClientRect();
    const r=disc?.getBoundingClientRect();
    return {
      format:node.dataset.support,
      tilt:getComputedStyle(model).transform,
      reflection:getComputedStyle(model,'::after').backgroundImage,
      shadow:getComputedStyle(model).filter,
      fit:getComputedStyle(front).objectFit,
      ratio:front.width/front.height,
      rendered:front.clientWidth/front.clientHeight,
      spine:spine && spine.width>0 && spine.clientWidth>0,
      disc:disc && r.x+r.width/2>front.getBoundingClientRect().right && r.right<=poster.right+1 &&
        getComputedStyle(disc).maskImage!=='none' && getComputedStyle(disc).backgroundImage.includes('conic-gradient')
    };
  });
  assert.equal(metrics.format,['bluray','box','album','bd','comics','book','manga'][names.indexOf(name)]);
  assert.notEqual(metrics.tilt,'none');
  assert.match(metrics.reflection,/gradient/);
  assert.match(metrics.shadow,/drop-shadow/);
  assert.equal(metrics.fit,'contain');
  assert(Math.abs(metrics.ratio-metrics.rendered)<.025,name+' · proportions '+JSON.stringify(metrics));
  if(name==='Manga') assert(metrics.spine);
  if(name==='Albums') assert(metrics.disc);
}

const play=c=>c.locator('footer button').nth(1);
const next=c=>c.locator('footer button').last();
const title=c=>c.locator('.slide strong').innerText();
const waitCount=(c,count)=>c.getByText(count,{exact:true}).waitFor();
function insert(items,name,title) {
  const row=items[name][0];
  items[name].unshift({...row,ref:revision([title,name]),stamp:row.stamp+1,title});
}

async function selection({q,card,items,open,close,refresh,snap}) {
  for(const [id,names] of Object.entries(groups)) {
    await open(id);
    assert.deepEqual(await q('dialog article').evaluateAll(nodes=>nodes.map(n=>n.getAttribute('aria-label'))),names);
    for(const name of names) {
      const c=card(name);
      await c.locator('canvas.cover:not([hidden])').waitFor();
      await material(c,name);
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
      await material(c,name);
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
    await jump();
    assert.equal(await title(first),'Horizon 2','Animation désactivée · '+id);
    await page.emulateMedia({reducedMotion:'no-preference'});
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
  streams[0].cover=red;
  streams[1].cover=blue;
  streams.forEach(s=>s.art=null);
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
      for(const [viewport,run] of [['desktop',status],['desktop',palette],['desktop',replacement],['desktop',selection],
        ['desktop',rotation],['desktop',filtering],['desktop',sizes],['portrait',gestures],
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
