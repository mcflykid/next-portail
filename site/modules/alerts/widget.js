import {portalClock} from '/portal/cache.js';
import {element} from '/portal/ui.js';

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
          x.validUntil-entry.at>1800+61)) return false;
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
  dial.dataset.level=level;
  dial.classList.remove('stale');
  dial.style.setProperty('--hi',colors[level]);
  dial.style.setProperty('--part','100%');
  dial.querySelector('b').textContent=unavailable?(updatedAt?'Ancien':'—'):labels[level];
  dial.title=title+(updatedAt?' · '+date(updatedAt):'');
  dial.setAttribute('aria-label','Alertes');
  dial.setAttribute('aria-description',dial.title);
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

function voice(selected) {
  try {
    if(typeof window.SpeechSynthesisUtterance!=='function') return;
    return window.speechSynthesis?.getVoices().find(v=>
      (!selected || v===selected) && v.localService===true && /^fr(?:-[a-z0-9]{2,8})*$/i.test(v.lang));
  } catch {return undefined}
}

function reader(root,signal) {
  const button=element(root,'button');
  button.className='alerts-listen';
  let utterance;
  function refresh() {
    button.hidden=latest.unavailable || !voice();
    button.textContent=utterance?'Arrêter':'Écouter';
    button.setAttribute('aria-pressed',String(!!utterance));
  }
  function stop() {
    if(!utterance) return;
    utterance=null;
    try {window.speechSynthesis.cancel()} catch {}
    refresh();
  }
  function check() {
    if(utterance && voice(utterance.voice)?.lang!==utterance.lang) stop();
    refresh();
  }
  button.onclick=event=>{
    if(!event.isTrusted || signal.aborted) return;
    if(utterance) return stop();
    const local=voice();
    if(!local || !available(latest)) return refresh();
    try {
      const reading=new SpeechSynthesisUtterance(narration(latest));
      reading.voice=local;
      reading.lang=local.lang;
      if(reading.voice!==local || local.localService!==true) return;
      reading.onend=reading.onerror=()=>{
        if(utterance!==reading) return;
        utterance=null;
        refresh();
      };
      utterance=reading;
      refresh();
      window.speechSynthesis.speak(reading);
    } catch {stop()}
  };
  window.speechSynthesis?.addEventListener?.('voiceschanged',check,{signal});
  signal.addEventListener('abort',stop,{once:true});
  return {refresh:check,stop};
}

