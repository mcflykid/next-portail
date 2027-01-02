'use strict';
// node tests/alerts.cjs DEMO_AVEC_ALERTES DOSSIER_NEUF
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const {createHash} = require('node:crypto');
const playwright = require('playwright');
const {prepare,origin,localPage,viewports} = require('./measure.cjs');

const demo=prepare(process.argv[2],process.argv[3]);
const read=file=>fs.readFileSync(demo.resolve(origin+'/'+file),'utf8');
const original=read('portal/modules.txt');
const index=JSON.parse(read('cadrans.json'));
const start=demo.fixtures.timestamp;
const dial='nav button[data-key=alerts]';
const panel='dialog[open][data-module=alerts]';
const current='dialog[open] .alerts-intro';
const notify='dialog[open] .alerts-notify';
const groupButton=(page,key)=>page.locator(panel+' button[data-target="'+key+'"]');
const back=page=>page.getByRole('button',{name:'Retour au bilan',exact:true});
const visibleRow=(page,key)=>page.locator(panel+' [data-group="'+key+'"] article:visible');
const step=(page,label,forward=true)=>page.getByRole('button',{name:(forward?'Suivant':'Précédent')+' · '+label,exact:true});
const groups=['incidents','recoveries','verified','resources'];
const colors={ok:'rgb(96, 237, 180)',unknown:'rgb(169, 182, 200)',
  warning:'rgb(255, 174, 72)',critical:'rgb(255, 101, 109)'};

// Les visites de référence lisent les fichiers du collecteur sans modification.
// Ces assertions excluent la grille historique et le faux cadran de personnalisation.
function projection() {
  const spec=JSON.parse(read('modules/alerts/module.json'));
  assert.equal(spec.dial[0],'alerts');
  assert.equal(spec.dial[1],'Alertes');
  assert.deepEqual(spec.assets,['widget.js','style.css']);
  assert(!spec.url);
  const hash=createHash('sha256');
  for(const name of spec.assets) hash.update(read('modules/alerts/'+name));
  assert.equal(spec.revision,hash.digest('hex').slice(0,16));
  const line=original.split('\n').filter(l=>l.startsWith('alerts '));
  assert.equal(line.length,1);
  assert.deepEqual(JSON.parse(Buffer.from(line[0].split(' ')[1],'base64')),spec);
  const report=index.alerts;
  assert(report?.summary && report.title && report.updatedAt===start,'Rapport de démo absent');
  assert(report.validUntil>start && report.validUntil<=start+180);
  for(const key of groups) assert(Array.isArray(report[key]));
  assert.equal(report.level,'ok');
  assert.equal(report.title,'Aucune anomalie détectée');
  assert.equal(report.incidents.length+report.recoveries.length,0);
  for(const id of ['cpu','ram','storage','dsm','myelectricaldata']) assert(report.resources.some(row=>row.module===id));
  for(const id of ['plex','freebox-delta','airvpn','radarr','sonarr','deemix','raid','weather','bookorbit'])
    assert(report.verified.some(row=>row.module===id));
  for(const row of [...report.verified,...report.resources]) {
    assert.equal(index.status[row.module].state,'fresh');
    assert(row.at>0 && row.at<=start && row.text && row.title);
  }
}

function simulate() {
  // Les API système restent isolées. Même une voix française disponible ne
  // doit déclencher ni inventaire, ni lecture, ni arrêt d’un lecteur natif.
  const api=window.mock={voiceReads:0,calls:0,messages:[],permission:localStorage.getItem('mock-permission')||'default',
    result:'granted'};
  const speech=new EventTarget();
  speech.getVoices=()=>[{localService:true,lang:'fr-FR'}];
  api.voicesChanged=()=>speech.dispatchEvent(new Event('voiceschanged'));
  const services={speechSynthesis:speech,SpeechSynthesisUtterance:class {}};
  for(const [name,value] of Object.entries(services))
    Object.defineProperty(window,name,{get(){api.voiceReads++;return value}});
  for(const [name,value] of Object.entries({
    Notification:class {
      static synthetic=true;
      static get permission() {return api.permission}
      static async requestPermission() {
        api.calls++;
        if(api.hold) await new Promise(resolve=>{api.release=resolve});
        localStorage.setItem('mock-permission',api.result);
        return api.permission=api.result;
      }
      constructor(title,options) {api.messages.push({title,options})}
      close() {}
    }
  })) Object.defineProperty(window,name,{value});
  Object.defineProperty(navigator,'mediaDevices',{value:undefined});
}

async function visit(browser,viewport,run,options={}) {
  const errors=[];
  const {page,context}=await localPage(browser,demo,viewport,errors,()=>{});
  const state={data:structuredClone(index),catalog:original};
  try {
    await context.addInitScript(simulate);
    if(options.mock) {
      await context.route(origin+'/portal/modules.txt',r=>r.fulfill({body:state.catalog,contentType:'text/plain'}));
      await context.route(origin+'/cadrans.json',r=>r.fulfill({json:state.data,
        headers:{Date:new Date((state.now??state.data.timestamp)*1000).toUTCString()}}));
    }
    await page.emulateMedia({reducedMotion:options.reduced?'reduce':'no-preference',colorScheme:options.theme||'dark'});
    await run(page,state);
    if(!page.isClosed()) assert.equal(await page.evaluate(()=>mock.voiceReads),0,'API vocale intacte');
    assert.deepEqual(errors,[]);
  } finally {await context.close()}
}

