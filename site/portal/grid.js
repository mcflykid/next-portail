import {repartirTelephone} from './verticale.js';
import {widgets} from './modules.js';
import {construire,remplacer} from './grille.js';
import {cellOutline} from './backdrop.js';
import {nav,motion,panel} from './ui.js';
import {links, services} from './catalog.js';

// Les cibles et le tracé du contour restent fixes sous le pointeur.
function trackPointer(blocked) {
  const fine=matchMedia('(hover:hover) and (pointer:fine) and (prefers-reduced-motion:no-preference) and (forced-colors:none)');
  // La lumière traverse le trait de la tuile. Le dégradé tourne dans le
  // repère de son SVG et reprend sa couleur sans dessiner de forme en plus.
  const glint=document.createElementNS('http://www.w3.org/2000/svg','radialGradient');
  glint.id='grid-reflection';
  glint.classList.add('grid-glint');
  glint.setAttribute('gradientUnits','userSpaceOnUse');
  glint.setAttribute('cx','52');
  glint.setAttribute('cy','0');
  glint.setAttribute('r','52');
  glint.innerHTML='<stop stop-color="color-mix(in srgb,currentColor 24%,white)"/>'+
    '<stop offset=".24" stop-color="color-mix(in srgb,currentColor 37%,white)"/>'+
    '<stop offset=".52" stop-color="color-mix(in srgb,currentColor 67%,white)"/>'+
    '<stop offset=".78" stop-color="color-mix(in srgb,currentColor 92%,white)"/>'+
    '<stop offset="1" stop-color="currentColor"/>';
  let lit=new Set(),pending,rotation,target,x,y;
  // Animer la source du reflet, sans dépendre de l'animation SVG d'un
  // dégradé déplacé entre deux icônes. Aucune mesure de grille par image.
  function rotate(time) {
    if(!glint.isConnected || document.hidden || !motion.matches) return clear();
    const angle=(time%2800)*(2*Math.PI/2800);
    glint.setAttribute('cx',(52*Math.cos(angle)).toFixed(3));
    glint.setAttribute('cy',(52*Math.sin(angle)).toFixed(3));
    rotation=requestAnimationFrame(rotate);
  }
  function clear() {
    if(pending) cancelAnimationFrame(pending);
    if(rotation) cancelAnimationFrame(rotation);
    pending=rotation=0;
    glint.remove();
    for(const node of lit) node.style.removeProperty('--proximity');
    lit.clear();
  }
  function paint(time) {
    pending=0;
    if(document.hidden || blocked() || !motion.matches || !nav.contains(target)) return clear();
    const border=target.querySelector('.orbit svg');
    if(!border) return clear();
    if(glint.parentNode!==border) border.append(glint);
    if(!rotation) rotate(time);
    const next=new Map();
    for(const node of nav.querySelectorAll('div:not([hidden]) > :is(a,button)[data-key]:not([hidden])')) {
      const r=node.getBoundingClientRect();
      if(!r.width) continue;
      const d=Math.hypot(x-r.x-r.width/2,y-r.y-r.height/2)/r.width;
      if(d<1.6) {
        const influence=.32*(1-(d/1.6)**2)**2;
        next.set(node,(influence+(node===target ? .68 : 0)).toFixed(2));
      }
    }
    for(const node of lit) if(!next.has(node)) node.style.removeProperty('--proximity');
    for(const [node,value] of next) node.style.setProperty('--proximity',value);
    lit=new Set(next.keys());
  }
  nav.addEventListener('pointermove',event=>{
    if(event.pointerType!=='mouse' || !fine.matches || !motion.matches) return;
    target=event.target.closest('[data-key]');
    if(!target) return clear();
    x=event.clientX;
    y=event.clientY;
    if(!pending) pending=requestAnimationFrame(paint);
  },{passive:true});
  nav.addEventListener('pointerleave',clear);
  nav.addEventListener('pointercancel',clear);
  document.addEventListener('focusin',event=>{
    if(!nav.contains(event.target)) return clear();
    if(!event.target.matches(':focus-visible')) return;
    clear();
    // WebKit peut rétablir :focus-visible après une fermeture au toucher.
    if(document.body.classList.contains('pointer-open')) return;
    if(blocked() || !motion.matches || matchMedia('(forced-colors:active)').matches) return;
    const border=event.target.querySelector('.orbit svg');
    if(!border) return;
    border.append(glint);
    rotation=requestAnimationFrame(rotate);
  });
  fine.addEventListener('change',clear);
  document.addEventListener('visibilitychange',clear);
  window.addEventListener('blur',clear);
  return clear;
}

