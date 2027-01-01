'use strict';
// node scripts/previews.cjs DEMO_PUBLIQUE_AVEC_ALERTES DOSSIER_NEUF
const fs=require('node:fs');
const path=require('node:path');
const {isDeepStrictEqual:same}=require('node:util');
const {createHash}=require('node:crypto');
const {prepare,origin,localPage,viewports}=require('../tests/measure.cjs');

const project=path.resolve(__dirname,'..');
const site=path.join(project,'site');
const modules=fs.readdirSync(path.join(site,'modules')).sort();
const dials=modules.filter(id=>id!=='additions');
const hash=value=>createHash('sha256').update(value).digest('hex');
const exists=file=>fs.lstatSync(file,{throwIfNoEntry:false})!==undefined;
class Refusal extends Error {}
function check(ok,message='Projection de démonstration non conforme') {
  if(!ok) throw new Refusal(message);
}

// Les empreintes portent sur le contenu public de src/demo.rs, illustrations
// comprises. Toute nouvelle variante exige une revue des données publiables.
// Les champs qui dépendent du cycle sont contrôlés séparément ci-dessous.
const fingerprints={
  cadrans:'a6f6ab81dd1f036dc5cc0a3d27a066b4b88cc04fa1029ceaedeb32dce1a1d5a0',
  'details-plex':'a0b09267e96891b46de1bdf131635dc1daede5478c845b2b9ffeeae7c1998d3c',
  'details-releases':'b8a283f5463cd7a8843efa3d87af9ac9c942b8213c51c6a79d749e09d939a26d',
  'details-requests':'b4769f94c4df2a251825771a72377c1ae72927d8636387fc9b23e2c3e0a0b272',
  meteo:'20ebc125c467a5dc2dbc41116324d993b3a8264a0d599b815eeb8bad16e04dce',
  nouveautes:'ad5bdd402ce054c3eb6ced7beb1de903f42f33c07fcc0e213331344f470eced5'
};

function paths(input,output) {
  check(input&&output&&process.argv.length===4,'Exécuter node scripts/previews.cjs DEMO DOSSIER_NEUF');
  check(fs.lstatSync(input).isDirectory(),'Projection isolée attendue');
  const root=fs.realpathSync(input);
  const target=path.resolve(output);
  const parent=fs.realpathSync(path.dirname(target));
  const destination=path.join(parent,path.basename(target));
  check(!exists(destination),'La destination doit être neuve');
  for(const dir of [root,path.resolve(input),path.dirname(target),parent]){
    for(let p=dir;p!==path.dirname(p);p=path.dirname(p)){
      check(p!==project&&!exists(path.join(p,'.git')),'Choisir des dossiers extérieurs au dépôt');
    }
  }
  check(parent!==root&&!parent.startsWith(root+path.sep),'Choisir une cible extérieure à la projection');
  return {root,parent,destination};
}

// Refuser avant copie les archives, liens et fichiers étrangers, même cachés.
// Seule la projection produite par tests/managed.cjs --alerts convient.
function inventory(root) {
  const marker='.next-portal-rust';
  const expected=new Set([marker,'portal/modules.txt',...fs.readdirSync(site,{recursive:true}),
    ...Object.keys(fingerprints).map(key=>key+'.json')]);
  function walk(dir='') {
    for(const entry of fs.readdirSync(path.join(root,dir),{withFileTypes:true})){
      const name=path.join(dir,entry.name);
      check(expected.delete(name),'Élément étranger à la projection publique');
      if(entry.isDirectory()){
        check(fs.lstatSync(path.join(site,name)).isDirectory());
        walk(name);
      }else{
        check(entry.isFile());
        const stat=fs.lstatSync(path.join(root,name));
        check(stat.nlink===1&&stat.size>0&&stat.size<2*1024*1024);
      }
    }
  }
  walk();
  check(!expected.size&&dials.length===31);
  check(fs.readFileSync(path.join(root,marker),'utf8')==='isolated');
}

