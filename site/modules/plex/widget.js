import {samplePlayers} from '/portal/preferences.js';
import {portalClock,importShared,readSheet} from '/portal/cache.js';
import {fit,motion,paint} from '/portal/ui.js';
const {artworkColor,jacket,printCover}=await importShared('/portal/artwork.js');
export const showReading = true;

export const openLabel = 'Ouvrir Plex';
export const allowEmpty = true;

// Le fragment seul n’autorise rien. La simulation gérée, le catalogue factice
// et les trois images de référence doivent tous être vérifiés.
const examples=[
  {group:'Films',hash:'a61d0b5d1bf26b8d3eca99975c7140de2ec8dd63ec5ae88901da26ac347d1421',
   title:'Horizon',movie:true,year:2026,resolution:'1080p',audio:'AAC',bitrate:6500,
   duration:6820,position:2538,device:'Apple TV'},
  {group:'Séries',hash:'c9cff6f8e9f6dcc3db68c226bc80908399003f4f6881f22f340d308a949cb66c',
   title:'Horizon',series:'Horizon',number:'S01 E01',episode:'La traversée',resolution:'4K',audio:'EAC3',bitrate:12800,
   duration:3140,position:1751,device:'Téléviseur'},
  {group:'Albums',hash:'cbca8e877e554426f719c7d8233418815fe5477affb4209a03bdc376f57b4c6b',
   title:'Fréquence',trackTitle:'Fréquence',music:true,artist:'Aurore du Nord',album:'Horizon',audio:'FLAC',bitrate:932,
   duration:249,position:76,device:'iPhone'}
];

async function sampleStreams(version) {
  const {items}=await readSheet('additions',version,'nouveautes');
  return Promise.all(examples.map(async({group,hash,device,...entry})=>{
    const cover=items[group]?.[0]?.cover;
    if(typeof cover!=='string' || cover.length>100000) throw Error('Aperçu absent');
    const bytes=Uint8Array.from(atob(cover),c=>c.charCodeAt(0));
    const digest=await crypto.subtle.digest('SHA-256',bytes);
    if(Array.from(new Uint8Array(digest),n=>n.toString(16).padStart(2,'0')).join('')!==hash)
      throw Error('Illustration inattendue');
    return {...entry,cover,art:cover,playing:true,mode:'direct',demoDevice:device};
  }));
}

let preview,observedSession;
function displayed({x,data,signal,detail,panel}) {
  if(!samplePlayers || !signal || signal.aborted) return x;
  const refresh=()=>{
    if(!signal.aborted && panel.open && panel.dataset.module==='plex') detail('plex');
  };
  if(observedSession!==signal) {
    observedSession=signal;
    window.addEventListener('hashchange',refresh,{signal});
  }
  const version=data.versions?.additions;
  if(location.hash!=='#plex' || !version || !x?.length || data.stale?.plex!=null ||
      !x.every(entry=>entry.title==='Session Plex') ||
      examples.some(({group})=>!data.galleryStatus?.[group]?.at || data.galleryStatus[group].expired)) {
    preview=null;
    return x;
  }
  const scope=data.catalogScopes?.additions;
  // Réessayer une lecture interrompue au prochain relevé visible, même
  // si sa révision est identique. Un rendu du même index ne relance rien.
  const retry=preview?.failed && preview.index!==data && !document.hidden;
  if(preview?.signal!==signal || preview.version!==version || preview.scope!==scope || retry) {
    // Une révision change aussi lorsque seuls les horodatages des ajouts
    // changent. Les trois exemples déjà vérifiés restent alors à leur place.
    const reuse=preview?.signal===signal && preview.scope===scope ? preview : null;
    const request=preview={version,scope,signal,streams:reuse?.streams,start:reuse?.start};
    sampleStreams(version).then(streams=>{
      if(preview!==request || signal.aborted || location.hash!=='#plex') return;
      request.streams=streams;
      request.start??=performance.now();
      refresh();
    },()=>{
      if(preview!==request) return;
      request.failed=true;
      request.streams=null;
      refresh();
    });
  }
  preview.index=data;
  if(!preview.streams) return x;
  const seconds=Math.max(0,Math.floor((performance.now()-preview.start)/1000));
  return preview.streams.map(item=>({...item,position:(item.position+seconds)%item.duration}));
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
  activePanel?.style.removeProperty('--plex-color');
  activePanel?.querySelector(':scope > .plex-backdrop')?.remove();
  activePanel?.querySelectorAll('.player .plex-meta').forEach(node=>fit.unobserve(node));
  preview=null;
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
    if(distance<=0 || !motion.matches) return;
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
  const {list,line,element,panel,content,ticks} = context;
  const x=displayed(context);
  if(x!==context.x) context.sampleAt=performance.now();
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
  activePanel=panel;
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
  const backdrop=panel.querySelector(':scope > .plex-backdrop') || element(panel,'div');
  backdrop.classList.add('plex-backdrop');
  backdrop.setAttribute('aria-hidden','true');
  const updates=[];
  const dots=[];
  let counter;
  function show(next, direction=0) {
    index=(next+count)%count;
    updates.length=0;
    // Garder le défilement, le titre et la cible des gestes si seule la position change.
    const stream=x[index];
    // Un changement de droits ou de catalogue prime sur le fondu.
    for(const layer of [...backdrop.children])
      if(!x.some(item=>(item.art || item.cover)===layer.source)) layer.remove();
    const stale=Boolean(context.data.stale?.plex);
    let row=stage.querySelector('.player');
    const prior=row?.stream;
    if(prior && row.index===index && row.stale===stale && Object.keys({...prior,...stream})
        .every(key=>key==='position' || prior[key]===stream[key])) {
      row.syncProgress?.(stream,context.sampleAt,updates,context.refreshSeconds);
    } else {
      row=renderPlayer(context,list,stream,updates,direction===0?current:null,index);
      stage.replaceChildren(row);
      backdrop.classList.toggle('sample',!!stream.demoDevice);
      showBackground(context,backdrop,row,stream,index);
      row.stale=stale;
    }
    row.stream=x[index];
    row.index=index;
    if(count===1) return;
    row.setAttribute('aria-label','Lecture '+(index+1)+' sur '+count);
    if(counter) counter.textContent=(index+1)+' / '+count;
    dots.forEach((dot,i)=>dot.setAttribute('aria-current',String(i===index)));
    if(direction && motion.matches)
      row.animate([{opacity:.42},{opacity:1}],{duration:180,easing:'ease-out'});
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
    panel.addEventListener('keydown',navigate);
    if(!existing) bindGestures(stage,box);
  }
  show(index);
  if(count>1 || updates.length) ticks.push(()=>updates.forEach(update=>update()));
  return Boolean(existing);
}

