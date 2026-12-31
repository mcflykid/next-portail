'use strict';
// node tests/interaction-reliability.cjs DEMO
const assert = require('node:assert/strict');
const {test} = require('node:test');
const fs = require('node:fs');
const path = require('node:path');
const {createHash} = require('node:crypto');
const playwright = require('playwright');
const {origin,gridService,readCatalog} = require('./measure.cjs');

const root = fs.realpathSync(process.argv[2]);
assert.equal(fs.readFileSync(path.join(root, '.next-portal-rust'), 'utf8'), 'isolated');
const files = new Set(fs.readdirSync(root, {recursive:true}));
const read = name => fs.readFileSync(path.join(root, name), 'utf8');
const revision = value => createHash('sha256').update(JSON.stringify(value)).digest('hex').slice(0,20);
const refresh = page => page.evaluate(() => document.dispatchEvent(new Event('visibilitychange')));
const dismiss = async page => {
  await page.keyboard.press('Escape');
  await page.locator('dialog[open]').waitFor({state:'hidden'});
};

async function scenario(browser, run) {
  const page = await browser.newPage({viewport:{width:844,height:390}, isMobile:true,
    hasTouch:true, reducedMotion:'reduce', serviceWorkers:'block'});
  const errors = [];
  page.on('pageerror', e => errors.push(e.name));
  page.setDefaultTimeout(3500);
  const index = JSON.parse(read('cadrans.json'));
  const clock = new Date(index.timestamp * 1000);
  const state = {index, catalog:read('portal/modules.txt')};
  let published=state.catalog, grid=gridService(readCatalog(published));
  try {
    await page.clock.setFixedTime(clock);
    await page.context().routeWebSocket('**/*', socket => {
      errors.push('WebSocket bloqué');
      return socket.close();
    });
    await page.context().route('**/*', route => {
      const url = new URL(route.request().url());
      const name = url.pathname.slice(1) || 'index.html';
      const projected=/^(?:api|decors|themes)\//.test(name);
      if (url.origin===origin && route.request().method()==='GET' && projected) {
        // Un retrait redistribue les décors avant la prochaine lecture des positions.
        if (state.catalog!==published) {
          published=state.catalog;
          grid=gridService(readCatalog(published));
        }
        const body=grid.resolve(url.href);
        if(body) return route.fulfill({body,contentType:name==='api/positions'?'application/json':'image/webp',
          headers:{'Cache-Control':'no-store'}});
      }
      if (url.origin !== origin || route.request().method() !== 'GET' || projected || !files.has(name)) {
        errors.push('Requête hors démo');
        return route.abort();
      }
      if (name === 'cadrans.json') return route.fulfill({json:index,headers:{Date:clock.toUTCString()}});
      if (name === 'portal/modules.txt') return route.fulfill({body:state.catalog,contentType:'text/plain'});
      return route.fulfill({path:path.join(root,name)});
    });
    await run(page, state);
    assert.deepEqual(errors, []);
  } finally { await page.context().close(); }
}