// Les deux dates traitées et le compteur de retraits restent locaux.
// Ne conserver ni texte, ni nom de module, ni identité.
const preference='portail.alertes';
const revocation=preference+'.retrait';
let opening;
function subscription() {
  try {
    const saved=JSON.parse(localStorage.getItem(preference));
    if(saved && stamp(saved.critical) && stamp(saved.recovery)) return saved;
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
  navigator.locks.request(preference,()=>{
    const seen=subscription();
    if(!seen || !available(report) || Notification.permission!=='granted' || at<=seen[kind]) return;
    seen[kind]=at;
    localStorage.setItem(preference,JSON.stringify(seen));
    if(now()-at>90) return;
    new Notification('Next Portail',{tag:'portail-alertes',silent:true,
      body:kind==='critical'?'Incident critique confirmé.':'Rétablissement confirmé.'});
  }).catch(()=>view?.failure());
}

function notifications(root,signal) {
  const button=element(root,'button');
  button.className='alerts-notify';
  const note=element(root,'small');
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
    try {
      const disable=button.getAttribute('aria-pressed')==='true';
      const before=localStorage.getItem(revocation);
      requesting=true;
      refresh();
      // La permission doit partir du geste, sans garder le verrou pendant
      // l’invite. Un autre onglet peut encore retirer son accord entre-temps.
      if(!disable && Notification.permission!=='granted' &&
        await Notification.requestPermission()!=='granted') return;
      await navigator.locks.request(preference,()=>{
        const current=localStorage.getItem(revocation);
        if(disable) {
          localStorage.removeItem(preference);
          localStorage.setItem(revocation,String((Number(current)||0)+1));
        } else if(before===current && !signal.aborted && !document.hidden &&
          Notification.permission==='granted' && !subscription()) {
          const at=Math.floor(now());
          localStorage.setItem(preference,JSON.stringify({critical:at,recovery:at}));
        }
      });
    } catch {failure()}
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

function narration(report) {
  const lines=[report.title+'.','Bilan du '+date(report.updatedAt)+'.',report.summary];
  for(const [key,entries] of sections(report)) {
    lines.push(groups[key]+'.');
    for(const row of entries) {
      lines.push(row.title+'.');
      if(report.summary!==row.text) lines.push(row.text);
      if(row.advice) lines.push(row.advice);
      for(const [label,at] of timeline(key,row)) lines.push(label+' '+date(at)+'.');
    }
  }
  return lines.join(' ');
}

// La nature d’une date reste significative, même lorsqu’elle n’est affichée
// qu’une fois. Une heure ordinaire qui avance ne coupe pas la voix.
function signature(report) {
  return JSON.stringify([report.level,report.title,report.summary,sections(report).map(([key,rows])=>
    [key,rows.map(r=>[r.module,r.level,r.title,r.text,r.advice,r.since,
      key==='recoveries'?r.at:dateLabel(key,r)])])]);
}

function updateTimes(root,report) {
  const nodes=root.querySelectorAll('article footer span');
  let index=0;
  for(const [key,rows] of sections(report)) {
    for(const row of rows) {
      const times=nodes[index++];
      times.replaceChildren();
      for(const [label,at] of timeline(key,row)) {
        const time=element(times,'time',label+' '+date(at));
        time.dateTime=new Date(at*1000).toISOString();
      }
    }
  }
}

function renderGroups(root,report,canOpenDetail,openDetail) {
  const expanded=new Map(Array.from(root.children,d=>[d.dataset.group,d.open]));
  const focus=root.contains(document.activeElement)?document.activeElement.dataset.focus:null;
  const list=document.createDocumentFragment();
  for(const [key,rows] of sections(report)) {
    const details=element(list,'details');
    details.dataset.group=key;
    details.open=expanded.get(key)??key==='incidents';
    const summary=element(details,'summary');
    summary.dataset.focus=key;
    element(summary,'span',groups[key]);
    element(summary,'b',rows.length);
    for(const row of rows) {
      const article=element(details,'article');
      article.dataset.level=row.level;
      const title=element(article,'h4',row.title);
      if(key==='incidents') element(title,'small',row.level==='critical'?'Critique':'Attention');
      if(row.text!==report.summary) element(article,'p',row.text);
      if(row.advice) element(article,'aside',row.advice);
      const footer=element(article,'footer');
      element(footer,'span');
      if(canOpenDetail?.(row.module)) {
        const button=element(footer,'button','Voir la fiche');
        button.dataset.focus=key+'-'+row.module+'-'+row.title;
        button.setAttribute('aria-label','Voir la fiche · '+row.title);
        button.onclick=()=>openDetail(row.module);
      }
    }
  }
  root.replaceChildren(list);
  if(focus) {
    const node=[...root.querySelectorAll('[data-focus]')].find(n=>n.dataset.focus===focus);
    (node || root.closest('section')).focus({preventScroll:true});
  }
}

function createView({signal,content,panel,summary,canOpenDetail,openDetail}) {
  const intro=element(content,'div');
  intro.className='alerts-intro';
  const heading=element(intro,'h3');
  const lead=element(intro,'p');
  const actions=element(content,'div');
  actions.className='alerts-actions';
  const speech=reader(actions,signal);
  const notices=notifications(actions,signal);
  const root=element(content,'div');
  root.className='alerts-groups';
  let prior,targets;
  function refresh(report) {
    summary.textContent=report.updatedAt?date(report.updatedAt):'';
    const color=colors[report.level];
    panel.style.setProperty('--hi',color);
    panel.style.setProperty('--ambient',color);
    const key=signature(report);
    const links=sections(report).flatMap(([,rows])=>rows.map(row=>Number(canOpenDetail(row.module)))).join('');
    if(prior!==key) {
      speech.stop();
      intro.dataset.level=report.level;
      heading.textContent=report.title;
      lead.textContent=report.summary;
    }
    if(prior!==key || links!==targets) renderGroups(root,report,canOpenDetail,openDetail);
    updateTimes(root,report);
    prior=key;
    targets=links;
    speech.refresh();
    notices.refresh();
  }
  signal.addEventListener('abort',()=>{view=null},{once:true});
  return {refresh,failure:notices.failure};
}

export function detailView(context) {
  view??=createView(context);
  view.refresh(latest);
  return true;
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
