import {aLaReprise,debutPrive,portalClock,restePrive,surDeconnexion} from '/portal/cache.js';
import {reportList,fitMessages} from '/portal/navigation.js';
import {node,action} from '/portal/components.js';

export const allowEmpty=true;
export const slot=31;

const colors={ok:'#60edb4',warning:'#ffae48',critical:'#ff656d',unknown:'#a9b6c8'};
const labels={ok:'OK',warning:'À voir',critical:'Urgent',unknown:'Inconnu'};
const groups={incidents:'Incidents',unknown:'Points à vérifier',recoveries:'Rétablissements',
  verified:'Services vérifiés',resources:'Ressources du serveur'};
const timeZone=document.documentElement.dataset.zone || 'Europe/Paris';
const days=new Intl.DateTimeFormat('fr-FR',{day:'numeric',month:'short',timeZone});
const hours=new Intl.DateTimeFormat('fr-FR',{hour:'2-digit',minute:'2-digit',second:'2-digit',timeZone});
const date=seconds=>days.format(seconds*1000)+' à '+hours.format(seconds*1000);
const now=()=>portalClock.now()/1000;
const stamp=t=>Number.isSafeInteger(t) && t>0 && t<8640000000000;
const phrase=text=>typeof text==='string' && text.trim().length>0;
let dial,expiry,view,latest,isActive,statuses;

// N’utiliser que le rapport de cette génération. Le niveau d’un incident
// confirmé prime sur les lacunes des autres sources, jamais sur sa péremption.
function valid(data) {
  const x=data.alerts;
  if(!x || !stamp(x.updatedAt) || x.updatedAt!==data.timestamp || x.updatedAt>now() ||
    !stamp(x.validUntil) || x.validUntil<=x.updatedAt || x.validUntil>x.updatedAt+180 ||
    !phrase(x.title) || !phrase(x.summary)) return false;
  // Une rubrique groupée peut n’apparaître que dans les états de l’index.
  if(!isActive || !Object.keys(data.status??{}).every(isActive)) return false;
  for(const key of ['incidents','recoveries','verified','resources']) {
    if(!Array.isArray(x[key])) return false;
    for(const entry of x[key]) {
      if(!entry || typeof entry.level!=='string' || !Object.hasOwn(colors,entry.level) ||
        (entry.level==='ok')===(key==='incidents') || typeof entry.module!=='string' ||
        !Object.hasOwn(data.status??{},entry.module) || !phrase(entry.title) || !phrase(entry.text) ||
        (entry.advice!=null && !phrase(entry.advice)) ||
        (entry.at==null ? entry.level!=='unknown' : !stamp(entry.at) || entry.at>x.updatedAt) ||
        (entry.since!=null && (!stamp(entry.since) ||
          entry.since>(entry.level==='unknown'?x.updatedAt:entry.at)))) return false;
      // Une lacune peut dater le dernier succès et le début de l’interruption
      // séparément. Seuls les constats actuels engagent la fraîcheur du bilan.
      if(entry.level!=='unknown' && key!=='recoveries' &&
        (!['fresh','partial'].includes(data.status[entry.module]?.state) ||
          // Les disques suivent la durée SMART de 35 minutes. Le RAID
          // et les autres relevés conservent leur propre borne.
          x.validUntil-entry.at>(entry.module==='raid' && entry.title==='Santé des disques'?2100:1800+61))) return false;
    }
  }
  const priority=['critical','warning','unknown'].find(level=>x.incidents.some(r=>r.level===level));
  return x.level===(priority || (x.verified.length || x.resources.length ? 'ok':'unknown'));
}

function snapshot(data) {
  const offline=data.offline || !navigator.onLine;
  const x=valid(data) ? data.alerts:null;
  if(x && !offline && !data.stale?.alerts && now()<x.validUntil) return x;
  return unavailable(offline,x?.updatedAt);
}

function unavailable(offline,at) {
  const previous=stamp(at) && now()-at<3600;
  return {level:'unknown',updatedAt:previous?at:null,unavailable:true,expired:previous && !offline,
    title:offline?'Actualisation interrompue':previous?'Bilan expiré':'Bilan indisponible',
    summary:previous?'Le dernier bilan n’est plus à jour. L’état actuel des services reste inconnu.':
      'Aucun bilan récent ne permet de vérifier les services.'};
}