async function galleries(page, state) {
  const groups = ['radarr','sonarr','deemix','bookorbit'];
  const gate = Promise.withResolvers();
  let requests = 0;
  await page.route(origin+'/modules/additions/widget.js*', async route => {
    requests++;
    await gate.promise;
    await route.fallback();
  });
  try {
    await page.goto(origin+'/', {waitUntil:'commit'});
    await page.locator('nav.ready').waitFor();
    const links = [];
    for (const id of groups) {
      const link = page.locator('nav a[data-key="'+id+'"]');
      assert.equal((await link.locator('.caption').innerText()).toLowerCase(),id);
      assert.equal(await link.getAttribute('aria-haspopup'), null);
      links.push(await link.elementHandle());
    }
    await links[0].focus();
    // L'import réussit après les deux délais, sans changement de visibilité ni de réseau.
    await page.waitForTimeout(5100);
    gate.resolve();
    await page.waitForFunction(() => document.querySelectorAll('nav [aria-haspopup]').length===21);
    assert.equal(await page.locator('nav [aria-haspopup]:not([data-key=alerts],[data-key=settings])').count(),19);
    assert.equal(requests, 1);
    assert(await links[0].evaluate(a=>a===document.activeElement));
    for (const [i,link] of links.entries()) {
      assert(await link.evaluate((a,id)=>a.isConnected && a.dataset.key===id && !!a.href,groups[i]));
      await link.click();
      await page.locator('dialog .slide').first().waitFor();
      await dismiss(page);
      assert(await link.evaluate(a=>a===document.activeElement));
    }
  } finally { gate.resolve(); }
  // Pendant qu'une autre fenêtre diffère le rechargement, ignorer le retardataire retiré.
  const second = Promise.withResolvers();
  await page.route(origin+'/modules/bookorbit/widget.js*', async route => {
    await second.promise;
    await route.fallback();
  });
  try {
    await page.reload({waitUntil:'commit'});
    await page.locator('nav.ready [data-key=cpu]').click();
    await page.locator('link[href*="/modules/clock/"]').waitFor({state:'attached'});
    state.catalog = state.catalog.replace(/^(bookorbit|clock) .*\n/gm,'');
    await refresh(page);
    await page.waitForFunction(() => !document.querySelector('link[href*="/modules/clock/"]') &&
      document.querySelector('dialog[open]'));
    const loaded = page.waitForResponse(origin+'/modules/bookorbit/widget.js*');
    second.resolve();
    await (await loaded).finished();
    await page.evaluate(()=>new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve))));
    assert.equal(await page.locator('nav [data-key=bookorbit][aria-haspopup]').count(),0);
    await page.waitForFunction(()=>document.querySelectorAll('nav .hex-decor img:not([hidden])').length===6);
  } finally { second.resolve(); }
}

// Le même YAML peut perdre l’autorisation côté BookOrbit. Plex publie encore
// des films. Le navigateur doit retirer immédiatement l’ancienne fiche commune.
async function revokedBooks(page,{index}) {
  const name=origin+'/nouveautes.json?*';
  const gate=Promise.withResolvers();
  let active=true;
  const previous=JSON.parse(read('nouveautes.json'));
  previous.BD=[{title:'Ouvrage retiré',stamp:index.timestamp-18,ref:'1234567890abcdeffedc'}];
  const next={Films:previous.Films};
  index.versions.additions=revision(previous);
  index.catalogScopes={...index.catalogScopes,additions:'aabbccddeeff1122'};
  index.galleryStatus={BD:{at:index.timestamp-18},Films:{at:index.timestamp-12}};
  await page.route(name,async route=>{
    if(active) return route.fulfill({json:previous});
    await gate.promise;
    await route.fulfill({status:503});
  });
  const old=page.getByText('Ouvrage retiré',{exact:true});
  try {
    await page.goto(origin+'/');
    await page.locator('nav.ready [data-key=bookorbit]').click();
    await old.waitFor();
    active=false;
    delete index.galleryStatus.BD;
    index.versions.additions=revision(next);
    index.catalogScopes.additions='1122334455667788';
    const requested=page.waitForRequest(name);
    await refresh(page);
    await requested;
    assert.equal(await old.count(),0,'ancien ouvrage encore visible pendant la lecture');
    assert.equal(await page.locator('dialog .slide').count(),0);
    gate.resolve();
    await page.getByText(/Chargement impossible/).waitFor();
    assert.equal(await old.count(),0,'retour à une fiche dont l’autorisation est révoquée');
    await dismiss(page);
    await page.unroute(name);
    await page.route(name,route=>route.fulfill({json:next}));
    await page.locator('nav.ready [data-key=radarr]').click();
    await page.locator('dialog .slide').first().waitFor();
    assert.equal(await old.count(),0);
  } finally { gate.resolve(); }
}

