import {portalClock} from '/portal/cache.js';
export const showReading = true;

export const openLabel = 'Ouvrir Plex';
export const allowEmpty = true;

export function headerView({panel,data}) {
  panel.toggleAttribute('data-single',data.plex?.length===1);
}

export function reading({ d }) {
  return [d.plex?.length,d.plex?.length===1 && d.playback>0?Math.min(100,100*d.plex[0].position/d.playback):undefined];
}

function navigate(event) {
  if(event.altKey || event.ctrlKey || event.metaKey) return;
  const step = {ArrowLeft:-1, ArrowRight:1}[event.key];
  const carousel = event.currentTarget.querySelector('.plex-carousel');
  if(step && carousel) {
    event.preventDefault();
    carousel.move(step);
  }
}

let titleObserver, titleStart, activePanel;
export function onClose() {
  activePanel?.removeEventListener('keydown',navigate);
  activePanel=null;
  titleObserver?.disconnect();
  titleObserver=null;
  titleStart=null;
}
export function onError() {
  if(document.activeElement?.closest('.plex-controls')) {
    activePanel?.querySelector('header button').focus({preventScroll:true});
  }
  onClose();
}

function trackTitle(info,text,element) {
  const box=element(info,'strong');
  const label=element(box,'span',text);
  if(titleStart?.text!==text) titleStart={text,time:performance.now()};
  titleObserver?.disconnect();
  titleObserver=new ResizeObserver(()=>{
    const distance=label.offsetWidth-box.clientWidth;
    label.getAnimations().forEach(animation=>animation.cancel());
    if(distance<=0 || matchMedia('(prefers-reduced-motion: reduce)').matches) return;
    const duration=Math.max(2000,distance*35)+1800;
    const pause=900/duration;
    const animation=label.animate([
      {transform:'translateX(0)',offset:pause},
      {transform:'translateX(-'+distance+'px)',offset:1-pause},
      {transform:'translateX(-'+distance+'px)'}
    ],{duration,iterations:Infinity,direction:'alternate'});
    animation.currentTime=performance.now()-titleStart.time;
  });
  titleObserver.observe(box);
  titleObserver.observe(label);
}

export function detailView(context) {
  const {x,list,line,element,panel,content,ticks} = context;
  const count = x?.length ?? 0;
  panel.removeEventListener('keydown',navigate);
  const focused=document.activeElement?.closest('.plex-controls button');
  if(focused && count<2) panel.querySelector('header button').focus({preventScroll:true});
  if(!count) {
    onClose();
    panel.style.removeProperty('--plex-color');
    if(x==null) line('Données indisponibles');
    else line('Aucune lecture en cours','Les sessions Plex apparaîtront ici.').className='highlight';
    return;
  }
  panel.toggleAttribute('data-single',count===1);
  const previous = content.querySelector('.player');
  const current = previous?.stream;
  const matches=f=>current.streamRef ? f.streamRef===current.streamRef :
    f.title===current.title && f.duration===current.duration && f.year===current.year;
  let index=current ? x.findIndex(matches) : 0;
  if(current && x[previous.index] && matches(x[previous.index])) index=previous.index;
  if(index<0) index=Math.min(previous.index,count-1);
  // Garder la cible des gestes en place pendant les relevés successifs.
  const existing=content.querySelector(count>1?'.plex-carousel':'.plex-single');
  const box=existing || element(list,'div');
  if(count===1) box.className='plex-single';
  const stage=box.querySelector('.plex-stage') || element(box,'div');
  stage.className='plex-stage';
  const backdrop=box.querySelector('.plex-backdrop') || element(box,'div');
  backdrop.className='plex-backdrop';
  const updates=[];
  const dots=[];
  let counter;
  function show(next, direction=0) {
    index=(next+count)%count;
    updates.length=0;
    // Garder le défilement, le titre et la cible des gestes si seule la position change.
    const stream=x[index];
    const stale=Boolean(context.data.stale?.plex);
    let row=stage.querySelector('.player');
    const prior=row?.stream;
    if(prior && row.stale===stale && Object.keys({...prior,...stream})
        .every(key=>key==='position' || prior[key]===stream[key])) {
      row.syncProgress?.(stream,context.sampleAt,updates,context.refreshSeconds);
    } else {
      row=renderPlayer(context,list,stream,updates,direction===0?current:null);
      stage.replaceChildren(row);
      backdrop.classList.toggle('soft',!!stream.music || !stream.art);
      backdrop.replaceChildren(...row.querySelectorAll('canvas.art'));
      row.stale=stale;
    }
    row.stream=x[index];
    row.index=index;
    if(count===1) return;
    row.setAttribute('aria-label','Lecture '+(index+1)+' sur '+count);
    if(counter) counter.textContent=(index+1)+' / '+count;
    dots.forEach((dot,i)=>dot.setAttribute('aria-current',String(i===index)));
    if(direction && matchMedia('(prefers-reduced-motion: no-preference)').matches)
      row.animate([{opacity:.45,transform:'translateX('+Math.sign(direction)*18+'px)'},{opacity:1,transform:'none'}],{duration:180,easing:'ease-out'});
  }
  if(count>1) {
    box.className='plex-carousel';
    box.setAttribute('role','group');
    box.setAttribute('aria-roledescription','carrousel');
    box.setAttribute('aria-label','Lectures Plex');
    stage.setAttribute('aria-live','polite');
    stage.setAttribute('aria-relevant','additions');
    let controls=box.querySelector('.plex-controls');
    if(controls && box.count!==count) {
      controls.remove();
      controls=null;
    }
    box.count=count;
    const rebuild=!controls;
    controls??=element(box,'div');
    controls.className='plex-controls';
    function button(text,label,action) {
      const control=element(controls,'button',text);
      control.setAttribute('aria-label',label);
      control.onclick=action;
      return control;
    }
    box.move=step=>show(index+step,step);
    box.go=i=>show(i,i-index);
    if(rebuild) {
      button('‹','Lecture précédente',()=>box.move(-1));
      if(count>10) counter=element(controls,'span');
      else for(let i=0;i<count;i++) dots.push(button('','Lecture '+(i+1)+' sur '+count,()=>box.go(i)));
      button('›','Lecture suivante',()=>box.move(1));
    } else if(count>10) counter=controls.querySelector('span');
    else dots.push(...Array.from(controls.children).slice(1,-1));
    if(focused && rebuild) {
      const target=focused.matches(':first-child')?controls.firstChild:focused.matches(':last-child')?controls.lastChild:dots[index];
      queueMicrotask(()=>(target||controls.lastChild).focus({preventScroll:true}));
    }
    activePanel=panel;
    panel.addEventListener('keydown',navigate);
    if(!existing) bindGestures(stage,box);
  }
  show(index);
  if(count>1 || updates.length) ticks.push(()=>updates.forEach(update=>update()));
  return Boolean(existing);
}