async function ready(page) {
  await page.goto(origin+'/');
  assert(await page.evaluate(()=>Notification.synthetic && typeof Object.getOwnPropertyDescriptor(window,'speechSynthesis')?.get==='function' && !navigator.mediaDevices),
    'Arrêt obligatoire si les doubles locaux ne sont pas installés');
  await page.locator('nav.ready').waitFor();
  await page.locator('nav').evaluate(n=>Promise.all(n.getAnimations().map(a=>a.finished)));
}
async function capture(page,file) {
  const png=await page.screenshot({path:path.join(demo.destination,file+'.png')});
  assert.deepEqual([png.readUInt32BE(16),png.readUInt32BE(20)],Object.values(page.viewportSize()));
}
async function close(page,id='alerts') {
  await page.keyboard.press('Escape');
  await page.locator('dialog[open]').waitFor({state:'hidden'});
  assert.equal(await page.evaluate(()=>document.activeElement?.dataset.key),id);
}
async function geometry(page) {
  const result=await page.evaluate(()=>{
    const main=document.querySelector('main');
    const nodes=[...document.querySelectorAll('nav > div:not([hidden]) > *')];
    const keys=nodes.filter(n=>n.hasAttribute('data-key')).map(n=>n.dataset.key);
    const rows=[...document.querySelectorAll('nav > div:not([hidden])')];
    const center=rows[Math.floor(rows.length/2)];
    return {keys,pair:[...center.children].map(n=>n.dataset.key).join(' '),
      lengths:rows.map(r=>r.childElementCount),
      vertical:matchMedia('(max-width: 600px) and (orientation: portrait)').matches,
      ordered:nodes.every((n,i)=>n.dataset.position===String(i)),
      clock:nodes[18]?.dataset.key,decor:nodes.filter(n=>n.classList.contains('hex-decor')).length,
      overflow:Math.max(main.scrollHeight-main.clientHeight,main.scrollWidth-main.clientWidth),
      fits:nodes.every(node=>{
        const bubble=node.querySelector('.bubble').getBoundingClientRect();
        return Math.abs(bubble.width-bubble.height*104/116)<1 && bubble.top>=0 && bubble.left>=0
          && bubble.right<=innerWidth+1 && bubble.bottom<=innerHeight+1
          && (node.hasAttribute('data-key') ? node.querySelector('.caption').getBoundingClientRect().bottom<=innerHeight+1 :
            node.getAttribute('aria-hidden')==='true' && getComputedStyle(node).pointerEvents==='none' &&
            node.tabIndex<0 && !node.querySelector('.caption,.orbit-edge,button,a'));
      })};
  });
  assert.deepEqual(result.lengths,result.vertical?[3,4,5,4,5,4,5,4,3]:[4,5,6,7,6,5,4]);
  assert(result.ordered);
  assert.equal(result.clock,'clock');
  assert.equal(result.decor,4);
  assert.equal(result.keys.length,33);
  assert.equal(new Set(result.keys).size,33);
  for(const id of ['clock','date','weather','alerts','settings']) assert(result.keys.includes(id));
  assert.equal(result.keys.at(-1),'alerts');
  assert.match(result.pair,/\bclock plex\b/);
  assert(result.fits && result.overflow<=1,'Grille hexagonale sans débordement');
  assert.equal(await page.locator(dial).count(),1);
  assert.equal(await page.locator(dial+' .caption').innerText(),'Alertes');
  assert.equal(await page.locator(dial).getAttribute('aria-haspopup'),'dialog');
  assert.equal(await page.locator(dial).getAttribute('href'),null);
  assert.equal(await page.locator(dial+' .dial svg path').count(),1);
  assert.equal(await page.locator(dial+' .orbit').evaluate(n=>getComputedStyle(n).color),'rgb(255, 213, 74)');
}
async function layout(page) {
  await page.evaluate(()=>new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(()=>resolve()))));
  await page.locator(panel).evaluate(d=>Promise.all(d.getAnimations().map(a=>a.finished)));
  assert(await page.locator(panel).evaluate(d=>{
    const box=d.getBoundingClientRect();
    const scroll=d.querySelector('section');
    const heading=d.querySelector('h3').getBoundingClientRect();
    const stamp=d.querySelector('header small').getBoundingClientRect();
    const close=d.querySelector('header button').getBoundingClientRect();
    return Math.abs(box.left+box.right-innerWidth)<=2 && Math.abs(box.top+box.bottom-innerHeight)<=2 &&
      box.top>=0 && box.bottom<=innerHeight && box.left>=0 && box.right<=innerWidth &&
      close.right<=box.right && close.top>=box.top && stamp.bottom<=box.bottom &&
      heading.bottom<=scroll.getBoundingClientRect().bottom && scroll.scrollWidth<=scroll.clientWidth+1 &&
      scroll.scrollHeight<=scroll.clientHeight+1 && scroll.scrollTop===0 &&
      d.scrollWidth<=d.clientWidth+1 && d.scrollHeight<=d.clientHeight+1;
  }),'Fenêtre centrée, bilan et commandes visibles');
}
async function level(page,expected) {
  const button=page.locator(dial);
  await page.waitForFunction(([selector,state])=>document.querySelector(selector)?.dataset.level===state,[dial,expected]);
  assert.match(await button.getAttribute('aria-label'),/^Alertes\b/);
  // Le liseré indique un natif, la couleur du relevé porte encore la gravité.
  assert.equal(await button.locator('.orbit').evaluate(n=>getComputedStyle(n).color),'rgb(255, 213, 74)');
  assert.equal(await button.locator('.dial b').evaluate(n=>getComputedStyle(n).color),colors[expected]);
  assert.equal(await button.evaluate(n=>n.getAnimations({subtree:true}).length),0);
  if(page.viewportSize().width===320) {
    const {gap,label}=await button.evaluate(n=>{
      const face=n.querySelector('.orbit > svg > path');
      const range=document.createRange();
      range.selectNodeContents(n.querySelector('b'));
      const text=range.getBoundingClientRect();
      // Aux deux bouts de la ligne, élargir le trait sans modifier le SVG.
      // Le premier contact tient compte des pans inclinés et des arrondis.
      const matrix=face.getScreenCTM();
      const outline=new Path2D();
      outline.addPath(new Path2D(face.getAttribute('d')),matrix);
      const ctx=document.createElement('canvas').getContext('2d');
      const stroke=parseFloat(getComputedStyle(face).strokeWidth)*Math.hypot(matrix.a,matrix.b);
      const y=(text.top+text.bottom)/2;
      const ends=[text.left,text.right];
      let gap=0,upper=face.getBoundingClientRect().width;
      if(ends.every(x=>ctx.isPointInPath(outline,x,y))) for(let i=0;i<20;i++) {
        const mid=(gap+upper)/2;
        ctx.lineWidth=stroke+2*mid;
        if(ends.some(x=>ctx.isPointInStroke(outline,x,y))) upper=mid;
        else gap=mid;
      }
      return {gap,label:range.toString()};
    });
    assert(gap>=1,'Laisser 1 px entre « '+label+' » et le contour à 320 px, marge mesurée '+gap.toFixed(2)+' px');
  }
}
async function detailTitles(browser) {
  await visit(browser,'desktop',async page=>{
    await ready(page);
    for(const [id,group,title] of [
      ['freebox-delta','verified','Freebox'],
      ['myelectricaldata','resources','MyElectricalData']
    ]) {
      const row=index.alerts[group].find(item=>item.module===id);
      await page.locator(dial).click();
      await groupButton(page,group).click();
      const position=index.alerts[group].indexOf(row);
      for(let i=0;i<position;i++) await step(page,'Ressources du serveur').click();
      await page.getByRole('button',{name:'Voir la fiche · '+row.title,exact:true}).click();
      const heading=page.locator('dialog[open][data-module='+id+'] h2');
      assert.equal(await heading.evaluate(h=>h.firstChild.textContent),title);
      await close(page,id);
    }
  },{mock:true,reduced:true});
}