const weatherURL=origin+'/meteo.json';
function weatherSample(index) {
  const sample=JSON.parse(read('meteo.json'));
  sample.temp=31;
  sample.celebration='Fête témoin';
  sample.hours[0].rain=87;
  sample.hours[0].time=index.timestamp+600;
  sample.sun={[sample.date]:[index.timestamp-1800,index.timestamp+3600]};
  index.weatherRevision=revision(sample);
  index.catalogScopes={...index.catalogScopes,weather:'1122334455667788'};
  index.status={...index.status,weather:{state:'fresh',attempt:index.timestamp,lastSuccess:index.timestamp}};
  return sample;
}

async function openWeather(page) {
  await page.goto(origin+'/');
  const dial=page.locator('nav.ready [data-key=weather]');
  await dial.click();
  await page.locator('dialog .weather-now strong').filter({hasText:'31°'}).waitFor();
  assert.match(await dial.getAttribute('aria-description'),/87 %/);
  assert.match(await page.locator('dialog section').textContent(),/Fête témoin/);
  return dial;
}

async function noWeather(page,dial) {
  assert.equal(await dial.locator('b').textContent(),'—');
  assert.equal(await dial.getAttribute('aria-label'),'Météo, indisponible');
  assert.equal(await dial.getAttribute('aria-description'),null);
  assert.equal(await dial.getAttribute('title'),'');
  assert.equal(await dial.evaluate(b=>b.classList.contains('rain-soon')),false);
  assert.equal(await page.locator('dialog .weather-now,dialog .hours,dialog [data-solar]').count(),0);
  assert.doesNotMatch(await page.locator('dialog section').textContent(),/Fête témoin|Dernier relevé/);
}

async function withdrawWeather(page,index) {
  delete index.catalogScopes.weather;
  delete index.weatherRevision;
  delete index.observed.weather;
  index.status.weather={state:'unconfigured',attempt:null,lastSuccess:null};
  // Ce second cadran confirme que le nouvel index est appliqué, même en cas de régression météo.
  index.system.cpu=53;
  index.vpn='stopped';
  await refresh(page);
  await page.locator('nav [data-key=cpu] b').filter({hasText:'53 %'}).waitFor({state:'attached'});
  assert.doesNotMatch(await page.locator('nav [data-key=airvpn]').getAttribute('aria-label'),/Arrêté|Gluetun/);
}

async function revokedWeather(page,{index}) {
  const sample=weatherSample(index);
  let requests=0;
  await page.route(weatherURL,route=>{
    requests++;
    return route.fulfill({json:sample});
  });
  const dial=await openWeather(page);
  const freshness=page.locator('dialog header .freshness');
  await withdrawWeather(page,index);
  await noWeather(page,dial);
  const unavailable=page.getByText('Météo indisponible',{exact:true});
  await unavailable.waitFor();
  const withdrawn=await freshness.textContent();
  await dismiss(page);
  assert(await dial.evaluate(b=>b===document.activeElement));
  await dial.click();
  await unavailable.waitFor();
  assert.equal(requests,1);
  // La même révision peut être autorisée de nouveau, après une nouvelle lecture.
  index.catalogScopes.weather='8877665544332211';
  index.weatherRevision=revision(sample);
  index.observed.weather=index.timestamp;
  index.status.weather={state:'fresh',attempt:index.timestamp,lastSuccess:index.timestamp};
  await refresh(page);
  await page.locator('dialog .weather-now').waitFor();
  assert.equal(requests,2);
  assert.deepEqual([withdrawn,await freshness.textContent()],['Non configuré','']);
}

async function lateWeather(page,{index}) {
  const sample=weatherSample(index);
  const gate=Promise.withResolvers();
  await page.route(weatherURL,async route=>{
    await gate.promise;
    await route.fulfill({json:sample});
  });
  try {
    const pending=page.waitForRequest(weatherURL);
    await page.goto(origin+'/',{waitUntil:'domcontentloaded'});
    const dial=page.locator('nav.ready [data-key=weather]');
    await dial.click();
    const request=await pending;
    await page.getByText(/Chargement des prévisions/).waitFor();
    await withdrawWeather(page,index);
    gate.resolve();
    assert.equal((await request.response())?.status(),undefined,'La lecture retirée doit être annulée');
    await page.getByText('Météo indisponible',{exact:true}).waitFor();
    await noWeather(page,dial);
  } finally { gate.resolve(); }
}