// Comparer les octets qui seront servis, y compris les libellés, les URL
// factices et les réglages publics de l'exemple avec Alertes.
function application(read) {
  for(const name of fs.readdirSync(site,{recursive:true})){
    const source=path.join(site,name);
    if(fs.lstatSync(source).isFile()&&!name.endsWith('/module.json'))
      check(read(name).equals(fs.readFileSync(source)),'Ressource différente du site courant');
  }
  const lines=['catalog-v1'];
  for(const id of modules){
    const dir='modules/'+id+'/';
    const name=dir+'module.json';
    const {sources,requires,usedBy,...spec}=JSON.parse(fs.readFileSync(path.join(site,name)));
    if(spec.url) spec.url='https://'+id+'.example.invalid/';
    if(id!=='additions') spec.category='accueil';
    if(id==='alerts') Object.assign(spec,{order:31,portrait:31,short:31,size:'L',placement:{order:31}});
    if(id==='clock') spec.interface={
      apparence:{accent:'#93dbff',animations:true,espacement_px:8,flou_px:12,
        fond:'#101522',theme:'sombre',titre:'Next Portail',animation_fond:'pulse',matiere_fond:'plastique'},
      apercu_matieres:true,apercu_lectures:true,categories:[{id:'accueil',nom:'Accueil',ordre:1}],raccourcis:[]
    };
    spec.assets=['widget.js','style.css'].filter(file=>exists(path.join(site,dir,file)));
    const assets=spec.icon?[spec.icon,...spec.assets]:spec.assets;
    spec.revision=hash(Buffer.concat(assets.map(file=>read(dir+file)))).slice(0,16);
    const bytes=read(name);
    const actual=JSON.parse(bytes);
    check(same(actual,spec)&&JSON.stringify(actual)===bytes.toString(),'Manifeste différent de la démo');
    lines.push(id+' '+bytes.toString('base64'));
  }
  check(read('portal/modules.txt').toString()===lines.join('\n')+'\n');
}

// Seule la copie analysée en mémoire sert au calcul des empreintes.
// Le navigateur reçoit les fichiers originaux de la projection figée.
function validateData(read) {
  const values={};
  for(const key of Object.keys(fingerprints)) {
    const raw=read(key+'.json').toString('utf8');
    const value=values[key]=JSON.parse(raw);
    // Écarter les clés dupliquées. Serde conserve le .0 des décimaux entiers.
    check(JSON.stringify(value)===raw.replace(/\.0(?=[,}\]])/g,''));
  }
  const {cadrans:d,meteo:w,nouveautes:gallery}=values;
  const {timestamp:now, alerts:report}=d;
  const day=new Intl.DateTimeFormat('sv-SE',{timeZone:'Europe/Paris'}).format(now*1000);
  check(Number.isSafeInteger(now)&&now>0&&report?.updatedAt===now,'Bilan Alertes de démonstration attendu');
  check(Number.isSafeInteger(report.validUntil)&&report.validUntil>now&&report.validUntil<=now+180);
  function near(value,offset=0){
    check(Number.isSafeInteger(value)&&Math.abs(value-now-offset)<=5);
    return 0;
  }
  for(const key of Object.keys(fingerprints)){
    if(key==='cadrans') continue;
    const id=key==='meteo'?'weather':key==='nouveautes'?'additions':key.slice(8);
    const revision=hash(read(key+'.json')).slice(0,20);
    if(id==='weather'){
      check(d.weatherRevision===revision);
      d.weatherRevision='';
    }else{
      check(d.versions[id]===revision);
      d.versions[id]='';
    }
  }
  for(const key in d.catalogScopes){
    check(typeof d.catalogScopes[key]==='string'&&/^[0-9a-f]{16}$/.test(d.catalogScopes[key]));
    d.catalogScopes[key]='';
  }
  for(const entry of [...report.resources,...report.verified]){
    const expected=entry.module==='cpu'&&entry.title==='Température'
      ?d.system.temperatures.at(-1)[0]:d.status[entry.module].lastSuccess;
    check(entry.at===expected);
    entry.at=near(entry.at);
  }
  report.validUntil=report.updatedAt=d.timestamp=0;
  for(const state of Object.values(d.status)){
    check(state.attempt>=state.lastSuccess&&state.attempt<=now);
    state.attempt=near(state.attempt);
    state.lastSuccess=near(state.lastSuccess);
  }
  for(const key in d.observed)d.observed[key]=near(d.observed[key]);
  for(const state of Object.values(d.galleryStatus))state.at=near(state.at);
  check(same(d.downloads,{count:1,speed:12000,stalled:false,eta:3750,sharing:3,freeBytes:137438953472}));
  check(same(d.uploads,{count:1,speed:2000})&&d.waiting===0);
  check(same(d.freebox,{down:80000,up:600,bandwidth_down:8000000000,bandwidth_up:700000000,uptime:200000,missed:2}));
  check(gallery.Films.some(item=>item.cover===values['details-requests'][0].cover));
  for(const points of [d.system.history,d.system.temperatures])
    points[0][0]=near(points[0][0]);
  d.airvpn.since=near(d.airvpn.since,-800);
  check(Number.isSafeInteger(d.dsm.latency)&&d.dsm.latency>=0&&d.dsm.latency<=500);
  d.dsm.latency=0;
  const releases=values['details-releases'];
  check(d.additions.day===day&&releases[0][0]===day&&w.date===day);
  check(d.myelectricaldata.end===new Date(Date.parse(day)-86400000).toISOString().slice(0,10));
  d.additions.day=releases[0][0]=d.myelectricaldata.end=w.date='';
  check(same(d.tautulli,{[day]:3}));
  d.tautulli={};
  for(const group of Object.values(gallery))group.forEach((card,i)=>{card.stamp=near(card.stamp,-i-2)});
  const midnight=w.time-w.time%86400;
  check(same(w.sun,{[day]:[midnight+21600,midnight+64800]}),'Éphéméride de démo incomplète');
  w.sun={};
  w.hours.forEach((hour,i)=>{hour.time=near(hour.time,3600*(i+1))});
  w.time=near(w.time);
  w.updated=near(w.updated);
  for(const [name,value] of Object.entries(values))
    check(hash(JSON.stringify(value))===fingerprints[name],'Contenu synthétique non reconnu pour '+name);
}

