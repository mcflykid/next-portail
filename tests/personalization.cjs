'use strict';
// node tests/personalization.cjs DEMO DOSSIER_NEUF
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const {prepare,localPage,origin,viewports} = require('./measure.cjs');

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
      id:'outil-'+i,nom:'Ressource '+(i+1),categorie:i<6?'accueil':'liens',ordre:i<6?32+i:i-5,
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
  signal.addEventListener('abort',()=>{window.voiceStopped=true},{once:true});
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
          Math.abs(r.width-r.height)<1 && node.querySelector('.caption').getBoundingClientRect().bottom<=innerHeight+1};
    }
    return {keys,overflow:main.scrollHeight-main.clientHeight,horizontal:main.scrollWidth-main.clientWidth};
  });
  assert(layout.overflow<=1,'Défilement vertical '+layout.overflow+' px');
  assert(layout.horizontal<=1,'Défilement horizontal '+layout.horizontal+' px');
  assert.equal(Object.keys(layout.keys).length,count);
  for (const [id,r] of Object.entries(layout.keys)) assert(r.fits,id);
  if (count>=30) {
    const {clock,plex}=layout.keys;
    assert(Math.abs(clock.y-plex.y)<1 && plex.x>clock.x && plex.x-clock.x<clock.size*2.7,'Couple central');
  }
  return layout.keys;
}

async function exercise(browser,engine,viewport) {
  const errors=[];
  const {page,context}=await localPage(browser,demo,viewport,errors,()=>{});
  const q = s=>page.locator(s);
  const close = async ()=>{
    await page.keyboard.press('Escape');
    await q('dialog[open]').waitFor({state:'hidden'});
  };
  const capture = async name=>page.screenshot({path:path.join(demo.destination,engine+'-'+viewport+'-'+name+'.png')});
  const ready = async ()=>{
    await page.goto(origin+'/');
    await q('nav.ready').waitFor();
    await q('nav').evaluate(n=>Promise.all(n.getAnimations().map(a=>a.finished)));
  };
  try {
    await ready();
    await capture('historique');
    const baseline=await geometry(page,30);
    let catalog=configured('clair',false,'S');
    let reads=0;
    await page.route(origin+'/portal/modules.txt',r=>r.fulfill({body:catalog,contentType:'text/plain'}));
    await page.route(origin+'/modules/alerts/widget.js*',r=>r.fulfill({body:alerts,contentType:'text/javascript'}));
    await page.route(origin+'/cadrans.json',r=>{
      reads++;
      return r.fulfill({json:{...index,status:{cpu:{state:'partial',attempt:index.timestamp,lastSuccess:index.timestamp-10}}}});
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
    assert(await page.evaluate(()=>window.voiceStopped && !window.oldAction('weather') &&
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
    await page.keyboard.press('ArrowRight');
    const links=await geometry(page,2);
    const portrait=viewport==='portrait'||viewport==='compact';
    assert.equal(links['fiche-0'].x>links['fiche-1'].x,portrait);
    await capture('liens');
    await page.reload();
    await q('nav.ready').waitFor();
    await geometry(page,2);
    // Playwright ne fournit pas de molette matérielle sur WebKit mobile.
    if(engine==='webkit' && viewport!=='desktop') {
      await page.evaluate(()=>window.dispatchEvent(new WheelEvent('wheel',{deltaX:-120,cancelable:true})));
    } else await page.mouse.wheel(-120,0);
    await q('nav [data-key=cpu]').waitFor();
    const zoom=await cpu.locator('.bubble').boundingBox();
    await page.keyboard.press('+');
    assert((await cpu.locator('.bubble').boundingBox()).width>zoom.width);
    await page.keyboard.press('0');
    await geometry(page,31);
    if(viewport!=='desktop') {
      await q('#pages button:last-child').tap();
      await geometry(page,2);
      await q('#pages button:first-child').tap();
      await geometry(page,31);
    }
    if(engine==='chromium' && viewport!=='desktop') {
      const cdp=await context.newCDPSession(page);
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
      await page.keyboard.press('ArrowLeft');
      await geometry(page,31);
      const fingers=span=>[{x:w/2-span,y:h/2},{x:w/2+span,y:h/2}];
      await send('touchStart',...fingers(30));
      await send('touchMove',...fingers(60));
      await send('touchEnd');
      assert((await cpu.locator('.bubble').boundingBox()).width>width*1.5);
      await page.keyboard.press('0');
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
      await q('nav [data-key=bookorbit]').click();
      await q('dialog .slide').first().waitFor();
      await page.setViewportSize({width:844,height:390});
      await q('nav > div:not([hidden])').nth(4).waitFor();
      await q('dialog .gallery-picker').waitFor();
      await close();
      assert(await q('nav [data-key=bookorbit]').evaluate(n=>n===document.activeElement));
      await geometry(page,31);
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