async function outageWeather(page,{index}) {
  const sample=weatherSample(index);
  let available=true;
  await page.route(weatherURL,route=>route.fulfill(available?{json:sample}:{status:503}));
  const dial=await openWeather(page);
  available=false;
  index.weatherRevision=revision({...sample,temp:32});
  const failed=page.waitForResponse(weatherURL);
  await refresh(page);
  const response=await failed;
  assert.equal(response.status(),503);
  await response.finished();
  assert.equal(await dial.locator('b').textContent(),'31°');
  assert.equal(await page.locator('dialog .weather-now strong').textContent(),'31°');
}

async function rotatedWeather(page,{index}) {
  const sample=weatherSample(index);
  const gate=Promise.withResolvers();
  let requests=0;
  await page.route(weatherURL,async route=>{
    if(++requests===1) return route.fulfill({json:sample});
    await gate.promise;
    await route.fulfill({status:503});
  });
  try {
    const dial=await openWeather(page);
    // Même empreinte annoncée, mais autre origine. Effacer dès l'index.
    index.catalogScopes.weather='8877665544332211';
    const next=page.waitForRequest(weatherURL);
    await refresh(page);
    await next;
    await noWeather(page,dial);
    gate.resolve();
    await page.getByText('Météo indisponible',{exact:true}).waitFor();
    await noWeather(page,dial);
    assert.equal(requests,2);
  } finally { gate.resolve(); }
}

async function legacyWeather(page,{index}) {
  const sample=weatherSample(index);
  delete index.catalogScopes;
  delete index.status;
  await page.route(weatherURL,route=>route.fulfill({json:sample}));
  const dial=await openWeather(page);
  sample.temp=32;
  index.weatherRevision=revision(sample);
  await refresh(page);
  await page.locator('dialog .weather-now strong').filter({hasText:'32°'}).waitFor();
  assert.equal(await dial.locator('b').textContent(),'32°');
}

async function retiredWeather(page,state) {
  const sample=weatherSample(state.index);
  await page.route(weatherURL,route=>route.fulfill({json:sample}));
  const dial=await openWeather(page);
  await dismiss(page);
  await page.locator('nav.ready [data-key=cpu]').click();
  const close=page.locator('dialog[open][data-module=cpu] header button');
  await close.focus();
  const neighbors=()=>dial.evaluate(b=>[...b.parentElement.children].filter(n=>n!==b)
    .map(n=>n.getBoundingClientRect().x));
  const before=await neighbors();
  const catalog=state.catalog;
  state.catalog=catalog.replace(/^weather .*\n/m,'');
  await refresh(page);
  await page.locator('link[href*="/modules/weather/"]').waitFor({state:'detached'});
  assert.equal(await page.locator('dialog[open][data-module=cpu] .chart').count(),2);
  await dial.waitFor({state:'hidden'});
  assert.equal(await dial.filter({hasText:'31°'}).count(),0);
  assert.equal(await page.locator('nav [data-key=weather][aria-description]').count(),0);
  assert.deepEqual(await neighbors(),before);
  assert(await close.evaluate(b=>b===document.activeElement));
  state.catalog=catalog;
  const reset=page.waitForEvent('framenavigated');
  await page.keyboard.press('Escape');
  await reset;
  await dial.click();
  await page.locator('dialog .weather-now strong').filter({hasText:'31°'}).waitFor();
}