async function ownerExpiry(browser) {
  await visit(browser,'desktop',async(page,state)=>{
    const spec=JSON.parse(read('modules/alerts/module.json'));
    spec.acknowledgements=true;
    state.catalog=original.replace(/^alerts .*$/m,'alerts '+Buffer.from(JSON.stringify(spec)).toString('base64'));
    const calls=[];
    await page.route(origin+'/api/alertes',route=>{
      calls.push(route.request().method());
      return route.fulfill({json:{csrf:'a'.repeat(43),maintenant:start,validite:start+120,reste_ms:300000,
        alertes:[{id:'a'.repeat(64),titre:'Volume du banc',niveau:'critical',depuis:start-300,masquee:false}]}});
    });
    await ready(page);
    await page.locator(dial).click();
    const sheet=page.locator(panel);
    const manage=sheet.getByRole('button',{name:'Gérer les alertes'});
    await manage.click();
    const button=sheet.getByRole('button',{name:'Masquer · Volume du banc'});
    await button.waitFor();
    await button.evaluate(el=>{
      const now=Date.now;
      Date.now=()=>now()+121000;
      window.dispatchEvent(new Event('focus'));
      el.click(); // Un clic déjà en attente ne doit jamais envoyer un PATCH périmé.
    });
    assert.equal(await sheet.locator('.alerts-owner').textContent(),'');
    assert(await manage.isVisible());
    assert(await sheet.locator('.report').isVisible());
    await close(page);
    assert.deepEqual(calls,['GET']);
  },{mock:true,reduced:true});
}

async function visitors(browser,name) {
  let first;
  for(const viewport of Object.keys(viewports)) await visit(browser,viewport,async page=>{
    await ready(page);
    await geometry(page);
    await level(page,index.alerts.level);
    await capture(page,name+'-'+viewport+'-grille');
    const trigger=page.locator(dial);
    if(viewport==='desktop') await trigger.click();
    else if(viewport==='portrait') await trigger.tap();
    else {
      await trigger.focus();
      await page.keyboard.press(viewport==='landscape'?'Space':'Enter');
    }
    await page.locator(current).waitFor();
    await layout(page);
    const dialog=page.locator(panel);
    assert(await dialog.evaluate(d=>d.querySelector('section').getBoundingClientRect().bottom-
      d.querySelector('.alerts-groups').getBoundingClientRect().bottom<55),'Éviter une grande zone vide sous le bilan');
    assert.equal(await dialog.locator('h3').textContent(),index.alerts.title);
    assert.equal(await dialog.locator('.alerts-intro p').textContent(),index.alerts.summary);
    assert.match(await dialog.locator('header small').innerText(),/\d\d:\d\d/);
    assert.equal(await dialog.locator('footer.readings time').getAttribute('datetime'),new Date(index.alerts.updatedAt*1000).toISOString());
    const text=await dialog.textContent();
    for(const entry of groups.flatMap(k=>index.alerts[k])) assert(text.includes(entry.text));
    first??=text;
    assert.equal(text,first,'Même bilan pour chaque contexte anonyme');
    assert.equal(await dialog.locator('a').count(),0);
    assert.equal(await dialog.locator('.alerts-listen').count(),0);
    assert.deepEqual(await page.evaluate(()=>[mock.voiceReads,mock.calls,mock.messages.length]),[0,0,0]);
    await capture(page,name+'-'+viewport+'-bilan');
    await close(page);
  });
}

function sample(offset=0) {
  const at=start+offset;
  const entry=(module,title,text,level='ok')=>({module,title,text,level,at,since:null,advice:null});
  const outage=entry('airvpn','Tunnel VPN','Le tunnel VPN est arrêté. Les transferts qui en dépendent peuvent être interrompus.','critical');
  outage.since=start-90;
  outage.advice='Vérifiez le tunnel avant de reprendre les transferts qui l’exigent.';
  const lost=entry('radarr','Nouveautés','Les galeries Films, Séries et Albums utilisent le même relevé Plex. Les dernières nouveautés ne peuvent pas toutes être vérifiées.','unknown');
  lost.at=null;
  const disk=entry('raid','Santé des disques','Les données SMART sont incomplètes. La santé de tous les disques reste à vérifier.','unknown');
  const recovered=entry('freebox-delta','Connexion Internet','La Freebox confirme le retour de la connexion Internet.');
  recovered.at=start-300;
  return {title:'Incident critique confirmé',level:'critical',summary:outage.text,updatedAt:at,validUntil:at+66,
    incidents:[outage,lost,disk],recoveries:[recovered],
    verified:[entry('raid','Ensemble RAID','Tous les membres du RAID sont synchronisés.')],
    resources:[entry('cpu','Processeur','La charge est redescendue après une pointe.'),
      entry('ram','Mémoire','La consommation de mémoire est stable.'),
      entry('storage','Volume du portail','Espace disponible, historique insuffisant pour mesurer une tendance.')]};
}

async function refresh(page) {
  await Promise.all([
    page.waitForResponse(origin+'/cadrans.json'),
    page.evaluate(()=>document.dispatchEvent(new Event('visibilitychange')))
  ]);
  await page.evaluate(()=>new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(()=>resolve()))));
}
function install(state,snapshot) {
  state.data={...index,timestamp:snapshot.updatedAt,alerts:snapshot};
  state.now=snapshot.updatedAt;
}

async function reportPages(browser,name) {
  for(const viewport of Object.keys(viewports)) await visit(browser,viewport,async(page,state)=>{
    const report=sample();
    const other={...report.incidents[0],module:'raid',level:'warning',title:'Synchronisation du RAID',
      text:'La synchronisation du RAID est en cours.',advice:'Vérifiez la progression.'};
    report.incidents.splice(1,0,other);
    install(state,report);
    await ready(page);
    await page.locator(dial).click();
    await page.locator(current).waitFor();
    const dialog=page.locator(panel);
    assert.equal(await dialog.locator('details, summary, [aria-expanded]').count(),0,'Le rapport ne se déplie pas');
    const height=await dialog.evaluate(d=>d.offsetHeight);
    const fixed=async()=>{
      await layout(page);
      assert.equal(await dialog.evaluate(d=>d.offsetHeight),height,'Hauteur de la fenêtre constante');
      assert.equal(await dialog.locator('h3:visible').first().textContent(),report.title);
    };
    await fixed();
    assert.equal(await dialog.locator('button[data-target]:visible').count(),4);
    assert.equal(await visibleRow(page,'incidents').count(),1);
    assert(await visibleRow(page,'incidents').getByText(report.incidents[0].title,{exact:true}).isVisible());
    await capture(page,name+'-'+viewport+'-incidents');
    await step(page,'Incidents').click();
    assert((await visibleRow(page,'incidents').innerText()).includes(other.text));
    assert((await visibleRow(page,'incidents').innerText()).includes(other.advice));
    await fixed();
    await groupButton(page,'resources').focus();
    await page.keyboard.press('Enter');
    assert(await back(page).isVisible());
    assert.equal(await dialog.locator('button[data-target]:visible').count(),0);
    assert.equal(await visibleRow(page,'incidents').count(),0);
    await step(page,'Ressources du serveur').click();
    const item=visibleRow(page,'resources');
    assert((await item.innerText()).includes(report.resources[1].text));
    await fixed();
    await capture(page,name+'-'+viewport+'-ressources');
    const dates=await item.locator('time').elementHandles();
    assert(dates.length);
    await refresh(page);
    for(const date of dates) assert(await date.evaluate(n=>n.isConnected),'Date intacte sur un relevé identique');
    const [held]=report.resources.splice(1,1);
    report.resources.unshift(held);
    held.text='La mesure mémoire a été renouvelée.';
    const link=item.getByRole('button',{name:/Voir la fiche/});
    await link.focus();
    await refresh(page);
    assert((await item.innerText()).includes(held.text));
    assert(await link.evaluate(n=>n===document.activeElement));
    assert(await step(page,'Ressources du serveur',false).isDisabled());
    await back(page).click();
    assert(await groupButton(page,'resources').evaluate(b=>b===document.activeElement));
    assert((await visibleRow(page,'incidents').innerText()).includes(other.title));
    await step(page,'Incidents',false).click();
    await fixed();
    for(const [key,rows] of [['unknown',report.incidents.slice(2)],['recoveries',report.recoveries],['verified',report.verified]]) {
      await groupButton(page,key).click();
      for(const [i,row] of rows.entries()) {
        if(i) await step(page,'Points à vérifier').click();
        const entry=visibleRow(page,key);
        assert((await entry.innerText()).includes(row.title));
        assert((await entry.innerText()).includes(row.text));
        if(row.at) assert.equal(await entry.locator('time').getAttribute('datetime'),new Date(row.at*1000).toISOString());
        await fixed();
      }
      await back(page).click();
      assert(await groupButton(page,key).evaluate(b=>b===document.activeElement));
    }
    await close(page);
  },{mock:true,reduced:true});
}