function update(report,refreshView=true) {
  clearTimeout(expiry);
  latest=report;
  const {level,title,unavailable,updatedAt}=report;
  if(dial.dataset.level!==level)dial.dataset.level=level;
  dial.classList.remove('stale');
  dial.style.setProperty('--hi',colors[level]);
  const badge=dial.querySelector('b');
  const label=unavailable?(updatedAt?'Ancien':'—'):labels[level];
  if(badge.textContent!==label)badge.textContent=label;
  const description=title+(updatedAt?' · '+date(updatedAt):'');
  if(dial.title!==description)dial.title=description;
  if(dial.getAttribute('aria-label')!=='Alertes')dial.setAttribute('aria-label','Alertes');
  if(dial.getAttribute('aria-description')!==description)dial.setAttribute('aria-description',description);
  if(!unavailable) {
    // Une requête suspendue ne doit pas prolonger la validité du bilan.
    expiry=setTimeout(()=>update(snapshot({alerts:report,timestamp:report.updatedAt,status:statuses})),
      Math.max(1,(report.validUntil-now())*1000));
  }
  if(refreshView) view?.refresh(report);
}

export function dialView({button,d}) {
  dial=button;
  statuses=d.status;
  const report=snapshot(d);
  // Le cœur actualisera la fenêtre une fois tous les cadrans mis à jour.
  update(report,false);
  if(!report.unavailable) observe(report);
}

export function onRetire(id) {
  if(id==='alerts') window.removeEventListener('offline',suspend);
  if(dial && (id==='alerts' || statuses?.[id])) update(unavailable(false));
}

// Les deux dates traitées et le compteur de retraits restent locaux.
// Ne conserver ni texte, ni nom de module, ni identité.
const preference='portail.alertes';
const revocation=preference+'.retrait';
let opening;
function subscription() {
  try {
    const saved=JSON.parse(localStorage.getItem(preference));
    if(saved && stamp(saved.critical) && stamp(saved.recovery))
      return {critical:saved.critical,recovery:saved.recovery};
  } catch {}
}
function supported() {
  return window.isSecureContext && typeof window.Notification==='function' &&
    typeof Notification.requestPermission==='function' && !!navigator.locks?.request;
}
function available(report) {
  return report===latest && !report.unavailable && !document.hidden &&
    now()<report.validUntil && navigator.onLine;
}

// Le verrou organise les gestes et les retraits. Deux processus WebKit
// peuvent pourtant lire des copies différentes de localStorage. La même
// transaction doit donc lire et réserver l'avis pour tous les onglets.
function changeReceipt(change) {
  return new Promise((resolve,reject)=>{
    const request=indexedDB.open(preference,1);
    request.onupgradeneeded=()=>request.result.createObjectStore('avis');
    request.onerror=()=>reject(request.error);
    request.onsuccess=()=>{
      const db=request.result;
      try {
        const tx=db.transaction('avis','readwrite');
        const store=tx.objectStore('avis');
        const read=store.get(1);
        let next;
        read.onsuccess=()=>{
          try {
            next=change(read.result);
            if(next!==undefined) store.put(next,1);
          } catch {tx.abort()}
        };
        tx.onabort=()=>reject(tx.error);
        tx.oncomplete=()=>resolve(next);
      } catch(error) {reject(error)}
      finally {db.close()}
    };
  });
}

function observe(report) {
  const notice=report.notice;
  // Figer la paire d’ouverture avant toute attente. Un second relevé peut
  // arriver pendant qu’un autre onglet possède toujours le verrou.
  opening??={kind:notice?.kind,at:notice?.at};
  if(!supported() || !subscription() || Notification.permission!=='granted' || !notice ||
    Object.keys(notice).length!==2 || !['critical','recovery'].includes(notice.kind) ||
    !stamp(notice.at) || notice.at>report.updatedAt) return;
  const {at,kind}=notice;
  if(kind===opening.kind && at===opening.at) return;
  // Sérialiser les onglets et acquitter avant l’affichage. En cas d’arrêt
  // incertain, un ancien événement ne sera pas rejoué à l’ouverture.
  const active=()=>available(report) && Notification.permission==='granted' && subscription();
  navigator.locks.request(preference,async()=>{
    const saved=active();
    if(!saved || at<=saved[kind]) return;
    const seen=await changeReceipt((prior=saved)=>{
      if(!active() || !stamp(prior.critical) || !stamp(prior.recovery) || at<=prior[kind]) return;
      return {critical:prior.critical,recovery:prior.recovery,[kind]:at};
    });
    if(!seen || !active()) return;
    localStorage.setItem(preference,JSON.stringify(seen));
    if(now()-at>=90) return;
    new Notification('Next Portail',{tag:'portail-alertes',silent:true,
      body:kind==='critical'?'Incident critique confirmé.':'Rétablissement confirmé.'});
  }).catch(()=>view?.failure());
}

