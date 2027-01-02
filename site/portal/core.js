import {accueil} from './accueil.js';
import {retirer} from './grille.js';
import { modules, widgets, watchWidgets } from './modules.js';
import {readPortal,readSheet,reconcileSheets,suspendSheets,portalClock} from './cache.js';
import {readingTime} from './media.js';
import {fitPages,forgetPages} from './navigation.js';
import {definitions, links, services, addLogo} from './catalog.js';
import {panel,content,fit,motion} from './ui.js';
import {initGrid} from './grid.js';
import {backdropReady} from './backdrop.js';
import {renderDials} from './indicators.js';
import {renderDetail,stopTicker} from './details.js';
import {personalize,status} from './preferences.js';
import {installMenu} from './menu.js';

let data={},poll,pending,offline=false,suspended=false;
let currentSheet,sheetRequest,lastGood,sheetRetry,smartExpiry;
const serverNow=portalClock.now;
const retryDelays=[250,1200];
const freshness=document.createElement('span');
freshness.className='freshness';
panel.querySelector('h2').after(freshness);
const readings=document.createElement('footer');
readings.className='readings';
panel.append(readings);
// Le module choisit le relevé standard, un contenu libre ou un pied vide.
function updateFooter(id) {
  for(const child of [...readings.childNodes]) if(child.className!=='frame-actions') child.remove();
  const widget=widgets.get(id);
  const key=widget?.readingSource ?? widget?.detailKey ?? id;
  const sample=widget?.detailView?.sample?.(data);
  const {state,label}=status(data,id,key,sample);
  freshness.textContent=state==='fresh'?'':label;
  if(state==='waiting' || state==='unconfigured' || state==='unavailable') return;
  const stale=sample ? (sample.stale ? sample.at : null) : data.stale?.[key];
  const stamp=sample?.at ?? stale ?? data.observed?.[key] ?? data.timestamp;
  if(data[key]==null) return;
  try {
    if(widget?.showReading) readingTime(readings,stamp);
    widget?.footerView?.({footer:readings, data, stamp, stale, freshness, readingTime,source:modules.find(m=>m.id===id)});
  } catch {
    readings.replaceChildren();
    console.warn('Pied de fenêtre indisponible',id);
  }
}
function detail(id) {
  const key=widgets.get(id)?.readingSource ?? widgets.get(id)?.detailKey ?? id;
  const observed=(data.observed?.[key] ?? data.timestamp)*1000;
  renderDetail(id,data,currentSheet,performance.now()-Math.max(0,serverNow()-observed),detail,session,serverNow());
}
async function display(moduleId) {
  const widget=widgets.get(moduleId);
  const id=widget?.detailKey ?? moduleId;
  const sample=widget?.detailView?.sample?.(data);
  const version=sample?.expired ? null : data.versions?.[id];
  const scope=JSON.stringify(data.catalogScopes?.[id]);
  // La vue peut conserver des repères sans contenu pour cette fenêtre.
  // Recontrôler leur portée à chaque index, y compris pendant une reprise.
  if(!currentSheet || currentSheet.scope!==scope)
    widget?.detailView?.prepareReload?.(data,session.signal);
  // Ne jamais réafficher un fournisseur retiré ou le calendrier de la veille,
  // même si la prochaine fiche tarde à arriver ou échoue.
  if(currentSheet && (currentSheet.scope!==scope ||
     (widget?.sheetDay && currentSheet.day!==widget.sheetDay(data)))) {
    currentSheet=null;
    if(content.contains(document.activeElement)) panel.querySelector('header button').focus({preventScroll:true});
    widget?.onError?.();
    stopTicker();
    readings.replaceChildren();
    forgetPages(session);
    content.textContent='Chargement…';
  }
  const loaded=currentSheet?.id===id && currentSheet.version===version;
  if(sheetRetry?.id===id && sheetRetry.scope!==scope) sheetRetry=null;
  if(sheetRequest?.id===id && sheetRequest.version===version && sheetRequest.scope===scope) return;
  sheetRequest=null;
  const sampledAt=()=>1000*(sample?.at ?? data.stale?.[id] ?? data.observed?.[id] ?? data.timestamp);
  if(loaded) currentSheet.sampledAt=sampledAt();
  if(loaded || !version) updateFooter(moduleId);
  if(loaded && widget?.reuseSheet?.(data,currentSheet)) return;
  if(!version) {
    currentSheet=null;
    return detail(moduleId);
  }
  if(!loaded) {
    // Fermer la fenêtre détache la vue, sans annuler une lecture partagée.
    const request={id,version,scope};
    sheetRequest=request;
    if(currentSheet){
      stopTicker();
      freshness.textContent='Ancienne fiche · actualisation en cours';
    } else {
      readings.replaceChildren();
      freshness.textContent='';
      panel.dataset.view=id;
      panel.querySelector('small').textContent='';
      content.textContent='Chargement…';
    }
    const filename=widget?.sheetName ?? 'details-'+id;
    try {
      const count=data[id]?.length;
      const validate=widget?.mergeItems ? items=>Array.isArray(items) && items.length===count &&
        items.every(item=>item && typeof item==='object' && widget.validateItem?.(item)!==false) : undefined;
      const sheet=await readSheet(id,version,filename,validate);
      // La lecture part dès le clic. Si le calcul du cadre était lent,
      // laisser finir son trajet avant la mise en page de la galerie.
      // Une fermeture ou un changement de droits peut survenir entre-temps.
      if(sheetRequest===request && session?.opening) await session.opening;
      if(sheetRequest!==request || closing || selected?.dataset.key!==moduleId) return;
      currentSheet={...sheet,scope,sampledAt:sampledAt()};
      sheetRetry=null;
      updateFooter(moduleId);
    } catch(error) {
      if(sheetRequest===request && !closing) {
        // Une lecture peut chevaucher la publication. Borner les relances par fiche.
        const attempt=sheetRetry?.id===id && sheetRetry.version===version ? sheetRetry.attempt : 0;
        if(error.name==='RevisionMismatch' && attempt<retryDelays.length && !offline) {
          const retry=sheetRetry={id,version,scope,attempt:attempt+1};
          setTimeout(()=>{
            if(!closing && !document.hidden && selected?.dataset.key===moduleId &&
               sheetRetry===retry && data.versions?.[id]===version && !pending) refresh();
          },retryDelays[attempt]);
          return;
        }
        if(currentSheet?.id===id && Math.abs(serverNow()-currentSheet.sampledAt)<3600000) {
          stopTicker();
          freshness.textContent='Ancienne fiche · nouvel essai automatique';
          return;
        }
        currentSheet=null;
        forgetPages(session);
        readings.replaceChildren();
        widget?.onError?.();
        stopTicker();
        panel.querySelector('small').textContent='';
        content.textContent='Chargement impossible. Nouvel essai au prochain relevé.';
      }
      return;
    } finally {
      if(sheetRequest===request) sheetRequest=null;
    }
  }
  if(widget?.sheetDay) currentSheet.day=widget.sheetDay(data);
  detail(moduleId);
}
let selected,session,closing = false;
// Une actualisation ne déplace ni la croix ni la limite du fond cliquable.
// Rendre la main aux tailles CSS uniquement si le format de l'écran change.
function sizePanel() {
  if(!panel.open || closing) return;
  panel.style.removeProperty('height');
  panel.style.height=getComputedStyle(panel).height;
  fitPages(session);
}
window.addEventListener('resize',sizePanel);

