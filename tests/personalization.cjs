'use strict';
// node tests/personalization.cjs DEMO DOSSIER_NEUF
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const {prepare,localPage,origin,viewports,gestureRelay} = require('./measure.cjs');

const demo = prepare(process.argv[2],process.argv[3]);
const read = file=>fs.readFileSync(demo.resolve(origin+'/'+file),'utf8');
const original = read('portal/modules.txt');
const index = JSON.parse(read('cadrans.json'));
const groups = [{id:'accueil',nom:'Accueil',ordre:1},{id:'liens',nom:'Ressources',ordre:2}];

function configured(theme,animations,size,overflow=false) {
  const title = 'Maison des sciences';
  const lines = original.trim().split('\n').slice(1).map(line=>{
    const [id,encoded] = line.split(' ');
    const m = JSON.parse(Buffer.from(encoded,'base64'));
    m.category = 'accueil';
    if (id==='clock') m.interface = {
      apparence:{titre:title,theme,animations,fond:'#102039',accent:'#077f94',flou_px:8,espacement_px:10},
      categories:groups,
      raccourcis:['Manuel de référence des installations','Atelier des sciences'].map((nom,i)=>({
        id:'fiche-'+i,nom,categorie:'liens',ordre:i+1,portrait:2-i,compact:i+1,url:'https://example.invalid/'+i
      }))
    };
    // Les liens publics longs peuvent porter la fiche d'interface au-delà de
    // 32 Kio en base64, tout en restant bien en deçà des 128 Kio de réglages.
    if (id==='clock' && overflow) m.interface.raccourcis=Array.from({length:20},(_,i)=>({
      id:'outil-'+i,nom:i===6?'W'.repeat(120):'Ressource '+(i+1),categorie:i<6?'accueil':'liens',ordre:i<6?32+i:i-5,
      url:'https://example.invalid/'+'repertoire/'.repeat(120)+i
    }));
    if (id==='cpu') Object.assign(m,{size,color:'#a59aff',placement:{order:2,portrait:1,short:3}});
    return [id,m];
  });
  lines.push(['alerts',{category:'accueil',order:31,placement:{order:31},assets:['widget.js'],
    dial:['alerts','Alertes','#ef765a','<circle cx="32" cy="32" r="20"/>']}]);
  return 'catalog-v1\n'+lines.map(([id,m])=>id+' '+Buffer.from(JSON.stringify(m)).toString('base64')).join('\n')+'\n';
}

// La simulation expose seulement le contrat d'une fiche, sans moteur de synthèse.
const alerts = `
export const allowEmpty=true;
export function detailView({element,list,openDetail,signal}) {
  window.oldAction=openDetail;
  signal.addEventListener('abort',()=>{window.sessionStopped=true},{once:true});
  element(list,'button','Voir le processeur').onclick=()=>openDetail('cpu');
}`;

async function geometry(page,count) {
  const layout = await page.evaluate(()=>{
    const main=document.querySelector('main');
    const keys = {};
    for(const node of document.querySelectorAll('nav > div:not([hidden]) > *')) {
      const r=node.querySelector('.bubble').getBoundingClientRect();
      keys[node.dataset.key ?? node.querySelector('.caption').textContent]={x:r.x+r.width/2,y:r.y+r.height/2,size:r.width,
        fits:r.top>=0 && r.left>=0 && r.right<=innerWidth+1 && r.bottom<=innerHeight+1 &&
          Math.abs(r.width-r.height*104/116)<1 && node.querySelector('.caption').getBoundingClientRect().bottom<=innerHeight+1};
    }
    return {keys,overflow:main.scrollHeight-main.clientHeight,horizontal:main.scrollWidth-main.clientWidth,
      width:innerWidth,height:innerHeight,rows:document.querySelectorAll('nav > div:not([hidden])').length};
  });
  const size=layout.width+' × '+layout.height+', '+layout.rows+' rangées';
  assert(layout.overflow<=1,'Défilement vertical '+layout.overflow+' px à '+size);
  assert(layout.horizontal<=1,'Défilement horizontal '+layout.horizontal+' px');
  assert.equal(Object.keys(layout.keys).length,count);
  for (const [id,r] of Object.entries(layout.keys)) assert(r.fits,id);
  if (count>=30) {
    const {clock,plex}=layout.keys;
    assert(Math.abs(clock.y-plex.y)<1 && plex.x>clock.x && plex.x-clock.x<clock.size*2.7,'Couple central');
  }
  return layout.keys;
}

