import {content,panel,fit,motion,element,picture} from '/portal/ui.js';
import {importShared} from '/portal/cache.js';

const [{prepareColor,jacket,jacketStyles,printCover},{swipe}]=await Promise.all([
  importShared('/portal/artwork.js'),importShared('/portal/swipe.js')
]);
jacketStyles('additions');

const compact=matchMedia('(max-width:700px), (max-width:1024px) and (max-height:600px)');
const hover=matchMedia('(hover:hover)');

function enter(node,step) {
  if(!step || !motion.matches) return;
  node.animate([{opacity:.55,transform:'translateX('+Math.sign(step)*18+'px)'},{opacity:1,transform:'none'}],
    {duration:190,easing:'ease-out'});
}

export function createGallery({view,names,first,supports,describe}) {
  const controller=new AbortController();
  const {signal}=controller;
  content.replaceChildren();
  fit.disconnect();
  const root=element(content,'div');
  root.className='galleries';
  const picker=names.length>1 ? element(root,'div') : null;
  let active=names.indexOf(first),cancelPicker;
  const cards=names.map((name,i)=>createCard(root,name,supports[name],i,signal,describe,()=>{
    if(!picker || !compact.matches) active=i;
  }));
  function select(index,focus=false,step=0) {
    cancelPicker?.();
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
    cancelPicker=swipe(picker,{signal,enabled:()=>!picker.hidden,
      drag:dx=>cards[active].card.style.translate=dx?dx+'px':'',
      move:step=>select(active+step,false,step),
      engage:value=>cards[active].engage(value)
    });
    compact.addEventListener('change',()=>select(active),{signal});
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
    view,abort:()=>controller.abort(),mounted:()=>root.isConnected,
    positions() {
      const saved=new Map();
      cards.forEach((card,i)=>{
        const state=card.position();
        if(state) saved.set(names[i],{...state,active:i===active});
      });
      return saved;
    },
    update(group,saved) {
      cards.forEach((card,i)=>card.update(group(names[i]),saved?.get(names[i])));
    }
  };
}

function createCard(parent,name,support,index,signal,describe,activate) {
  const card=element(parent,'article');
  card.id='gallery-'+support;
  card.dataset.support=support;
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
  let entries=[],current=0,version,paused=false,busy=false,pressed=false,away=false,timer,drawCover;
  button('Précédent',()=>move(-1));
  const play=button('Pause',()=>{paused=!paused;schedule()});
  button('Suivant',()=>move(1));
  function suspended() {
    return signal.aborted || away || document.hidden || !motion.matches || paused || busy || pressed ||
      card.hidden || entries.length<2 ||
      (hover.matches && card.matches(':hover')) ||
      (document.activeElement!==play && !!card.querySelector(':focus-visible'));
  }
  function schedule() {
    clearTimeout(timer);
    // Les onglets masqués gardent leur place et leur légende. Ne décoder
    // leur couverture qu'à la première présentation, même sans rotation.
    if(drawCover && !card.hidden && !signal.aborted) {
      const draw=drawCover;
      drawCover=null;
      draw();
    }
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
  // Sur écran tactile, les changements de carte peuvent déplacer la cible
  // du pointeur sans qu’un survol ait suspendu la rotation.
  for(const type of ['pointerenter','pointerleave']) card.addEventListener(type,()=>{
    if(hover.matches) schedule();
  },{signal});
  hover.addEventListener('change',schedule,{signal});
  document.addEventListener('visibilitychange',()=>{if(document.hidden) pressed=false;schedule()},{signal});
  window.addEventListener('pagehide',()=>{away=true;pressed=false;schedule()},{signal});
  window.addEventListener('pageshow',()=>{away=false;schedule()},{signal});
  signal.addEventListener('abort',()=>clearTimeout(timer),{once:true});

  function clear() {
    drawCover=null;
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
    const frame=jacket(slide,support);
    drawCover=()=>illustrate(frame,card,entry,key,signal);
    caption(slide,describe(entry,name));
    enter(slide,step);
    schedule();
  }
  const identity=e=>e.ref ?? JSON.stringify([e.stamp,e.title,e.subtitle,e.year]);
  let authorized=false;
  function position() {
    const ref=entries[current]?.ref;
    if(authorized && typeof ref==='string' && /^[a-f0-9]{20}$/.test(ref)) return {ref,paused};
  }
  function update({rows,stamp,expired,version:revision,authorized:trusted},saved) {
    authorized=trusted;
    if(badge.textContent!==stamp) badge.textContent=stamp;
    if((!rows || rows.length<2) && footer.contains(document.activeElement)) content.focus({preventScroll:true});
    if(!rows?.length) {
      cancel();
      clearTimeout(timer);
      clear();
      entries=[];
      paused=false;
      count.textContent='';
      notice.hidden=false;
      notice.textContent=expired?'Relevé expiré':rows?'Aucun ajout':'Source indisponible';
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
    version=revision;
    entries=rows;
    if(saved) paused=saved.paused;
    const key=saved?.ref ?? (before && identity(before));
    const i=key?Math.max(0,rows.findIndex(e=>identity(e)===key)):0;
    if(!before || Object.keys({...before,...rows[i]}).some(k=>before[k]!==rows[i][k])) show(i);
    else {
      const label=(i+1)+' / '+rows.length;
      current=i;
      if(count.textContent!==label) {count.textContent=label;schedule()}
    }
  }
  return {card,update,move,engage,schedule,position};
}

function caption(slide,{title,subtitle,kind,time}) {
  const info=element(slide,'div');
  function label(tag,value,style) {
    if(!value) return;
    const field=element(info,tag);
    if(style) field.className=style;
    element(field,'span',value);
    fit.observe(field);
  }
  label('strong',title);
  label('p',subtitle);
  label('p',kind,'kind');
  label('time',time);
}

function illustrate(frame,card,entry,key,signal) {
  picture(frame,entry,'◇',(canvas,image)=>{
    if(signal.aborted || !canvas.isConnected) return;
    const color=prepareColor(image,key);
    if(card.dataset.support==='manga') mangaSpine(canvas,image);
    else printCover(canvas,image);
    function tint() {
      if(signal.aborted || !canvas.isConnected) return;
      const value=color();
      if(value) card.style.setProperty('--gallery-tint',value);
    }
    // La jaquette est visible dès le décodage. Seule sa teinte attend
    // l'arrivée du dialogue. Une fermeture annule la vue et sa lecture.
    if(panel.classList.contains('moving'))
      panel.addEventListener('portal:opened',tint,{once:true,signal});
    else tint();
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
  const ratio=cover.width/cover.height;
  if(ratio>=.5 && ratio<=.9) cover.parentElement.style.setProperty('--ratio',ratio);
  const shade=ctx.createLinearGradient(0,0,fold,0);
  shade.addColorStop(0,'#0009');
  shade.addColorStop(.7,'#0004');
  shade.addColorStop(.92,'#ffffff30');
  shade.addColorStop(1,'#0005');
  ctx.fillStyle=shade;
  ctx.fillRect(0,0,fold,image.height);
  cover.before(spine);
}