async function calendar(page, state) {
  const {index, catalog} = state;
  const [day] = JSON.parse(read('details-releases.json'))[0];
  const pending = Promise.withResolvers();
  const replacement = Promise.withResolvers();
  let rows = [[day,'Film','Première séance',null]];
  index.versions.releases = revision(rows);
  await page.route(origin+'/details-releases.json?*',async route=>{
    const value = rows;
    if (value[0][2]==='Ancien catalogue') await pending.promise;
    if (value[0][2]==='Nouvelle séance') await replacement.promise;
    await route.fulfill({json:value});
  });
  try {
    await page.goto(origin+'/');
    await page.locator('nav.ready [data-key=releases]').click();
    await page.getByText('Première séance').waitFor();
    rows = [[day,'Film','Ancien catalogue',null]];
    index.versions.releases = revision(rows);
    const requested = page.waitForRequest(origin+'/details-releases.json?*');
    await refresh(page);
    await requested;
    index.catalogScopes.releases = [false,true];
    rows = [[day,'Série','Nouvelle séance',null]];
    index.versions.releases = revision(rows);
    const next = page.waitForRequest(origin+'/details-releases.json?*');
    await refresh(page);
    await next;
    pending.resolve();
    assert.equal(await page.getByText('Première séance').count(),0,'Ancien fournisseur retiré');
    replacement.resolve();
    await page.getByText('Nouvelle séance').waitFor();
    assert.equal(await page.locator('dialog .movie').count(),0);
    await page.locator('.week button:enabled').focus();
    const reset = page.waitForEvent('framenavigated');
    state.catalog = catalog.replace(/^(releases|radarr|sonarr) .*\n/gm,'');
    await refresh(page);
    await reset;
    await page.locator('nav.ready').waitFor();
    assert.equal(await page.locator('nav [data-key=releases],dialog[open]').count(),0);
    await page.waitForFunction(()=>document.querySelectorAll('nav .hex-decor img:not([hidden])').length===8);
    state.catalog = catalog;
    await refresh(page);
    await page.locator('nav.ready [data-key=releases]').click();
    await page.getByText('Nouvelle séance').waitFor();
    assert.equal(await page.locator('.week button:enabled').getAttribute('data-day'),day);
  } finally { pending.resolve(); replacement.resolve(); }
}

async function icons(page, state) {
  const broken = ['Seerr.svg','seerr.SVG','seerr.jpeg',undefined,['seerr.svg']];
  // Le serveur compte toujours Seerr. Seul le navigateur écarte sa fiche
  // mal formée. Son sixième décor doit donc recevoir une 404 sans image.
  const missing=origin+'/decors/espace/06.webp';
  assert.equal(gridService(readCatalog(state.catalog)).resolve(missing),undefined);
  let refusals=0;
  await page.route(missing,route=>{
    const request=route.request();
    if (request.url()!==missing || request.method()!=='GET' || request.resourceType()!=='image')
      return route.fallback();
    refusals++;
    return route.fulfill({status:404,body:'',headers:{'Cache-Control':'no-store'}});
  });
  for (const [i,icon] of broken.entries()) {
    state.catalog = state.catalog.replace(/^seerr (.+)$/m, (_,encoded)=>{
      const value = JSON.parse(Buffer.from(encoded,'base64'));
      return 'seerr '+Buffer.from(JSON.stringify({...value,icon})).toString('base64');
    });
    await page.goto(origin+'/');
    await page.locator('nav.ready').waitFor();
    assert.equal(await page.locator('nav img[src*="/modules/seerr/"]').count(),0,String(icon));
    assert.equal(await page.locator('nav [data-key=seerr]').count(),0,String(icon));
    await page.waitForFunction(()=>document.querySelectorAll('nav .hex-decor img').length===5 &&
      !document.querySelector('nav .hex-decor img[hidden]'));
    assert.equal(await page.locator('nav .hex-decor').count(),6);
    assert.equal(refusals,i+1);
  }
}

