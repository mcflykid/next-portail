'use strict';
// node tests/windows.cjs DEMO_PUBLIQUE_AVEC_ALERTES
const assert=require('node:assert/strict');
const fs=require('node:fs');
const path=require('node:path');
const playwright=require('playwright');
const {localPage,origin,viewports}=require('./measure.cjs');
const root=fs.realpathSync(process.argv[2]);
const read=name=>fs.readFileSync(path.join(root,name),'utf8');
assert.equal(read('.next-portal-rust'),'isolated');
const files=new Map();
for(const item of fs.readdirSync(root,{recursive:true,withFileTypes:true})) {
  if(!item.isFile() || item.name.startsWith('.')) continue;
  const file=path.join(item.parentPath,item.name);
  files.set('/'+path.relative(root,file),file);
}
const base=JSON.parse(read('cadrans.json'));
const {timestamp}=base;
const {createHash}=require('node:crypto');
const requestCover=JSON.parse(read('details-requests.json'))[0].cover;
const requests=Array.from({length:8},(_,i)=>{
  const label='Demande '+(i+1)+' · Le carnet des phares oubliés et le voyage de la jeune étoile parmi les îles du grand archipel de la mer de verre, saison du vent';
  return {title:i?label.toLocaleUpperCase('fr-FR'):label,series:!!(i%2),status:i===0?'pending':i===1?'processing':'partial',
    percent:i<2?null:54,stalled:i===2,cover:requestCover};
});
const demo={fixtures:{timestamp},resolve(url){
  const target=new URL(url);
  if(target.origin===origin) return files.get(target.pathname==='/'?'/index.html':target.pathname);
}};

function fixture() {
  const d=structuredClone(base);
  d.system.history=Array.from({length:481},(_,i)=>[timestamp-(480-i)*30,
    i===480?8:Math.round(11+4*Math.sin(i/23)+30*Math.exp(-((i-181)**2)/150)+3*Math.sin(i/5)),
    i===480?38:Math.round(39+2*Math.sin(i/67)+10*Math.exp(-((i-235)**2)/2300))]);
  d.system.temperatures=Array.from({length:241},(_,i)=>[timestamp-(240-i)*60,
    i===240?41:Math.round(43+1.6*Math.sin(i/16)+11*Math.exp(-((i-90)**2)/110))]);
  d.disks=[32,35,34,36].map((temp,i)=>({model:'SATA',ok:true,size:1862.6,state:'sync',temp,slot:i+1}));
  d.storage={shared:false,root:{total:80,used:36,free:44,percent:45},home:{total:100,used:86,free:14,percent:86},
    data:{total:32,used:31,free:1,percent:96.9}};
  d.freebox={down:80000,up:600,bandwidth_down:8000000000,bandwidth_up:700000000,uptime:200000,missed:2};
  d.comparisons={};
  for(const key of ['cpu','ram','temperature','local_free','portal_free','host_free']) {
    d.comparisons[key]={at:timestamp,week:{at:timestamp-7*86400,delta:.5},
      month:{at:timestamp-30*86400,delta:-.3},year:{at:timestamp-365*86400,delta:0}};
  }
  return d;
}

function box() {
  const frame=document.querySelector('dialog[open]');
  const section=frame.querySelector(':scope > section');
  const bounds=frame.getBoundingClientRect();
  const clipped=[];
  for(const node of [frame,section,...frame.querySelectorAll('article,header,footer,.metric,.page-body')]) {
    if(node.clientWidth && (node.scrollHeight>node.clientHeight+2 || node.scrollWidth>node.clientWidth+2))
      clipped.push([node.tagName,node.className,node.scrollWidth-node.clientWidth,node.scrollHeight-node.clientHeight]);
  }
  return {width:Math.round(bounds.width),height:Math.round(bounds.height),clipped};
}

async function waitForPlexArt(page) {
  await page.waitForFunction(()=>{
    const art=document.querySelector('.plex-backdrop .art:not([hidden])');
    const stream=document.querySelector('.player').stream;
    return art && art.source===(stream.art || stream.cover) &&
      getComputedStyle(art).opacity==='1' && !document.querySelector('.plex-backdrop .previous');
  });
}