// Ces contrôles observent la page sans changer sa mise en forme. Un
// débordement décoratif (nuages, reflet, tranche) peut être intentionnel.
function geometry(root) {
  const box=node=>node.getBoundingClientRect();
  const bounds=box(root);
  const inside=(a,b)=>a.top>=b.top-1&&a.bottom<=b.bottom+1&&a.left>=b.left-1&&a.right<=b.right+1;
  const overlap=(a,b)=>Math.min(a.right,b.right)-Math.max(a.left,b.left)>2 &&
    Math.min(a.bottom,b.bottom)-Math.max(a.top,b.top)>2;
  if(!inside(bounds,{top:0,left:0,right:innerWidth,bottom:innerHeight}))return 'cadre hors écran';
  const words=[];
  const walker=document.createTreeWalker(root,NodeFilter.SHOW_TEXT);
  for(let node=walker.nextNode();node;node=walker.nextNode()){
    const el=node.parentElement;
    if(!node.data.trim()||el.closest('svg')||
      !parseFloat(getComputedStyle(el).fontSize))continue;
    const range=document.createRange();
    range.selectNodeContents(node);
    for(const rect of range.getClientRects()){
      if(!rect.width||!rect.height)continue;
      if(!inside(rect,bounds))return 'texte hors cadre';
      for(let p=el;p&&p!==root;p=p.parentElement){
        if(getComputedStyle(p).overflow!=='visible'&&!inside(rect,box(p)))return 'texte rogné';
      }
      if(words.some(prev=>overlap(prev,rect)))return 'textes superposés';
      words.push(rect);
    }
  }
  if(root.matches('nav')){
    // Une alvéole contient son titre. Les coins des rectangles englobants
    // se croisent normalement, mais jamais les faces des hexagones.
    const cells=[...root.querySelectorAll('.bubble')];
    const parts=cells.map(box);
    if(parts.length!==31 || cells.some((node,i)=>{
      const rect=parts[i],label=node.querySelector('.caption');
      if(!label || !rect.width || !inside(rect,bounds) || Math.abs(rect.width-rect.height*104/116)>1 ||
          node.querySelectorAll('.orbit svg path').length!==1)return true;
      if(!label.innerText || !box(label).width || !inside(box(label),rect))return true;
      if(node.closest('[data-key]').dataset.key==='clock'){
        const time=node.querySelectorAll('.dial text');
        if(time.length!==1 || !/^\d{2}:\d{2}$/.test(time[0].textContent) ||
           !/^(Lun|Mar|Mer|Jeu|Ven|Sam|Dim)\. \d{1,2} [a-zéû]+\.?$/u.test(label.innerText) ||
           Math.abs(box(label).y-rect.y-(box(cells[0].querySelector('.caption')).y-parts[0].y))>1)return true;
      }
      return parts.slice(i+1).some(other=>{
        const dx=Math.abs(rect.x-other.x),dy=Math.abs(rect.y-other.y);
        return dx<rect.width-1 && dy<rect.height*(1-dx/(2*rect.width))-1;
      });
    }))return 'grille incomplète ou superposée';
  }else{
    const body=root.querySelector('section');
    if(body.scrollHeight>body.clientHeight+1||body.scrollWidth>body.clientWidth+1)
      return 'fiche tronquée';
    const close=root.querySelector('header button[aria-label="Fermer"]');
    const r=box(close);
    if(!close.contains(document.elementFromPoint(r.x+r.width/2,r.y+r.height/2)))return 'fermeture masquée';
    if(root.querySelector('.freshness').textContent.trim())return 'fiche périmée';
  }
  // La démonstration donne le SMART sans associer le disque à une baie.
  const text=root.dataset.module==='raid'
    ?root.innerText.replace('Emplacements indisponibles',''):root.innerText;
  if(!words.length||/(^|\s)chargement|erreur|hors ligne|ancien relevé|expiré|indisponible/i.test(text))
    return 'contenu absent ou en erreur';
}