async function failedLoad(page) {
  for (const [id,resource] of [['weather','meteo.json'],['plex','details-plex.json'],['bookorbit','nouveautes.json']]) {
    const gate = Promise.withResolvers();
    const url = origin+'/'+resource+'*';
    await page.route(url,async route=>{
      await gate.promise;
      await route.fulfill({status:503});
    });
    try {
      const requested = page.waitForRequest(url);
      await page.goto(origin+'/', {waitUntil:'domcontentloaded'});
      const trigger = page.locator('nav.ready [data-key='+id+']');
      await trigger.click();
      await requested;
      const close = page.getByRole('button',{name:'Fermer',exact:true});
      const {x,y,width,height} = await close.boundingBox();
      await page.mouse.move(x+width/2,y+height/2);
      await page.mouse.down();
      gate.resolve();
      await page.locator('dialog section').filter({hasText:/Météo indisponible|Chargement impossible/}).waitFor();
      const after = await close.boundingBox();
      assert(Math.hypot(after.x-x,after.y-y)<=1, id);
      await page.mouse.up();
      await page.locator('dialog[open]').waitFor({state:'hidden'});
      assert(await trigger.evaluate(b=>b===document.activeElement));
    } finally {
      gate.resolve();
      await page.unroute(url);
    }
  }
}

// Une fiche lente peut aussi compléter le titre (mois de Sorties). Vérifier
// la position de la commande et du cadre, y compris au retour du réseau.
async function lateDetails(page, {index}) {
  await page.setViewportSize({width:390,height:844});
  const shifts = {};
  const bounds = () => page.locator('dialog').evaluate(panel => {
    const {x,y} = panel.querySelector('header button').getBoundingClientRect();
    return {x,y,height:panel.getBoundingClientRect().height};
  });
  for (const [id,resource,loaded] of [
    ['releases','details-releases.json','.week'],
    ['seerr','details-requests.json','.request'],
    ...['radarr','sonarr','deemix'].map(id=>[id,'nouveautes.json','.slide']),
    ['airvpn','cadrans.json','.exit-map']
  ]) {
    const url = origin+'/'+resource+'*';
    const gate = Promise.withResolvers();
    const vpn = index.vpn;
    if (id==='airvpn') delete index.vpn;
    else await page.route(url,async route=>{
      await gate.promise;
      return route.fallback();
    });
    try {
      await page.goto(origin+'/', {waitUntil:'domcontentloaded'});
      const trigger = page.locator('nav.ready [data-key='+id+']');
      await trigger.click();
      await page.locator('dialog[open]').waitFor();
      assert.equal(await page.locator('dialog '+loaded).count(),0);
      const before = await bounds();
      if (id==='airvpn') {
        index.vpn = vpn;
        await refresh(page);
      } else gate.resolve();
      await page.locator('dialog '+loaded).waitFor();
      const after = await bounds();
      if (Math.hypot(after.x-before.x,after.y-before.y)>1 || Math.abs(after.height-before.height)>1) {
        shifts[id] = {before,after};
      }
      await dismiss(page);
      assert(await trigger.evaluate(b=>b===document.activeElement));
    } finally {
      gate.resolve();
      if (id!=='airvpn') await page.unroute(url);
    }
  }
  assert.deepEqual(shifts,{});
}

async function plexLandscape(page) {
  await page.goto(origin+'/');
  await page.locator('nav.ready button[data-key=plex]').click();
  const buttons = page.locator('.plex-controls button');
  await buttons.last().waitFor();
  assert(await buttons.evaluateAll(nodes => nodes.every(node=>{
    const r=node.getBoundingClientRect();
    return [r.top+1,r.bottom-1].every(y=>node.contains(document.elementFromPoint(r.x+r.width/2,y)));
  })), 'Commandes Plex entièrement visibles en paysage');
}