function variantCatalog(size) {
  return original.replace(/^alerts (.+)$/m,(_,encoded)=>{
    const spec=JSON.parse(Buffer.from(encoded,'base64'));
    spec.size=size;
    spec.color='#0055ff';
    return 'alerts '+Buffer.from(JSON.stringify(spec)).toString('base64');
  });
}

// Un paragraphe peut être présent et le dialogue tenir dans l’écran alors
// que sa zone de lecture, rognée par overflow:clip, ne contient aucune ligne.
async function landscapeMessages(browser,name) {
  for(const size of ['démo','S']) await visit(browser,'compact',async(page,state)=>{
    if(size==='S') state.catalog=variantCatalog(size);
    await ready(page);
    await page.locator(dial).tap();
    await groupButton(page,'resources').tap();
    const first=index.alerts.resources[0];
    const read=async(label,text,key='resources',tag='p')=>{
      const row=visibleRow(page,key),message=row.locator(tag);
      assert.equal(await message.textContent(),text);
      await page.evaluate(()=>new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(()=>resolve()))));
      const {height,line}=await message.evaluate(p=>({
        height:p.closest('.report-message').clientHeight,line:parseFloat(getComputedStyle(p).lineHeight)
      }));
      assert(height>=Math.floor(line),label+' · '+height+' px pour une ligne de '+line+' px');
      await layout(page);
      const previous=step(page,'Texte de la fiche',false);
      for(let i=0;i<30 && await previous.isVisible() && await previous.isEnabled();i++) await previous.tap();
      await capture(page,name+'-'+size+'-'+label);
      const seen=new Set(),more=step(page,'Texte de la fiche');
      for(let i=0;i<30;i++) {
        await layout(page);
        const letters=await message.evaluate(p=>{
          const result=[],range=document.createRange(),n=p.firstChild;
          for(let i=0;i<n.length;i++) {
            if(!n.data[i].trim()) continue;
            range.setStart(n,i);
            range.setEnd(n,i+1);
            const r=range.getBoundingClientRect();
            if(p.contains(document.elementFromPoint(r.x+r.width/2,r.y+r.height/2))) result.push(i);
          }
          return result;
        });
        letters.forEach(i=>seen.add(i));
        if(!await more.isVisible() || await more.isDisabled()) break;
        await more.tap();
      }
      assert.equal(seen.size,text.replace(/\s/g,'').length,label+' · texte intégralement accessible');
      assert(await row.getByRole('button',{name:/Voir la fiche/}).isVisible());
      if(key!=='incidents') assert(await back(page).isVisible());
    };
    for(const [width,height] of [[568,320],[667,375]]) {
      await page.setViewportSize({width,height});
      await read('rotation-'+width,first.text);
    }
    await page.setViewportSize({width:320,height:568});
    const long=first.text+' '+first.text;
    state.data.alerts.resources[0].text=long;
    await refresh(page);
    await page.setViewportSize({width:568,height:320});
    await read('rotation-long',long);
    await back(page).tap();
    await layout(page);
    assert(await groupButton(page,'resources').evaluate(b=>b===document.activeElement));
    const report=sample();
    report.incidents.splice(1,0,{...report.incidents[0],module:'raid',title:'Synchronisation du RAID',
      text:'La synchronisation du RAID est en cours.',advice:'Vérifiez la progression.',level:'warning'});
    install(state,report);
    await refresh(page);
    await read('rotation-conseil',report.incidents[0].advice,'incidents','aside');
    await step(page,'Incidents').tap();
    await read('rotation-incident',report.incidents[1].text,'incidents');
    await read('rotation-suite',report.incidents[1].advice,'incidents','aside');
    // Dans le petit cadre, un titre plus long peut aussi repousser le
    // conseil sous le pagineur. Vérifier la lecture après le changement.
    await step(page,'Incidents',false).tap();
    report.level=report.incidents[0].level='warning';
    report.title='Un point demande votre attention';
    install(state,report);
    await refresh(page);
    await page.getByRole('heading',{name:report.title,exact:true}).waitFor();
    await read('rotation-attention',report.incidents[0].advice,'incidents','aside');
    await close(page);
  },{mock:true,reduced:true});
}

async function variants(browser,name) {
  for(const [i,size] of ['S','M','L','XL'].entries()) {
    await visit(browser,'desktop',async(page,state)=>{
      state.catalog=variantCatalog(size);
      const report=sample();
      install(state,report);
      await ready(page);
      await geometry(page);
      await level(page,'critical');
      await page.locator(dial).click();
      assert.equal(await page.locator(panel).getAttribute('data-size'),size);
      assert.equal(await page.locator(panel).evaluate(d=>d.offsetWidth),[430,590,760,960][i]);
      assert.equal(await page.locator(panel).evaluate(d=>d.getAnimations().length),0);
      assert.equal(await page.locator(panel+' [data-group=incidents] article').count(),1);
      assert.equal(await page.locator(panel+' [data-group=unknown] article').count(),2);
      assert.equal(await page.locator(panel+' [data-group=recoveries] article time').count(),1);
      assert.equal(await page.locator(panel+' [data-group=resources] article').count(),3);
      assert.equal(await page.locator(panel+' [data-group=verified] article').count(),1);
      assert((await page.locator(panel).innerText()).includes(report.incidents[0].advice));
      for(const [viewport,[width,height]] of Object.entries(viewports)) {
        await page.setViewportSize({width,height});
        await layout(page);
        await capture(page,name+'-'+viewport+'-'+size);
      }
      await groupButton(page,'resources').focus();
      await page.keyboard.press('Space');
      const detail=visibleRow(page,'resources').getByRole('button',{name:/Voir la fiche/});
      await detail.focus();
      assert(await detail.isVisible());
      const held=await detail.elementHandle();
      install(state,sample(1));
      await refresh(page);
      assert(await held.evaluate(n=>n.isConnected && document.activeElement===n),'Conserver la cible pendant un simple changement de date');
      await detail.click();
      assert.equal(await page.locator('dialog').count(),1);
      await page.locator('dialog[open][data-module=cpu]').waitFor();
      await close(page,'cpu');
    },{mock:true,reduced:true,theme:i%2?'light':'dark'});
  }
}