// La fiche est demandée dès le clic. Sur un appareil lent, monter la
// jaquette et le fond après le trajet du cadre, comme dans les galeries.
detailView.deferLayout=true;

function bindGestures(stage,box) {
  let start;
  function scrollsTitle(target) {
    const title=target.closest?.('strong,.plex-meta');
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

function tint(panel,image,data,f,index) {
  const version=f.demoDevice?data.versions?.additions:data.versions?.plex;
  const color=artworkColor(image,version && 'plex:'+version+':'+index);
  if(color) panel.style.setProperty('--plex-color',color);
}

async function showBackground({panel,data,signal},backdrop,row,f,index) {
  const source=f.art || f.cover;
  if(!source) return backdrop.replaceChildren();
  if(backdrop.lastElementChild?.source===source) return;
  // Décoder hors du dialogue. Le fond précédent reste opaque jusque sous
  // le dernier pixel du fondu. Un clic plus récent détache la ligne en attente.
  const canvas=document.createElement('canvas');
  canvas.hidden=true;
  await paint(canvas,source);
  if(signal?.aborted || !row.isConnected || !backdrop.isConnected) return;
  if(canvas.hidden) return backdrop.replaceChildren();
  // Même si deux pochettes arrivent presque ensemble, ne pas forcer
  // l'opacité du fond en cours de transition en retirant son support.
  if(motion.matches && backdrop.querySelector('.previous')) {
    await Promise.allSettled(backdrop.lastElementChild.getAnimations().map(a=>a.finished));
    if(signal?.aborted || !row.isConnected || !backdrop.isConnected) return;
  }
  canvas.source=source;
  canvas.className='art';
  canvas.classList.toggle('soft',!!f.music || !f.art);
  if(!f.cover) tint(panel,canvas,data,f,index);
  const previous=backdrop.lastElementChild;
  if(!previous || !motion.matches) return backdrop.replaceChildren(canvas);
  previous.classList.replace('art','previous');
  backdrop.replaceChildren(previous,canvas);
  await Promise.allSettled(canvas.getAnimations().map(a=>a.finished));
  previous.remove();
}

function renderPlayer({panel,element,picture,format,data,sampleAt,clock,refreshSeconds,signal},list,f,ticks,previous,index) {
  panel.querySelectorAll('.player .plex-meta').forEach(node=>fit.unobserve(node));
  const row = element(list,'article');
  row.className = 'player'+(f.music?' music':'');
  // Réutiliser la coque entière si seul le relevé change. Une nouvelle
  // image ne doit jamais repeindre la lecture ou la fenêtre suivante.
  const kind=entry=>entry.music?'album':entry.series || entry.episode!=null?'box':'bluray';
  const sameArt=previous && previous.cover===f.cover && previous.art===f.art && kind(previous)===kind(f);
  const poster=sameArt && panel.querySelector('.player .poster:has(.cover:not([hidden]))');
  if(poster) row.append(poster);
  else {
    if(!sameArt) panel.style.removeProperty('--plex-color');
    if(f.cover) {
      picture(jacket(row,kind(f)),f,f.music?'♫':'▶',(canvas,image)=>{
        if(signal?.aborted || !row.isConnected || !canvas.isConnected) return;
        printCover(canvas,image);
        tint(panel,image,data,f,index);
      });
    }
  }
  const info = element(row,'div');
  info.className='plex-info';
  const paused=f.playing!==true || f.paused || f.buffering || data.stale?.plex;
  const state=element(info,'div');
  state.className='plex-state';
  const meter=element(state,'b');
  meter.setAttribute('aria-hidden','true');
  for(let i=0;i<4;i++) element(meter,'em');
  if(!paused) meter.className='playing';
  const activity=f.paused?'En pause':f.buffering?'Chargement':f.playing===true?'En lecture':'État inconnu';
  state.append(activity);
  trackTitle(info,f.title==='Session Plex' ? 'Session Plex '+(index+1) : f.series || f.trackTitle || f.title || 'Lecture Plex',element);
  const subtitle=f.series?[f.number,f.episode]:[f.artist,f.year];
  for(const text of [subtitle.filter(Boolean).join(' · '), f.album]) {
    if(!text) continue;
    const field=element(info,'p');
    field.className='plex-meta';
    element(field,'span',text);
    fit.observe(field);
  }
  const specs=element(info,'div');
  specs.className='plex-specs';
  const rate=f.bitrate?(f.bitrate<1000?f.bitrate+' kbit/s':format(f.bitrate/1000)+' Mbps'):'';
  const mode={direct:'Direct Play',stream:'Remux',transcode:'Transcodage'}[f.mode];
  const quality=f.music?(f.audio||f.quality):(f.resolution||f.quality);
  for(const label of [quality?.toLowerCase()==='4k'?'4K':quality,f.range,!f.music&&f.audio,mode,rate])
    if(label) element(specs,'span',label);
  if(f.demoDevice && samplePlayers && location.hash==='#plex') {
    element(info,'p','Démo · '+f.demoDevice).className='plex-device';
  }
  info.prepend(specs);
  // La validité du relevé ne dépend ni d’une durée ni d’une miniature.
  let progress;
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
    progress=(delta,late)=>{
      if(finish) finish.hidden=late;
      const position=Math.min(f.duration,(f.position??0)+Math.floor(delta));
      fill.style.width=100*position/f.duration+'%';
      track.setAttribute('aria-valuenow',position);
      elapsed.textContent=clock(position);
      left.textContent='−'+clock(f.duration-position);
      if(finish && !finish.hidden) finish.textContent='Fin à '+new Date(portalClock.now()+(f.duration-position)*1000).toLocaleTimeString('fr-FR',{timeZone:(document.documentElement.dataset.zone||'Europe/Paris'),hour:'2-digit',minute:'2-digit'});
    };
  }
  const tick=()=>{
    const age=Math.max(0,(performance.now()-sampleAt)/1000);
    const budget=Math.min(1800,refreshSeconds ?? 30)+60;
    const late=Boolean(data.stale?.plex) || age>budget;
    meter.classList.toggle('playing',!paused && !late);
    const label=late?'Relevé ancien':activity;
    if(state.lastChild.nodeValue!==label) state.lastChild.nodeValue=label;
    progress?.(paused?0:Math.min(budget,age),late);
  };
  row.syncProgress=(stream,at,updates,seconds=refreshSeconds)=>{
    refreshSeconds=seconds;
    f=stream;
    sampleAt=at;
    tick();
    if(!data.stale?.plex) updates.push(tick);
  };
  row.syncProgress(f,sampleAt,ticks);
  info.insertBefore(state,info.querySelector('.plex-device'));
  return row;
}

export const center=true;
export const related=['playback'];
export const mergeItems=true;
export const useDial=d=>Boolean(d?.plex?.length);

export const validateItem=item=>typeof item.title==='string';