async function plex(page, {index}) {
  const [movie] = JSON.parse(read('details-plex.json'));
  let rows;
  function streams(count, extra={}) {
    rows = Array.from({length:count},()=>({...movie}));
    index.plex = rows.map(()=>({playing:!extra.buffering,paused:false,buffering:false,...extra}));
    index.versions.plex = revision(rows);
    delete index.playback;
  }
  await page.route(origin+'/details-plex.json?*',route=>route.fulfill({json:rows}));
  streams(10);
  await page.goto(origin+'/');
  const dial = page.locator('nav.ready button[data-key=plex]');
  await dial.click();
  const buttons = page.locator('.plex-controls button');
  await buttons.last().waitFor();
  assert.equal(await page.locator('.plex-controls [aria-current]').count(),10);
  await buttons.last().focus();
  await page.keyboard.press('Enter');
  streams(11);
  await refresh(page);
  await page.locator('.plex-controls span').filter({hasText:'2 / 11'}).waitFor();
  assert(await buttons.last().evaluate(b=>b===document.activeElement));
  // Le retrait des titres et durées ne doit pas prolonger la lecture.
  streams(1);
  index.observed.plex=index.timestamp-70;
  await refresh(page);
  await page.locator('.plex-state').filter({hasText:'Relevé ancien'}).waitFor();
  assert.equal(await page.locator('.player .playing,.player .plex-progress').count(),0);
  assert.equal(await dial.locator('b').count(),0);
  index.observed.plex=index.timestamp;
  await refresh(page);
  await page.locator('.plex-state').filter({hasText:'En lecture'}).waitFor();
  assert.equal(await dial.locator('b').textContent(),'1 lecture');
  streams(1,{buffering:true});
  await refresh(page);
  await page.locator('.plex-state').filter({hasText:'Chargement'}).waitFor();
  assert(await page.locator('dialog header button').evaluate(b=>b===document.activeElement));
  assert.equal(await dial.getAttribute('aria-label'),'Plex');
  assert.equal(await dial.locator('b').count(),0);
  streams(1,{playing:false});
  await refresh(page);
  await page.locator('.plex-state').filter({hasText:'État inconnu'}).waitFor();
  assert.equal(await dial.locator('b').count(),0);
  streams(1,{playing:false,paused:true});
  await refresh(page);
  await page.getByText('En pause').waitFor();
  index.stale.plex = index.timestamp-70;
  await refresh(page);
  await page.locator('.plex-state').filter({hasText:'Relevé ancien'}).waitFor();
  delete index.stale.plex;
  streams(0);
  await refresh(page);
  await page.getByText('Aucune lecture en cours').waitFor();
  await dismiss(page);
  const shortcut = page.locator('nav a:has(img[src$="/plex.svg"])');
  assert(await shortcut.evaluate(a=>a===document.activeElement && !!a.href && !a.hasAttribute('aria-haspopup')));
  streams(2);
  await refresh(page);
  await dial.waitFor();
  assert(await dial.evaluate(b=>b===document.activeElement));
  await dial.click();
  await buttons.first().focus();
  delete index.plex;
  delete index.versions.plex;
  await refresh(page);
  await page.getByText('Données indisponibles').waitFor();
  assert(await page.locator('dialog header button').evaluate(b=>b===document.activeElement));
  await dismiss(page);
  assert(await shortcut.evaluate(a=>a===document.activeElement));
}

// La fiche est déjà disponible. Simuler 26 ms de calcul du cadre dans la
// seule pile synchrone d’ouverture, sans changer l’horloge des animations.
async function plexBusyFrame(page,{index}) {
  await page.emulateMedia({reducedMotion:'no-preference'});
  await page.goto(origin+'/');
  const dial=page.locator('nav.ready [data-key=plex][aria-haspopup]');
  await dial.waitFor();
  await page.evaluate(async version=>{
    const {readSheet}=await import('/portal/cache.js');
    await readSheet('plex',version,'details-plex');
    const panel=document.querySelector('dialog');
    const open=panel.showModal.bind(panel);
    panel.showModal=()=>{
      open();
      delete panel.showModal;
      const now=performance.now;
      performance.now=()=>now.call(performance)+26;
      queueMicrotask(()=>{performance.now=now});
    };
    panel.addEventListener('portal:opened',()=>{
      window.plexAtArrival={mounted:!!panel.querySelector('.player'),module:panel.dataset.module};
    },{once:true});
  },index.versions.plex);
  await dial.tap();
  await page.waitForFunction(()=>window.plexAtArrival && document.querySelector('dialog .player'));
  assert.deepEqual(await page.evaluate(()=>window.plexAtArrival),{mounted:false,module:'plex'});
  await dismiss(page);
  assert(await dial.evaluate(button=>document.activeElement===button));
}