async function revoke(browser) {
  await visit(browser,'desktop',async(page,state)=>{
    // Publication entre deux générations. L'index porte encore une source qui n’est plus au registre.
    state.catalog=original.replace(/^airvpn .*\n/m,'');
    await ready(page);
    await page.locator(dial).click();
    assert(!(await page.locator(panel).textContent()).includes('VPN'),'Ancien index avec source retirée au démarrage');
    await level(page,'unknown');
  },{mock:true,reduced:true});
  await visit(browser,'portrait',async(page,state)=>{
    install(state,sample());
    await ready(page);
    await page.locator(dial).tap();
    const body=page.locator(panel);
    assert((await body.textContent()).includes('Séries'));
    // Retrait d’une galerie qui partage le relevé d’une autre, avant le prochain index.
    state.catalog=original.replace(/^sonarr .*\n/m,'');
    await page.evaluate(()=>dispatchEvent(new Event('online')));
    await level(page,'unknown');
    assert(!(await body.textContent()).includes('Séries'));
    assert.equal(await body.locator('article').count(),0);
    assert.equal(await body.locator('footer.readings time').count(),0,'Le retrait invalide aussi le relevé');
    await refresh(page);
    assert(!(await body.textContent()).includes('Séries'),'Ancien index refusé');
  },{mock:true,reduced:true});
}

async function writtenReport(browser) {
  await visit(browser,'portrait',async(page,state)=>{
    const report=sample();
    install(state,report);
    await ready(page);
    await page.locator(dial).tap();
    const sheet=page.locator(panel);
    const written=async()=>{
      assert.equal(await sheet.locator('.alerts-listen').count(),0,'Commande de lecture vocale retirée');
      assert.equal(await sheet.getByRole('button',{name:/Écouter|Arrêter la lecture/}).count(),0);
      assert.equal(await page.evaluate(()=>mock.voiceReads),0,'Aucune consultation du service vocal');
    };
    await written();
    await page.evaluate(()=>mock.voicesChanged());
    await written();
    assert.match(await sheet.locator('[data-group=incidents] time').first().innerText(),/^Depuis le /);
    assert.equal((await sheet.innerText()).split(report.summary).length,2,'Une seule occurrence du bilan');
    const words=await sheet.textContent();
    for(const text of [report.title,report.summary,...groups.flatMap(k=>report[k].flatMap(x=>[x.title,x.text,x.advice].filter(Boolean)))])
      assert(words.includes(text),'Bilan écrit complet');
    assert(await page.locator(notify).isVisible());
    await close(page);
    await page.locator(dial).tap();
    install(state,sample(2));
    await refresh(page);
    await written();
    state.data.alerts.summary='Deux incidents indépendants sont signalés.';
    state.data.alerts.incidents.splice(1,0,{...report.incidents[0],module:'raid',title:'RAID',
      text:'Le RAID est dégradé.',advice:null});
    await refresh(page);
    assert.equal(await sheet.locator('[data-group=incidents] article').count(),2);
    assert.equal(await sheet.locator('.alerts-intro p').textContent(),state.data.alerts.summary);
    await written();
    await visibleRow(page,'incidents').getByRole('button',{name:/Voir la fiche/}).tap();
    await page.locator('dialog[open][data-module=airvpn]').waitFor();
    await close(page,'airvpn');
  },{mock:true,reduced:true});
}

async function continuity(browser) {
  await visit(browser,'compact',async(page,state)=>{
    install(state,sample());
    await ready(page);
    await page.locator(dial).tap();
    await page.evaluate(()=>window.dispatchEvent(new Event('offline')));
    assert.match(await page.locator(panel+' header small').innerText(),/\d\d:\d\d/,'Heure du dernier bilan à la coupure');
    assert.match(await page.locator(current).innerText(),/interrompu/i);
    await level(page,'unknown');
    install(state,sample(1));
    await refresh(page);
    await level(page,'critical');
    assert.equal(await page.locator(dial).getAttribute('aria-label'),'Alertes','Nom accessible stable');
    assert.match(await page.locator(dial).getAttribute('aria-description'),/critique/);
    assert(await page.locator(notify).isVisible());
  },{mock:true,reduced:true});
}

async function freshness(browser,name) {
  await visit(browser,'compact',async(page,state)=>{
    const report=sample();
    report.validUntil=start+3;
    install(state,report);
    await ready(page);
    await level(page,'critical');
    await page.locator(dial).tap();
    // Échéance sans aucune nouvelle réponse du serveur.
    await level(page,'unknown');
    assert.match(await page.locator(current).innerText(),/ancien|plus à jour|expiré/i);
    assert(!(await page.locator(panel).textContent()).includes(report.summary));
    assert.equal(await page.locator(panel+' footer.readings time').count(),0,'Un bilan expiré garde sa date en tête uniquement');
    assert.match(await page.locator(panel+' header small').innerText(),/\d\d:\d\d/);
    await capture(page,name+'-compact-expire');
    install(state,sample(4));
    await refresh(page);
    await level(page,'critical');
    state.data.timestamp=start-300;
    await refresh(page);
    await level(page,'unknown');
    assert.match(await page.locator(current).innerText(),/interrompu|hors ligne|connexion|actualisation/i);
    assert.match(await page.locator(panel+' header small').innerText(),/\d\d:\d\d/);
    install(state,sample(5));
    delete state.data.alerts;
    await refresh(page);
    await level(page,'unknown');
    assert.match(await page.locator(current).innerText(),/indisponible|en attente/i);
    assert.equal(await page.locator(panel+' header small').innerText(),'');
    for(const bad of [{resources:null},{level:'ok'},{validUntil:start+9999},{updatedAt:start+120}]) {
      install(state,sample(6));
      Object.assign(state.data.alerts,bad);
      await refresh(page);
      await level(page,'unknown');
    }
    const incomplete=sample(7);
    incomplete.incidents.shift();
    Object.assign(incomplete,{level:'unknown',title:'Bilan incomplet',summary:incomplete.incidents[0].text});
    install(state,incomplete);
    await refresh(page);
    await level(page,'unknown');
    assert((await page.locator(panel).textContent()).includes('SMART'));
    await close(page);
    await capture(page,name+'-compact-inconnu');
    await page.locator(dial).tap();
    incomplete.incidents.unshift({...report.incidents[0],level:'warning',advice:null,text:'Le rétablissement reste à confirmer.'});
    Object.assign(incomplete,{level:'warning',title:'Un point demande votre attention',summary:incomplete.incidents[0].text});
    await refresh(page);
    await level(page,'warning');
    incomplete.incidents[0].text='<img src=x onerror=alert()> '+('A'.repeat(320));
    await refresh(page);
    assert.equal(await page.locator(panel+' img').count(),0);
    await layout(page);
    const message=visibleRow(page,'incidents').locator('p');
    assert.equal(await message.textContent(),incomplete.incidents[0].text);
    const more=step(page,'Texte de la fiche');
    assert(await more.isVisible(),'Le message long reste accessible en entier');
    for(let i=0;i<20 && await more.isEnabled();i++) await more.click();
    assert(await more.isDisabled());
    await layout(page);
    assert(await message.evaluate(p=>{
      const range=document.createRange(),n=p.firstChild;
      range.setStart(n,n.length-1);
      range.setEnd(n,n.length);
      const rect=range.getBoundingClientRect();
      return p.contains(document.elementFromPoint(rect.x+rect.width/2,rect.y+rect.height/2));
    }),'Dernier caractère accessible dans le cadre');
  },{mock:true,reduced:true});
}

