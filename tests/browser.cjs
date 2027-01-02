const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const {createHash} = require('node:crypto');
const playwright = require('playwright');
const root = path.resolve(process.argv[2]);
assert.equal(fs.readFileSync(path.join(root, '.next-portal-rust'), 'utf8'), 'isolated');

const groups = {
  radarr: ['Films'], sonarr: ['Séries'], bookorbit: ['BD', 'Comics', 'Livres', 'Manga'], deemix: ['Albums']
};
const calendarDays = {'2026-01-01':2,'2026-12-31':3};

async function weatherCurve(page) {
  const chart=page.locator('dialog .hours');
  await chart.waitFor();
  const {hours}=JSON.parse(fs.readFileSync(path.join(root,'meteo.json')));
  const timeZone=await page.locator('html').getAttribute('data-zone');
  const hour=new Intl.DateTimeFormat('fr-FR',{timeZone,hour:'2-digit',hourCycle:'h23'});
  const labels=await chart.locator(':scope > div:not(.curve)').evaluateAll(cells=>cells.map(cell=>[
    parseInt(cell.querySelector('span').textContent,10),cell.querySelector('b').textContent
  ]));
  assert.equal(labels.length,8);
  assert.deepEqual(labels,hours.slice(0,8).map(h=>[parseInt(hour.format(h.time*1000),10),h.temp+'°']));
  for(const reducedMotion of ['no-preference','reduce']) {
    await page.emulateMedia({reducedMotion});
    const result=await chart.evaluate(async chart=>{
      const curve=chart.querySelector('.curve');
      const animations=curve.getAnimations({subtree:true});
      await Promise.all(animations.map(a=>a.finished));
      const path=curve.querySelector('path'), length=path.getTotalLength();
      const end=path.getPointAtLength(length);
      const x=end.matrixTransform(path.getScreenCTM()).x;
      const last=Array.from(chart.querySelectorAll('b')).at(-1).getBoundingClientRect();
      // Les huit pastilles peuvent être visibles malgré une ligne interrompue.
      const painted=Array.from({length:7},(_,i)=>path.isPointInStroke(path.getPointAtLength(length*(i+.5)/7)));
      return {animated:animations.length>0,aligned:Math.abs(x-last.x-last.width/2)<1,
        painted,lastPoint:path.isPointInStroke(end)};
    });
    assert.equal(result.animated,reducedMotion==='no-preference');
    assert(result.aligned,'La courbe doit atteindre la dernière heure affichée');
    assert.deepEqual(result.painted,Array(7).fill(true),'Trait de température incomplet');
    assert(result.lastPoint,'Le dernier point doit appartenir au trait de température');
  }
}

async function tautulliCalendar(page) {
  const box=page.locator('dialog .watch-history');
  await box.waitFor();
  // En 2026 les deux semestres commencent et finissent au milieu d'une semaine.
  const grids=box.locator('.watch-days');
  assert.deepEqual(await grids.evaluateAll(items=>items.map(grid=>grid.childElementCount)),[27*7,27*7]);
  assert.equal(await grids.locator('.watch-empty').count(),363);
  assert.equal(await grids.locator('button').count(),2);
  assert(await grids.evaluateAll(items=>items.every((grid,half)=>{
    const cells=[...grid.children];
    const first=half===0?3:2,last=first+(half===0?181:184);
    return cells.every((cell,i)=>{
      const {width,height}=cell.getBoundingClientRect();
      if(width<=0 || Math.abs(width-height)>1) return false;
      if(i>=first && i<last) return cell.matches('button,.watch-empty');
      return cell.matches('span[aria-hidden=true]') && !cell.textContent &&
        !cell.matches('[data-date],[data-level],[title],[aria-label],[tabindex]') &&
        getComputedStyle(cell).boxShadow!=='none';
    });
  })),'Deux grilles carrées, sans date ni interaction sur les cases hors période');
  assert.doesNotMatch(await box.innerText(),/12 derniers mois|5 lectures/);
  const detail=box.locator('.watch-summary span').first();
  const first=box.locator('button[data-date="2026-01-01"]');
  assert.equal(await detail.innerText(),'Record · 3 lectures');
  if(page.viewportSize().width===390) {
    // Un relevé peut arriver entre l’ouverture et le premier survol.
    const next=page.waitForResponse(r=>r.url()==='https://mock.test/cadrans.json');
    await page.evaluate(()=>document.dispatchEvent(new Event('visibilitychange')));
    const response=await next;
    assert.deepEqual((await response.json()).tautulli,calendarDays);
  }
  await first.hover();
  assert.equal(await detail.innerText(),'1 janvier 2026 · 2 lectures');
  await page.mouse.move(1,1);
  assert.equal(await detail.innerText(),'Record · 3 lectures');
  await first.focus();
  await page.keyboard.press('ArrowDown');
  assert.equal(await detail.innerText(),'31 décembre 2026 · 3 lectures');
  assert.equal(await box.locator('button:focus').getAttribute('data-date'),'2026-12-31');
  assert(await box.evaluate(el=>{
    const section=el.closest('section');
    return section.scrollHeight<=section.clientHeight+1 && section.scrollWidth<=section.clientWidth+1;
  }),'Calendrier et légende sans défilement');
}