// Le navigateur peut agrandir la page entière. La grille, son défilement et
// la signature doivent conserver leurs coordonnées en pixels CSS.
async function gridState(page) {
  return page.evaluate(async()=>{
    await new Promise(requestAnimationFrame);
    const main=document.querySelector('main');
    const rect=selector=>{
      const {x,y,width,height}=document.querySelector(selector).getBoundingClientRect();
      return [x,y,width,height];
    };
    const signature=document.querySelector('#signature');
    return {
      grid:rect('nav'),cpu:rect('nav [data-key=cpu] .bubble'),
      signature:rect('#signature'),symbol:signature.getAttribute('viewBox'),
      visibility:getComputedStyle(signature).visibility,
      scroll:[main.scrollLeft,main.scrollTop,main.scrollWidth,main.scrollHeight],
      page:document.querySelector('#pages small').textContent
    };
  });
}

async function nativeZoom(page,engine) {
  const before=await gridState(page);
  const intercepted=await page.evaluate(webkit=>{
    const nav=document.querySelector('nav');
    const events=[];
    const send=(event,name=event.type)=>{if(!nav.dispatchEvent(event)) events.push(name)};
    const options={bubbles:true,cancelable:true};
    for(const modifiers of [{},{ctrlKey:true},{metaKey:true}]) {
      send(new WheelEvent('wheel',{...options,...modifiers,deltaY:-90}),
        modifiers.ctrlKey?'Ctrl+molette':modifiers.metaKey?'Commande+molette':'molette');
    }
    for(const type of ['gesturestart','gesturechange','gestureend'])
      send(Object.assign(new Event(type,options),{scale:1.75}));
    const pair=[{clientX:60,clientY:100},{clientX:140,clientY:100}];
    const spread=[{clientX:5,clientY:100},{clientX:195,clientY:100}];
    const touch=(type,touches,changedTouches)=>send(Object.assign(new Event(type,options),
      {touches,changedTouches}));
    touch('touchstart',pair,pair);
    touch('touchmove',spread,spread);
    touch('touchend',[],spread);
    // Sans CDP, simuler uniquement l’échelle signalée par WebKit et vérifier
    // que le déplacement à un doigt reste à la disposition du navigateur.
    if(webkit) {
      try {
        Object.defineProperty(visualViewport,'scale',{configurable:true,value:1.75});
        visualViewport.dispatchEvent(new Event('resize'));
        touch('touchstart',[pair[1]],[pair[1]]);
        touch('touchmove',[pair[0]],[pair[0]]);
        touch('touchend',[],[pair[0]]);
      } finally {
        delete visualViewport.scale;
        visualViewport.dispatchEvent(new Event('resize'));
      }
    }
    return events;
  },engine==='webkit');
  assert.deepEqual(intercepted,[],'Gestes réservés au navigateur');
  assert.deepEqual(await gridState(page),before,'La grille change de taille après un geste natif');
  for(const key of ['+','-','0','Escape']) {
    await page.keyboard.press(key);
    assert.deepEqual(await gridState(page),before,'La touche '+key+' modifie la grille');
  }
}

async function pinchAndPan(page,cdp,viewport) {
  const [w,h]=viewports[viewport];
  const before=await gridState(page);
  const send=(type,...touchPoints)=>cdp.send('Input.dispatchTouchEvent',{type,touchPoints});
  const fingers=span=>[{x:w/2-span,y:h/2},{x:w/2+span,y:h/2}];
  await send('touchStart',...fingers(30));
  for(const span of [45,60,75,90]) await send('touchMove',...fingers(span));
  await send('touchEnd');
  await page.waitForFunction(()=>visualViewport.scale>1);
  assert.deepEqual(await gridState(page),before,'Le pincement a déplacé la grille');
  const visible=await page.evaluate(()=>({
    left:visualViewport.offsetLeft,width:visualViewport.width,height:visualViewport.height
  }));
  for(const [i,part] of [.75,.65,.55,.45,.35,.25].entries()) {
    await send(i?'touchMove':'touchStart',{x:visible.width*part,y:visible.height/2});
    await page.evaluate(()=>new Promise(requestAnimationFrame));
  }
  await send('touchEnd');
  assert.equal(await page.locator('#pages small').textContent(),before.page,'Le déplacement a tourné la page');
  // Atteindre le bord droit avant de rétablir l’échelle évite une course avec l’inertie.
  await page.waitForFunction(left=>visualViewport.offsetLeft>left+1 &&
    visualViewport.offsetLeft+visualViewport.width>=innerWidth-1,visible.left);
  assert.deepEqual(await gridState(page),before,'Le déplacement natif a déplacé la grille');
  await cdp.send('Emulation.resetPageScaleFactor');
  await page.waitForFunction(()=>visualViewport.scale===1 && visualViewport.offsetLeft===0);
  assert.deepEqual(await gridState(page),before,'La grille a changé après le retour à l’échelle initiale');
}