function bindGestures(stage,box) {
  let start;
  function scrollsTitle(target) {
    const title=target.closest?.('strong');
    return title && title.scrollWidth>title.clientWidth && getComputedStyle(title).overflowX==='auto';
  }
  function cancel() {
    start?.target.removeEventListener('touchend',finish);
    start?.target.removeEventListener('touchcancel',cancel);
    start=null;
  }
  function finish(e) {
    const end=e.changedTouches[0], dx=start.clientX-end.clientX;
    if(Math.abs(dx)>40 && Math.abs(dx)>Math.abs(start.clientY-end.clientY)) box.move(Math.sign(dx));
    cancel();
  }
  stage.ontouchstart=e=>{
    cancel();
    if(e.touches.length!==1 || scrollsTitle(e.target)) return;
    // La cible initiale reçoit la fin du geste même si la fiche a changé.
    start=e.touches[0];
    start.target.addEventListener('touchend',finish);
    start.target.addEventListener('touchcancel',cancel);
  };
  let distance=0, last=-Infinity, moved=false;
  stage.addEventListener('wheel',e=>{
    if(e.ctrlKey || Math.abs(e.deltaX)<=Math.abs(e.deltaY) || scrollsTitle(e.target)) return;
    e.preventDefault();
    if(e.timeStamp-last>160) {distance=0; moved=false}
    last=e.timeStamp;
    distance+=e.deltaX;
    if(!moved && Math.abs(distance)>32) {box.move(Math.sign(distance)); moved=true}
  },{passive:false});
}