// Garder les vraies animations, mais retenir leurs notifications de fin.
// WebKit peut signaler une animation terminée sans libérer la fenêtre.
async function lostAnimationSignal(page) {
  await page.emulateMedia({reducedMotion:'no-preference'});
  await page.goto(origin+'/');
  const trigger = page.locator('nav.ready [data-key=bookorbit][aria-haspopup]');
  await trigger.waitFor();
  await page.evaluate(()=>{
    const dialog = document.querySelector('dialog');
    const animate = dialog.animate.bind(dialog);
    window.delayed = [];
    dialog.animate = (frames,options)=>{
      const animation = animate(frames,options);
      animation.finished.catch(()=>{});
      const held = new Promise(resolve=>window.delayed.push({duration:options.duration,resolve}));
      Object.defineProperty(animation,'finished',{value:held});
      if (window.delayed.length===2) delete dialog.animate;
      return animation;
    };
  });
  await trigger.click();
  const panel = page.locator('dialog[open]');
  await page.locator('dialog[open]:not(.moving)').waitFor({timeout:900});
  await page.locator('dialog[open] header button[aria-label="Fermer"]').click();
  await panel.waitFor({state:'hidden',timeout:900});
  assert.deepEqual(await page.evaluate(()=>window.delayed.map(d=>d.duration)),[240,200]);
  assert(await trigger.evaluate(node=>document.activeElement===node));
  assert.equal(await page.locator('dialog section > *').count(),0);
  await trigger.click();
  await panel.waitFor();
  await page.evaluate(()=>window.delayed.forEach(d=>d.resolve()));
  await page.locator('dialog[open]:not(.moving)').waitFor();
  assert(await panel.evaluate(dialog=>dialog.contains(document.activeElement)));
  await dismiss(page);
}

// Isoler la dépendance à la variable d’arrivée. La laisser figée au
// retour ne doit empêcher ni la réduction du panneau ni son fondu.
async function frozenReturn(page) {
  await page.emulateMedia({reducedMotion:'no-preference'});
  await page.goto(origin+'/');
  const trigger=page.locator('nav.ready [data-key=cpu][aria-haspopup]');
  await trigger.click();
  await page.locator('dialog[open]:not(.moving)').waitFor();
  const initial=await page.evaluate(()=>{
    const dialog=document.querySelector('dialog');
    const animate=dialog.animate.bind(dialog);
    const samples=window.returnSamples=[];
    dialog.animate=(frames,options)=>{
      if(options.duration!==200) return animate(frames,options);
      const fixed=frames.map(frame=>({...frame,'--arrival':'1'}));
      const back=animate(fixed,options);
      requestAnimationFrame(function measure(){
        if(!dialog.open || !dialog.classList.contains('closing')) return;
        const opacity=Number(getComputedStyle(dialog).opacity);
        samples.push({opacity,width:dialog.getBoundingClientRect().width});
        requestAnimationFrame(measure);
      });
      return back;
    };
    return dialog.getBoundingClientRect().width;
  });
  await dismiss(page);
  const samples=await page.evaluate(()=>window.returnSamples);
  assert(samples.some(s=>s.width>0 && s.width<initial-1 && s.opacity<1),
    'La fenêtre doit rétrécir et disparaître même si la variable reste figée');
  assert(await trigger.evaluate(button=>document.activeElement===button));
}

for (const engine of ['webkit','chromium']) {
  test(engine, async t => {
    const browser = await playwright[engine].launch();
    try {
      for (const run of [galleries,revokedBooks,revokedWeather,lateWeather,outageWeather,rotatedWeather,legacyWeather,
        retiredWeather,calendar,icons,failedLoad,lateDetails,plexLandscape,plex,plexBusyFrame,lostAnimationSignal,frozenReturn]) {
        await t.test(run.name,()=>scenario(browser,run));
      }
    } finally { await browser.close(); }
  });
}