let flight;
function transition(reverse,startTime,openedAt) {
  if(!motion.matches) return Promise.resolve();
  // Copier la pose visible avant l’annulation de l’aller. La variable
  // d’arrivée peut rester figée alors que le calque a déjà grandi.
  const style=reverse && flight ? getComputedStyle(panel) : null;
  const current=style && {transform:style.transform,opacity:style.opacity,'--arrival':style.opacity};
  flight?.cancel();
  const box=selected.firstElementChild.getBoundingClientRect();
  const x=box.left+box.width/2-innerWidth/2;
  const y=box.top+box.height/2-innerHeight/2;
  panel.style.setProperty('--from-x',x+'px');
  panel.style.setProperty('--from-y',y+'px');
  panel.classList.toggle('closing',reverse);
  panel.classList.add('moving');
  // À l'ouverture, les couvertures peuvent retarder le recalcul des
  // variables CSS. Confier directement la géométrie au compositeur.
  function pose(t) {
    const transform='translate('+x*(1-t)+'px,'+y*(1-t)+'px) scale('+(.16+.84*t)+')';
    return {transform,opacity:t,'--arrival':String(t)};
  }
  // Amortir le trajet initial avant que les commandes soient visées.
  // Le dernier ajustement reste lent et sans dépassement, même quand
  // l’icône et la croix sont dans deux coins opposés de l’écran.
  const approach=.975;
  const frames=reverse ? [
    {...(current || pose(1)),easing:'cubic-bezier(.2,.5,.5,1)'},
    pose(0)
  ] : [
    {...pose(0),easing:'cubic-bezier(.28,.55,.3,1)'},
    {...pose(approach),offset:1/3,easing:'ease-out'},
    pose(1)
  ];
  const duration=reverse?200:240;
  const animation=flight=panel.animate(frames,{duration,fill:'both'});
  // Sans origine explicite, le navigateur peut attendre le prochain rendu
  // pour lancer le trajet, après le chargement des premières couvertures.
  if(Number.isFinite(startTime)) animation.startTime=startTime;
  // Sur une première image coûteuse, WebKit peut encore donner la position
  // de l'icône alors que le premier tiers du trajet devrait être terminé.
  // Rattraper uniquement cette portion, sans avancer l'horloge de l'animation.
  let frame;
  if(!reverse) {
    function checkApproach() {
      if(flight!==animation || closing) return;
      if(performance.now()-openedAt < duration*frames[1].offset) {
        frame=requestAnimationFrame(checkApproach);
        return;
      }
      const progress=Number(getComputedStyle(panel).getPropertyValue('--arrival'));
      if(progress<approach) animation.effect.setKeyframes([pose(approach),frames[1],frames[2]]);
    }
    checkApproach();
  }
  // WebKit peut finir le rendu sans livrer la notification de fin.
  // Laisser une durée supplémentaire avant de libérer la fenêtre et le focus.
  let timer;
  const limit=new Promise(resolve=>{timer=setTimeout(resolve,2*duration)});
  return Promise.race([animation.finished,limit]).finally(()=>{
    clearTimeout(timer);
    if(frame!==undefined) cancelAnimationFrame(frame);
    if(!reverse && flight===animation) {
      panel.classList.remove('moving');
      animation.cancel();
      flight=null;
      // Les finitions de la vue utilisent aussi le secours de WebKit.
      panel.dispatchEvent(new Event('portal:opened'));
    }
  });
}
function detachView() {
  session?.abort();
  sheetRetry=null;
  sheetRequest=null;
  currentSheet=null;
  stopTicker();
  fit.disconnect();
  try { widgets.get(selected.dataset.key)?.onClose?.() }
  catch { console.warn('Nettoyage du module interrompu') }
}
async function dismiss() {
  if (closing || !panel.open) return;
  const startTime=document.timeline.currentTime;
  closing = true;
  const trigger=selected;
  detachView();
  try {
    await transition(true,startTime);
  } catch {
    // L'annulation de l'animation ne doit jamais bloquer la fermeture.
  } finally {
    closing=false;
    selected=null;
    session=null;
    panel.close();
    flight?.cancel();
    flight=null;
    panel.style.removeProperty('height');
    content.replaceChildren();
    panel.classList.remove('closing','moving');
    trigger?.focus({preventScroll:true});
  }
  syncCenter(data);
}
// Le dernier geste décide du repère de retour, y compris quand une
// fenêtre ouverte au clavier est finalement fermée avec le pointeur.
panel.addEventListener('pointerdown',()=>document.body.classList.add('pointer-open'),{passive:true});
document.addEventListener('keydown', event => {
  if (['Tab','Escape','Enter',' '].includes(event.key)) document.body.classList.remove('pointer-open');
});
panel.querySelector('button').onclick = dismiss;
panel.oncancel = event => {event.preventDefault(); dismiss()};
panel.onclick = event => {if(event.target === panel) dismiss()};