function frame(rect,pad) {
  const x=Math.floor(rect.x)-pad,y=Math.floor(rect.y)-pad;
  return {x,y,width:Math.ceil(rect.x+rect.width)+pad-x,height:Math.ceil(rect.y+rect.height)+pad-y};
}

async function settle(root,label) {
  await root.evaluate(async node=>{
    await document.fonts.ready;
    await Promise.all([...node.querySelectorAll('img')].map(image=>image.decode()));
    const finite=node.getAnimations({subtree:true}).filter(a=>
      a.playState==='running'&&a.effect?.getComputedTiming().endTime<=1500);
    await Promise.allSettled(finite.map(a=>a.finished));
    await new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(()=>resolve())));
  });
  const issue=await root.evaluate(geometry);
  check(!issue,label+' — '+issue);
}

// WebKit peut signaler la nouvelle fenêtre avant le recalcul des alvéoles.
// Attendre le signal de la grille, puis exécuter les mêmes contrôles de cadre.
async function resizeGrid(page,width,height) {
  const size=await page.evaluateHandle(({width,height})=>{
    const state={ready:false};
    function measured() {
      if(innerWidth!==width || innerHeight!==height) return;
      window.removeEventListener('portal-geometry',measured);
      state.ready=true;
    }
    window.addEventListener('portal-geometry',measured);
    return state;
  },{width,height});
  try {
    await page.setViewportSize({width,height});
    await page.waitForFunction(state=>state.ready,size,{timeout:3500});
  } finally {await size.dispose()}
}

