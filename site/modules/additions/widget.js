import {importShared} from '/portal/cache.js';

const {createGallery}=await importShared('/portal/carousel.js');

export const detailKey='additions';
export const showReading=true;
export const allowEmpty=true;
export const sheetName='nouveautes';

const supports={Films:'bluray',Séries:'box',Albums:'album',BD:'bd',Comics:'comics',Livres:'book',Manga:'manga'};
const kinds={Films:'Film',Séries:'Série',Albums:'Album'};
const zone=document.documentElement.dataset.zone || 'Europe/Paris';
const day=new Intl.DateTimeFormat('sv-SE',{timeZone:zone});
const date=new Intl.DateTimeFormat('fr-FR',{timeZone:zone,day:'numeric',month:'short',year:'numeric'});
let gallery;

function expiredGroup(data,name) {
  const value=data.galleryStatus?.[name];
  return !!value?.expired || (Number.isFinite(value?.at) && Math.abs(data.consultedAt-value.at)>=3600);
}

function available(data,name) {
  if(expiredGroup(data,name)) return false;
  // Les anciennes démonstrations n’avaient pas de jeton commun. Dans la
  // projection actuelle, une rubrique doit avoir son propre relevé daté.
  const token=data.catalogScopes?.additions;
  if(typeof token!=='string') return !data.galleryStatus || !!data.galleryStatus[name];
  const at=data.galleryStatus?.[name]?.at;
  return !!token && Number.isSafeInteger(at) && at>0;
}

function mayResume(data,name) {
  return typeof data.catalogScopes?.additions==='string' && available(data,name);
}

export function cards(...requested) {
  const names=requested.filter(name=>Object.hasOwn(supports,name));
  const bookmarks=new WeakMap();
  const view=({data,line,items,signal})=>{
    const saved=bookmarks.get(signal);
    bookmarks.delete(signal);
    const expired=view.sample(data)?.expired;
    if(expired || !items || !names.length) {
      stopGallery();
      line(expired?'Relevé expiré':'Ajouts indisponibles');
      return;
    }
    if(gallery?.view!==view || !gallery.mounted()) {
      stopGallery();
      // Une bibliothèque réaffectée peut garder le même libellé. Exiger
      // le même repère dans la nouvelle projection avant toute reprise.
      for(const [name,state] of saved ?? []) {
        if(!mayResume(data,name) || !Array.isArray(items[name]) || !items[name].some(e=>e.ref===state.ref))
          saved.delete(name);
      }
      // Une ancienne fiche peut ne contenir qu’une partie des rubriques.
      const first=names.find(n=>saved?.get(n)?.active) ??
        names.find(n=>items[n]?.length && available(data,n)) ?? names[0];
      gallery=createGallery({view,names,first,supports,describe});
    }
    updateGallery(items,data,saved);
    return true;
  };
  view.deferLayout=true;
  view.prepareReload=(data,signal)=>{
    const saved=gallery?.view===view?gallery.positions():bookmarks.get(signal);
    if(!saved) return;
    for(const name of saved.keys()) if(!mayResume(data,name)) saved.delete(name);
    bookmarks.set(signal,saved);
  };
  view.sample=data=>{
    if(!data.galleryStatus) return;
    const present=names.filter(name=>data.galleryStatus[name]);
    const valid=present.filter(name=>available(data,name));
    const samples=valid.map(name=>data.galleryStatus[name]);
    const limited=valid.some(name=>data.additions?.limitedGroups?.includes(name));
    // Le collecteur sait quelles bibliothèques sont configurées. Les quatre
    // onglets ne constituent donc pas, à eux seuls, une liste d’attendus.
    const state=names.length>1 && data.status?.bookorbit?.state;
    const incomplete=state ? state==='partial' || valid.length<present.length : valid.length<names.length;
    return {
      at:samples.find(v=>Number.isFinite(v.at))?.at,
      expired:present.length>0 && present.every(name=>expiredGroup(data,name)),
      partial:valid.length>0 && (incomplete || limited),
      stale:data.offline || samples.some(v=>v.stale)
    };
  };
  return view;
}

function stopGallery() {
  gallery?.abort();
  gallery=null;
}
export const onClose=stopGallery;
export const onError=stopGallery;
export function reuseSheet(data,sheet) {
  if(!gallery?.mounted() || !sheet?.items) return false;
  updateGallery(sheet.items,data);
  return true;
}

// La vue partagée ne reçoit que les fiches autorisées de chaque rubrique.
function updateGallery(items,data,saved) {
  const today=data.additions?.day ?? day.format((data.observed?.additions ?? data.timestamp)*1000);
  const current=today===day.format((data.consultedAt ?? data.timestamp)*1000);
  gallery.update(name=>{
    const rows=available(data,name) && Array.isArray(items[name]) ? items[name] : null;
    const n=rows && current ? data.additions?.counts?.[name] : null;
    const limited=rows && data.additions?.limitedGroups?.includes(name);
    const suffix=kinds[name] && !limited ? (n>1?' ajouts':' ajout')+' aujourd’hui' : ' auj.';
    const stamp=[n!=null?n.toLocaleString('fr-FR')+suffix:'',limited?'Aperçu partiel':''].filter(Boolean).join(' · ');
    return {rows,stamp,expired:expiredGroup(data,name),version:data.versions?.additions,
      authorized:!!rows && typeof data.catalogScopes?.additions==='string'};
  },saved);
}

function describe(entry,name) {
  const title=typeof entry.title==='string'?entry.title.trim():'';
  let subtitle=typeof entry.subtitle==='string'?entry.subtitle:'';
  if(['BD','Comics','Livres','Manga'].includes(name) && subtitle) {
    const [series,volume]=subtitle.split(' · ');
    const prefix=series.split(' (')[0].trim();
    if(title.startsWith(prefix)) subtitle=/\b(?:tome|n°)\s*\d/i.test(title)?'':volume;
  }
  if(name==='Films' && subtitle==='Film') subtitle='';
  const kind=[kinds[name],entry.year,entry.pages?entry.pages+' pages':''].filter(Boolean).join(' · ');
  const when=Number.isFinite(entry.stamp) && new Date(entry.stamp*1000);
  return {title:title || 'Titre indisponible',subtitle,kind,
    time:when && Number.isFinite(when.valueOf())?'Ajout du '+date.format(when):''};
}