function renderPlayer({panel,element,picture,format,data,sampleAt,clock,refreshSeconds},list,f,ticks,previous) {
  const row = element(list,'article');
  row.className = 'player'+(f.music?' music':'');
  // Un changement de position ne nécessite pas de décoder les mêmes visuels.
  const sameArt=previous && previous.cover===f.cover && previous.art===f.art;
  const poster=sameArt && panel.querySelector('.player .cover:not([hidden])');
  const background=sameArt && panel.querySelector('.plex-backdrop .art:not([hidden])');
  if(poster && background) row.append(poster,background);
  else picture(row,f,f.music?'♫':'▶',f.art||f.cover);
  const info = element(row,'div');
  const paused=f.paused || f.buffering || data.stale?.plex;
  const state=element(info,'div');
  state.className='plex-state';
  const meter=element(state,'b');
  meter.setAttribute('aria-hidden','true');
  for(let i=0;i<4;i++) element(meter,'em');
  if(!paused) meter.className='playing';
  state.append(data.stale?.plex?'Relevé ancien':f.paused?'En pause':f.buffering?'Chargement':'En lecture');
  trackTitle(info,f.series || f.trackTitle || f.title || 'Lecture Plex',element);
  const subtitle=f.series?[f.number,f.episode]:[f.artist,f.year];
  element(info,'p',subtitle.filter(Boolean).join(' · '));
  if(f.album) element(info,'p',f.album);
  const specs=element(info,'div');
  specs.className='plex-specs';
  const rate=f.bitrate?(f.bitrate<1000?f.bitrate+' kbit/s':format(f.bitrate/1000)+' Mbps'):'';
  const mode={direct:'Direct Play',stream:'Remux',transcode:'Transcodage'}[f.mode];
  const quality=f.music?(f.audio||f.quality):(f.resolution||f.quality);
  for(const label of [quality?.toLowerCase()==='4k'?'4K':quality,f.range,!f.music&&f.audio,mode,rate])
    if(label) element(specs,'span',label);
  if(!f.music) row.classList.add('cinema');
  if(f.cover && (f.movie || f.episode!=null)) row.classList.add('with-poster');
  info.prepend(specs);
  const cover=row.querySelector('.cover') || row.querySelector('.art');
  if(cover?.hidden) {
    const observer=new MutationObserver(()=>{
      observer.disconnect();
      if(row.isConnected) tint(cover,row.closest('dialog'));
    });
    observer.observe(cover,{attributes:true,attributeFilter:['hidden']});
  } else if(!cover) panel.style.removeProperty('--plex-color');
  if(f.duration) {
    const track=element(info,'aside');
    track.className='plex-progress';
    track.setAttribute('role','progressbar');
    track.setAttribute('aria-label','Progression');
    track.setAttribute('aria-valuemax',f.duration);
    const fill=element(track,'b');
    const times=element(info,'footer');
    const elapsed=element(times,'span');
    const finish=!f.music&&!paused?element(times,'span'):null;
    const left=element(times,'span');
    const tick=()=>{
      const age=Math.max(0,(performance.now()-sampleAt)/1000);
      const budget=Math.min(1800,refreshSeconds ?? 30)+60;
      const delta=paused?0:Math.min(budget,age);
      if(!paused) {
        const late=age>budget;
        meter.classList.toggle('playing',!late);
        state.lastChild.nodeValue=late?'Relevé ancien':'En lecture';
        if(finish) finish.hidden=late;
      }
      const position=Math.min(f.duration,f.position+Math.floor(delta));
      fill.style.width=100*position/f.duration+'%';
      track.setAttribute('aria-valuenow',position);
      elapsed.textContent=clock(position);
      left.textContent='−'+clock(f.duration-position);
      if(finish && !finish.hidden) finish.textContent='Fin à '+new Date(portalClock.now()+(f.duration-position)*1000).toLocaleTimeString('fr-FR',{timeZone:(document.documentElement.dataset.zone||'Europe/Paris'),hour:'2-digit',minute:'2-digit'});
    };
    row.syncProgress=(stream,at,updates,seconds=refreshSeconds)=>{
      refreshSeconds=seconds;
      f=stream;
      sampleAt=at;
      tick();
      if(!paused) updates.push(tick);
    };
    row.syncProgress(f,sampleAt,ticks);
  }
  info.append(state);
  return row;
}

// Regrouper les teintes saturées sur une miniature, sans conserver l’image.
function tint(cover,panel) {
  const canvas=document.createElement('canvas');
  canvas.width=canvas.height=12;
  const ctx=canvas.getContext('2d');
  ctx.drawImage(cover,0,0,12,12);
  const pixels=ctx.getImageData(0,0,12,12).data;
  const bins=new Map();
  for(let i=0;i<pixels.length;i+=4) {
    const [r,g,b]=pixels.subarray(i,i+3);
    const chroma=Math.max(r,g,b)-Math.min(r,g,b);
    if(chroma<24) continue;
    const key=(r>>6)*16+(g>>6)*4+(b>>6);
    const bin=bins.get(key)||[0,0,0,0];
    bin[0]+=chroma; bin[1]+=r*chroma; bin[2]+=g*chroma; bin[3]+=b*chroma;
    bins.set(key,bin);
  }
  const best=[...bins.values()].sort((a,b)=>b[0]-a[0])[0];
  if(!best) return panel.style.removeProperty('--plex-color');
  const rgb=best.slice(1).map(v=>Math.round(95+v/best[0]*.63));
  panel.style.setProperty('--plex-color','rgb('+rgb.join(' ')+')');
}

export const center=true;
export const related=['playback'];
export const mergeItems=true;
export const idleAtZero=true;
export const useDial=d=>Boolean(d?.plex?.length);

export const validateItem=item=>typeof item.title==='string';
