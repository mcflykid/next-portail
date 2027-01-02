// Une seule version par source et par page, sans stockage persistant.
const sheets=new Map();

// Après synchronisation, seul le temps monotone avance entre deux réponses.
export function referenceClock(mono=()=>performance.now(),wall=()=>Date.now()) {
  let offset;
  return {
    now:()=>offset==null?wall():mono()+offset,
    get synced(){return offset!=null},
    sync(date,age){
      const epoch=Date.parse(date);
      if(!Number.isFinite(epoch)) return;
      const seconds=Number(age);
      offset=epoch+(Number.isSafeInteger(seconds) && seconds>0 ? Math.min(seconds,2147483648)*1000 : 0)-mono();
    }
  };
}
export const portalClock=referenceClock();

// La veille peut suspendre l’horloge monotone. Un recul de l’heure
// civile ne doit pas non plus prolonger un affichage privé.
export const debutPrive=()=>({mur:Date.now(),mono:performance.now()});
export function restePrive(duree,debut) {
  const age=Math.max(0,Date.now()-debut.mur,performance.now()-debut.mono);
  return Math.max(0,Math.floor(duree-age));
}
export function aLaReprise(signal,verifier) {
  for(const name of ['focus','pageshow'])window.addEventListener(name,verifier,{signal});
  for(const name of ['pointerdown','keydown','click','visibilitychange'])document.addEventListener(name,verifier,{signal,capture:true});
}

// Une autre fenêtre peut seulement demander le masquage. Aucun contenu de
// session n’est partagé. À défaut de canal, les délais et le serveur font foi.
export function surDeconnexion(signal,masquer){
  if(signal.aborted||!window.BroadcastChannel)return;
  let canal;
  try{canal=new window.BroadcastChannel('next-portail:session');}catch{return;}
  canal.onmessage=({data})=>{if(data==='logout'&&!signal.aborted)masquer();};
  signal.addEventListener('abort',()=>canal.close(),{once:true});
  return canal;
}

// Même délai pour les en-têtes et le corps, y compris sur les anciens WebKit.
export async function readPortal(url, {signal, text=false, cache='no-cache',revision}={}) {
  const controller=new AbortController();
  const cancel=()=>controller.abort();
  if(signal?.aborted) cancel();
  else signal?.addEventListener('abort',cancel,{once:true});
  const timer=setTimeout(cancel,8000);
  try {
    const response=await fetch(url,{cache,signal:controller.signal});
    if(!response.ok) throw new Error('Données indisponibles');
    const body=await (text || revision ? response.text() : response.json());
    if(revision) await verifyRevision(body,revision);
    const value=revision && !text ? JSON.parse(body) : body;
    if(controller.signal.aborted) throw new DOMException('Lecture annulée','AbortError');
    return {value,date:response.headers?.get('Date'),age:response.headers?.get('Age')};
  } finally {
    clearTimeout(timer);
    signal?.removeEventListener('abort',cancel);
  }
}

// Une seule importation pour les modules qui partagent la même vue.
// WebKit conserve l'échec de la dépendance même si l'appelant change d'URL.
const shared=new Map();
export function importShared(path) {
  const prior=shared.get(path);
  if(prior?.promise) return prior.promise;
  const url=new URL(path,location.href);
  const attempt=(prior?.attempt ?? -1)+1;
  if(attempt) url.searchParams.set('retry',attempt);
  const entry={attempt};
  entry.promise=import(url.href).catch(error=>{
    entry.failed=true;
    throw error;
  });
  shared.set(path,entry);
  return entry.promise;
}

// Après les deux essais rapides, le catalogue cadence seul les reprises.
const failedStyles=new Map();
const failedLogos=new Map();
export function retryLogo(id,logo) {
  failedLogos.set(id,logo);
}
export function retryAssets(active,scheduled) {
  for(const entry of shared.values()) if(entry.failed) entry.promise=null;
  for(const [id,logo] of failedLogos) {
    if(!active.has(id) || !logo.isConnected) failedLogos.delete(id);
    else if(scheduled) {
      failedLogos.delete(id);
      logo.src=logo.src;
    }
  }
  for(const [link,{retry,owner}] of failedStyles) {
    if(!link.isConnected || !active.has(owner)) {
      link.remove();
      failedStyles.delete(link);
    } else if(scheduled) {
      failedStyles.delete(link);
      retry();
    }
  }
}

export function loadStyle(path,owner) {
  const link=document.createElement('link');
  const url=new URL(path,location.href);
  owner??=url.pathname.split('/')[2];
  let attempt=0;
  link.rel='stylesheet';
  function retry() {
    if(!link.isConnected) return;
    if(document.hidden) return failedStyles.set(link,{retry,owner});
    url.searchParams.set('retry',++attempt);
    link.href=url.href;
  }
  link.onerror=()=>{
    if(attempt>=2) failedStyles.set(link,{retry,owner});
    else setTimeout(retry,[250,1200][attempt]);
  };
  link.href=url.href;
  document.head.append(link);
  return link;
}

export function suspendSheets() {
  for(const [id,entry] of sheets) {
    if(entry.complete) continue;
    sheets.delete(id);
    entry.controller.abort();
  }
}

export function reconcileSheets(versions) {
  for(const [id,entry] of sheets) {
    if(versions?.[id]===entry.version) continue;
    sheets.delete(id);
    entry.controller.abort();
  }
}

async function verifyRevision(raw,version) {
  // Le fichier peut avoir changé depuis le dernier relevé des cadrans.
  if(!globalThis.crypto?.subtle) throw new Error('Vérification indisponible');
  const hash=await crypto.subtle.digest('SHA-256',new TextEncoder().encode(raw));
  const revision=Array.from(new Uint8Array(hash,0,10),b=>b.toString(16).padStart(2,'0')).join('');
  if(revision!==version) throw new DOMException('Révision différente','RevisionMismatch');
}

async function download(id,version,filename,signal,validate) {
  const {value:raw}=await readPortal(filename+'.json?v='+encodeURIComponent(version),{signal,text:true});
  await verifyRevision(raw,version);
  if(signal.aborted) throw new DOMException('Fiche annulée','AbortError');
  const items=JSON.parse(raw);
  if(validate && !validate(items)) throw new Error('Fiche incohérente');
  return {id,version,items};
}

export function readSheet(id,version,filename,validate) {
  const previous=sheets.get(id);
  if(previous?.version===version) return previous.promise;
  previous?.controller.abort();
  const controller=new AbortController();
  const entry={version,controller};
  entry.promise=download(id,version,filename,controller.signal,validate).then(sheet=>{
    entry.complete=true;
    return sheet;
  }).catch(error=>{
    if(sheets.get(id)===entry) sheets.delete(id);
    throw error;
  });
  sheets.set(id,entry);
  return entry.promise;
}