async function check(name) {
  const browser = await playwright[name].launch();
  try {
    const page = await browser.newPage({timezoneId:'UTC', reducedMotion: 'reduce', serviceWorkers: 'block'});
    const errors = [];
    page.on('pageerror', e => errors.push(e.name));
    if(name==='webkit') await page.addInitScript(()=>{
      for(const key of ['any','timeout']) Object.defineProperty(AbortSignal,key,{value:undefined});
      Object.defineProperty(AbortSignal.prototype,'throwIfAborted',{value:undefined});
    });
    let testingCalendar=true,positionsRead=0;
    await page.route('**/*', route => {
      const url = new URL(route.request().url());
      // Ce jeu historique ne possède aucun service de réglages. La demande
      // publique doit tout de même partir sous WebKit sans AbortSignal.timeout.
      if(url.origin==='https://mock.test' && route.request().method()==='GET' &&
         ['/api/positions','/api/reglages'].includes(url.pathname)) {
        if(url.pathname==='/api/positions') positionsRead++;
        return route.fulfill({status:404,body:''});
      }
      const file = path.resolve(root, url.pathname.slice(1) || 'index.html');
      if (url.origin !== 'https://mock.test' || !file.startsWith(root + path.sep) || !fs.existsSync(file)) {
        return route.abort();
      }
      // Chaque moteur doit lire le même relevé, même si les fenêtres ou le
      // contrôle précédent ont pris plus de 90 secondes.
      if(url.pathname==='/cadrans.json') {
        const index=JSON.parse(fs.readFileSync(file));
        const headers={Date:new Date(index.timestamp*1000).toUTCString()};
        // Fournir les deux jours dès la première lecture et à chaque reprise.
        // Une injection dans le DOM disparaîtrait au prochain relevé.
        if(testingCalendar) {
          assert(index.tautulli && Object.keys(index.tautulli).length);
          return route.fulfill({json:{...index,tautulli:calendarDays},headers});
        }
        return route.fulfill({path:file,headers});
      }
      return route.fulfill({path:file});
    });
    await page.goto('https://mock.test/');
    const q = s => page.locator(s);
    for (const width of [1440,390,320]) {
      if(width===390) await q('nav [data-key=cpu]').focus();
      await page.setViewportSize({width,height:width===1440?910:width===390?844:568});
      await page.waitForFunction(n => document.querySelectorAll('nav>div').length===n, width>500?7:9);
      if(width===390) {
        assert.equal(await page.evaluate(()=>document.activeElement.dataset.key),'cpu');
      }
      // Le focus revient à la dernière fenêtre fermée. Contrôler sa mise
      // en évidence, puis la couleur normale après sortie de la tuile.
      await page.mouse.move(1,1);
      assert(await page.evaluate(()=>{
        const focused=document.querySelector('nav [data-key]:focus-visible');
        const style=focused && getComputedStyle(focused.querySelector('.orbit path'));
        const visible=!focused || (style.stroke===style.color &&
          (document.body.classList.contains('pointer-open') ||
            getComputedStyle(focused.querySelector('.caption')).textDecorationLine==='underline'));
        document.activeElement?.blur();
        return visible;
      }));
      await q('nav.ready').waitFor();
      assert.equal(positionsRead,1);
      assert.equal(await q('nav .bubble').count(),37);
      assert.deepEqual(await q('nav>div').evaluateAll(rows=>rows.map(r=>r.childElementCount)),
        width>500?[4,5,6,7,6,5,4]:[3,4,5,4,5,4,5,4,3]);
      assert.equal(await q('nav [data-position="18"]').getAttribute('data-key'),'clock');
      assert.equal(await q('nav [data-key]').count(),33);
      assert.equal(await q('nav [data-position="14"]').getAttribute('data-key'),'date');
      assert.equal(await q('nav .hex-decor').count(),4);
      assert(await q('nav .hex-decor').evaluateAll(nodes=>nodes.every(node=>
        node.getAttribute('aria-hidden')==='true' && node.tabIndex<0 && getComputedStyle(node).pointerEvents==='none' &&
        !node.querySelector('a,button,[tabindex],.orbit-edge,.grid-glint') && !node.hasAttribute('data-key'))));
      for(const [id,title] of [['ram','RAM'],['freebox-delta','Freebox'],['myelectricaldata','MyElectricalData']]) {
        assert.equal(await q('nav [data-key='+id+'] .caption').textContent(),title);
      }
      const memory=q('nav [data-key=ram]');
      await memory.getByText('10 / 16 Go libres',{exact:true}).waitFor();
      assert.equal(await memory.getAttribute('aria-label'),'RAM · 10 / 16 Go libres');
      assert.equal(await q('nav .orbit').count(),37);
      assert.equal(await q('nav [aria-haspopup]').count(),21);
      assert.equal(await q('nav [aria-haspopup]:not([data-key=alerts],[data-key=settings])').count(),19);
      assert.equal(await q('nav [data-key=additions]').count(),0);
      for(const id of ['alerts','settings','clock','date','weather']) {
        assert.equal(await q('nav [data-key='+id+'] .orbit').evaluate(n=>getComputedStyle(n).color),'rgb(255, 213, 74)');
      }
      assert(await q('nav [data-key] .bubble').evaluateAll(nodes => {
        // Tracé de référence indépendant du fond, côtés à ±50,1 et congés de rayon 11.
        const tokens=d=>d?.match(/[a-z]|-?[\d.]+/gi)?.join(' ');
        const shape=tokens('M-5.5 -54.7a11 11 0 0 1 11 0l39.1 22.575a11 11 0 0 1 5.5 9.525'+
          'v45.2a11 11 0 0 1-5.5 9.525L5.5 54.7a11 11 0 0 1-11 0l-39.1-22.575'+
          'a11 11 0 0 1-5.5-9.525v-45.2a11 11 0 0 1 5.5-9.525Z');
        return nodes.every(node=>{
          const box=node.getBoundingClientRect();
          const svg=node.querySelector('.orbit > svg');
          const face=svg?.firstElementChild;
          if(!face?.matches('path') || svg.childElementCount!==1 || svg.parentElement.childElementCount!==1) return false;
          const style=getComputedStyle(face), painted=face.getBoundingClientRect();
          return box.width>0 && Math.abs(box.width-box.height*104/116)<1 &&
            svg.getAttribute('viewBox')==='-52 -58 104 116' && svg.getAttribute('stroke')==='currentColor' &&
            svg.getAttribute('stroke-width')==='2.55' && Math.abs(parseFloat(style.strokeWidth)-2.55)<1e-10 &&
            tokens(face.getAttribute('d'))===shape && face.getAttribute('fill')==='#000' &&
            painted.width>0 && painted.height>0 && node.checkVisibility({checkOpacity:true,checkVisibilityCSS:true}) &&
            style.stroke===style.color && +style.strokeOpacity>0 && style.opacity==='1' &&
            style.fill==='rgba(0, 0, 0, 0)' && style.fillOpacity==='1' &&
            getComputedStyle(svg.parentElement).opacity==='0';
        });
      }),'Un seul contour transparent au repos par tuile fonctionnelle');
      for (const dial of await q('nav [aria-haspopup]').all()) {
        const id = await dial.getAttribute('data-key');
        await dial.click();
        await q('dialog[open]').waitFor();
        await page.mouse.move(1,1);
        if(id==='weather') await weatherCurve(page);
        if(id==='tautulli') await tautulliCalendar(page);
        // Le banc sans Alertes ni service de réglages montre les deux replis
        // locaux. La météo inscrit son heure dans sa propre illustration.
        if(id==='settings' || id==='alerts') {
          await q('dialog').getByText(id==='settings'?'Accès non configuré':'Données indisponibles',{exact:true}).waitFor();
          assert.equal(await q('dialog .readings time,dialog input').count(),0);
        } else if(id!=='weather') {
          const footer=q('dialog > footer.readings');
          await footer.locator('time').first().waitFor();
          assert(await footer.evaluate((element,id)=>{
            const timeZone=document.documentElement.dataset.zone||'Europe/Paris';
            const stamps=[...element.querySelectorAll('time')];
            const labels=stamps.map(t=>'Dernier relevé à '+new Date(t.dateTime).toLocaleTimeString('fr-FR',{
              timeZone,hour:'2-digit',minute:'2-digit'
            }));
            const expected=id==='cpu' && labels.length===2
              ? 'Charge · '+labels[0]+'Température · '+labels[1] : labels[0];
            const copy=element.cloneNode(true);
            copy.querySelector('.frame-actions')?.remove();
            return copy.textContent===expected && stamps.every(t=>t.offsetHeight>0 && t.offsetWidth>0);
          },id),id+' · heures du relevé sans répétition du jour');
        }
        if (groups[id]) {
          await q('dialog .slide').first().waitFor();
          assert.deepEqual(await q('dialog article').evaluateAll(nodes =>
            nodes.map(e => e.getAttribute('aria-label'))),groups[id]);
          assert.equal(await q('dialog .open-app').innerText(),'Ouvrir');
          assert.equal(await q('dialog .readings time').count(),1);
          await q('dialog article footer button:last-child').first().click();
          assert.match(await q('dialog .slide').first().innerText(),/Horizon 1/);
        }
        if (id==='plex') {
          await q('dialog').getByText('Session Plex 1',{exact:true}).first().waitFor();
          assert.doesNotMatch(await q('dialog').innerText(),/Horizon|Artiste|2026/);
          assert.equal(await q('.player canvas,.player [role=progressbar]').count(),0);
          assert.match(await q('.plex-state').textContent(),/en lecture/i);
          await q('.plex-controls button').last().click();
          await q('dialog').getByText('Session Plex 2',{exact:true}).waitFor();
          assert.match(await q('.plex-state').textContent(),/en pause/i);
        }
        assert.doesNotMatch(await q('dialog').innerText(),/impossible|Détails indisponibles/i,id);
        assert(await q('dialog section').evaluate(e => e.scrollWidth<=e.clientWidth+1),id);
        const close = q('dialog header button[aria-label=Fermer]');
        assert.equal(await close.count(),1);
        assert(await close.evaluate(b => {
          const r=b.getBoundingClientRect();
          return r.width===36 && r.height===36 && document.elementFromPoint(r.x+18,r.y+18)===b;
        }),id);
        await close.click();
        await q('dialog[open]').waitFor({state:'hidden'});
      }
      console.log(name,width,'37 cases, 19 fenêtres historiques et deux replis natifs');
    }
    testingCalendar=false;
    await page.setViewportSize({width:320,height:350});
    await page.mouse.move(160,160);
    await page.mouse.wheel(0,200);
    await page.waitForFunction(()=>document.querySelector('main').scrollTop>0);
    await page.setViewportSize({width:1440,height:910});
    // Deux séries courtes avec récupération des objets inaccessibles sur Chromium.
    const cdp=name==='chromium'?await page.context().newCDPSession(page):null;
    if(cdp) await cdp.send('Performance.enable');
    for(let batch=0;batch<3;batch++) {
      for(const id of ['plex','weather','cpu','bookorbit','tautulli','airvpn']) {
        await q('nav [data-key='+id+']').click();
        await q('dialog[open]').waitFor();
        if(id==='plex') await q('.player').waitFor();
        if(id==='bookorbit') await q('.slide').first().waitFor();
        await page.keyboard.press('Escape');
        await q('dialog[open]').waitFor({state:'hidden'});
        assert.equal(await q('dialog section canvas,dialog .player,dialog .slide').count(),0);
      }
      if(cdp) {
        await cdp.send('HeapProfiler.collectGarbage');
        const {metrics}=await cdp.send('Performance.getMetrics');
        console.log('Chromium',batch+1,Object.fromEntries(metrics.filter(m=>
          ['Nodes','JSHeapUsedSize','JSEventListeners'].includes(m.name)).map(m=>[m.name,m.value])));
      }
    }
    if(cdp) await cdp.detach();
    // Changement de période pendant la navigation au clavier dans l'historique.
    assert(await page.evaluate(async()=>{
      const {detailView}=await import('/modules/tautulli/widget.js');
      const {element}=await import('/portal/ui.js');
      const content=document.createElement('section');
      document.body.append(content);
      const render=x=>{
        const list=document.createDocumentFragment();
        detailView({list,x,element,content});
        content.replaceChildren(list);
      };
      render({'2026-01-01':2,'2026-01-02':1});
      const active=()=>content.querySelector('button[tabindex="0"]');
      active().focus();
      active().dispatchEvent(new KeyboardEvent('keydown',{key:'ArrowUp'}));
      const moved=active()===document.activeElement && active().dataset.date==='2026-01-01';
      render({'2027-01-01':1});
      await Promise.resolve();
      const retained=active()===document.activeElement && active()?.dataset.date==='2027-01-01';
      content.remove();
      return moved && retained;
    }));
    // Passer par le répartiteur de la fenêtre, y compris si la source est absente.
    const historyDial=q('nav [data-key=tautulli]');
    await historyDial.click();
    await q('dialog[open]').waitFor();
    assert(await page.evaluate(async()=>{
      const {renderDetail}=await import('/portal/details.js');
      const {content}=await import('/portal/ui.js');
      const render=data=>renderDetail('tautulli',{timestamp:Date.UTC(2024,11,30)/1000,...data});
      for(const data of [{},{tautulli:{}}]) {
        render(data);
        const grids=content.querySelectorAll('.watch-days');
        const empty=content.querySelectorAll('.watch-days .watch-empty');
        if(grids.length!==2 || empty.length!==366 || content.querySelector('button,[data-level]') ||
          !content.innerText.includes('Historique indisponible') || /lecture|Record/.test(content.innerText) ||
          ![...empty].every(cell=>cell.offsetWidth>0 && cell.offsetHeight>0 &&
            cell.checkVisibility({checkOpacity:true,checkVisibilityCSS:true}) && getComputedStyle(cell).boxShadow!=='none')) return false;
      }
      // Le mois du portail a déjà changé, pas celui du navigateur UTC.
      render({timestamp:Date.UTC(2024,11,31,23,30)/1000});
      const january=new Intl.DateTimeFormat('fr-FR',{month:'short',timeZone:'UTC'}).format(Date.UTC(2025,0,1));
      if(Array.from(content.querySelectorAll('.watch-months span')).at(-1)?.textContent!==january) return false;
      render({tautulli:{'2024-02-29':0}});
      const zero=content.querySelector('button[data-date="2024-02-29"][data-level="0"][tabindex="0"]');
      if(!zero || !zero.getAttribute('aria-label').includes('0 lecture') ||
        content.querySelectorAll('.watch-days .watch-empty').length!==365 ||
        getComputedStyle(zero).backgroundColor===getComputedStyle(content.querySelector('.watch-empty')).backgroundColor) return false;
      zero.focus();
      render({});
      await Promise.resolve();
      return document.activeElement===content && !content.querySelector('button');
    }),'Tautulli distingue un historique indisponible du zéro mesuré');
    await page.keyboard.press('Escape');
    await q('dialog[open]').waitFor({state:'hidden'});
    assert(await historyDial.evaluate(node=>node===document.activeElement));
    assert(await page.evaluate(async()=>{
      // Le cœur donne temporairement le rôle bouton au cadran informatif.
      const widget=await import('/modules/weather/widget.js?test=placement');
      const tile=document.createElement('span');
      tile.dataset.key='weather';
      tile.append(document.querySelector('nav [data-key=weather] .bubble').cloneNode(true));
      tile.querySelector('.dial-art')?.remove();
      document.body.prepend(tile);
      try {
        for(const role of ['img','button','img']){
          tile.setAttribute('role',role);
          widget.renderWeather();
          if(!tile.querySelector('.dial-art path[fill="url(#sky0)"]') ||
            !tile.querySelector('.dial-art text') || tile.querySelectorAll('.dial-art').length!==1)return false;
        }
        return true;
      } finally {tile.remove()}
    }),'Météo conserve ses données et son fond pendant une édition de la grille');
    assert(await page.evaluate(async()=>{
      const {validWeather}=await import('/modules/weather/widget.js');
      const {detailView}=await import('/modules/freebox-delta/widget.js');
      const {element,format}=await import('/portal/ui.js');
      const list=document.createElement('div');
      detailView({list,x:{history:[[10,0,1],[20,1,1]],online:true,fiber:true,down:1,up:1},
        data:{stale:{freebox:20}},element,format,line:()=>{}});
      return !/Fibre connectée|Maintenant/.test(list.textContent) && list.textContent.includes('État relevé') &&
        !validWeather({updated:5000,time:1000},5000) && validWeather({updated:5000,time:4800},5000);
    }));
    const seedbox=await page.evaluate(async()=>{
      const {detailView}=await import('/modules/c411/widget.js');
      const {format,rate}=await import('/portal/ui.js');
      const render=(patch,stale={})=>{
        const list=document.createElement('section');
        const x={count:2,speed:12000,stalled:false,eta:120,sharing:5,freeBytes:2**30,...patch};
        const data={timestamp:7200,observed:{downloads:3600},uploads:{count:1,speed:2000},waiting:2,stale};
        detailView({list,x,data,format,rate});
        return Object.fromEntries([...list.querySelectorAll('.fact')].map(row=>[
          row.querySelector('strong').textContent,row.querySelector('.fact-value').textContent]));
      };
      return {
        tiny:render({speed:1}),rates:[0,4,9,10,1000000].map(rate),
        stale:render({},{downloads:3600,uploads:3600}),separate:render({},{downloads:3600,uploads:3500}),
        blocked:render({stalled:true}),unknown:render({eta:null}),
        empty:render({count:0,speed:0,eta:0,sharing:0,freeBytes:0}),
        missing:render({sharing:undefined,freeBytes:null}),fresh:render({eta:0,freeBytes:1.5*2**40}),
        at:new Date(3600000).toLocaleTimeString('fr-FR',{hour:'2-digit',minute:'2-digit',timeZone:document.documentElement.dataset.zone||'Europe/Paris'})
      };
    });
    const finish='Fin estimée des transferts actifs',sharing='Torrents en partage',space='Espace libre du volume de téléchargement';
    for(const result of [seedbox.stale,seedbox.separate,seedbox.blocked,seedbox.unknown,seedbox.empty])
      assert.ok(!Object.hasOwn(result,finish),'Seedbox · aucune estimation non vérifiable');
    assert.equal(seedbox.tiny['Débits'],'↓ 1 o/s · ↑ 2 ko/s');
    assert.deepEqual(seedbox.rates,['0 Mo/s','4 o/s','9 o/s','0,01 ko/s','1 Mo/s']);
    assert.equal(seedbox.stale['Débits au dernier relevé'],'↓ 12 ko/s · ↑ 2 ko/s');
    assert.equal(seedbox.separate['Débits au dernier relevé'],'↓ 12 ko/s · ↑ —');
    assert.equal(seedbox.stale[sharing+' au dernier relevé'],'5');
    assert.equal(seedbox.stale[space+' au dernier relevé'],'1 Gio');
    assert.equal(seedbox.empty[sharing],'0');
    assert.equal(seedbox.empty[space],'0 octet');
    assert.equal(seedbox.missing[sharing],'Indisponible');
    assert.equal(seedbox.missing[space],'Indisponible');
    assert.equal(seedbox.fresh[finish],seedbox.at);
    assert.equal(seedbox.fresh[space],'1,5 Tio');
    assert(await page.evaluate(async()=>{
      const {reading}=await import('/modules/releases/widget.js');
      const {makeChart}=await import('/portal/media.js');
      const d={timestamp:82800,observed:{releases:82799},releases:{count:1}};
      const list=document.createElement('section');
      if(reading({d})[0]!=null) return false;
      d.timestamp--;
      if(reading({d})[0]!==1) return false;
      const proto=CanvasRenderingContext2D.prototype, draw=proto.quadraticCurveTo;
      let lines=0;
      try {
        proto.quadraticCurveTo=function(...args){lines++;return draw.apply(this,args)};
        for(const dt of [30,60,120,300]) makeChart('cpu',{list,data:{}},dt)({
          points:[[1,10],[1+dt,12],[1+5*dt,13]],title:'CPU',value:10,critical:95});
        return lines===4;
      } finally { proto.quadraticCurveTo=draw }
    }));
    await page.setViewportSize({width:390,height:650});
    await q('nav [data-key=bookorbit]').click();
    await q('dialog .gallery-picker').waitFor();
    assert.deepEqual(await page.evaluate(async()=>{
      const gallery=await import('/modules/additions/widget.js');
      const preview=gallery.cards('Séries');
      preview({items:{'Séries':[{title:'Test',stamp:100}]},data:{timestamp:100,additions:{limitedGroups:['Séries'],counts:{'Séries':0}}}});
      const partial=document.querySelector('dialog h3 small').textContent;
      const cards=gallery.cards('Livres','Comics');
      const sample={title:'Test',stamp:100};
      const items={Livres:[{...sample,ref:'a',year:1990},{...sample,ref:'b',year:1991}],Comics:[]};
      const draw=()=>cards({items,data:{timestamp:100}});
      draw();
      await Promise.resolve();
      document.querySelector('dialog article footer button:last-child').click();
      document.querySelector('dialog .gallery-picker button').focus();
      draw();
      await Promise.resolve();
      const result=[document.querySelector('dialog .slide').textContent.includes('1991'),
        document.activeElement===document.querySelector('dialog .gallery-picker button'),partial];
      const mixed={timestamp:4000,consultedAt:4000,galleryStatus:{
        Livres:{at:200,expired:true},Comics:{at:3990,stale:false}
      }};
      cards({items:{...items,Comics:[sample]},data:mixed,line:()=>{}});
      result.push(cards.sample(mixed).at,
        document.querySelector('dialog article[aria-label=Livres] p')?.textContent,
        document.querySelector('dialog article[aria-label=Comics] .slide strong')?.textContent);
      gallery.onClose();
      return result;
    }),[true,true,'0 auj. · Aperçu partiel',3990,'Relevé expiré','Test']);
    await page.keyboard.press('Escape');
    await q('dialog[open]').waitFor({state:'hidden'});

    await page.setViewportSize({width:1440,height:910});
    const night=Date.UTC(2026,0,15,22)/1000;
    await page.route('**/meteo.json',route=>route.fulfill({json:{day:true,code:0,
      sun:{'2026-01-15':[night-15*3600,night-5*3600]},updated:night,time:night,temp:10,feels:9,high:12,low:4,hours:Array.from({length:12},()=>({time:night}))}}));
    assert.deepEqual(await page.evaluate(async night=>{
      const weather=await import('/modules/weather/widget.js?test=night');
      const {detailView}=await import('/modules/freebox-delta/widget.js');
      const {element,format}=await import('/portal/ui.js');
      const {readingTime}=await import('/portal/media.js');
      const list=document.createElement('div'),now=Date.now;
      const missing=[];
      try{
        Date.now=()=>night*1000;
        await weather.refresh(()=>{},900,{synced:true,now:()=>Date.now()});
        weather.forecast(list,text=>missing.push(text));
      }finally{Date.now=now}
      const states=[list.querySelector('.weather-now p')?.textContent,missing,!!list.querySelector('.curve')];
      for(const date of ['2026-03-29T00:55Z','2026-03-29T01:05Z','2026-10-25T01:05Z']){
        const stamp=Date.parse(date)/1000,foot=document.createElement('div');
        list.replaceChildren();
        detailView({list,x:{history:[],down:0,up:0},data:{stale:{freebox:stamp}},element,format,line:()=>{}});
        readingTime(foot,stamp);
        states.push(list.textContent.includes(foot.querySelector('b').textContent));
      }
      return states;
    },night),['Nuit claire',['Prévisions indisponibles'],false,true,true,true]);
    await page.unroute('**/meteo.json');
    const probe=await page.evaluate(async night=>{
      const gallery=await import('/modules/additions/widget.js');
      const releases=await import('/modules/releases/widget.js');
      const seerr=await import('/modules/seerr/widget.js');
      const data={timestamp:night+3590,consultedAt:night+3610,
        observed:{releases:night+3590},releases:{count:5},galleryStatus:{
          Films:{at:night+3580,stale:false},Livres:{at:night,stale:true}
        }};
      const link=document.createElement('a');
      link.innerHTML='<span class="face"></span>';
      seerr.iconView({link,data:{requests:{count:3},stale:{requests:night}}});
      const weather=await import('/modules/weather/widget.js?test=expires');
      const save=Date.now;
      let changes=0,calls=0;
      const original=window.fetch;
      try {
        Date.now=()=>night*1000;
        window.fetch=async()=>new Response(JSON.stringify({updated:night,time:++calls===1?night-3500:night,
          code:0,temp:10,hours:Array.from({length:12},()=>({time:night}))}));
        const reference={synced:true,now:()=>Date.now()};
        await weather.refresh(()=>changes++,900,reference);
        Date.now=()=>(night+101)*1000;
        await weather.refresh(()=>changes++,900,reference);
      } finally {weather.suspend();Date.now=save;window.fetch=original}
      return [gallery.cards('Films').sample?.(data).at??null,
        gallery.cards('Livres').sample?.(data).expired??null,
        releases.reading({d:data})[0],link.querySelector('b')===null,calls];
    },night);
    // L'index peut rester en attente pendant toute la fenêtre de renouvellement.
    assert.deepEqual(await page.evaluate(async night=>{
      const w=await import('/modules/weather/widget.js?test=alarm');
      const original=[window.fetch,window.setTimeout,window.clearTimeout];
      let time=night*1000,calls=0;
      const timers=new Map();
      try {
        window.setTimeout=(fn,ms)=>{const id={};timers.set(id,{fn,ms});return id};
        window.clearTimeout=id=>timers.delete(id);
        window.fetch=async()=>new Response(JSON.stringify({updated:night,time:++calls===1?night-3590:night,
          code:0,temp:10,hours:Array.from({length:12},()=>({time:night}))}));
        const clock={synced:true,now:()=>time};
        await w.refresh(()=>{},900,clock);
        await w.refresh(()=>{},900,clock);
        const [id,alarm]=[...timers][0]??[];
        if(!alarm)return [];
        timers.delete(id);
        time+=alarm.ms;
        await alarm.fn();
        const active=timers.size;
        w.suspend();
        return [alarm.ms,calls,active,timers.size];
      } finally {
        w.suspend();
        [window.fetch,window.setTimeout,window.clearTimeout]=original;
      }
    },night),[5000,2,1,0]);
    // Une mesure proche de sa limite doit être relue avant l’expiration.
    assert.deepEqual(await page.evaluate(async night=>{
      const widget=await import('/modules/weather/widget.js?test=early');
      const {referenceClock}=await import('/portal/cache.js');
      let mono=0,calls=0;
      const clock=referenceClock(()=>mono,()=>0);
      clock.sync(new Date(night*1000).toUTCString());
      const original=window.fetch;
      window.fetch=async()=>new Response(JSON.stringify({updated:night,time:++calls===1?night-3590:night,
        code:0,temp:10,hours:Array.from({length:12},()=>({time:night}))}));
      const result=[];
      try {
        for(mono of [0,1000,5000,6000]) {
          await widget.refresh(()=>{},900,clock);
          result.push(calls);
        }
      } finally {widget.suspend();window.fetch=original}
      return result;
    },night),[1,1,2,2]);
    assert.deepEqual(await page.evaluate(async night=>{
      const w=await import('/modules/weather/widget.js?test=pending');
      const clock={synced:true,now:()=>night*1000};
      let calls=0,updates=0;
      const original=window.fetch;
      try {
        window.fetch=async(_,options)=>{
          if(++calls===1) return new Promise((_,reject)=>options.signal.addEventListener('abort',()=>reject(options.signal.reason)));
          return new Response(JSON.stringify({updated:night,code:0,temp:10,hours:Array.from({length:12},()=>({time:night}))}));
        };
        const pending=w.refresh(()=>updates++,900,clock);
        w.suspend();
        await w.refresh(()=>updates++,900,clock);
        await pending;
        return [calls,updates];
      } finally {window.fetch=original}
    },night),[2,1]);
    let restored=0;
    const countRefresh=r=>{if(r.url().endsWith('/cadrans.json')) restored++};
    page.on('request',countRefresh);
    await page.evaluate(()=>window.dispatchEvent(new PageTransitionEvent('pageshow',{persisted:true})));
    await page.evaluate(()=>new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve))));
    page.off('request',countRefresh);
    console.log(name,'galeries, minuit, demandes, météo, reprise',...probe,restored);
    assert.deepEqual([...probe,restored],[night+3580,true,null,true,2,1]);
    // Deux spectateurs du même film, puis une inversion de l'ordre des sessions.
    const snapshot=JSON.parse(fs.readFileSync(path.join(root,'cadrans.json')));
    const [movie]=JSON.parse(fs.readFileSync(path.join(root,'details-plex.json')));
    // Une ancienne fiche est émulée ici, jamais publiée par le démonstrateur.
    snapshot.plex.forEach((s,i)=>{s.position=i?0:12});
    const sessions=['a','b'].map(streamRef=>({...movie,streamRef,duration:60,title:'Horizon '.repeat(24)}));
    let attempts=0;
    await page.route('**/details-plex.json?*',route=>route.fulfill({json:++attempts<=2?[]:sessions}));
    await page.route('**/cadrans.json',route=>{
      snapshot.timestamp=snapshot.observed.plex=Math.floor(Date.now()/1000);
      snapshot.versions.plex=createHash('sha256').update(JSON.stringify(sessions)).digest('hex').slice(0,20);
      return route.fulfill({json:snapshot,headers:{Date:new Date(snapshot.timestamp*1000).toUTCString()}});
    });
    await q('nav [data-key=plex]').click();
    await q('dialog .player').waitFor();
    const refresh=()=>page.evaluate(()=>document.dispatchEvent(new Event('visibilitychange')));
    await refresh();
    await page.waitForFunction(()=>document.querySelector('.player')?.stream.streamRef==='a');
    assert.equal(attempts,3);
    assert(await q('.player').evaluate(node=>{
      const end=node.querySelector('footer span:nth-child(2)');
      const progress=node.querySelector('[role=progressbar]');
      const remaining=Number(progress.getAttribute('aria-valuemax'))-Number(progress.getAttribute('aria-valuenow'));
      const label=delta=>'Fin à '+new Date(Date.now()+remaining*1000+delta).toLocaleTimeString('fr-FR',{
        hour:'2-digit',minute:'2-digit',timeZone:'Europe/Paris'});
      return [label(0),label(-1000)].includes(end?.textContent);
    }),'Heure de fin à Paris');
    assert.deepEqual(await q('.player').evaluate(node=>{
      const stream={...node.stream,position:0,duration:500};
      const read=(age,seconds)=>{
        node.syncProgress(stream,performance.now()-age*1000,[],seconds);
        return [+node.querySelector('[role=progressbar]').getAttribute('aria-valuenow'),
          node.querySelector('footer span:nth-child(2)').hidden];
      };
      const values=[read(90,120),read(200,120),read(6,5)];
      node.syncProgress(node.stream,performance.now(),[],5);
      return values;
    }),[[90,false],[180,true],[6,false]]);
    const stage=await q('.plex-stage').elementHandle();
    const title=await q('.player strong').elementHandle();
    assert(await title.evaluate(node=>{
      node.scrollLeft=40;
      return node.scrollLeft>0 && node.dispatchEvent(new WheelEvent('wheel',
        {bubbles:true,deltaX:64,cancelable:true}));
    }));
    snapshot.plex[0].position+=1;
    await refresh();
    await page.waitForFunction(n=>document.querySelector('.player')?.stream.position===n,snapshot.plex[0].position);
    assert(await title.evaluate(node=>node===document.querySelector('.player strong') && node.scrollLeft>0));
    const swipe=time=>stage.evaluate((node,t)=>{
      const event=new WheelEvent('wheel',{deltaX:20,cancelable:true});
      Object.defineProperty(event,'timeStamp',{value:t});
      node.dispatchEvent(event);
    },time);
    await swipe(10);
    sessions.reverse();
    snapshot.plex.reverse();
    await refresh();
    await page.waitForFunction(()=>document.querySelector('.player')?.index===1);
    assert.equal(await q('.player').evaluate(p=>p.stream.streamRef),'a');
    assert.equal(await q('.player').evaluate(p=>p.stream.position),snapshot.plex[1].position);
    assert(await stage.evaluate(node=>node===document.querySelector('.plex-stage')));
    await swipe(45);
    assert.equal(await q('.player').evaluate(p=>p.stream.streamRef),'b');
    await page.evaluate(()=>{
      const dialog=document.querySelector('dialog');
      dialog.querySelector('header button').click();
      dialog.getAnimations().forEach(a=>a.cancel());
    });
    await q('dialog[open]').waitFor({state:'hidden'});
    await q('nav [data-key=plex]').click();
    await page.keyboard.press('Escape');
    await q('dialog[open]').waitFor({state:'hidden'});
    // Un import bloqué ne doit ni bloquer la grille ni empêcher une reprise.
    let releaseClock;
    const gate=new Promise(resolve=>{releaseClock=resolve});
    let clockLoads=0;
    await page.route('**/modules/clock/widget.js*',async route=>{
      if(++clockLoads===1) await gate;
      return route.fallback();
    });
    let styleLoads=0;
    await page.route('**/modules/plex/style.css*',route=>++styleLoads===1?route.abort():route.fallback());
    await page.route('**/modules/additions/widget.js*',route=>route.abort());
    await page.reload({waitUntil:'commit'});
    await q('nav.ready').waitFor();
    assert.equal(await q('nav .bubble').count(),37);
    assert.equal(await q('nav [data-position="18"][data-key=clock]:disabled').count(),1);
    assert.equal(await q('nav [data-key]:not(:disabled)').count(),32);
    assert.equal(await q('nav [data-key=date][role=img]').count(),1);
    assert.equal(await q('nav [data-key=date] .matrix').count(),0);
    for(const id of Object.keys(groups)) {
      const link=q('nav a[data-key="'+id+'"]');
      assert.equal((await link.locator('.caption').innerText()).toLowerCase(),id);
      assert.equal(await link.count(),1);
      assert(await link.getAttribute('href'));
      assert.equal(await link.getAttribute('aria-haspopup'),null);
    }
    await page.waitForTimeout(5100);
    await refresh();
    await q('nav [data-key=clock] .matrix').waitFor();
    assert.equal(await q('nav .bubble').count(),37);
    assert.equal(await q('nav [data-position="18"][data-key=clock][role=img]').count(),1);
    assert.equal(await q('nav [data-key]:not(:disabled)').count(),33);
    assert.equal(clockLoads,2);
    const mountedClock=await q('nav [data-key=clock]').elementHandle();
    releaseClock();
    await page.waitForTimeout(100);
    assert(await mountedClock.evaluate(node=>node.isConnected));
    assert(await page.evaluate(()=>{
      const face=document.querySelector('[data-key=clock]');
      Object.defineProperty(document,'hidden',{value:true,configurable:true});
      document.dispatchEvent(new Event('visibilitychange'));
      face.setAttribute('aria-label','--');
      delete document.hidden;
      document.dispatchEvent(new Event('visibilitychange'));
      return /^Horloge · \d\d:\d\d$/.test(face.getAttribute('aria-label'));
    }));
    // Une coupure sur la dépendance commune doit permettre la reprise des quatre vues.
    await page.unroute('**/modules/additions/widget.js*');
    await refresh();
    await page.waitForFunction(()=>document.querySelectorAll('nav [aria-haspopup]:not([data-key=alerts],[data-key=settings])').length===19);
    assert.equal(await q('nav [aria-haspopup]').count(),21);
    await page.waitForFunction(()=>[...document.styleSheets].some(s=>s.href?.includes('/plex/style.css') && s.href.includes('retry=')));
    assert.equal(styleLoads,2);
    // La date de mesure de la fiche en cours survit à un échec de la suivante.
    await q('nav [data-key=plex]').click();
    await q('dialog .player').waitFor();
    const before=Math.floor(Date.now()/1000);
    snapshot.timestamp=before;
    snapshot.observed.plex=before-3550;
    snapshot.plex[0].position+=3;
    await page.route('**/cadrans.json',route=>route.fulfill({json:snapshot,headers:{Date:new Date(snapshot.timestamp*1000).toUTCString()}}));
    await refresh();
    await page.waitForFunction(n=>document.querySelector('.player')?.stream.position===n,snapshot.plex[0].position);
    snapshot.versions.plex='e'.repeat(20);
    const skewed=t=>page.evaluate(t=>{Date.now=()=>t*1000},t);
    await skewed(before+7200);
    let serverTime=before;
    await page.route('**/cadrans.json',route=>route.fulfill({json:snapshot,headers:{Date:new Date(serverTime*1000).toUTCString()}}));
    snapshot.observed.plex=before;
    await page.route('**/details-plex.json?*',route=>route.fulfill({status:503}));
    await refresh();
    await q('.freshness').filter({hasText:'nouvel essai automatique'}).waitFor();
    assert.equal(await q('.player').count(),1);
    serverTime=before+55;
    await skewed(before+55);
    await refresh();
    await q('dialog').getByText(/Chargement impossible/).waitFor();
    assert.equal(await q('.player').count(),0);
    await page.keyboard.press('Escape');
    await q('dialog[open]').waitFor({state:'hidden'});
    // Un changement de l’heure de la machine hors ligne ne rajeunit ni ne supprime la galerie.
    snapshot.timestamp=serverTime;
    snapshot.observed.additions=serverTime-2;
    snapshot.stale.additions=serverTime-3601;
    snapshot.galleryStatus={Films:{at:serverTime-2,stale:false},Livres:{at:serverTime-3601,stale:true}};
    await refresh();
    await q('nav [data-key=radarr]').click();
    await q('dialog .slide').first().waitFor();
    assert.equal(await q('.freshness').innerText(),'');
    await page.route('**/cadrans.json',route=>route.fulfill({status:503}));
    await page.evaluate(()=>window.dispatchEvent(new PageTransitionEvent('pagehide',{persisted:true})));
    await skewed(serverTime+7200);
    await refresh();
    await q('.freshness').filter({hasText:'Relevé ancien'}).waitFor();
    assert.equal(await q('dialog .slide').count(),1);
    await page.keyboard.press('Escape');
    await q('dialog[open]').waitFor({state:'hidden'});
    await q('nav [data-key=bookorbit]').click();
    await q('dialog section').getByText('Relevé expiré').waitFor();
    assert.equal(await q('dialog .slide').count(),0);
    await page.keyboard.press('Escape');
    await q('dialog[open]').waitFor({state:'hidden'});
    // La veille reste visible uniquement tant que le jour de consultation correspond.
    let stamp=Date.parse('2026-03-28T22:59:58Z')/1000;
    const agenda=[['2026-03-28','Film','Veille fictive',null]];
    snapshot.versions.releases=createHash('sha256').update(JSON.stringify(agenda)).digest('hex').slice(0,20);
    snapshot.releases={count:1};
    snapshot.observed.releases=stamp;
    await page.route('**/cadrans.json',route=>route.fulfill({json:{...snapshot,timestamp:stamp},headers:{Date:new Date(stamp*1000).toUTCString()}}));
    await page.route('**/details-releases.json?*',route=>stamp===snapshot.observed.releases ?
      route.fulfill({json:agenda}):route.fulfill({status:503}));
    await refresh();
    await q('nav [data-key=releases]').click();
    await q('dialog').getByText('Veille fictive').waitFor();
    stamp+=5;
    snapshot.versions.releases='d'.repeat(20);
    await refresh();
    await q('dialog').getByText(/Chargement impossible|en attente d’actualisation/).waitFor();
    assert.equal(await q('dialog .week').count(),0);
    assert.equal(await q('dialog').getByText('Veille fictive').count(),0);
    // Le navigateur reste connecté pendant les trois erreurs HTTP.
    await page.unroute('**/modules/plex/style.css*');
    await page.unroute('**/cadrans.json');
    await page.clock.install();
    let logos=0;
    await page.route(/\/modules\/seerr\/[^/]+\.(svg|png)$/,route=>
      ++logos===1 ? route.fulfill({status:503}) : route.fallback());
    const recoveries=new Map();
    for(const asset of ['plex/style.css','clock/widget.js','additions/widget.js']) {
      await page.route('**/modules/'+asset+'*',route=>{
        const count=(recoveries.get(asset)??0)+1;
        recoveries.set(asset,count);
        return count<=3 ? route.fulfill({status:503}) : route.fallback();
      });
    }
    await page.reload();
    await q('nav.ready').waitFor();
    // Les deux premières reprises CSS restent courtes.
    await page.clock.fastForward(300);
    await page.clock.fastForward(1500);
    for(let i=0;i<3;i++) {
      await page.clock.fastForward(30000);
      await page.evaluate(()=>new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve))));
    }
    await q('nav [data-key=clock] .matrix').waitFor();
    await page.waitForFunction(()=>document.querySelectorAll('nav [aria-haspopup]:not([data-key=alerts],[data-key=settings])').length===19);
    assert.equal(await q('nav [aria-haspopup]').count(),21);
    await page.waitForFunction(()=>[...document.styleSheets].some(s=>s.href?.includes('/plex/style.css')));
    assert.equal(await q('link[href*="/plex/style.css"]').count(),1);
    assert.deepEqual([...recoveries.values()],[4,4,4]);
    await page.waitForFunction(()=>document.querySelector('img[src*="/modules/seerr/"]')?.naturalWidth>0);
    assert.equal(logos,2);
    assert.deepEqual(errors,[]);
  } finally { await browser.close(); }
}

(async () => {for(const name of ['webkit','chromium']) await check(name)})().catch(err=>{
  console.error(err.name,err.message.split('\n')[0].slice(0,120),err.stack?.match(/browser\.cjs:\d+/)?.[0]);
  process.exitCode=1;
});
