import {content,fit,motion,element,picture} from '/portal/ui.js';

// Le collecteur reste commun. Chaque application déclare ses propres cartes.
import {loadStyle} from '/portal/cache.js';
loadStyle(new URL('style.css',import.meta.url));

export const detailKey='additions';
export const showReading=true;
export const allowEmpty=true;

function expiredGroup(data,name) {
  const value=data.galleryStatus?.[name];
  return !!value?.expired || (Number.isFinite(value?.at) && Math.abs(data.consultedAt-value.at)>=3600);
}

export function cards(...names) {
  const view=({data,line,items})=>{
    if(view.sample(data)?.expired) {
      stopGallery();
      line('Relevé expiré');
      return;
    }
    if(!items) {
      stopGallery();
      line('Ajouts indisponibles');
      return;
    }
    gallery(names,items,data);
    return true;
  };
  view.sample=data=>{
    if(!data.galleryStatus) return;
    const values=names.filter(name=>data.galleryStatus[name]);
    const valid=values.filter(name=>!expiredGroup(data,name)).map(name=>data.galleryStatus[name]);
    const at=valid.find(v=>Number.isFinite(v.at))?.at;
    return {at,expired:values.length>0 && !valid.length,stale:data.offline || valid.some(v=>v.stale)};
  };
  return view;
}