function notifications(root,signal) {
  const button=action(root,'',null,'action alerts-notify');
  const note=node(root,'small');
  note.setAttribute('role','status');
  let requesting=false;
  function refresh() {
    button.hidden=!supported();
    if(button.hidden) return;
    const active=!!subscription() && Notification.permission==='granted';
    button.setAttribute('aria-pressed',String(active));
    button.disabled=requesting || (!active && Notification.permission==='denied');
    button.textContent=active?'Désactiver les notifications':
      Notification.permission==='denied'?'Notifications refusées':'Activer les notifications';
    button.title='Incidents critiques et rétablissements, quand le portail est visible.';
  }
  function failure() {note.textContent='Notifications indisponibles sur cet appareil.'}
  button.onclick=async event=>{
    if(!event.isTrusted || signal.aborted || requesting) return;
    note.textContent='';
    const disable=button.getAttribute('aria-pressed')==='true';
    try {
      const before=localStorage.getItem(revocation);
      requesting=true;
      refresh();
      // La permission doit partir du geste, sans garder le verrou pendant
      // l’invite. Un autre onglet peut encore retirer son accord entre-temps.
      if(!disable && Notification.permission!=='granted' &&
        await Notification.requestPermission()!=='granted') return;
      await navigator.locks.request(preference,async()=>{
        if(disable) {
          // Un onglet en retard doit voir le retrait même si la mise à
          // jour de sa copie locale échoue. Ne confirmer qu'après commit.
          const current=Number(localStorage.getItem(revocation))||0;
          const {withdrawn}=await changeReceipt(prior=>({
            withdrawn:String(Math.max(current,Number(prior?.withdrawn)||0)+1)
          }));
          localStorage.removeItem(preference);
          localStorage.setItem(revocation,withdrawn);
        } else {
          const canEnable=()=>before===localStorage.getItem(revocation) && !signal.aborted &&
            !document.hidden && Notification.permission==='granted' && !subscription();
          if(!canEnable()) return;
          // L'accord local doit réussir avant la levée du retrait partagé.
          // Si la transaction avorte, effacer l'accord provisoire sous verrou.
          let provisional=false;
          try {
            await changeReceipt(prior=>{
              if(!canEnable()) return;
              if(prior?.withdrawn && prior.withdrawn!==before) {
                localStorage.setItem(revocation,prior.withdrawn);
                failure();
                return;
              }
              const at=Math.floor(now());
              const floor=value=>stamp(value)?Math.max(value,at):at;
              const next={critical:floor(prior?.critical),recovery:floor(prior?.recovery)};
              localStorage.setItem(preference,JSON.stringify(next));
              provisional=true;
              return next;
            });
          } catch(error) {
            if(provisional) localStorage.removeItem(preference);
            throw error;
          }
        }
      });
    } catch {
      if(disable && subscription()) note.textContent='Retrait non confirmé. Réessayez.';
      else failure();
    }
    finally {requesting=false;refresh()}
  };
  window.addEventListener('storage',refresh,{signal});
  return {refresh,failure};
}

function sections(report) {
  if(report.unavailable) return [];
  const {incidents,recoveries,verified,resources}=report;
  return [['incidents',incidents.filter(r=>r.level!=='unknown')],
    ['unknown',incidents.filter(r=>r.level==='unknown')],['recoveries',recoveries],
    ['verified',verified],['resources',resources]].filter(([,entries])=>entries.length);
}

function dateLabel(key,row) {
  if(!row.at) return null;
  if(key==='recoveries') return 'Rétabli le';
  if(key!=='unknown') return 'Relevé le';
  // La première tentative peut coïncider avec le début de l’interruption.
  return row.since && row.at>=row.since?'Vérifié le':'Dernier relevé le';
}