// Sur WebKit, une ouverture encore active pouvait reprendre la main après
// la dernière image du retour. Observer aussi la réouverture immédiate.
async function earlyReturn(page,engine) {
  const runs=[];
  const pair=await gestureRelay(page,'thirdFrame',()=>page.touchscreen.tap(3,3));
  for(let i=0;i<3;i++) {
    await page.evaluate(()=>{
      const dialog=document.querySelector('dialog');
      const run=window.early={frames:[]};
      function frame() {
        const durations=[],tints=[];
        for(const animation of dialog.getAnimations()) {
          // La couleur extraite de la jaquette de Plex a sa propre transition.
          // Toute autre animation compte, y compris les transitions CSS.
          const tint=animation instanceof CSSTransition && animation.transitionProperty==='--plex-color';
          (tint?tints:durations).push(animation.effect.getTiming().duration);
        }
        return {width:dialog.getBoundingClientRect().width,opacity:+getComputedStyle(dialog).opacity,
          closing:dialog.classList.contains('closing'),durations,tints};
      }
      dialog.addEventListener('click',()=>{run.action=frame()},{once:true,capture:true});
      requestAnimationFrame(function tick() {
        if(dialog.open) {
          run.frames.push(frame());
          if(run.frames.length===3) window.thirdFrame();
        }
        if(dialog.open || !run.frames.length) requestAnimationFrame(tick);
      });
    });
    await pair(()=>page.locator('nav button[data-key=plex]').tap());
    await page.locator('dialog[open]').waitFor({state:'hidden'});
    runs.push(await page.evaluate(()=>window.early));
    assert.equal(await page.evaluate(()=>document.activeElement?.dataset.key),'plex');
  }
  fs.writeFileSync(path.join(demo.destination,engine+'-retour.json'),JSON.stringify(runs));
  for(const {frames,action} of runs) {
    assert.deepEqual(action.durations,[240]);
    for(const frame of [...frames,action]) assert(frame.tints.length<=1,'Plusieurs couleurs de Plex en transition');
    const closing=frames.filter(f=>f.closing);
    assert(closing.length>1 && closing[0].width-closing.at(-1).width>1);
    let last=action;
    for(const frame of closing) {
      assert.deepEqual(frame.durations,[200],'Une seule animation de retour');
      assert(frame.width<=last.width+1 && frame.opacity<=last.opacity+.01,'Rebond pendant la fermeture');
      last=frame;
    }
  }
}