let galleryController;
export function stopGallery() {
  galleryController?.abort();
  galleryController=null;
}
export function resetGallery() {
  stopGallery();
  galleryPositions.clear();
}
const galleryPositions=new Map();
const categoryColors={
  Films:'#69c3ff', Séries:'#bc9aff', Albums:'#ff92c9',
  Comics:'#ffab61', Livres:'#60edb4', Mangas:'#ffe169',
};
function updateCounts(data) {
  const day=stamp=>new Intl.DateTimeFormat('sv-SE',{timeZone:(document.documentElement.dataset.zone||'Europe/Paris')}).format(stamp*1000);
  const current=(data.additions?.day ?? day(data.observed?.additions ?? data.timestamp))===day(data.consultedAt ?? data.timestamp);
  for(const card of content.querySelectorAll('article')) {
    const name=card.getAttribute('aria-label');
    if(expiredGroup(data,name)) continue;
    const n=data.additions?.counts?.[name];
    const badge=card.querySelector('h3 small');
    const label=[current && n!=null?n+' auj.':'',
      data.additions?.limitedGroups?.includes(name)?'Aperçu partiel':''].filter(Boolean).join(' · ');
    if(badge && badge.textContent!==label) badge.textContent=label;
  }
}
function gallery(names,groups,data) {
  const scroll=content.scrollTop;
  const selected=content.querySelector('.gallery-picker [aria-pressed=true]')?.textContent;
  const pickerFocus=content.querySelector('.gallery-picker button:focus')?.textContent;
  const focused=content.querySelector('footer button:focus');
  const cardName=focused?.closest('article').getAttribute('aria-label');
  const indexOfButton=focused?[...focused.parentElement.children].indexOf(focused):-1;
  galleryController?.abort();
  fit.disconnect();
  galleryController=new AbortController();
  const signal=galleryController.signal;
  content.replaceChildren();
  if(names.length>1) {
    const picker=element(content,'div');
    picker.className='gallery-picker';
    const compact=matchMedia('(max-height:740px)');
    let active=selected || names[0];
    function select() {
      picker.hidden=!compact.matches;
      for(const button of picker.children)
        button.setAttribute('aria-pressed',String(button.textContent===active));
      for(const card of content.querySelectorAll('article'))
        card.hidden=compact.matches && card.getAttribute('aria-label')!==active;
    }
    for(const name of names) {
      const button=element(picker,'button',name);
      button.onclick=()=>{active=name;select()};
    }
    compact.addEventListener('change',select,{signal});
    queueMicrotask(()=>{
      if(signal.aborted) return;
      select();
      if(compact.matches && pickerFocus)
        [...picker.children].find(b=>b.textContent===pickerFocus)?.focus({preventScroll:true});
    });
  }
  function label(parent,tag,value) {
    const field=element(parent,tag);
    element(field,'span',value);
    fit.observe(field);
  }
  names.forEach((name,index)=>{
    const entries = groups[name];
    const card = element(content,'article');
    card.setAttribute('aria-label',name);
    const top = element(card,'div');
    const heading=element(top,'h3',name);
    heading.style.color=categoryColors[name];
    element(heading,'small').style.color='inherit';
    if(expiredGroup(data,name)) {
      card.dataset.expired='true';
      element(card,'p','Relevé expiré');
      return;
    }
    if(!entries?.length) {
      element(card,'p',entries?'Aucun ajout':'Source indisponible');
      return;
    }
    const count = element(top,'span');
    const slide = element(card,'div');
    slide.className='slide';
    const bottom = element(card,'footer');
    function control(text,label,action) {
      const button = element(bottom,'button',text);
      button.setAttribute('aria-label',label+' · '+name);
      button.onclick=action;
      return button;
    }
    const saved=galleryPositions.get(name);
    let paused=saved?.paused ?? !motion.matches, timer, play;
    const key=e=>e.ref ?? JSON.stringify([e.stamp,e.title]);
    const sameFirst=saved?.first===key(entries[0]);
    let current=saved && (sameFirst || paused) ? Math.max(0,entries.findIndex(e=>key(e)===saved.key)) : 0;
    function schedule() {
      clearTimeout(timer);
      if(document.hidden || paused || entries.length<2 || signal.aborted) return;
      timer=setTimeout(()=>{
        const focus=card.querySelector(':focus-visible');
        const hover=matchMedia('(hover:hover)').matches && card.matches(':hover');
        if(!card.hidden && !document.hidden && (focus===play || (!focus && !hover))) show(1);
        else schedule();
      },Math.max(6500+index*1150,...Array.from(slide.querySelectorAll('span'),text=>
        (text.offsetWidth-text.parentElement.clientWidth)*48+3000)));
    }
    function show(delta) {
      current=(current+delta+entries.length)%entries.length;
      const entry=entries[current];
      galleryPositions.set(name,{paused,key:key(entry),first:key(entries[0])});
      count.textContent=(current+1)+' / '+entries.length;
      slide.querySelectorAll('strong,p,time').forEach(field=>fit.unobserve(field));
      slide.replaceChildren();
      const art=element(slide,'div');
      art.className='poster';
      picture(art,entry,'◇',null,name==='Mangas'?mangaSpine:null);
      const info=element(slide,'div');
      label(info,'strong',entry.title);
      let subtitle=entry.subtitle;
      if(['Comics','Livres','Mangas'].includes(name) && subtitle) {
        const [series,volume]=subtitle.split(' · ');
        const name=series.split(' (')[0].trim();
        if(entry.title.startsWith(name)) subtitle=/\b(?:tome|n°)\s*\d/i.test(entry.title)?'':volume;
      }
      if(subtitle) label(info,'p',subtitle);
      const meta=[entry.year,entry.pages?entry.pages+' pages':''].filter(Boolean).join(' · ');
      if(meta) label(info,'p',meta);
      const when=new Date(entry.stamp*1000);
      label(info,'time','Ajout du '+when.toLocaleDateString('fr-FR',{timeZone:(document.documentElement.dataset.zone||'Europe/Paris'),day:'numeric',month:'short',year:'numeric'}));
      if(delta && motion.matches) slide.animate([{opacity:.3,transform:'translateX('+delta*8+'px)'},{opacity:1,transform:'none'}],{duration:280,easing:'ease-out'});
      schedule();
    }
    if(entries.length>1) {
      document.addEventListener('visibilitychange',schedule,{signal});
      control('‹','Précédent',()=>show(-1));
      play=control(paused?'▶':'Ⅱ',paused?'Démarrer':'Pause',()=>{
        paused=!paused;
        galleryPositions.get(name).paused=paused;
        play.textContent=paused?'▶':'Ⅱ';
        play.setAttribute('aria-label',(paused?'Reprendre':'Pause')+' · '+name);
        schedule();
      });
      control('›','Suivant',()=>show(1));
    }
    signal.addEventListener('abort',()=>clearTimeout(timer),{once:true});
    show(0);
    if(name===cardName) (bottom.children[indexOfButton]||content).focus({preventScroll:true});
  });
  updateCounts(data);
  content.scrollTop=scroll;
}



export const onClose=resetGallery;
export const onError=stopGallery;
export const sheetName='nouveautes';
export function reuseSheet(data) {
  for(const card of content.querySelectorAll('article')) {
    if(card.hasAttribute('data-expired')!==expiredGroup(data,card.getAttribute('aria-label'))) return false;
  }
  updateCounts(data);
  return true;
}
function mangaSpine(cover,image) {
  const spine=document.createElement('canvas');
  spine.className='manga-spine';
  spine.setAttribute('aria-hidden','true');
  spine.width=48;
  spine.height=360;
  const ctx=spine.getContext('2d');
  const fold=Math.floor(image.width*.11);
  ctx.drawImage(image,0,0,fold,image.height,0,0,48,360);
  cover.getContext('2d').drawImage(image,fold,0,image.width-fold,image.height,0,0,cover.width,cover.height);
  const shade=ctx.createLinearGradient(0,0,48,0);
  shade.addColorStop(0,'#0009');
  shade.addColorStop(.7,'#0004');
  shade.addColorStop(.92,'#ffffff30');
  shade.addColorStop(1,'#0005');
  ctx.fillStyle=shade;
  ctx.fillRect(0,0,48,360);
  cover.before(spine);
}
