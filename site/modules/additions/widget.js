import {content,panel,fit,motion,element,picture} from '/portal/ui.js';
import {importShared,loadStyle} from '/portal/cache.js';

const [{artworkColor},{swipe}]=await Promise.all([
  importShared('/portal/artwork.js'),importShared('/portal/swipe.js')
]);
loadStyle(new URL('style.css',import.meta.url));

export const detailKey='additions';
export const showReading=true;
export const allowEmpty=true;
export const sheetName='nouveautes';

const supports={Films:'bluray',Séries:'box',Albums:'album',BD:'bd',Comics:'comics',Livres:'book',Manga:'manga'};
const compact=matchMedia('(max-width:700px), (max-width:1024px) and (max-height:600px)');
const zone=document.documentElement.dataset.zone || 'Europe/Paris';
const day=new Intl.DateTimeFormat('sv-SE',{timeZone:zone});
const date=new Intl.DateTimeFormat('fr-FR',{timeZone:zone,day:'numeric',month:'short',year:'numeric'});
let gallery;

function expiredGroup(data,name) {
  const value=data.galleryStatus?.[name];
  return !!value?.expired || (Number.isFinite(value?.at) && Math.abs(data.consultedAt-value.at)>=3600);
}

export function cards(...requested) {
  const names=requested.filter(name=>Object.hasOwn(supports,name));
  const view=({data,line,items})=>{
    const expired=view.sample(data)?.expired;
    if(expired || !items || !names.length) {
      stopGallery();
      line(expired?'Relevé expiré':'Ajouts indisponibles');
      return;
    }
    if(gallery?.view!==view) {
      stopGallery();
      // Une ancienne fiche peut ne contenir qu’une partie des rubriques.
      const first=names.find(n=>items[n]?.length && !expiredGroup(data,n)) ?? names[0];
      gallery=createGallery(view,names,first);
    }
    gallery.update(items,data);
    return true;
  };
  view.sample=data=>{
    if(!data.galleryStatus) return;
    const present=names.filter(name=>data.galleryStatus[name]);
    const valid=present.filter(name=>!expiredGroup(data,name));
    const samples=valid.map(name=>data.galleryStatus[name]);
    const limited=valid.some(name=>data.additions?.limitedGroups?.includes(name));
    return {
      at:samples.find(v=>Number.isFinite(v.at))?.at,
      expired:present.length>0 && !valid.length,
      partial:valid.length>0 && (valid.length<names.length || limited),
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
  if(!gallery || !sheet?.items) return false;
  gallery.update(sheet.items,data);
  return true;
}

function enter(node,step) {
  if(!step || !motion.matches) return;
  node.animate([{opacity:.55,transform:'translateX('+Math.sign(step)*18+'px)'},{opacity:1,transform:'none'}],
    {duration:190,easing:'ease-out'});
}

function createGallery(view,names,first) {
  const controller=new AbortController();
  const {signal}=controller;
  content.replaceChildren();
  fit.disconnect();
  const root=element(content,'div');
  root.className='galleries';
  const picker=names.length>1 ? element(root,'div') : null;
  let active=names.indexOf(first);
  const cards=names.map((name,i)=>createCard(root,name,i,signal,()=>{
    if(!picker || !compact.matches) active=i;
  }));
  function select(index,focus=false,step=0) {
    active=(index+names.length)%names.length;
    const tabbed=compact.matches;
    const hadFocus=picker.contains(document.activeElement);
    picker.hidden=!tabbed;
    for(const [i,{card,schedule}] of cards.entries()) {
      const button=picker.children[i];
      button.setAttribute('aria-selected',String(i===active));
      button.tabIndex=i===active?0:-1;
      card.hidden=tabbed && i!==active;
      if(tabbed) card.setAttribute('role','tabpanel');
      else card.removeAttribute('role');
      schedule();
    }
    if(tabbed && (focus || hadFocus)) picker.children[active].focus({preventScroll:true});
    else if(!tabbed && hadFocus) content.focus({preventScroll:true});
    enter(cards[active].card,step);
  }
  if(picker) {
    picker.className='gallery-picker';
    picker.setAttribute('role','tablist');
    picker.setAttribute('aria-label','Bibliothèques');
    names.forEach((name,i)=>{
      const button=element(picker,'button',name);
      button.setAttribute('role','tab');
      button.setAttribute('aria-controls',cards[i].card.id);
      button.onclick=()=>select(i,false,i-active);
    });
    const cancel=swipe(picker,{signal,enabled:()=>!picker.hidden,
      drag:dx=>cards[active].card.style.translate=dx?dx+'px':'',
      move:step=>select(active+step,false,step),
      engage:value=>cards[active].engage(value)
    });
    compact.addEventListener('change',()=>{cancel();select(active)},{signal});
    select(active);
  }
  panel.addEventListener('keydown',event=>{
    if(event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
    const step={ArrowLeft:-1,ArrowRight:1}[event.key];
    if(picker?.contains(event.target)) {
      if(!step && event.key!=='Home' && event.key!=='End') return;
      const i=step?active+step:event.key==='Home'?0:names.length-1;
      select(i,true,i-active);
    } else {
      if(!step) return;
      cards[active].move(step);
    }
    event.preventDefault();
  },{signal});

  function motionChanged() {
    for(const {card,schedule} of cards) {
      if(!motion.matches) for(const a of card.getAnimations({subtree:true})) a.cancel();
      for(const field of card.querySelectorAll('.slide :is(strong,p,time)')) {
        fit.unobserve(field);
        fit.observe(field);
      }
      schedule();
    }
  }
  matchMedia('(prefers-reduced-motion: reduce)').addEventListener('change',motionChanged,{signal});
  const settings=new MutationObserver(motionChanged);
  settings.observe(document.documentElement,{attributes:true,attributeFilter:['data-motion']});
  signal.addEventListener('abort',()=>{settings.disconnect();fit.disconnect()},{once:true});
  return {
    view,abort:()=>controller.abort(),
    update(items,data) {
      const today=data.additions?.day ?? day.format((data.observed?.additions ?? data.timestamp)*1000);
      const current=today===day.format((data.consultedAt ?? data.timestamp)*1000);
      cards.forEach((card,i)=>card.update(items[names[i]],data,current));
    }
  };
}

function createCard(parent,name,index,signal,activate) {
  const card=element(parent,'article');
  card.id='gallery-'+supports[name];
  card.dataset.support=supports[name];
  card.setAttribute('aria-label',name);
  const head=element(card,'div');
  const badge=element(element(head,'h3',name),'small');
  const count=element(head,'span');
  const notice=element(card,'p');
  const slide=element(card,'div');
  slide.className='slide';
  slide.setAttribute('aria-atomic','true');
  const footer=element(card,'footer');
  function button(label,action) {
    const node=element(footer,'button');
    node.setAttribute('aria-label',label+' · '+name);
    node.onclick=action;
    return node;
  }
  let entries=[],current=0,version,paused=false,busy=false,pressed=false,away=false,timer;
  button('Précédent',()=>move(-1));
  const play=button('Pause',()=>{paused=!paused;schedule()});
  button('Suivant',()=>move(1));
  function suspended() {
    return signal.aborted || away || document.hidden || !motion.matches || paused || busy || pressed ||
      card.hidden || entries.length<2 ||
      (matchMedia('(hover:hover)').matches && card.matches(':hover')) ||
      (document.activeElement!==play && !!card.querySelector(':focus-visible'));
  }
  function schedule() {
    clearTimeout(timer);
    play.disabled=!motion.matches;
    const label=play.disabled?'Défilement automatique désactivé':paused?'Reprendre':'Pause';
    play.setAttribute('aria-label',label+' · '+name);
    play.classList.toggle('resume',paused || play.disabled);
    slide.setAttribute('aria-live',paused || play.disabled?'polite':'off');
    if(suspended()) return;
    const delay=Math.max(6500+index*1150,...Array.from(slide.querySelectorAll('span'),text=>
      (text.offsetWidth-text.parentElement.clientWidth)*48+3000));
    timer=setTimeout(()=>{if(!suspended()) show((current+1)%entries.length,1)},delay);
  }
  function move(step) {
    if(entries.length<2) return;
    activate();
    show((current+step+entries.length)%entries.length,step);
  }
  function engage(value) {
    busy=value;
    if(busy) activate();
    schedule();
  }
  const cancel=swipe(slide,{signal,enabled:()=>!card.hidden && entries.length>1,
    drag:dx=>slide.style.translate=dx?dx+'px':'',move,engage});
  card.addEventListener('pointerdown',()=>{pressed=true;clearTimeout(timer)},{signal});
  for(const type of ['pointerup','pointercancel','blur']) window.addEventListener(type,()=>{
    if(pressed) {pressed=false;schedule()}
  },{signal});
  card.addEventListener('focusin',()=>{activate();schedule()},{signal});
  card.addEventListener('focusout',()=>queueMicrotask(()=>{if(!signal.aborted) schedule()}),{signal});
  for(const type of ['pointerenter','pointerleave']) card.addEventListener(type,schedule,{signal});
  document.addEventListener('visibilitychange',()=>{if(document.hidden) pressed=false;schedule()},{signal});
  window.addEventListener('pagehide',()=>{away=true;pressed=false;schedule()},{signal});
  window.addEventListener('pageshow',()=>{away=false;schedule()},{signal});
  signal.addEventListener('abort',()=>clearTimeout(timer),{once:true});

  function clear() {
    slide.querySelectorAll('strong,p,time').forEach(field=>fit.unobserve(field));
    slide.replaceChildren();
    card.style.removeProperty('--gallery-tint');
  }
  function show(i,step=0) {
    current=i;
    const entry=entries[i];
    count.textContent=(current+1)+' / '+entries.length;
    clear();
    const key=version && name+':'+version+':'+i;
    illustrate(slide,card,entry,key,signal);
    describe(slide,entry,name);
    enter(slide,step);
    schedule();
  }
  const identity=e=>e.ref ?? JSON.stringify([e.stamp,e.title,e.subtitle,e.year]);
  function update(rows,data,today) {
    const expired=expiredGroup(data,name);
    const missing=data.galleryStatus && !data.galleryStatus[name];
    const valid=!expired && !missing && Array.isArray(rows);
    const n=valid?data.additions?.counts?.[name]:null;
    const stamp=[today && n!=null?n.toLocaleString('fr-FR')+' auj.':'',
      valid && data.additions?.limitedGroups?.includes(name)?'Aperçu partiel':''].filter(Boolean).join(' · ');
    if(badge.textContent!==stamp) badge.textContent=stamp;
    if((!valid || rows.length<2) && footer.contains(document.activeElement)) content.focus({preventScroll:true});
    if(!valid || !rows.length) {
      cancel();
      clearTimeout(timer);
      clear();
      entries=[];
      count.textContent='';
      notice.hidden=false;
      notice.textContent=expired?'Relevé expiré':valid?'Aucun ajout':'Source indisponible';
      slide.remove();
      footer.remove();
      return;
    }
    notice.hidden=true;
    if(!slide.isConnected) card.append(slide);
    if(rows.length>1 && !footer.isConnected) card.append(footer);
    if(rows.length===1) footer.remove();
    // L’identité reste l’ancre, même si une nouveauté repousse la fiche
    // consultée pendant un geste ou lorsque la rotation est automatique.
    const before=entries[current];
    version=data.versions?.additions;
    entries=rows;
    const i=before?Math.max(0,rows.findIndex(e=>identity(e)===identity(before))):0;
    if(!before || Object.keys({...before,...rows[i]}).some(k=>before[k]!==rows[i][k])) show(i);
    else {
      const label=(i+1)+' / '+rows.length;
      current=i;
      if(count.textContent!==label) {count.textContent=label;schedule()}
    }
  }
  return {card,update,move,engage,schedule};
}

function describe(slide,entry,name) {
  const info=element(slide,'div');
  function label(tag,value) {
    if(!value) return;
    const field=element(info,tag);
    element(field,'span',value);
    fit.observe(field);
  }
  label('strong',entry.title);
  let subtitle=entry.subtitle;
  if(['BD','Comics','Livres','Manga'].includes(name) && subtitle) {
    const [series,volume]=subtitle.split(' · ');
    const prefix=series.split(' (')[0].trim();
    if(entry.title.startsWith(prefix)) subtitle=/\b(?:tome|n°)\s*\d/i.test(entry.title)?'':volume;
  }
  label('p',subtitle);
  label('p',[entry.year,entry.pages?entry.pages+' pages':''].filter(Boolean).join(' · '));
  if(Number.isFinite(entry.stamp)) label('time','Ajout du '+date.format(entry.stamp*1000));
}

function illustrate(slide,card,entry,key,signal) {
  const poster=element(slide,'div');
  poster.className='poster';
  poster.setAttribute('aria-hidden','true');
  const support=element(poster,'div');
  support.className='support';
  if(card.dataset.support==='album') element(support,'div').className='disc';
  const shell=element(support,'div',card.dataset.support==='bluray'?'Blu-ray':'');
  shell.className='shell';
  picture(support,entry,'◇',null,(canvas,image)=>{
    if(signal.aborted || !canvas.isConnected) return;
    const color=artworkColor(image,key);
    if(color) card.style.setProperty('--gallery-tint',color);
    if(card.dataset.support==='manga') mangaSpine(canvas,image);
    else canvas.getContext('2d').drawImage(image,0,0);
    // Garder le support reconnaissable si l’illustration est panoramique.
    const ratio=canvas.width/canvas.height;
    if(card.dataset.support!=='album' && ratio>=.5 && ratio<=.9)
      support.style.setProperty('--ratio',ratio);
  });
}

function mangaSpine(cover,image) {
  const spine=document.createElement('canvas');
  spine.className='manga-spine';
  spine.setAttribute('aria-hidden','true');
  const fold=Math.floor(image.width*.11);
  spine.width=fold;
  spine.height=image.height;
  cover.width=image.width-fold;
  const ctx=spine.getContext('2d');
  ctx.drawImage(image,0,0,fold,image.height,0,0,fold,image.height);
  cover.getContext('2d').drawImage(image,fold,0,cover.width,cover.height,0,0,cover.width,cover.height);
  const shade=ctx.createLinearGradient(0,0,fold,0);
  shade.addColorStop(0,'#0009');
  shade.addColorStop(.7,'#0004');
  shade.addColorStop(.92,'#ffffff30');
  shade.addColorStop(1,'#0005');
  ctx.fillStyle=shade;
  ctx.fillRect(0,0,fold,image.height);
  cover.before(spine);
}