async function exercise(browser,engine,viewport) {
  const errors=[];
  const {page,context}=await localPage(browser,demo,viewport,errors,()=>{});
  const q = s=>page.locator(s);
  const close = async ()=>{
    await page.keyboard.press('Escape');
    await q('dialog[open]').waitFor({state:'hidden'});
  };
  const capture = async name=>{
    const png=await page.screenshot({path:path.join(demo.destination,engine+'-'+viewport+'-'+name+'.png')});
    assert.deepEqual([png.readUInt32BE(16),png.readUInt32BE(20)],viewports[viewport],name);
  };
  const ready = async ()=>{
    await page.goto(origin+'/');
    await q('nav.ready').waitFor();
    await q('nav').evaluate(n=>Promise.all(n.getAnimations().map(a=>a.finished)));
    // La grille peut précéder le premier index. Le compteur de lectures de
    // cette démo confirme son application avant toute consultation du menu.
    await q('nav [data-key=plex] b').first().waitFor({state:'attached'});
  };
  try {
    await ready();
    await capture('historique');
    const baseline=await geometry(page,30);
    const cdp=engine==='chromium' && viewport!=='desktop'?await context.newCDPSession(page):null;
    if(cdp) await pinchAndPan(page,cdp,viewport);
    if(engine==='webkit') await nativeZoom(page,engine);
    if(viewport==='landscape') await earlyReturn(page,engine);
    let catalog=configured('clair',false,'S');
    let reads=0;
    let snapshot={...index,status:{cpu:{state:'partial',attempt:index.timestamp,lastSuccess:index.timestamp-10}}};
    await page.route(origin+'/portal/modules.txt',r=>r.fulfill({body:catalog,contentType:'text/plain'}));
    await page.route(origin+'/modules/alerts/widget.js*',r=>r.fulfill({body:alerts,contentType:'text/javascript'}));
    await page.route(origin+'/cadrans.json',r=>{
      reads++;
      return r.fulfill({json:snapshot,headers:{Date:new Date(index.timestamp*1000).toUTCString()}});
    });
    await ready();
    assert.equal(await page.title(),'Maison des sciences');
    assert.equal(await q('html').getAttribute('data-theme'),'clair');
    const first = await geometry(page,31);
    assert(Math.abs(first.clock.y-baseline.clock.y)<12);
    assert.equal(Object.keys(first).indexOf('cpu'),viewport==='desktop'?1:viewport==='landscape'?2:0);
    assert.equal(Object.keys(first).at(-1),'alerts');
    await capture('clair');
    const cpu=q('nav [data-key=cpu]');
    const alert=q('nav [data-key=alerts]');
    await alert.focus();
    await page.keyboard.press('Space');
    await page.getByText('Voir le processeur').click();
    await q('dialog[open][data-module=cpu]').waitFor();
    assert(await page.evaluate(()=>window.sessionStopped && !window.oldAction('weather') &&
      document.querySelectorAll('dialog').length===1));
    assert.equal(await q('dialog[open]').evaluate(n=>n.getAnimations().length),0);
    await close();
    assert(await cpu.evaluate(n=>n===document.activeElement));
    await page.keyboard.press('Shift+F10');
    const menu=q('[role=menu]');
    await menu.waitFor();
    await capture('menu');
    await page.keyboard.press('End');
    await page.keyboard.press('Enter');
    await menu.getByText('Données partielles',{exact:true}).waitFor();
    await page.keyboard.press('Escape');
    assert(await cpu.evaluate(n=>n===document.activeElement));
    const app=q('nav [data-key=radarr]');
    await app.click({button:'right'});
    const destination=menu.getByRole('menuitem',{name:/Ouvrir le lien/});
    assert.equal(await destination.getAttribute('href'),await app.getAttribute('href'));
    assert.equal(await destination.getAttribute('rel'),'noopener noreferrer');
    await page.keyboard.press('Escape');
    await cpu.click({button:'right'});
    const prior=reads;
    await Promise.all([page.waitForResponse(origin+'/cadrans.json'),menu.getByText('Actualiser la vue').click()]);
    assert(reads>prior);
    await page.keyboard.press('ArrowLeft');
    assert(await q('#pages').isVisible());
    assert.equal(await q('#pages small').innerText(),'1/2');
    await page.keyboard.press('ArrowRight');
    const links=await geometry(page,2);
    await page.keyboard.press('ArrowRight');
    assert(await q('#pages').isVisible());
    assert.equal(await q('#pages small').innerText(),'2/2');
    const portrait=viewport==='portrait'||viewport==='compact';
    assert.equal(links['fiche-0'].x>links['fiche-1'].x,portrait);
    assert(await q('nav > div:not([hidden]) .caption').evaluateAll(nodes=>
      nodes.every(node=>!node.classList.contains('extended') &&
        node.scrollHeight<=node.clientHeight+1 &&
        node.getBoundingClientRect().height<=2*parseFloat(getComputedStyle(node).lineHeight)+1)),
      'Le titre du manuel doit rester lisible en entier');
    await capture('liens');
    await page.reload();
    await q('nav.ready').waitFor();
    await geometry(page,2);
    // Playwright ne fournit pas de molette matérielle sur WebKit mobile.
    if(engine==='webkit' && viewport!=='desktop') {
      await page.evaluate(()=>window.dispatchEvent(new WheelEvent('wheel',{deltaX:-120,cancelable:true})));
    } else await page.mouse.wheel(-120,0);
    await q('nav [data-key=cpu]').waitFor();
    await nativeZoom(page,engine);
    await geometry(page,31);
    if(viewport!=='desktop') {
      await q('#pages button:last-child').tap();
      await geometry(page,2);
      await q('#pages button:first-child').tap();
      await geometry(page,31);
    }
    if(cdp) {
      const send=(type,...touchPoints)=>cdp.send('Input.dispatchTouchEvent',{type,touchPoints});
      const {x,y,width,height}=await cpu.locator('.bubble').boundingBox();
      await send('touchStart',{x:x+width/2,y:y+height/2});
      await menu.waitFor();
      await send('touchEnd');
      await page.keyboard.press('Escape');
      assert.equal(await q('dialog[open]').count(),0);
      const [w,h]=viewports[viewport];
      await send('touchStart',{x:w*.75,y:h*.6});
      await send('touchMove',{x:w*.25,y:h*.6});
      await send('touchEnd');
      await geometry(page,2);
      await send('touchStart',{x:w*.75,y:h*.6});
      await send('touchMove',{x:w*.25,y:h*.6});
      await send('touchEnd');
      assert(await q('#pages').isVisible());
      assert.equal(await q('#pages small').innerText(),'2/2');
      await page.keyboard.press('ArrowLeft');
      await geometry(page,31);
      await pinchAndPan(page,cdp,viewport);
      await send('touchStart',{x:w*.75,y:h*.6});
      await send('touchMove',{x:w*.25,y:h*.6});
      await send('touchEnd');
      await geometry(page,2);
      await page.keyboard.press('ArrowLeft');
      await geometry(page,31);
      await cdp.detach();
    }
    await q('nav [data-key=radarr]').evaluate(a=>{
      document.addEventListener('click',e=>{window.modified=!e.defaultPrevented;e.preventDefault()},{once:true});
      a.dispatchEvent(new MouseEvent('click',{ctrlKey:true,cancelable:true,bubbles:true}));
    });
    assert(await page.evaluate(()=>window.modified && !document.querySelector('dialog[open]')));
    const widths=[];
    for(const size of ['S','M','L','XL']) {
      catalog=configured(size==='S'?'auto':'sombre',true,size);
      await page.emulateMedia({reducedMotion:'reduce',colorScheme:'dark'});
      await ready();
      assert.equal(await q('html').getAttribute('data-theme'),'sombre');
      assert.equal((await geometry(page,31)).cpu.size,first.cpu.size);
      await cpu.click();
      const panel=q('dialog[open]');
      widths.push((await panel.boundingBox()).width);
      assert(await panel.evaluate(n=>n.getAnimations().length===0 && n.scrollWidth<=n.clientWidth+1));
      if(size==='M') await capture('fenetre');
      await close();
    }
    if(viewport==='desktop') assert(widths.every((w,i)=>!i||w>widths[i-1]));
    if(viewport==='portrait') {
      // La cinquième rangée existe déjà en portrait. Attendre la nouvelle
      // disposition, indépendamment de la hauteur que l'on va contrôler.
      const rowsReady = async count=>{
        await page.waitForFunction(n=>document.querySelectorAll('nav > div:not([hidden])').length===n,count);
        await q('nav > div:not([hidden])').nth(count-1).waitFor();
      };
      await q('nav [data-key=bookorbit]').click();
      await q('dialog .slide').first().waitFor();
      await page.setViewportSize({width:844,height:390});
      await rowsReady(5);
      await q('dialog .gallery-picker').waitFor();
      await close();
      assert(await q('nav [data-key=bookorbit]').evaluate(n=>n===document.activeElement));
      assert.equal(Object.keys(await geometry(page,31)).indexOf('cpu'),2);
      await page.setViewportSize({width:390,height:844});
      await rowsReady(9);
      assert.equal(Object.keys(await geometry(page,31)).indexOf('cpu'),0);
      assert(await q('nav [data-key=bookorbit]').evaluate(n=>n===document.activeElement));
    }
    catalog=configured('auto',false,'M',true);
    await page.emulateMedia({colorScheme:'light'});
    await ready();
    assert.equal(await q('html').getAttribute('data-theme'),'clair');
    await geometry(page,31);
    await page.keyboard.press('PageDown');
    await geometry(page,6);
    assert(await q('nav > div:not([hidden]) .caption').evaluateAll(nodes=>
      nodes.every(node=>node.scrollWidth<=node.clientWidth+1 && node.scrollHeight<=node.clientHeight+1)));
    await capture('suite');
    await page.keyboard.press('PageDown');
    await geometry(page,14);
    const longest=q('nav [data-key=outil-6]');
    assert((await longest.getAttribute('aria-label')).includes('W'.repeat(120)));
    assert(await longest.locator('.caption').evaluate(n=>{
      const height=parseFloat(getComputedStyle(n).lineHeight);
      const box=n.getBoundingClientRect();
      return n.classList.contains('extended') && box.height>height &&
        box.height<=height*2+1 && n.scrollWidth<=n.clientWidth+1;
    }),'Titre long sur deux lignes au maximum');
    await longest.focus();
    await page.keyboard.press('Shift+F10');
    assert.equal(await menu.locator('strong').innerText(),'W'.repeat(120));
    await page.keyboard.press('Escape');
    assert(await longest.evaluate(n=>n===document.activeElement));
    if(viewport==='desktop') {
      await page.keyboard.press('PageUp');
      await page.keyboard.press('PageUp');
      const t=index.timestamp;
      // Une ancienne publication peut ignorer le statut par application.
      // Le diagnostic local de la rubrique reste alors la seule référence.
      assert.deepEqual(await page.evaluate(async at=>{
        const {status}=await import('/portal/preferences.js');
        const shared={stale:{additions:at-1},status:{additions:{state:'stale'}}};
        return [{at},{at,partial:true},{at,stale:true},{expired:true}].map(sample=>
          status(shared,'bookorbit','additions',sample).label);
      },t),['À jour','Données partielles','Relevé ancien','Relevé expiré']);
      for(const state of ['waiting','unconfigured']) {
        const info=await page.evaluate(async state=>{
          const {status}=await import('/portal/preferences.js');
          const data={status:{bookorbit:{state,lastSuccess:null,attempt:null}},stale:{additions:117}};
          return status(data,'bookorbit','additions');
        },state);
        assert.equal(info.state,state);
        assert.equal(info.success,null);
      }
      for(const [state,label] of [['partial','Données partielles'],['waiting','En attente'],
        ['unconfigured','Non configuré'],['unavailable','Données indisponibles']]) {
        const partial=state==='partial';
        snapshot={...index,status:{bookorbit:{state,attempt:t,lastSuccess:partial?t:null}},
          galleryStatus:partial?{...index.galleryStatus,Comics:{at:t-3620,expired:true,stale:true}}:
            {Films:{at:t,expired:false,stale:false}}};
        if(state==='waiting') {
          delete snapshot.galleryStatus;
          snapshot.stale={...index.stale,additions:t-15};
        }
        await ready();
        const book=q('nav [data-key=bookorbit]');
        await book.focus();
        await page.keyboard.press('Shift+F10');
        await menu.getByText('Informations').click();
        assert(await menu.getByText(label,{exact:true}).isVisible(),state);
        await page.keyboard.press('Escape');
        // Dans ces deux états les livres restent consultables. La fraîcheur
        // peut apparaître avant l’image CSS. Une nouvelle navigation à cet
        // instant annulerait la requête du scénario précédent.
        if (partial || state==='waiting') {
          const [image]=await Promise.all([
            page.waitForEvent('requestfinished',r=>r.url()===origin+'/portal/boitier-livre.webp'),
            book.click()
          ]);
          assert((await image.response())?.ok());
        } else await book.click();
        await q('dialog .freshness').filter({hasText:label}).waitFor();
        if(!partial) assert.equal(await q('dialog .readings time').count(),0);
        await close();
      }
      snapshot={...index,status:{cpu:{state:'fresh',attempt:t-3620,lastSuccess:t-3620}},
        observed:{...index.observed,system:t-3620}};
      await ready();
      await cpu.click({button:'right'});
      await menu.getByText('Informations').click();
      assert(await menu.getByText('Données indisponibles',{exact:true}).isVisible());
      await page.keyboard.press('Escape');
    }
    assert.deepEqual(errors,[]);
  } finally {await context.close()}
}

(async()=>{
  const playwright=require('playwright');
  const failures=[];
  for(const name of ['webkit','chromium']) {
    const browser=await playwright[name].launch();
    try {
      for(const viewport of Object.keys(viewports)) {
        try {
          await exercise(browser,name,viewport);
          console.log(name,viewport,'30 puis 31 cadrans, pages et fenêtres');
        } catch(e) {
          failures.push([name,viewport,e.message]);
        }
      }
    } finally {await browser.close()}
  }
  assert.deepEqual(failures,[]);
})().catch(error=>{console.error(error);process.exitCode=1});