export function initGrid(dials) {
  function frame(item) {
    const bubble=item.firstElementChild;
    const orbit=document.createElement('span');
    orbit.className='orbit';
    orbit.innerHTML='<svg viewBox="-52 -58 104 116" stroke="currentColor" stroke-width="2.55" aria-hidden="true">'+
      '<path class="orbit-edge" fill="#000" d="'+cellOutline+'"/></svg>';
    bubble.append(orbit,item.querySelector('.caption'));
  }
  for(const item of [...dials,...links]) frame(item);
  let centerId, shortcut, dial, center;
  const viewport=nav.parentElement;
  const portrait = matchMedia('(max-width: 600px) and (orientation: portrait)');
  const short = matchMedia('(max-height: 530px) and (orientation: landscape)');
  const pager=document.querySelector('#pages');
  const signature=document.querySelector('#signature');
  const nativePan=()=>window.visualViewport?.scale>1;
  const inactive=()=>panel.open || document.querySelector('#actions:not([hidden])');
  const clearLight=trackPointer(()=>nativePan() || inactive());
  const label=pager.querySelector('span');
  const [back,next]=pager.querySelectorAll('button');
  const storageKey='portail.page';
  let pages=[],page=0,saved;
  // La grille a priorité. Si la signature complète ne tient pas dans le
  // coin libre, cadrer seulement l’abeille, sans redimensionner les cartes.
  function fitSignature(rows) {
    const logo=signature.getBoundingClientRect();
    const scale=logo.height/206;
    let right=pager.hidden?innerWidth:pager.getBoundingClientRect().left;
    let covered=false;
    for(const row of rows) {
      const cell=row.firstElementChild.querySelector('.orbit').getBoundingClientRect();
      if(cell.top>=logo.bottom+2) break;
      if(cell.bottom<=logo.top) continue;
      // La pointe sous l’abeille descend plus bas que la branche du nom.
      if(cell.top<logo.top+158*scale+2) right=Math.min(right,cell.left);
      else if(cell.left<logo.left+148*scale+2) covered=true;
    }
    const space=right-logo.left-2;
    const width=space>=464*scale?464:216;
    if(signature.viewBox.baseVal.width!==width) signature.viewBox.baseVal.width=width;
    signature.toggleAttribute('data-symbol',width===216);
    signature.toggleAttribute('data-covered',covered || space<216*scale);
  }
  // Les six voisins sont à la même distance. Une seule échelle pour toutes
  // les rangées, y compris les pages qui comptent moins de 31 tuiles.
  let pending;
  function geometry() {
    pending=0;
    const row=pages[page]?.rows[0];
    if(!row) return;
    // Le pas s’applique aux centres de la trame d’origine avant la projection.
    for(const slot of nav.querySelectorAll('[data-position]'))slot.style.removeProperty('translate');
    const box=row.firstElementChild.getBoundingClientRect();
    const pitch=row.getBoundingClientRect().height;
    if(!box.width || !pitch) return;
    fitSignature(pages[page].rows);
    window.dispatchEvent(new CustomEvent('portal-geometry',{detail:{
      x:box.left+box.width/2,y:box.top+box.height/2,step:box.width,pitch
    }}));
  }
  function alignPlate() {
    if(!pending) pending=requestAnimationFrame(geometry);
  }
  function resize() {
    clearLight();
    const group=pages[page];
    if(!group) return;
    const {columns,rows}=group;
    const height=viewport.clientHeight-(pager.hidden ? 0 : 2*(pager.offsetHeight+6));
    const maxWidth=(viewport.clientWidth-8)/columns;
    const margin=innerWidth>=700 && height>=650 ? Math.round(height*.072) : 8;
    const maxHeight=(height-margin)/((rows.length-1)*Math.sqrt(3)/2+2/Math.sqrt(3));
    const cap=columns<=3 && rows.length<=3 ? 208 : 154;
    // Réserver un défilement uniquement aux fenêtres exceptionnellement basses.
    const step=Math.min(cap,maxWidth,Math.max(44,maxHeight));
    nav.style.setProperty('--columns',columns);
    nav.style.setProperty('--step',step+'px');
    nav.style.setProperty('--pitch',(step*Math.sqrt(3)/2)+'px');
    // Seuls les raccourcis trop longs pour deux lignes doivent réserver
    // de la place aux points de suspension dans le bas de l’alvéole.
    const titles=nav.querySelectorAll('div:not([hidden]) .monogram ~ .caption');
    for(const title of titles) title.classList.remove('extended');
    const long=Array.from(titles).filter(t=>t.scrollHeight>t.clientHeight+1);
    for(const title of long) title.classList.add('extended');
    alignPlate();
  }
  try {saved=localStorage.getItem(storageKey)} catch {}
  function showPage(index,manual=false) {
    if(!pages[index]) return;
    const direction=Math.sign(index-page);
    const moveFocus=nav.contains(document.activeElement);
    page=index;
    saved=pages[page].key;
    for (const [i,group] of pages.entries()) {
      for (const row of group.rows) row.hidden=i!==page;
    }
    pager.hidden=pages.length<2;
    label.textContent=pages[page].name;
    label.nextElementSibling.textContent=(page+1)+'/'+pages.length;
    back.disabled=page===0;
    next.disabled=page===pages.length-1;
    nav.setAttribute('aria-label',pages.length>1?pages[page].name:'Applications');
    resize();
    if(!manual) return;
    try {localStorage.setItem(storageKey,saved)} catch {}
    viewport.scrollTo(0,0);
    if(motion.matches && direction) nav.animate([
      {opacity:.45},{opacity:1}
    ],{duration:180,easing:'ease-out'});
    dials.forEach(align);
    if(moveFocus) nav.querySelector('div:not([hidden]) > :is(button,a)')?.focus({preventScroll:true});
  }
  function reveal(node) {
    const index=pages.findIndex(group=>group.rows.includes(node.parentElement));
    if(index>=0 && index!==page) showPage(index,true);
  }
  back.onclick=()=>showPage(page-1,true);
  next.onclick=()=>showPage(page+1,true);
  function arrange() {
    const focused=nav.contains(document.activeElement)?document.activeElement:null;
    const id=services.find(m=>widgets.get(m.id)?.center)?.id;
    if(id!==centerId) {
      centerId=id;
      shortcut=links[services.findIndex(m=>m.id===id)];
      dial=dials.find(b=>b.dataset.key===id);
      center=shortcut || dial;
    }
    pages=construire(links,dials,center);
    for(const group of pages) {
      if(portrait.matches) {
        group.rows=repartirTelephone(group.rows);
        group.columns=5;
      } else group.columns=7;
      group.rows=group.rows.map(nodes=>{
        const row=document.createElement('div');
        row.append(...nodes);
        return row;
      });
    }
    nav.replaceChildren(...pages.flatMap(group=>group.rows));
    const keep=focused || (panel.open && nav.querySelector('[data-key="'+panel.dataset.module+'"]'));
    const preferred=pages.findIndex(group=>keep?group.rows.includes(keep.parentElement):group.key===saved);
    showPage(Math.max(0,preferred));
    if(focused) {
      const target=focused.isConnected?focused:dials.find(b=>b.dataset.key===focused.dataset.key);
      if(target?.isConnected && !panel.open) target.focus({preventScroll:true});
    }
  }
  portrait.onchange = short.onchange = arrange;
  new ResizeObserver(resize).observe(viewport);
  viewport.addEventListener('scroll',alignPlate,{passive:true});
  window.addEventListener('resize',resize);
  arrange();

  // Normaliser le dessin de chaque pictogramme sans l’étirer.
  function align(button) {
    const svg=button.querySelector('.dial svg');
    if(!svg?.isConnected || widgets.get(button.dataset.key)?.dynamicSymbol) return;
    const {x,y,width,height}=svg.getBBox();
    if(!width || !height) return;
    const stroke=Math.max(0,...Array.from(svg.children,node=>
      Number(node.getAttribute('stroke-width') ?? svg.getAttribute('stroke-width'))));
    const side=(Math.max(width,height)+stroke)*64/45;
    svg.setAttribute('viewBox',[x+(width-side)/2,y+(height-side)/2,side,side].join(' '));
  }
  dials.forEach(align);

  // Après un pincement, laisser le navigateur parcourir la page agrandie.
  const syncPan=()=>{
    if(nativePan()) clearLight();
    nav.toggleAttribute('data-native-pan',nativePan());
  };
  window.visualViewport?.addEventListener('resize',syncPan);
  syncPan();
  let wheelTime=-Infinity,wheelX=0,turned=false;
  window.addEventListener('wheel',event=>{
    if(event.ctrlKey || event.metaKey || inactive() || pages.length<2 || nativePan()) return;
    if(!event.shiftKey && Math.abs(event.deltaX)<=Math.abs(event.deltaY)) return;
    event.preventDefault();
    if(event.timeStamp-wheelTime>180) {wheelX=0;turned=false}
    wheelTime=event.timeStamp;
    wheelX+=(event.deltaX || event.deltaY)*(event.deltaMode===1?16:1);
    if(!turned && Math.abs(wheelX)>42) {
      turned=true;
      showPage(page+Math.sign(wheelX),true);
    }
  },{passive:false});
  let swipe;
  viewport.addEventListener('touchstart',event=>{
    swipe=event.touches.length===1 && pages.length>1 && !nativePan()?event.touches[0]:null;
  },{passive:true});
  viewport.addEventListener('touchcancel',()=>{swipe=null});
  viewport.addEventListener('touchend',event=>{
    const start=swipe;
    swipe=null;
    if(!start || event.touches.length || event.changedTouches.length!==1 || inactive() || nativePan()) return;
    const end=event.changedTouches[0];
    const dx=start.clientX-end.clientX, dy=start.clientY-end.clientY;
    if(Math.abs(dx)>44 && Math.abs(dx)>Math.abs(dy)*1.3) {
      if(event.cancelable) event.preventDefault();
      showPage(page+Math.sign(dx),true);
    }
  },{passive:false});
  document.addEventListener('keydown',event=>{
    if(inactive() || event.defaultPrevented || event.metaKey || event.ctrlKey || event.altKey) return;
    const step={ArrowLeft:-1,ArrowRight:1,PageUp:-1,PageDown:1}[event.key];
    if(step && pages.length>1) {
      event.preventDefault();
      showPage(page+step,true);
    }
  });
  function syncCenter(data) {
    const active=widgets.get(centerId)?.useDial?.(data);
    const next = active ? dial : shortcut;
    if (!next || next === center) return;
    const focused = document.activeElement === center;
    remplacer(center,next);
    center = next;
    if (focused) next.focus({ preventScroll: true });
  }
  function replaceDial(i,button) {
    frame(button);
    dials[i]=button;
    arrange();
    align(button);
  }
  // Calculer les deux couches dans la même trame avant de les rendre visibles.
  function settle() {
    resize();
    cancelAnimationFrame(pending);
    geometry();
  }
  return {syncCenter,replaceDial,reveal,settle};
}
