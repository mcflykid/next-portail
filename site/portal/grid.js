import {widgets} from './modules.js';
import { arrangePages } from './layout.js';
import {cellOutline} from './backdrop.js';
import {nav,motion,panel} from './ui.js';
import {links, services} from './catalog.js';

export function initGrid(dials) {
  function frame(item) {
    const bubble=item.firstElementChild;
    const orbit=document.createElement('span');
    orbit.className='orbit';
    orbit.innerHTML='<svg viewBox="-52 -58 104 116" stroke="currentColor" stroke-width="2.55" aria-hidden="true">'+
      '<path fill="#000" d="'+cellOutline+'"/></svg>';
    bubble.append(orbit,item.querySelector('.caption'));
  }
  for(const item of [...dials,...links]) frame(item);
  let centerId, shortcut, dial, center;
  const viewport=nav.parentElement;
  const portrait = matchMedia('(max-width: 600px) and (orientation: portrait)');
  const short = matchMedia('(max-height: 530px) and (orientation: landscape)');
  const pager=document.querySelector('#pages');
  const signature=document.querySelector('#signature');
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
    const group=pages[page];
    if(!group) return;
    const {columns,rows}=group;
    const height=viewport.clientHeight-(pager.hidden ? 0 : 2*(pager.offsetHeight+6));
    const maxWidth=(viewport.clientWidth-8)/columns;
    const margin=innerWidth>=700 && height>=650 ? Math.round(height*.072) : 8;
    const maxHeight=(height-margin)/((rows.length-1)*Math.sqrt(3)/2+2/Math.sqrt(3));
    const cap=columns<=3 && rows.length<=3 ? 208 : 154;
    // Réserver un défilement uniquement aux fenêtres exceptionnellement basses.
    const step=Math.min(cap,maxWidth,Math.max(56,maxHeight));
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
    const mode = short.matches ? 'short' : portrait.matches ? 'portrait' : 'order';
    pages=arrangePages(mode, services, links, dials.filter(b=>!b.hidden), center);
    if(!pages.length) pager.hidden=true;
    for(const group of pages) {
      const {rows}=group;
      const mid=Math.floor(rows.length/2);
      group.columns=0;
      group.rows=rows.map((nodes,i)=>{
        const row=document.createElement('div');
        // Une ligne de même parité que sa voisine doit être décalée.
        // La rangée centrale conserve l’axe de l’horloge et de Plex.
        const offset=(nodes.length-rows[mid].length+i-mid)%2!==0;
        if(offset) row.classList.add('offset');
        group.columns=Math.max(group.columns,nodes.length+Number(offset));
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

  // Le zoom reste local à la grille. Les fenêtres conservent leurs dimensions.
  let magnification=1, initialZoom=1, span=0;
  function zoomTo(value,x=innerWidth/2,y=innerHeight/2) {
    const before=nav.getBoundingClientRect();
    const scale=Math.min(2,Math.max(.75,value));
    if(!Number.isFinite(scale))return;
    magnification=scale;
    nav.style.zoom=scale;
    nav.classList.toggle('zoomed',scale>1);
    const after=nav.getBoundingClientRect();
    if(scale<=1)viewport.scrollTo(0,0);
    else viewport.scrollBy(after.left-x+(x-before.left)*after.width/before.width,
                         after.top-y+(y-before.top)*after.height/before.height);
    alignPlate();
  }
  const inactive=()=>panel.open || document.querySelector('#actions:not([hidden])');
  let wheelTime=-Infinity,wheelX=0,turned=false;
  window.addEventListener('wheel',event=>{
    if(event.metaKey || inactive()) return;
    if(!event.ctrlKey && pages.length>1 && magnification<=1 &&
       (event.shiftKey || Math.abs(event.deltaX)>Math.abs(event.deltaY))) {
      event.preventDefault();
      if(event.timeStamp-wheelTime>180) {wheelX=0;turned=false}
      wheelTime=event.timeStamp;
      wheelX+=(event.deltaX || event.deltaY)*(event.deltaMode===1?16:1);
      if(!turned && Math.abs(wheelX)>42) {
        turned=true;
        showPage(page+Math.sign(wheelX),true);
      }
      return;
    }
    if(!event.deltaY || event.shiftKey) return;
    const overflow=viewport.scrollHeight>viewport.clientHeight+1;
    if(!event.ctrlKey && overflow && !(magnification>1 && event.deltaY>0)) return;
    event.preventDefault();
    const delta=event.deltaY*(event.deltaMode===1?16:1);
    zoomTo(magnification*Math.exp(-Math.max(-100,Math.min(100,delta))*(event.ctrlKey ? .009:.0026)),event.clientX,event.clientY);
  },{passive:false});
  const separation=touches=>Math.hypot(touches[1].clientX-touches[0].clientX,touches[1].clientY-touches[0].clientY);
  let swipe;
  viewport.addEventListener('touchstart',event=>{
    swipe=event.touches.length===1 && magnification<=1 && pages.length>1?event.touches[0]:null;
  },{passive:true});
  viewport.addEventListener('touchcancel',()=>{swipe=null});
  viewport.addEventListener('touchend',event=>{
    if(!swipe || inactive()) return;
    const end=event.changedTouches[0];
    const dx=swipe.clientX-end.clientX, dy=swipe.clientY-end.clientY;
    swipe=null;
    if(Math.abs(dx)>44 && Math.abs(dx)>Math.abs(dy)*1.3) {
      if(event.cancelable) event.preventDefault();
      showPage(page+Math.sign(dx),true);
    }
  },{passive:false});
  nav.addEventListener('touchstart',event=>{
    if(event.touches.length!==2) return;
    event.preventDefault();
    span=separation(event.touches);
    initialZoom=magnification;
  },{passive:false});
  nav.addEventListener('touchmove',event=>{
    if(!span || event.touches.length!==2) return;
    event.preventDefault();
    const [a,b]=event.touches;
    zoomTo(initialZoom*separation(event.touches)/span,(a.clientX+b.clientX)/2,(a.clientY+b.clientY)/2);
  },{passive:false});
  nav.addEventListener('touchend',()=>{span=0});
  nav.addEventListener('touchcancel',()=>{span=0});
  nav.addEventListener('gesturestart',event=>{
    if(span) return;
    event.preventDefault();
    initialZoom=magnification;
  });
  nav.addEventListener('gesturechange',event=>{
    event.preventDefault();
    if(!span) zoomTo(initialZoom*event.scale);
  });
  document.addEventListener('keydown',event=>{
    if(inactive() || event.defaultPrevented || event.metaKey || event.ctrlKey || event.altKey) return;
    const step={ArrowLeft:-1,ArrowRight:1,PageUp:-1,PageDown:1}[event.key];
    if(step && pages.length>1) {
      event.preventDefault();
      showPage(page+step,true);
      return;
    }
    if(event.key==='0'||event.key==='Escape') zoomTo(1);
    if(event.key==='+' || event.key==='-') zoomTo(magnification+(event.key==='+' ? .1:-.1));
  });
  // Le survol ne déplace ni le contenu ni la zone d’activation.
  let drag;
  nav.addEventListener('click',event=>{
    if(drag?.moved && event.detail){event.preventDefault();event.stopPropagation()}
    drag=null;
  },true);
  nav.onpointermove = event => {
    if(drag && event.buttons===1) {
      const dx=drag.x-event.clientX,dy=drag.y-event.clientY;
      if(drag.moved||Math.hypot(dx,dy)>6) {
        if(!drag.moved) nav.setPointerCapture(event.pointerId);
        drag.moved=true;
        viewport.scrollTo(drag.left+dx,drag.top+dy);
        return;
      }
    }
  };
  nav.onpointerdown=event=>{
    drag=event.pointerType==='mouse' && magnification>1 && event.button===0 ?
      {x:event.clientX,y:event.clientY,left:viewport.scrollLeft,top:viewport.scrollTop}:null;
  };
  nav.ondragstart=event=>{if(drag)event.preventDefault()};
  nav.onpointercancel=()=>{drag=null};
  function syncCenter(data) {
    const active=widgets.get(centerId)?.useDial?.(data);
    const next = active ? dial : shortcut;
    if (!next || next === center) return;
    const focused = document.activeElement === center;
    center.replaceWith(next);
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