async function capture(browser,demo,format,images) {
  const errors=[];
  const {page,context,touch}=await localPage(browser,demo,format,errors,()=>{},format==='desktop'?2:1);
  async function save(name,clip,scale=1){
    const png=await page.screenshot({clip,type:'png',scale:scale===2?'device':'css'});
    const {width,height}=clip??page.viewportSize();
    check(png.readUInt32BE(16)===width*scale&&png.readUInt32BE(20)===height*scale,'Capture tronquée');
    check(!images.has(name)&&!errors.length&&page.url()===origin+'/'&&context.pages().length===1,
      'Échec de la visite locale');
    images.set(name,png);
  }
  try{
    await context.addInitScript(()=>{
      // Aucune lecture système ni demande de permission. En cas de défaut
      // d'un gestionnaire, bloquer également la navigation native du lien.
      Object.defineProperty(navigator,'mediaDevices',{value:undefined});
      const blocked=()=>{throw Error('Action interdite')};
      for(const key of ['speechSynthesis','SpeechSynthesisUtterance'])
        Object.defineProperty(window,key,{get:blocked});
      if(window.Notification){
        Notification.requestPermission=blocked;
        window.Notification=new Proxy(Notification,{construct:blocked});
      }
      document.addEventListener('click',event=>{
        if(event.target.closest('a[href]')&&!event.defaultPrevented){
          event.preventDefault();
          blocked();
        }
      });
    });
    await page.emulateMedia({reducedMotion:'reduce',colorScheme:'dark'});
    await page.goto(origin+'/');
    const grid=page.locator('nav.ready');
    await grid.locator('[data-key=weather] b').filter({hasText:'18°'}).waitFor();
    await grid.locator('[data-key=alerts][data-level=ok]').waitFor();
    await settle(grid,format);
    const buttons=await grid.locator('[data-key]:visible').evaluateAll(nodes=>nodes.map(el=>({
      id:el.dataset.key,panel:el.getAttribute('aria-haspopup')==='dialog',
      passive:el.matches('a[href]:not([aria-haspopup]),span[data-key=clock][role=img]')
    })));
    check(same(buttons.map(b=>b.id).sort(),dials)&&buttons.filter(b=>b.panel).length===20,
      'Les 31 cadrans et 20 fenêtres sont nécessaires');
    check(buttons.every(b=>b.panel!==b.passive)&&!await grid.locator('.stale').count(),
      'Cadran périmé ou rôle inattendu');
    if(!touch){
      await save('dashboard.png');
      // Isoler les onze tuiles sans fiche à la densité native de la capture.
      await resizeGrid(page,1820,1480);
      await settle(grid,'Grille de référence');
      for(const {id,panel} of buttons){
        if(panel)continue;
        const area=await grid.locator('[data-key="'+id+'"] .bubble').boundingBox();
        check(area.width*2>=200&&area.height*2>=180,'Résolution insuffisante');
        const clip={x:Math.round(area.x+area.width/2-75),y:Math.round(area.y+area.height/2-83.5),width:150,height:167};
        check(clip.x<=area.x&&clip.y<=area.y&&clip.x+clip.width>=area.x+area.width&&
          clip.y+clip.height>=area.y+area.height,'Tuile partiellement cadrée');
        // Une page en quinconce peut montrer des fragments de titre dans les coins.
        const clean=await grid.evaluate((nav,{id,clip})=>[...nav.querySelectorAll('[data-key]')]
          .filter(n=>n.dataset.key!==id).every(n=>{
            const range=document.createRange();
            range.selectNodeContents(n.querySelector('.caption'));
            return [...range.getClientRects()].every(r=>r.bottom<=clip.y || r.top>=clip.y+clip.height ||
              r.right<=clip.x || r.left>=clip.x+clip.width);
          }),{id,clip});
        check(clean,'Titre voisin dans la capture de '+id);
        await save('previews/'+id+'.png',clip,2);
      }
      const [width,height]=viewports.desktop;
      await resizeGrid(page,width,height);
      await settle(grid,'Retour à la grille');
    }
    const covers={bookorbit:4,radarr:1,sonarr:1,deemix:1,releases:1,seerr:1};
    for(const {id,panel} of buttons){
      if(!panel||(touch&&id!=='weather'))continue;
      const button=grid.locator('[data-key="'+id+'"][aria-haspopup=dialog]');
      if(touch)await button.tap();
      else {
        await button.click();
        await page.mouse.move(0,0);
      }
      const sheet=page.locator('dialog[open][data-module="'+id+'"]');
      await sheet.locator('> section > *').first().waitFor();
      if(id==='weather')await sheet.locator('.hours > [aria-label]').nth(7).waitFor();
      if(id==='alerts')await sheet.locator('.alerts-intro[data-level=ok]').waitFor();
      if(id==='plex'){
        await sheet.locator('.player strong').filter({hasText:'Session Plex 1'}).waitFor();
        check(!await sheet.locator('canvas,.plex-progress,.plex-specs span').count(),'Fiche Plex non anonyme');
      }
      if(covers[id])await sheet.locator('canvas.cover:visible,canvas.release-cover:visible')
        .nth(covers[id]-1).waitFor();
      await settle(sheet,id);
      if(touch)await save('weather.png');
      else await save('previews/'+id+'.png',frame(await sheet.boundingBox(),24));
      await page.keyboard.press('Escape');
      await sheet.waitFor({state:'hidden'});
    }
    check(!errors.length,'Erreur ou requête bloquée');
  }finally{await context.close()}
}

async function main(){
  const {root,parent,destination}=paths(...process.argv.slice(2));
  check(same(viewports.desktop,[1440,910])&&same(viewports.portrait,[390,844]),
    'Dimensions de référence modifiées');
  inventory(root);
  const temp=fs.mkdtempSync(path.join(parent,'.previews-'));
  const images=new Map();
  try{
    const demo=prepare(root,path.join(temp,'demo'));
    const read=name=>fs.readFileSync(demo.resolve(origin+'/'+name));
    application(read);
    validateData(read);
    const browser=await require('playwright').webkit.launch();
    try{
      for(const format of ['desktop','portrait'])await capture(browser,demo,format,images);
    }finally{await browser.close()}
  }finally{fs.rmSync(temp,{recursive:true})}
  check(images.size===33&&new Set([...images.values()].map(hash)).size===33,
    'Capture absente ou identique');
  check(dials.every(id=>images.has('previews/'+id+'.png')));
  // La cible n'apparaît qu'après les 33 contrôles. Même un second processus
  // concurrent ne doit jamais pouvoir remplacer une livraison existante.
  fs.mkdirSync(destination,{mode:0o700});
  fs.mkdirSync(path.join(destination,'previews'),{mode:0o700});
  for(const [name,bytes] of images)
    fs.writeFileSync(path.join(destination,name),bytes,{mode:0o600,flag:'wx'});
  console.log('WebKit a produit 31 aperçus, la grille et la météo en portrait.');
}

main().catch(error=>{
  // Ne pas réimprimer une entrée refusée, un chemin local ou une réponse brute.
  console.error(error instanceof Refusal?error.message:'Échec de la projection ou de la capture WebKit.');
  process.exitCode=1;
});