async function holdPlexArt(page) {
  await waitForPlexArt(page);
  await page.evaluate(()=>{window.plexGate={film:document.querySelector('.plex-backdrop .art')}});
  await holdPlexDecode(page);
}

async function holdPlexDecode(page) {
  await page.evaluate(()=>{
    const gate=window.plexGate;
    gate.waiting=false;
    const pending=new Promise(resolve=>gate.release=resolve);
    const decode=window.createImageBitmap;
    let cover=true;
    window.createImageBitmap=async(...args)=>{
      // Laisser passer la jaquette, puis retenir uniquement le décor.
      if(cover) {cover=false;return decode(...args)}
      window.createImageBitmap=decode;
      const image=await decode(...args);
      gate.waiting=true;
      await pending;
      return image;
    };
  });
}

async function checkPlexFade(page,rapid=false) {
  await page.waitForFunction(()=>window.plexGate.waiting);
  assert.ok(await page.evaluate(()=>{
    const {film}=window.plexGate;
    return film===document.querySelector('.plex-backdrop .art:not([hidden])') &&
      film.getClientRects().length && getComputedStyle(film).opacity==='1';
  }),'Plex · le film reste opaque pendant le décodage du décor suivant');
  await page.evaluate(rapid=>{
    const gate=window.plexGate,{film}=gate,backdrop=film.parentElement;
    // Intercepter le fondu à son démarrage et le mesurer à mi-parcours ou au quart,
    // indépendamment de la durée ou de la cadence de rendu du moteur.
    const observer=new MutationObserver(()=>{
      const art=backdrop.querySelector('.art:not([hidden])');
      if(!art || art===film) return;
      observer.disconnect();
      const [fade]=art.getAnimations();
      if(!fade) {gate.overlap=false;return}
      fade.pause();
      fade.currentTime=fade.effect.getComputedTiming().activeDuration/(rapid?4:2);
      const opacity=Number(getComputedStyle(art).opacity);
      gate.overlap=opacity>0 && opacity<1 && film===backdrop.querySelector('.previous') &&
        film.nextElementSibling===art && film.getClientRects().length>0 && getComputedStyle(film).opacity==='1';
      if(rapid) gate.fade=fade;
      else fade.play();
    });
    observer.observe(backdrop,{childList:true,subtree:true,attributes:true});
    gate.release();
  },rapid);
  await page.waitForFunction(()=>window.plexGate.overlap!=null);
  assert.ok(await page.evaluate(()=>window.plexGate.overlap),'Plex · le nouveau fond apparaît sur le film encore opaque');
  if(rapid) {
    await holdPlexDecode(page);
    await page.evaluate(()=>document.querySelector('.plex-controls button:last-child').click());
    await page.waitForFunction(()=>window.plexGate.waiting);
    assert.equal(await page.locator('.player [data-support=album]').count(),1);
    assert.ok(await page.evaluate(async()=>{
      const {film,fade,release}=window.plexGate;
      const series=fade.effect.target;
      const opacity=getComputedStyle(series).opacity;
      release();
      // Laisser passer le dessin du décor de l'album, le premier fondu toujours figé.
      await new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve)));
      const intact=film===document.querySelector('.plex-backdrop .previous') &&
        film.getClientRects().length>0 && getComputedStyle(film).opacity==='1' &&
        film.nextElementSibling===series && getComputedStyle(series).opacity===opacity;
      fade.play();
      return intact;
    }),'Plex · le film reste sous la série quand le fond de l’album est prêt');
    await waitForPlexArt(page);
  }
  await page.waitForFunction(()=>!window.plexGate.film.isConnected && !document.querySelector('.plex-backdrop .previous'));
  assert.equal(await page.locator('.plex-backdrop .art').evaluate(art=>getComputedStyle(art).opacity),'1');
  await page.evaluate(()=>{delete window.plexGate});
}

// Le retour d’onglet synthétique annule une lecture périodique déjà en vol.
// Suivre le seul index jusqu’à la consommation du JSON (y compris invalide).
function observeIndex() {
  const request=window.fetch.bind(window);
  let reading=0;
  window.indexIdle=()=>reading===0;
  window.fetch=(...args)=>args[0]==='cadrans.json'?index(...args):request(...args);
  async function index(...args) {
    reading++;
    let response;
    try {
      response=await request(...args);
      if(response.ok) {
        const read=response.json.bind(response);
        response.json=async()=>{
          try { return await read() }
          finally { reading-- }
        };
      }
      return response;
    } finally {
      if(!response?.ok) reading--;
    }
  }
}