async function notifications(browser) {
  await visit(browser,'desktop',async(page,state)=>{
    const change=(offset,notice)=>{
      const report=sample(offset);
      if(notice) report.notice=notice;
      install(state,report);
    };
    const critical={kind:'critical',at:start};
    change(0,critical);
    await ready(page);
    await page.locator(dial).click();
    const button=page.locator(notify);
    const calls=()=>page.evaluate(()=>mock.calls);
    const sent=()=>page.evaluate(()=>mock.messages.length);
    assert.equal(await calls(),0);
    await button.evaluate(n=>n.click());
    assert.equal(await calls(),0,'Un clic fabriqué ne sollicite aucune permission');
    await button.click();
    assert.equal(await calls(),1);
    await page.locator(notify+'[aria-pressed=true]').waitFor();
    assert.equal(await sent(),0);
    for(const notice of [null,critical,{kind:'warning',at:start+1},{kind:'critical',at:start+200},
      {kind:'critical',at:start+1},{kind:'critical',at:'1'},{kind:'recovery',at:start+100,raw:'PRIVÉ'}]) {
      change(100,notice);
      await refresh(page);
      assert.equal(await sent(),0,'Refuser doublons, absence, date invalide, avis tardif ou non sollicité');
    }
    const next={kind:'critical',at:start+101};
    change(101,next);
    await refresh(page);
    await page.waitForFunction(()=>mock.messages.length===1);
    assert(!JSON.stringify(await page.evaluate(()=>mock.messages)).match(/VPN|RAID|PRIVÉ|CPU|Plex|https?:|@/));
    for(const notice of [next,null,next]) {
      change(102,notice);
      await refresh(page);
    }
    assert.equal(await sent(),1);
    // Un nouvel avis déjà présent au redémarrage ne doit pas faire l’objet
    // d’une notification à la première visite, ni à l’actualisation qui suit.
    change(103,{kind:'critical',at:start+103});
    await ready(page);
    await refresh(page);
    assert.equal(await sent(),0,'Aucun rappel à la réouverture');
    assert.equal(await calls(),0);
    await page.locator(dial).click();
    await page.locator(notify+'[aria-pressed=true]').waitFor();
    change(103,{kind:'recovery',at:start+103});
    await refresh(page);
    await page.waitForFunction(()=>mock.messages.length===1);
    assert.match(await page.evaluate(()=>mock.messages[0].options.body),/Rétablissement/);
    // Deux onglets d’un même navigateur partagent le consentement et l’acquittement.
    const twin=await page.context().newPage();
    twin.setDefaultTimeout(4500);
    await ready(twin);
    assert.equal(await twin.evaluate(()=>mock.calls+mock.messages.length),0);
    change(104,{kind:'critical',at:start+104});
    await Promise.all([refresh(page),refresh(twin)]);
    await page.evaluate(()=>navigator.locks.request('portail.alertes',()=>{}));
    const count=async()=>await sent()+await twin.evaluate(()=>mock.messages.length);
    assert.equal(await count(),2,'Un seul envoi pour les deux onglets');
    await button.click();
    await page.locator(notify+'[aria-pressed=false]').waitFor();
    change(105,{kind:'critical',at:start+105});
    await Promise.all([refresh(page),refresh(twin)]);
    assert.equal(await count(),2);
    await twin.close();
  },{mock:true,reduced:true});
  await visit(browser,'desktop',async page=>{
    await ready(page);
    await page.locator(dial).click();
    await page.evaluate(()=>{mock.result='denied'});
    await page.locator(notify).click();
    assert.equal(await page.evaluate(()=>mock.calls),1);
    assert.equal(await page.locator(notify).getAttribute('aria-pressed'),'false');
    assert.equal(await page.evaluate(()=>mock.messages.length),0);
  });
  await visit(browser,'desktop',async page=>{
    await ready(page);
    await page.locator(dial).click();
    await page.evaluate(()=>{mock.hold=true});
    await page.locator(notify).click();
    await close(page);
    await page.evaluate(()=>mock.release());
    await page.locator(dial).click();
    assert.equal(await page.locator(notify).getAttribute('aria-pressed'),'false','Demande tardive ignorée');
  },{reduced:true});
}