function timeline(key,row) {
  const values=[];
  if(row.since) values.push(['Depuis le',row.since]);
  if(row.at && row.at!==row.since) values.push([dateLabel(key,row),row.at]);
  return values;
}

// Seule une modification du contenu ou du sens des dates reconstruit les pages.
function signature(report,lists) {
  return JSON.stringify([report.level,report.title,report.summary,lists.map(([key,rows])=>
    [key,rows.map(r=>[r.module,r.level,r.title,r.text,r.advice,r.since,
      key==='recoveries'?r.at:dateLabel(key,r)])])]);
}

function updateTimes(root,lists) {
  const nodes=root.querySelectorAll('article .report-times');
  let index=0;
  for(const [key,rows] of lists) {
    for(const row of rows) {
      const times=nodes[index++];
      // Le changement de rubrique ou de libellé recrée les fiches. Pour
      // une même fiche, seuls ces deux instants modifient la chronologie.
      const stamp=(row.since??'')+'/'+(row.at??'');
      if(times.dataset.stamp===stamp)continue;
      times.dataset.stamp=stamp;
      times.replaceChildren();
      for(const [label,at] of timeline(key,row)) {
        const time=node(times,'time','',label+' '+date(at));
        time.dateTime=new Date(at*1000).toISOString();
      }
    }
  }
}

// Une seule lecture, sur geste. Le bilan public ne contient ni les
// identifiants d’acquittement ni la liste des incidents masqués.
function ownerView(content,body,actions,signal) {
  const panel=node(content,'section','alerts-owner');
  panel.hidden=true;
  const open=action(actions,'Gérer',()=>read(),'action alerts-manage');
  open.setAttribute('aria-label','Gérer les alertes');
  open.title='Masquer ou réafficher une alerte';
  let request,expiry,valid;
  function clear(){
    valid=null;
    clearTimeout(expiry);
    request?.abort();
    panel.replaceChildren();
    panel.hidden=true;
    body.hidden=false;
  }
  function back(){
    clear();
    open.focus({preventScroll:true});
  }
  const lose=()=>{if(!panel.hidden)clear()};
  surDeconnexion(signal,lose);
  aLaReprise(signal,()=>{if(valid&&!valid())back()});
  signal.addEventListener('abort',clear,{once:true});
  document.addEventListener('visibilitychange',()=>{if(document.hidden)lose()},{signal});
  window.addEventListener('pagehide',lose,{signal});

  function start(text){
    panel.replaceChildren();
    panel.hidden=false;
    body.hidden=true;
    const close=action(panel,'Retour au bilan',back,'action report-back');
    close.setAttribute('aria-label','Retour au bilan');
    const note=node(panel,'p','',text);
    note.setAttribute('role','status');
    close.focus({preventScroll:true});
  }
  async function read(change,csrf){
    if(signal.aborted || document.hidden)return;
    if(change&&!valid?.())return back();
    request?.abort();
    const local=request=new AbortController();
    const headers={Accept:'application/json'};
    const options={method:'GET',headers,credentials:'same-origin',cache:'no-store',
      redirect:'error',referrerPolicy:'no-referrer',signal:local.signal};
    if(change){
      headers['Content-Type']='application/json';
      headers['X-CSRF-Token']=csrf;
      options.method='PATCH';
      options.body=JSON.stringify(change);
      for(const button of panel.querySelectorAll('.alerts-item button'))button.disabled=true;
    }else start('Vérification de la session…');
    const at=debutPrive();
    const timeout=setTimeout(()=>{if(!local.signal.aborted){
      local.abort();
      start('Délai dépassé. Rouvrez la liste pour vérifier le dernier état.');
    }},8000);
    try{
      const answer=await fetch('/api/alertes',options);
      if(local.signal.aborted)return;
      if([401,403].includes(answer.status))return start('Connectez-vous dans Réglages pour gérer les alertes.');
      if(answer.status===409)return start('Le bilan a changé. Rouvrez la liste pour le vérifier.');
      if(answer.status!==200)throw Error();
      const data=await answer.json();
      if(local.signal.aborted)return;
      const {maintenant,validite,reste_ms,alertes}=data;
      const limit=Math.min(reste_ms,(validite-maintenant)*1000);
      const left=restePrive(limit,at);
      if(!stamp(maintenant)||!stamp(validite)||validite>maintenant+180||
        !Number.isInteger(reste_ms)||reste_ms>300000||!(left>0)||
        !/^[\w-]{43}$/.test(data.csrf)||!Array.isArray(alertes)||alertes.length>96||
        alertes.some(r=>!r||!/^[a-f0-9]{64}$/.test(r.id)||!phrase(r.titre)||
          !['critical','warning','unknown'].includes(r.niveau)||!stamp(r.depuis)||
          r.depuis>maintenant||typeof r.masquee!=='boolean'))throw Error();
      clearTimeout(expiry);
      valid=()=>restePrive(limit,at)>0;
      expiry=setTimeout(back,left);
      start(change?'Choix enregistré. Le bilan suivra au prochain relevé.':
        alertes.length?'La surveillance continue pour les alertes masquées.':'Aucune alerte confirmée à gérer.');
      const list=node(panel,'div','alerts-items');
      for(const r of alertes){
        const row=node(list,'div','alerts-item');
        const text=node(row,'div');
        node(text,'strong','',r.titre);
        node(text,'small','',(r.masquee?'Masquée':labels[r.niveau])+' · '+date(r.depuis));
        const label=r.masquee?'Réafficher':'Masquer';
        const button=action(row,label,()=>read({id:r.id,masquer:!r.masquee},data.csrf));
        button.setAttribute('aria-label',label+' · '+r.titre);
        if(change?.id===r.id)button.focus();
      }
    }catch{
      if(!local.signal.aborted)start(change?'Choix non confirmé. Rouvrez la liste pour le vérifier.':'Gestion des alertes indisponible.');
    }finally{clearTimeout(timeout)}
  }
  return lose;
}