function refreshIndex(page) {
  // Contrôle et événement dans la même tâche, sans aller-retour du pilote.
  return page.waitForFunction(()=>{
    if(!window.indexIdle()) return false;
    document.dispatchEvent(new Event('visibilitychange'));
    return true;
  });
}

// Le nombre de pages dépend de la hauteur utile. Le champ actif doit
// rester à l'écran si le téléphone pivote au milieu d'une saisie.
async function settingsRotation(page) {
  const {reference}=require('../site/portal/grille.js');
  const state={
    valeurs:{titre:'Portail',theme:'sombre',fond:'#101522',accent:'#93dbff',flou_px:12,
      espacement_px:8,matiere_fond:'carbone',couleur_lueur:'jaune',animation_fond:'pulse',
      animations:true,theme_decor:'espace'},
    positions:reference,libres:[6,9,14,28,32],themes:[{id:'espace',nom:'Espace'}],
    seuils_alertes:['cpu','ram','stockage'].map(mesure=>({mesure,avertissement:75,critique:95})),
    revision:'r'.repeat(43),csrf:'c'.repeat(43),reste_ms:300000
  };
  const writes=[];
  await page.route(origin+'/api/reglages',route=>{
    const req=route.request();
    if(req.method()==='PATCH'){
      writes.push([req.headers()['x-csrf-token'],req.postDataJSON()]);
      state.seuils_alertes[2].critique=91;
      state.revision='s'.repeat(43);
    }
    return route.fulfill({json:state,headers:{'Cache-Control':'no-store'}});
  });
  const panel=page.locator('dialog[open]');
  await page.locator('nav [data-key=settings]').tap();
  const next=panel.locator('[data-command=next]');
  const field=panel.locator('[name=stockage-critique]');
  await field.waitFor({state:'attached'});
  for(let n=0;n<12&&!await field.isVisible();n++)await next.tap();
  await field.fill('91');
  for(const [width,height] of [viewports.landscape,viewports.portrait]){
    await page.setViewportSize({width,height});
    await page.waitForFunction(w=>innerWidth===w,width);
    await page.evaluate(()=>new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>requestAnimationFrame(()=>r())))));
    assert(await field.isVisible(),'le seuil reste sur la page après rotation');
    assert(await field.evaluate(e=>document.activeElement===e),'la saisie conserve le focus');
    assert.equal(await field.inputValue(),'91');
  }
  await panel.getByRole('button',{name:'Enregistrer',exact:true}).tap();
  await panel.getByText('Réglages enregistrés.',{exact:true}).waitFor();
  assert.deepEqual(writes,[[state.csrf,{revision:'r'.repeat(43),
    seuils_alertes:[{mesure:'stockage',avertissement:75,critique:91}]}]]);
  await page.keyboard.press('Escape');
  await panel.waitFor({state:'hidden'});
}