// WebKit peut rendre la main au second onglet avant que sa copie du
// stockage local reflète l’acquittement ou le retrait du premier.
async function delayedStorage(browser) {
  await visit(browser,'desktop',async(page,state)=>{
    install(state,sample());
    await ready(page);
    await page.locator(dial).click();
    await page.locator(notify).click();
    await page.locator(notify+'[aria-pressed=true]').waitFor();
    const twin=await page.context().newPage();
    try {
      await ready(twin);
      await twin.locator(dial+'[data-level=critical]').waitFor();
      const tabs=[page,twin];
      const deliver=async(tab,offset,kind)=>{
        const title='Bilan simulé '+offset;
        install(state,{...sample(offset),title,notice:{kind,at:start+offset}});
        await refresh(tab);
        await tab.locator(dial+'[title^="'+title+' ·"]').waitFor();
        await tab.evaluate(()=>navigator.locks.request('portail.alertes',()=>{}));
      };
      const messages=()=>Promise.all(tabs.map(tab=>tab.evaluate(()=>mock.messages.map(x=>x.options.body))));
      await twin.evaluate(()=>{
        const old=Storage.prototype.getItem;
        const frozen=new Map(['portail.alertes','portail.alertes.retrait'].map(k=>[k,localStorage.getItem(k)]));
        if(!frozen.get('portail.alertes')) throw Error('Accord initial absent');
        Storage.prototype.getItem=function(k){
          return this===localStorage && frozen.has(k)?frozen.get(k):old.call(this,k);
        };
      });
      await deliver(page,10,'critical');
      await page.waitForFunction(()=>mock.messages.length===1);
      const first=await messages();
      assert.match(first[0][0],/Incident/);
      assert.deepEqual(first[1],[]);
      await deliver(twin,10,'critical');
      assert.deepEqual(await messages(),first,'Lecture retardée, aucun doublon');
      await deliver(twin,11,'recovery');
      await twin.waitForFunction(()=>mock.messages.length===1);
      const recovery=await messages();
      assert.match(recovery[1][0],/Rétablissement/);
      await deliver(page,11,'recovery');
      assert.deepEqual(await messages(),recovery);
      await page.evaluate(()=>{
        const save=Storage.prototype.setItem;
        Storage.prototype.setItem=function(k,v){
          if(k==='portail.alertes.retrait'){
            Storage.prototype.setItem=save;
            mock.refused=true;
            throw new DOMException('Refus simulé','QuotaExceededError');
          }
          return save.call(this,k,v);
        };
      });
      await page.locator(notify).click();
      await page.locator(notify+'[aria-pressed=false]').waitFor();
      assert(await page.evaluate(()=>mock.refused));
      await deliver(twin,12,'critical');
      assert.deepEqual(await messages(),recovery,'Le retrait prévaut même si la copie locale est ancienne');
    } finally {await twin.close()}
  },{mock:true,reduced:true});
}

async function failNextReceipt(page) {
  await page.evaluate(()=>{
    const put=IDBObjectStore.prototype.put;
    IDBObjectStore.prototype.put=function(...args){
      const result=put.apply(this,args);
      if(this.transaction.db.name==='portail.alertes') {
        IDBObjectStore.prototype.put=put;
        this.transaction.abort();
        mock.aborted=true;
      }
      return result;
    };
  });
}

async function abortedReceipt(browser) {
  await visit(browser,'desktop',async(page,state)=>{
    install(state,sample());
    await ready(page);
    await page.locator(dial).click();
    await page.locator(notify).click();
    await page.locator(notify+'[aria-pressed=true]').waitFor();
    await failNextReceipt(page);
    const notice={kind:'critical',at:start+10};
    install(state,{...sample(10),notice});
    await refresh(page);
    await page.waitForFunction(()=>mock.aborted);
    await page.evaluate(()=>navigator.locks.request('portail.alertes',()=>{}));
    assert.deepEqual(await page.evaluate(()=>[mock.messages.length,mock.aborted]),[0,true],
      'Aucun avis avant la validation de la transaction');
    install(state,{...sample(11),notice});
    await refresh(page);
    await page.waitForFunction(()=>mock.messages.length===1);
    assert.equal(await page.evaluate(()=>mock.calls),1,'Reprise sans nouvelle demande de permission');
    await failNextReceipt(page);
    const button=page.locator(notify);
    await button.click();
    await page.locator(notify+':enabled').waitFor();
    assert.equal(await button.getAttribute('aria-pressed'),'true','Ne pas confirmer un retrait interrompu');
    await button.click();
    await page.locator(notify+'[aria-pressed=false]').waitFor();
    await failNextReceipt(page);
    await button.click();
    await page.locator(notify+':enabled').waitFor();
    assert.equal(await button.getAttribute('aria-pressed'),'false','Un accord interrompu reste sans effet');
  },{mock:true,reduced:true});
}

async function permissionRevoked(browser) {
  await visit(browser,'desktop',async(page,state)=>{
    await ready(page);
    await page.locator(dial).click();
    await page.evaluate(()=>{mock.hold=true});
    const button=page.locator(notify);
    await button.click();
    assert.equal(await page.evaluate(()=>mock.calls),1);
    const twin=await page.context().newPage();
    twin.setDefaultTimeout(4500);
    try {
      await ready(twin);
      // L’arrivée du premier bilan décale le bouton dans la fenêtre.
      await twin.locator(dial+'[data-level=ok]').waitFor();
      await twin.locator(dial).click();
      await twin.locator(notify).click();
      await twin.locator(notify+'[aria-pressed=true]').waitFor();
      await twin.locator(notify).click();
      await twin.locator(notify+'[aria-pressed=false]').waitFor();
      const active=()=>page.evaluate(()=>localStorage.getItem('portail.alertes')!==null);
      assert(!await active());
      await page.evaluate(()=>mock.release());
      await page.locator(notify+':enabled').waitFor();
      assert(!await active(),'Le retrait dans le second onglet annule la demande en attente');
      assert.equal(await button.getAttribute('aria-pressed'),'false');
      install(state,{...sample(10),notice:{kind:'critical',at:start+10}});
      await Promise.all([refresh(page),refresh(twin)]);
      await page.evaluate(()=>navigator.locks.request('portail.alertes',()=>{}));
      for(const tab of [page,twin]) assert.equal(await tab.evaluate(()=>mock.messages.length),0);
      await button.click();
      await page.locator(notify+'[aria-pressed=true]').waitFor();
      assert(await active(),'Une nouvelle activation explicite reste possible');
    } finally {await twin.close()}
  },{mock:true,reduced:true});
}