function createView({signal,content,panel,summary,canOpenDetail,openDetail,source}) {
  const body=node(content,'div','report');
  const intro=node(body,'div','alerts-intro report-intro');
  const heading=node(intro,'h3');
  const lead=node(intro,'p');
  const actions=node(body,'div','alerts-actions');
  const notices=notifications(actions,signal);
  const closePrivate=source?.acknowledgements===true && location.protocol==='https:' ?
    ownerView(content,body,actions,signal):null;
  const root=node(body,'div','alerts-groups report-groups');
  // Le nouveau bouton peut réduire la place disponible pour le texte.
  // L’insérer au prochain rendu, en dehors du cycle de mesure.
  const messages=new ResizeObserver(entries=>requestAnimationFrame(()=>{
    if(!signal.aborted) fitMessages(entries);
  }));
  let prior,targets;
  function refresh(report) {
    summary.textContent=report.updatedAt?date(report.updatedAt):'';
    // L’échéance ou le retrait d’une source peut précéder le prochain index.
    if(report.unavailable) {
      closePrivate?.();
      panel.querySelector(':scope > footer.readings')?.replaceChildren();
    }
    const color=colors[report.level];
    panel.style.setProperty('--hi',color);
    panel.style.setProperty('--ambient',color);
    const lists=sections(report);
    const key=signature(report,lists);
    const links=lists.flatMap(([,rows])=>rows.map(row=>Number(canOpenDetail(row.module)))).join('');
    if(prior!==key) {
      intro.dataset.level=report.level;
      heading.textContent=report.title;
      lead.textContent=report.summary;
    }
    if(prior!==key || links!==targets) reportList(root,{
      sections:lists,labels:groups,primary:'incidents',summary:report.summary,
      showPreview:report.incidents?.length===0,canOpenDetail,openDetail,observer:messages
    });
    updateTimes(root,lists);
    prior=key;
    targets=links;
    notices.refresh();
  }
  signal.addEventListener('abort',()=>{messages.disconnect();view=null},{once:true});
  return {refresh,failure:notices.failure};
}

export function detailView(context) {
  view??=createView(context);
  view.refresh(latest);
  return true;
}

export function footerView({footer,stamp,readingTime}) {
  if(latest?.updatedAt && !latest.unavailable && latest.updatedAt===stamp) readingTime(footer,stamp);
}

// Le menu d’informations utilise la même échéance que le cadran.
detailView.sample=()=>({
  at:latest?.updatedAt,expired:latest?.expired,stale:latest?.unavailable,
  partial:latest?.level==='unknown' && !latest.unavailable
});

export function suspend() {
  if(dial) update(unavailable(true,latest.updatedAt));
}

export function initialize(context) {
  isActive=context.isActive;
  window.addEventListener('offline',suspend);
}