async function exercise(browser,engine,viewport) {
  const errors=[];
  const {page,context,touch}=await localPage(browser,demo,viewport,errors,()=>{});
  page.on('requestfailed',request=>{
    const route=new URL(request.url()).pathname;
    const target=/^\/(?:cadrans|details-(?:plex|requests))\.json$/.test(route)?route:request.resourceType();
    console.error('Échec réseau',engine,viewport,target);
  });
  const data=fixture();
  let interrupted=false;
  const versions=new Map();
  function setRequests(rows) {
    const raw=JSON.stringify(rows);
    data.versions.requests=createHash('sha256').update(raw).digest('hex').slice(0,20);
    versions.set(data.versions.requests,raw);
    data.requests.count=rows.length;
  }
  const q=s=>page.locator(s);
  const click=where=>touch?where.tap():where.click();
  const check=async id=>{
    await page.evaluate(()=>new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r()))));
    const {width,height,clipped}=await page.evaluate(box);
    assert.deepEqual(clipped,[],engine+' '+viewport+' '+id+' déborde');
    assert.equal(await q('dialog details, dialog summary').count(),0);
    if(viewport==='portrait')assert.deepEqual([width,height],[354,596]);
    if(viewport==='desktop') {
      const expected=({S:430,M:590,L:760,XL:960})[await q('dialog').getAttribute('data-size')]??590;
      assert.ok(height>=630 && width===expected,id+' · dimensions bureau '+width+'×'+height);
    }
    return [width,height];
  };
  try {
    await page.addInitScript(observeIndex);
    if(viewport==='portrait') {
      setRequests(requests);
      await page.route(origin+'/details-requests.json*',r=>r.fulfill({
        body:versions.get(new URL(r.request().url()).searchParams.get('v')),contentType:'application/json'
      }));
    }
    await page.route(origin+'/cadrans.json',r=>r.fulfill(interrupted
      ?{body:'{"timestamp":',contentType:'application/json'}
      :{json:data,headers:{Date:new Date(data.timestamp*1000).toUTCString()}}));
    await page.goto(origin+'/');
    const plex=q('nav [data-key=plex][aria-haspopup]');
    await click(plex.locator('.bubble'));
    await q('dialog[open][data-module=plex] .player').first().waitFor();
    await page.waitForFunction(()=>!document.querySelector('dialog[open]')?.getAnimations().some(a=>a.playState==='running'));
    assert.deepEqual((await page.evaluate(box)).clipped,[],engine+' '+viewport+' Plex · navigation sans défilement');
    // Le même cadre accueille les flux anonymes et les trois exemples privés de la démo.
    const bounds=()=>q('dialog[open]').boundingBox();
    const initial=await bounds();
    const changeHash=hash=>page.evaluate(hash=>{location.hash=hash},hash);
    assert.equal(await q('.player canvas, .plex-backdrop canvas').count(),0);
    const galleryURL=origin+'/nouveautes.json*';
    let galleryReads=0;
    if(viewport==='desktop') await page.route(galleryURL,route=>{
      if(++galleryReads===1) return route.fulfill({contentType:'application/json',body:'{}'});
      return route.fallback();
    });
    const firstRead=viewport==='desktop'?page.waitForResponse(r=>new URL(r.url()).pathname==='/nouveautes.json'):null;
    await changeHash('plex');
    const dots=q('.plex-controls button[aria-current]');
    if(firstRead) {
      await (await firstRead).finished();
      await page.evaluate(()=>new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r()))));
      assert.equal(await dots.count(),2,'La fiche invalide conserve les lectures anonymes');
      assert.equal(galleryReads,1,'Aucune boucle immédiate');
      await refreshIndex(page);
    }
    await dots.nth(2).waitFor({timeout:4000});
    if(firstRead) {
      assert.equal(galleryReads,2,'Une seule reprise au relevé suivant à révision inchangée');
      await page.unroute(galleryURL);
    }
    for(const [i,kind] of ['bluray','box','album','bluray'].entries()) {
      if(i===1) await holdPlexArt(page);
      if(i) await click(q('.plex-controls button').last());
      await q('.player [data-support="'+kind+'"] .cover:not([hidden])').waitFor();
      if(i===1) await checkPlexFade(page);
      const art=q('dialog > .plex-backdrop .art:not([hidden])');
      await art.waitFor();
      const geometry=await page.evaluate(()=>{
        const frame=document.querySelector('dialog[open]'),b=frame.getBoundingClientRect();
        const bg=frame.querySelector(':scope > .plex-backdrop').getBoundingClientRect();
        const axes=['left','top','right','bottom'];
        const nodes=[...frame.querySelectorAll('section,.plex-stage,.player,.plex-info,.plex-specs,.plex-controls,footer')];
        return {full:axes.every(key=>Math.abs(b[key]-bg[key])<=1.5),
          scroll:nodes.filter(n=>n.scrollTop || n.scrollLeft || n.scrollHeight>n.clientHeight+1 || n.scrollWidth>n.clientWidth+1).map(n=>n.className||n.tagName)};
      });
      assert.deepEqual(geometry,{full:true,scroll:[]},engine+' '+viewport+' Plex · '+kind);
      assert.deepEqual(await bounds(),initial,'Cadre de lecture fixe');
      assert.equal(await q('.player .plex-progress').count(),1);
      assert.equal(await q('.player .plex-state .playing').count(),1);
      assert.equal(await q('.player .plex-state em').count(),4);
      assert.ok(await q('.plex-specs').getByText('Direct Play').count());
      assert.equal(await q('.player .plex-device').count(),1);
    }
    if(viewport==='desktop') {
      await holdPlexArt(page);
      await click(q('.plex-controls button').last());
      await checkPlexFade(page,true);
      await click(q('.plex-controls button').last());
    }
    // Sortir de la démo avant la fin du décodage. Aucun décor tardif ne doit revenir.
    await holdPlexArt(page);
    await click(q('.plex-controls button').last());
    await page.waitForFunction(()=>window.plexGate.waiting);
    await changeHash('');
    await q('.player strong').filter({hasText:'Session Plex'}).waitFor();
    assert.equal(await dots.count(),2);
    assert.equal(await q('.player canvas, .plex-backdrop canvas, .player .plex-device').count(),0);
    const lateCanvas=await page.evaluate(async()=>{
      let added=false;
      const observer=new MutationObserver(changes=>{
        if(changes.some(change=>[...change.addedNodes].some(node=>node.nodeName==='CANVAS'))) added=true;
      });
      observer.observe(document.querySelector('dialog[open]'),{childList:true,subtree:true});
      window.plexGate.release();
      delete window.plexGate;
      await new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve)));
      observer.disconnect();
      return added;
    });
    assert.equal(lateCanvas,false,'Plex · aucun décor tardif, même brièvement');
    assert.equal(await q('.player canvas, .plex-backdrop canvas, .player .plex-device').count(),0,
      'Plex · aucun retour des illustrations après la sortie de #plex');
    assert.deepEqual(await bounds(),initial);
    // Une ancienne fiche peut contenir un titre et des métadonnées très longs.
    const original=data.plex,version=data.versions.plex;
    const label='Horizon et les lumières de la ville '.repeat(5);
    const single=JSON.stringify([{title:label,artist:label,album:label,music:true,audio:'FLAC',
      cover:requestCover,mode:'direct',duration:179,position:23,bitrate:934}]);
    const address=origin+'/details-plex.json*';
    await page.route(address,route=>route.fulfill({body:single,contentType:'application/json'}));
    data.plex=[{playing:true,paused:false}];
    data.versions.plex=createHash('sha256').update(single).digest('hex').slice(0,20);
    await refreshIndex(page);
    await q('.plex-single .player canvas.cover:not([hidden])').waitFor();
    assert.deepEqual((await page.evaluate(box)).clipped,[],engine+' '+viewport+' Plex · métadonnées longues');
    assert.deepEqual(await bounds(),initial,'Disparition du sélecteur sans saut');
    await page.unroute(address);
    data.plex=original;
    data.versions.plex=version;
    await refreshIndex(page);
    await dots.nth(1).waitFor();
    assert.deepEqual(await bounds(),initial,'Retour du sélecteur sans saut');
    await page.keyboard.press('Escape');
    await q('dialog[open]').waitFor({state:'hidden'});
    assert.equal(await q('.plex-backdrop').count(),0);
    assert.ok(await plex.evaluate(e=>document.activeElement===e));
    for(const id of ['cpu','ram','storage','raid','freebox-delta','dsm','dockhand','c411','airvpn','alerts','tautulli','myelectricaldata','seerr','radarr','sonarr','deemix']) {
      const key=q('nav [data-key="'+id+'"]');
      await click(key.locator('.bubble'));
      const panel=q('dialog[open][data-module="'+id+'"]');
      await panel.waitFor();
      await page.waitForFunction(()=>document.querySelector('dialog[open] > section')?.firstElementChild);
      await page.waitForFunction(()=>!document.querySelector('dialog[open]')?.getAnimations().some(a=>a.playState==='running'));
      const size=await check(id);
      const open=panel.locator('h2 .open-app');
      if(['dsm','radarr','freebox-delta'].includes(id))assert.equal(await open.count(),1);
      if(await open.count()) {
        assert(await open.evaluate((a,id)=>{
          const tile=document.querySelector('nav [data-key="'+id+'"]');
          const h=a.parentElement, s=getComputedStyle(a), r=a.getBoundingClientRect();
          return s.translate==='none' && s.clipPath==='none' && h.scrollWidth<=h.clientWidth+1 &&
            a.href===tile.href && a.target==='_blank' && a.relList.contains('noopener') &&
            a.relList.contains('noreferrer') && [r.left+1.5,r.right-1.5].every(x=>
              document.elementFromPoint(x,r.top+r.height/2)?.closest('a')===a);
        },id),id+' · les deux extrémités du lien Ouvrir sont actives dans le titre');
      }
      const text=async()=>panel.locator('section').textContent();
      if(id==='c411') {
        assert.equal(await key.getAttribute('aria-label'),'Seedbox · 1 en réception · 1 en envoi');
        const face=key.locator('.face');
        const direction=await face.getAttribute('data-direction');
        assert.ok(['down','up'].includes(direction));
        if(viewport==='portrait') {
          await page.waitForFunction(expected=>document.querySelector('nav [data-key=c411] .face')?.dataset.direction===expected,
            direction==='down'?'up':'down',{timeout:6000});
          assert.equal(await face.locator('b').textContent(),'1');
        }
        assert.deepEqual(await panel.locator('.metric-title').allTextContents(),['Téléchargement','Envoi']);
        assert.deepEqual(await panel.locator('.magnitude').allTextContents(),['1','1']);
        assert.equal(await panel.locator('.task,progress,section article:not(.fact)').count(),0);
        assert.doesNotMatch(await text(),/Transfert \d|Données restantes|min restantes|%/);
        const at=data.observed.downloads;
        const timeZone=await q('html').getAttribute('data-zone')||'Europe/Paris';
        const end=new Date((at+3750)*1000).toLocaleTimeString('fr-FR',{hour:'2-digit',minute:'2-digit',timeZone});
        const seen=[];
        const next=panel.locator('[data-command=next]');
        for(let i=1;i<=5;i++) {
          assert.deepEqual(await check('Seedbox · page '+i),size);
          seen.push(...await panel.locator('.fact:visible').evaluateAll(rows=>rows.map(row=>[
            row.querySelector('strong').textContent,row.querySelector('.fact-value').textContent])));
          if(!await next.count() || await next.isDisabled()) break;
          await click(next);
        }
        assert.deepEqual(seen,[
          ['Débits','↓ 12 ko/s · ↑ 2 ko/s'],['En attente','0 transfert'],
          ['Fin estimée des transferts actifs',end],['Torrents en partage','3'],
          ['Espace libre du volume de téléchargement','128 Gio']
        ]);
        assert.equal(await panel.locator('.readings time').getAttribute('datetime'),new Date(at*1000).toISOString());
      }
      assert.doesNotMatch(await text(),/Détails indisponibles|undefined|NaN/);
      if(id==='seerr') {
        await panel.locator('.request canvas.cover').first().waitFor();
        assert.equal(await panel.locator('.request button,.request a,.request[role=button]').count(),0,
          'Seerr · liste sans bouton Détail ni action superposée');
        await click(panel.locator('.request strong').first());
        assert.equal(await panel.locator('.item-detail,[data-command=back]').count(),0,'Seerr · liste seule');
        assert.ok(await panel.getByRole('link',{name:'Ouvrir Seerr dans un nouvel onglet'}).isVisible());
        assert.ok(await panel.locator('.readings time').isVisible(),'Seerr · dernier relevé');
      }
      if(id==='seerr' && viewport==='portrait') {
        const rows=panel.locator('.request');
        assert.deepEqual(await rows.locator('strong').allTextContents(),requests.map(r=>r.title));
        assert.deepEqual((await rows.locator('.request-status').allTextContents()).slice(0,3),
          ['En attente','En traitement','Partiellement disponible · 54 %']);
        const next=panel.locator('[data-command=next]');
        const prev=panel.locator('[data-command=prev]');
        const number=async()=>parseInt(await panel.locator('.pager .page-number').textContent(),10);
        const row=rows.nth(2);
        if(!await row.isVisible()) await next.press('Enter');
        assert.ok(await row.getByText('Aucune progression observée depuis 1 h').isVisible());
        assert.deepEqual(await check('Seerr · blocage'),size);
        if(await number()===1) await next.press('Enter');
        assert.equal(await number(),2);
        // La mise à jour conserve la page et le focus, même si sa composition change.
        const refresh=async items=>{
          setRequests(items);
          data.observed.requests=++data.timestamp;
          await refreshIndex(page);
          await page.waitForFunction(stamp=>document.querySelector('dialog .readings time')?.dateTime===stamp,
            new Date(data.timestamp*1000).toISOString());
          assert.deepEqual(await check('Seerr · actualisation'),size);
          assert.equal(await number(),2);
          assert.ok(await next.evaluate(b=>document.activeElement===b),'Seerr · focus sur la pagination');
        };
        await refresh(requests.map((item,i)=>i===2?{...item,percent:63,stalled:false}:item));
        // Sans le message de blocage, la troisième ligne peut tenir sur la première page.
        if(!await row.isVisible()) await prev.press('Enter');
        assert.ok(await row.getByText('63 %').isVisible());
        assert.equal(await row.locator('.blocked').count(),0);
        if(await number()===1) await next.press('Enter');
        const inserted={...requests[0],title:'Nouvelle demande'};
        const moved={...requests[2],percent:71,stalled:false};
        await refresh([inserted,requests[0],requests[1],moved,...requests.slice(3,7)]);
        assert.equal(await rows.nth(3).locator('strong').textContent(),moved.title);
        assert.equal(await rows.nth(3).locator('.quantity').textContent(),'71 %');
        const reordered=[inserted,requests[0],requests[1],moved,{...moved,percent:75},...requests.slice(4,7)];
        await refresh(reordered);
        await click(prev);
        const seen=[];
        for(let i=1;i<=reordered.length;i++) {
          assert.equal(await number(),i);
          assert.deepEqual(await check('Seerr · page '+i),size);
          seen.push(...await panel.locator('.request:visible').evaluateAll(nodes=>nodes.map(n=>[
            n.querySelector('strong').textContent,n.querySelector('.quantity')?.textContent??null])));
          if(await next.isDisabled()) break;
          await click(next);
        }
        assert.deepEqual(seen,reordered.map(r=>[r.title,r.percent==null?null:r.percent+' %']),
          'Seerr · tous les titres et les progressions des demandes homonymes');
        assert.ok(await prev.evaluate(b=>document.activeElement===b),'Seerr · retour possible au clavier');
      }
      if(id==='cpu' || id==='ram') {
        assert.equal(await panel.locator('.metric').count(),2);
        for(const m of await panel.locator('.metric').all())
          assert.equal(await m.evaluate(n=>getComputedStyle(n).backgroundColor),'rgba(0, 0, 0, 0)');
        assert.equal(await panel.locator('.chart canvas').count(),id==='cpu'?2:1);
        assert.equal(await panel.locator('[data-bar="1"]').count(),id==='ram'?1:0);
        if(id==='ram') {
          assert.equal(await panel.locator('.chart .series-label').textContent(),'Mémoire utilisée');
          const allocation=panel.locator('.allocation');
          assert.ok(await allocation.getByText('Mémoire actuelle',{exact:true}).isVisible(),'RAM · libellé de la barre instantanée');
          const bar=allocation.getByRole('progressbar',{name:'Mémoire actuelle',exact:true});
          assert.ok(await bar.isVisible(),'RAM · barre nommée et visible avec son libellé');
          assert.equal(await bar.evaluate(n=>n.value),data.system.ram);
        }
        const chart=panel.locator('.chart:visible').first();
        const slider=chart.locator('canvas');
        if(touch) await slider.tap();
        else await slider.press('ArrowLeft');
        assert.ok(await chart.locator('.stats').isVisible(),id+' · moyenne et maximum conservés');
        assert.ok(await chart.evaluate(n=>{
          const value=n.querySelector('.reading');
          const v=value.getBoundingClientRect();
          const times=n.querySelectorAll('footer span');
          const start=times[0].getBoundingClientRect(),end=times[times.length-1].getBoundingClientRect();
          return Number(getComputedStyle(value).opacity)>0 && v.width>0 && v.left>=start.right && v.right<=end.left &&
            v.bottom>=start.top && v.top<=start.bottom;
        }),id+' · point visible entre les repères sans les couvrir');
        assert.deepEqual(await check(id+' sélection'),size);
      }
      if(id==='storage') {
        assert.deepEqual(await panel.locator('[data-bar]').evaluateAll(a=>a.map(n=>n.dataset.tone)),['good','warning','critical']);
        assert.doesNotMatch(await text(),/Remplissage|Dès (85|95)\s*%/);
        assert.equal(await panel.locator('.legend').count(),0,'Stockage · légende et séparateur retirés');
        const footer=panel.locator('footer.readings');
        assert.ok(await footer.locator('time').isVisible(),'Stockage · dernier relevé visible');
        assert.ok(await footer.evaluate(n=>parseFloat(getComputedStyle(n).borderTopWidth)>0),
          'Stockage · séparateur du dernier relevé conservé');
      }
      if(['cpu','ram','storage'].includes(id)) {
        const compare=panel.getByRole('button',{name:/Écarts/});
        await click(compare);
        for(const days of [7,30,365]) {
          await click(panel.getByRole('button',{name:days+' jours',exact:true}));
          assert.deepEqual(await check(id+' '+days),size);
          const periods=await panel.locator('.comparisons tr:visible th').allTextContents();
          assert.ok(periods.length>0&&periods.every(v=>v===days+' jours'));
        }
        await click(panel.getByRole('button',{name:'Retour',exact:true}));
        assert.deepEqual(await check(id+' retour'),size);
        assert.ok(await compare.isVisible());
      }
      if(id==='raid') {
        assert.equal(await panel.locator('[data-bar="1"]').count(),4);
        assert.match(await text(),/Fonctionnel/);
        assert.equal(await panel.locator('.metric svg,.metric img').count(),0);
      }
      if(id==='freebox-delta') {
        assert.equal(await panel.locator('h2').evaluate(h=>h.firstChild.textContent),'Freebox');
        assert.doesNotMatch(await text(),/Delta|Fibre|[aA]ppareils|[Tt]empérature|firmware|adresse IP/);
        for(const value of ['0,64','0,0048','8 000','700'])
          assert.ok((await text()).replace(/\s/g,' ').includes(value+' Mbit/s'),value);
        assert.equal(await panel.locator('[data-field=missed]').textContent(),'2');
        // Une réponse interrompue déclenche le repli du navigateur sur le
        // relevé précédent. Le compteur ne doit alors plus être affirmé.
        interrupted=true;
        await refreshIndex(page);
        await page.waitForFunction(()=>document.querySelector('dialog section')?.textContent.includes('Débits au dernier relevé'));
        assert.equal(await panel.locator('[data-field=missed]').textContent(),'Indisponible');
        assert.deepEqual(await check(id+' hors ligne'),size);
        interrupted=false;
        data.freebox.missed=0;
        await refreshIndex(page);
        await page.waitForFunction(()=>document.querySelector('[data-field=missed]')?.textContent==='0');
        assert.ok((await text()).includes('Débits actuels'));
        delete data.freebox.missed;
        await refreshIndex(page);
        await page.waitForFunction(()=>document.querySelector('[data-field=missed]')?.textContent==='Indisponible');
        assert.deepEqual(await check(id+' sans droit appels'),size);
      }
      await page.keyboard.press('Escape');
      await q('dialog[open]').waitFor({state:'hidden'});
      assert.ok(await key.evaluate(e=>document.activeElement===e),id+' · retour clavier');
    }
    if(viewport==='portrait')await settingsRotation(page);
    assert.deepEqual(errors,[]);
    console.log(engine,viewport,'17 fenêtres, navigation et mesures vérifiées');
  } finally {await context.close()}
}

async function main() {
  for(const engine of ['webkit','chromium']) {
    const browser=await playwright[engine].launch();
    try {for(const viewport of Object.keys(viewports)) await exercise(browser,engine,viewport)}
    finally {await browser.close()}
  }
}
if(require.main===module) main().catch(e=>{console.error(e);process.exitCode=1});
module.exports={fixture,box,demo,settingsRotation};