async function observations(browser) {
  await visit(browser,'desktop',async(page,state)=>{
    await ready(page);
    await page.locator(dial).click();
    const links=page.locator(panel+' [data-group=verified] article button[aria-label^="Voir la fiche"]');
    const clean=async()=>{
      await level(page,'ok');
      assert.equal(await links.count(),15);
    };
    await clean();
    for(const [name,alter] of [
      ['observation ancienne',d=>d.alerts.verified.find(r=>r.module==='airvpn').at=start-86400],
      ['ressource ancienne',d=>d.alerts.resources[0].at=start-1861],
      ['module en tableau',d=>d.alerts.verified.find(r=>r.module==='dockhand').module=['dockhand']],
      ['niveau en tableau',d=>{d.alerts=sample();d.alerts.incidents[1].level=['unknown']}],
      ['source absente du registre',d=>d.status['unlisted-source']=d.status.cpu],
      ['source retirée',d=>delete d.status.dockhand],
      ['collecte périmée',d=>d.status.airvpn={state:'stale',attempt:start,lastSuccess:start-86400}],
      ['incident ancien',d=>{
        d.alerts=sample();
        d.alerts.incidents[0].at=start-86400;
        d.alerts.incidents[0].since=start-86500;
      }]
    ]) {
      state.data=structuredClone(index);
      alter(state.data);
      await refresh(page);
      assert.equal(await page.locator(dial).getAttribute('data-level'),'unknown',name);
      assert.equal(await page.locator(panel+' article').count(),0,name);
    }
    // Deux observations d’un même ensemble peuvent avoir des couvertures différentes.
    // Une lacune ne périme ni une autre mesure actuelle ni le récit d’un ancien retour.
    state.data=structuredClone(index);
    const report=state.data.alerts=sample();
    state.data.status.raid.state='partial';
    state.data.status.radarr.state='unavailable';
    report.incidents[0].since=start-172800;
    report.incidents[1].at=start-86400;
    report.incidents[1].since=start-3600;
    report.recoveries[0].at=start-7200;
    // L’heure du disque est indépendante de l’heure de collecte.
    report.verified[0].title='Santé des disques';
    report.verified[0].at=report.validUntil-2100;
    await refresh(page);
    await level(page,'critical');
    assert.equal(await links.count(),1);
    assert.equal(await page.locator(panel+' [data-group=unknown] article').count(),2);
    // Certaines dates signalent une tentative sans dernier relevé réussi.
    const dated=page.locator(panel+' [data-group=unknown] article').first();
    assert.match(await dated.textContent(),/Dernier relevé le/);
    // Au premier relevé, début et constat peuvent être simultanés. La
    // seconde date qui apparaît au relevé suivant ne change pas le sens.
    report.incidents[0].at=report.incidents[0].since=start;
    await refresh(page);
    const dates=page.locator(panel+' [data-group=incidents] article').first().locator('time');
    assert.equal(await dates.first().getAttribute('datetime'),new Date(start*1000).toISOString());
    for(let i=1;i<=3;i++) {
      state.now=state.data.timestamp=report.updatedAt=start+i;
      report.validUntil=start+i+60;
      report.incidents[0].at=start+i;
      await refresh(page);
      assert.equal(await dates.last().getAttribute('datetime'),new Date((start+i)*1000).toISOString());
      assert.equal(await page.locator(panel+' article').count(),8);
      assert.equal(await page.locator(panel+' .alerts-intro').count(),1);
      assert.equal(await page.locator(panel+' .alerts-groups').count(),1);
    }
    report.incidents[1].at=start-60;
    state.data.status.radarr.attempt=start-60;
    await refresh(page);
    assert.match(await dated.textContent(),/Vérifié le/);
    assert.doesNotMatch(await dated.textContent(),/Dernier relevé le/);
    assert.equal(await dated.locator('time').last().getAttribute('datetime'),new Date((start-60)*1000).toISOString());
    for(const at of [report.incidents[1].since,start-30]) {
      report.incidents[1].at=state.data.status.radarr.attempt=at;
      await refresh(page);
      assert.equal(await dated.locator('time').last().getAttribute('datetime'),new Date(at*1000).toISOString());
      assert.equal(await dated.locator('time').count(),at===report.incidents[1].since?1:2);
    }
    report.recoveries[0].at=start-200;
    await refresh(page);
    assert.equal(await page.locator(panel+' [data-group=recoveries] time').getAttribute('datetime'),new Date((start-200)*1000).toISOString());
    assert.equal(await page.locator(panel+' [data-group=recoveries] time').count(),1);
    state.data=structuredClone(index);
    await refresh(page);
    await clean();
  },{mock:true,reduced:true});
}

async function delayed(browser) {
  await visit(browser,'desktop',async(page,state)=>{
    await ready(page);
    await page.locator(dial).click();
    await page.locator(notify).click();
    await page.locator(notify+'[aria-pressed=true]').waitFor();
    // Un autre onglet retient le verrou entre la réouverture et l’actualisation.
    const twin=await page.context().newPage();
    await ready(twin);
    await twin.evaluate(()=>new Promise(acquired=>{
      navigator.locks.request('portail.alertes',()=>new Promise(release=>{
        window.release=release;
        acquired();
      }));
    }));
    install(state,{...sample(80),notice:{kind:'critical',at:start+80}});
    await ready(page);
    await refresh(page);
    await twin.evaluate(()=>window.release());
    await page.evaluate(()=>navigator.locks.request('portail.alertes',()=>{}));
    assert.equal(await page.evaluate(()=>mock.messages.length),0,'Pas de rejeu après attente du verrou à l’ouverture');
    await twin.close();
  },{mock:true,reduced:true});
}

async function gestures(browser) {
  await visit(browser,'portrait',async(page,state)=>{
    await ready(page);
    const target=page.locator(dial);
    await target.focus();
    await page.keyboard.press('Shift+F10');
    const menu=page.getByRole('menu');
    assert.equal(await menu.locator('a').count(),0);
    await menu.getByRole('menuitem',{name:'Informations'}).tap();
    assert.match(await menu.innerText(),/À jour/);
    assert.match(await menu.innerText(),/Dernière réussite/);
    await page.keyboard.press('Escape');
    await page.keyboard.press('Shift+F10');
    await menu.getByRole('menuitem',{name:'Ouvrir la fiche'}).tap();
    await page.locator(current).waitFor();
    await page.touchscreen.tap(3,3);
    await page.locator('dialog[open]').waitFor({state:'hidden'});
    assert(await target.evaluate(n=>n===document.activeElement));
    await target.tap();
    const group=page.locator(panel+' [data-group=verified]');
    await groupButton(page,'verified').tap();
    assert(await group.isVisible());
    const position=index.alerts.verified.findIndex(row=>row.module==='plex');
    for(let i=0;i<position;i++) await step(page,'Services vérifiés').tap();
    assert(await visibleRow(page,'verified').getByRole('button',{name:/Voir la fiche/}).isVisible());
    install(state,structuredClone(index.alerts));
    state.data.plex=[];
    await refresh(page);
    const plex=group.locator('article').filter({hasText:'Lectures Plex'});
    assert.equal(await plex.count(),1);
    assert.equal(await plex.locator('button').count(),0,'Pas de fiche Plex au repos');
    await page.setViewportSize({width:844,height:390});
    await layout(page);
    assert(await group.isVisible());
    assert(await plex.isVisible());
    for(let i=position+1;i<index.alerts.verified.length;i++) await step(page,'Services vérifiés').tap();
    const last=visibleRow(page,'verified').getByRole('button',{name:/Voir la fiche/});
    assert(await last.evaluate(n=>{
      const r=n.getBoundingClientRect();
      return document.elementFromPoint(r.x+r.width/2,r.y+r.height/2)===n;
    }),'Dernière commande accessible après rotation');
    await layout(page);
    await page.locator(panel+' header button').tap();
    await page.locator('dialog[open]').waitFor({state:'hidden'});
    assert(await target.evaluate(n=>n===document.activeElement));
  },{mock:true});
}

async function main() {
  projection();
  for(const name of ['webkit','chromium']) {
    const browser=await playwright[name].launch();
    try {
      for(const check of [reportPages,ownerExpiry,landscapeMessages,detailTitles,observations,permissionRevoked,freshness,delayed,notifications,delayedStorage,abortedReceipt,gestures,visitors,variants,continuity,revoke,writtenReport]) {
        await check(browser,name);
        console.log(name,check.name,'OK');
      }
    } finally {await browser.close()}
  }
}
main().catch(e=>{console.error(e);process.exitCode=1});