function makeDial([id,name,color,shape]) {
  const source=modules.find(m=>m.id===id);
  const passive=source.informative || widgets.get(id)?.passive;
  const button = document.createElement(passive?'span':'button');
  personalize(button,source);
  button.style.setProperty('--hi',color);
  if(source.access) button.dataset.access=source.access;
  button.innerHTML = '<span class="bubble"><span class="dial"><svg viewBox="0 0 64 64" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="4.3" stroke-linecap="round" stroke-linejoin="round">'+shape+'</svg><b></b></span></span><span class="caption">'+name+'</span>';
  if(id!=='clock' && (source.icon || source.customIcon)) addLogo(button.querySelector('.dial'),source);
  if(!widgets.has(id) && source.assets?.includes('widget.js')) {
    button.dataset.key=id;
    button.disabled=true;
    button.setAttribute('aria-label',name+' indisponible');
  } else if(passive) {
    button.dataset.key=id;
    button.setAttribute('role','img');
    button.tabIndex=0;
    button.setAttribute('aria-label',name);
  } else bindPanel(button,id,name);
  return button;
}
const dials = definitions.map(makeDial);
// Les modules ne reçoivent qu'un accès aux fiches actives. Une action
// tardive d'une vue fermée ne peut pas remplacer la suivante.
function viewSession() {
  const controller=new AbortController();
  const {signal}=controller;
  // La première vue est construite juste avant showModal(). Ne proposer
  // qu’une fiche disponible et contrôler de nouveau la cible à l’action.
  function detailTarget(id) {
    if(id==='ram' && modules.some(m=>m.id==='ram' && m.monitoring===true)) id='cpu';
    if(signal.aborted || closing || selected?.dataset.key===id) return;
    const widget=widgets.get(id);
    if(!widget || (widget.useDial && !widget.useDial(data))) return;
    return [...dials,...links].find(n=>n.dataset.key===id && n.isConnected &&
      !n.hidden && n.hasAttribute('aria-haspopup'));
  }
  function openDetail(id) {
    const target=panel.open && detailTarget(id);
    if(!target) return false;
    detachView();
    content.replaceChildren();
    reveal(target);
    present(target,target.dataset.key);
    return true;
  }
  return {signal,openDetail,canOpenDetail:id=>!!detailTarget(id),abort:()=>controller.abort()};
}
function bindPanel(button,id,name) {
  button.dataset.key=id;
  button.setAttribute('aria-haspopup','dialog');
  button.onclick = event => {
    if(panel.open || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
    event.preventDefault();
    document.body.classList.toggle('pointer-open', event.detail > 0);
    present(button,id,name);
  };
}
function present(button,id,name) {
  const openedAt=performance.now();
  const startTime=document.timeline.currentTime;
  session=viewSession();
  selected = button;
  panel.dataset.module=id;
  const spec=modules.find(m=>m.id===id);
  panel.dataset.size=['S','M','L','XL'].includes(spec?.size)?spec.size:'';
  // Une ouverture depuis Alertes conserve le nom complet du catalogue.
  if(id==='freebox-delta') name='Freebox';
  name??=spec?.name ?? spec?.dial?.[1] ?? id;
  const heading=panel.querySelector('h2');
  heading.textContent=name;
  const link=links[services.findIndex(m=>m.id===id)];
  const widget=widgets.get(id);
  try {
    const source=widget?.detailKey ?? id;
    panel.toggleAttribute('data-sheet',!!data.versions?.[source]);
    const count=data[source]?.count;
    panel.style.setProperty('--item-count',Number.isSafeInteger(count)?Math.max(1,count):1);
    if(link && widget?.openLabel) {
      // Ne pas importer la translation et la découpe radiales de l’alvéole.
      const open=document.createElement('a');
      open.href=link.href;
      open.target=link.target;
      open.rel=link.rel;
      open.title=link.title;
      open.className='open-app';
      open.textContent='Ouvrir';
      open.setAttribute('aria-label',widget.openLabel+' dans un nouvel onglet');
      heading.append(open);
    }
    widget?.headerView?.({heading,link,source:spec});
  } catch {
    heading.textContent=name;
  }
  panel.style.setProperty('--hi',button.style.getPropertyValue('--module-color') || button.style.getPropertyValue('--hi') || 'var(--accent,#ffbf63)');
  // Les autres cadres ont un fond fixe dans panels.css. Éviter d’y
  // forcer un recalcul de style de la grille avant showModal().
  if(id==='weather' || id==='plex' || id==='releases')
    panel.style.setProperty('--ambient',getComputedStyle(button.querySelector('.orbit') || button).color);
  display(id);
  const replacing=panel.open;
  if(replacing) panel.querySelector('header button').focus({preventScroll:true});
  else {
    button.focus({preventScroll:true});
    panel.showModal();
  }
  sizePanel();
  content.scrollTop = 0;
  if(!replacing) {
    const opening=transition(false,startTime,openedAt).catch(()=>{});
    // Budget de fluidité du protocole T1, en ms de travail synchrone.
    // Une réouverture rapide utilise la fiche en cache sans attendre.
    if(flight && widget?.detailView?.deferLayout && performance.now()-openedAt>25)
      session.opening=opening;
  }
}
services.forEach(({id,name,dial},i)=>{
  if(!dial && !services[i].direct && widgets.get(id)?.detailView) bindPanel(links[i],id,name);
});
const { syncCenter, replaceDial, reveal, settle } = initGrid(dials);
installMenu(refresh,()=>data);
function render(d) {
  // Le contrôle des disques peut arriver à échéance avant l’index RAID.
  // Le prochain index remplace ce délai, sans relancer la collecte.
  clearTimeout(smartExpiry);
  if(typeof d.raidSmart==='boolean' && Object.hasOwn(d,'raidSmartUntil')){
    const delay=d.raidSmartUntil*1000-serverNow();
    if(!Number.isSafeInteger(d.raidSmartUntil)||!(delay>0&&delay<=90000))d.raidSmart=null;
    else smartExpiry=setTimeout(()=>{
      data={...data,raidSmart:null};
      renderDials(data,dials,selected);
      if(selected?.dataset.key==='raid'&&!closing&&!document.hidden)detail('raid');
    },Math.ceil(delay));
  }
  const prior=data.catalogScopes;
  data=renderDials(d,dials,selected);
  // Une révocation invalide aussi les lectures partagées et en cours,
  // même si le contenu public conserve la même empreinte.
  const retained={...data.versions};
  for(const id of Object.keys(retained))
    if(JSON.stringify(prior?.[id])!==JSON.stringify(data.catalogScopes?.[id])) delete retained[id];
  reconcileSheets(retained);
  if (!selected) syncCenter(data);
  if(selected && !closing && !document.hidden) {
    const id=selected.dataset.key;
    // Les fenêtres autonomes gèrent leur contenu. Leur état vient de l'index.
    if(widgets.get(id)?.refresh) updateFooter(id);
    else display(id);
  }
}
// La panne du navigateur ne doit jamais renouveler un relevé déjà ancien.
function validSamples(source,now,offline=false) {
  const d={...source,consultedAt:now/1000,offline,stale:{...source.stale},versions:{...source.versions},expiredSamples:new Set()};
  function check(key,related=[]) {
    if(d[key]==null)return;
    const stamp=d.stale[key]??d.observed?.[key]??d.timestamp;
    if(!Number.isFinite(stamp) || Math.abs(now-stamp*1000)>=3600000) {
      d.expiredSamples.add(key);
      for(const field of [key,...related])delete d[field];
      delete d.versions[key];
      delete d.stale[key];
    } else if(offline) d.stale[key]=stamp;
  }
  for(const [id,widget] of widgets) {
    if(widget.refresh || widget.detailView?.sample?.(d))continue;
    check(widget.readingSource ?? widget.detailKey ?? id,widget.related);
    for(const key of widget.secondarySources ?? []) check(key);
  }
  return d;
}
function fallback(now) {
  offline=true;
  if(!lastGood || Math.abs(now-lastGood.timestamp*1000)>=3600000) return render({});
  render(validSamples(lastGood,now,true));
}
// Un seul flux pour tous les cadrans visibles, avec la cadence du plus rapide.
const live = modules.filter(m => !widgets.get(m.id)?.refresh && Number.isInteger(m.refreshSeconds));
const period = 1000 * Math.min(30, ...live.map(m => Math.max(5,
  Number.isInteger(m.refreshSeconds) ? m.refreshSeconds : 30)));
async function refresh() {
  clearTimeout(poll);
  if(document.hidden || suspended) return;
  for(const {id,refreshSeconds} of modules) {
    const widget=widgets.get(id);
    if(!widget?.refresh) continue;
    try {
      const update=()=>{if(widgets.get(id)===widget && selected?.dataset.key===id && !closing) detail(id)};
      Promise.resolve(widget.refresh(update,refreshSeconds,portalClock,()=>lastGood)).catch(()=>console.warn('Actualisation indisponible',id));
    } catch {console.warn('Actualisation indisponible',id)}
  }
  pending?.abort();
  const controller = new AbortController();
  pending=controller;
  try {
    const {value:d,date,age}=await readPortal('cadrans.json',{signal:controller.signal,cache:'no-store'});
    if(controller.signal.aborted || document.hidden || suspended) return;
    portalClock.sync(date,age);
    const now=serverNow();
    if(Math.abs(now/1000-d.timestamp)<90) {
      offline=false;
      render(validSamples(d,now));
      lastGood=d;
      for(const widget of widgets.values()) widget.onIndex?.(d);
    } else {
      if(!lastGood && Number.isFinite(d.timestamp))lastGood=d;
      fallback(now);
    }
  } catch {
    if(!controller.signal.aborted) fallback(serverNow());
  } finally {
    if(pending===controller) {
      pending=null;
      if(!document.hidden && !suspended) poll=setTimeout(refresh,period);
    }
  }
}
const activeModules=new Set(modules.map(m=>m.id));
const isActive=id=>activeModules.has(id);
render({});
watchWidgets(id=>{
  try {
    const index=definitions.findIndex(([key])=>key===id);
    const service=services.findIndex(m=>m.id===id);
    const widget=widgets.get(id);
    if(index>=0) replaceDial(index,makeDial(definitions[index]));
    else if(service>=0 && !services[service].direct && widget.detailView) bindPanel(links[service],id,services[service].name);
    widget.initialize?.({isActive});
    if(!document.hidden) {
      if(data.timestamp) data=validSamples(data,serverNow(),offline);
      renderDials(data,dials,selected);
      if(!selected) syncCenter(data);
    }
  } catch { console.warn('Activation du module interrompue',id) }
},id=>{
  activeModules.delete(id);
  retirer(id);
  if(selected?.dataset.key===id) void dismiss();
  const dial=dials.find(button=>button.dataset.key===id);
  if(dial) dial.hidden=true;
  // Une synthèse ouverte peut encore contenir des faits de ce module
  // pendant que la fenêtre diffère le rechargement du registre.
  for(const widget of widgets.values()) {
    try {widget.onRetire?.(id)} catch {console.warn('Retrait incomplet',id)}
  }
});
for(const [id,widget] of widgets) {
  try {widget.initialize?.({isActive})} catch {console.warn('Initialisation indisponible',id)}
}
// Laisser les styles et les premières mesures se stabiliser avant le fondu.
const styles=[...document.querySelectorAll('link[rel=stylesheet]')].map(link=>
  link.sheet || new Promise(resolve=>{
    link.addEventListener('load',resolve,{once:true});
    link.addEventListener('error',resolve,{once:true});
  }));
const grid=document.querySelector('nav');
// Une lecture déjà terminée nourrit la première trame. Seules les
// ressources visuelles conditionnent l’apparition de la grille.
void refresh();
const initial=[backdropReady,...styles,...Array.from(grid.querySelectorAll('img'),img=>img.decode())];
let deadline;
Promise.race([Promise.allSettled(initial),new Promise(resolve=>{deadline=setTimeout(resolve,320)})])
  .then(()=>{
    clearTimeout(deadline);
    requestAnimationFrame(()=>{
      settle();
      grid.classList.replace('loading','ready');
      accueil(grid);
    });
  });
function syncVisibility(hidden=document.hidden) {
  if(hidden && suspended) return;
  suspended=hidden;
  if(hidden) suspendSheets();
  clearTimeout(poll);
  stopTicker();
  pending?.abort();
  sheetRequest=null;
  for(const [id,widget] of widgets) {
    try {
      if(hidden) widget.suspend?.();
      else widget.resume?.();
    } catch { console.warn('Changement de visibilité interrompu',id) }
  }
  if(!hidden) refresh();
}
document.addEventListener('visibilitychange',()=>syncVisibility());
window.addEventListener('pagehide',()=>syncVisibility(true));
window.addEventListener('pageshow',event=>{
  if(event.persisted && !document.hidden && (!pending || pending.signal.aborted)) syncVisibility();
});
