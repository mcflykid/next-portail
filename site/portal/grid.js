import {widgets} from './modules.js';
import { arrangePages } from './layout.js';
import {nav,motion,panel} from './ui.js';
import {links, services} from './catalog.js';

export function initGrid(dials) {
  // Un anneau par cadran, y compris les raccourcis temporairement masqués.
  for(const item of [...dials,...links]) {
    const orbit=document.createElement('span');
    orbit.className='orbit';
    orbit.innerHTML='<svg viewBox="0 0 100 100" fill="none" stroke="currentColor" stroke-width="2.55" aria-hidden="true">'+
      '<circle cx="50" cy="50" r="48.675" opacity=".18"/>'+
      '<circle cx="50" cy="50" r="48.675" stroke-linecap="round" transform="rotate(-90 50 50)"/></svg>';
    item.firstElementChild.append(orbit);
  }
  let centerId, shortcut, dial, center;
  const items = [...dials,...links];
  const portrait = matchMedia('(max-width: 600px) and (orientation: portrait)');
  const short = matchMedia('(max-height: 530px) and (orientation: landscape)');
  const pager=document.querySelector('#pages');
  const label=pager.querySelector('span');
  const [back,next]=pager.querySelectorAll('button');
  const storageKey='portail.page';
  let pages=[],page=0,saved;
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
    if(!manual) return;
    try {localStorage.setItem(storageKey,saved)} catch {}
    rest();
    viewport.scrollTo(0,0);
    if(motion.matches && direction) nav.animate([
      {opacity:.55,transform:'translateX('+direction*32+'px)'},{opacity:1,transform:'none'}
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
      const last=rows.length-1;
      const offset=last>0 && rows[last-1].length%2===rows[last].length%2;
      const sparse=rows.length<=3 && rows.every(r=>r.length<=3) && rows.flat().some(n=>n.querySelector('.monogram'));
      const columns=Math.max(...rows.map(r=>r.length),rows[last].length+Number(offset));
      group.rows=rows.map((nodes,i)=>{
        const row=document.createElement('div');
        if(i===last && offset) row.classList.add('offset');
        if(sparse) {
          row.classList.add('sparse');
          row.style.setProperty('--columns',columns);
        }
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
  arrange();

  // La lune occupe 45 unités sur 64, trait compris. Centrer chaque
  // dessin dans ce même carré sans déformer les symboles non circulaires.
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
  const viewport=nav.parentElement;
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
    rest();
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
  // Les centres sont mesurés sur les liens fixes, jamais sur les icônes animées.
  const bubbles = items.map(item => item.firstElementChild);
  const levels = bubbles.map(() => 0);
  let frame = 0;
  let last = 0;
  const targets = bubbles.map(() => 0);
  const offsets = bubbles.map(()=>0), shifts=bubbles.map(()=>0);
  let point;

  function animate(now) {
    const blend = motion.matches ? 1 - Math.exp(-Math.min(now - last, 32) / 64) : 1;
    last = now;
    // Un seul calcul des cibles par déplacement, avant les écritures de style.
    if (point && bubbles.length) {
      const first=items.findIndex(item=>item.isConnected && !item.parentElement.hidden);
      if(first<0) { frame=0; point=null; return; }
      const radius = bubbles[first].getBoundingClientRect().width / (1+levels[first]) / 2;
      let glint;
      items.forEach((item,i)=>{
        const {left,top,width}=item.getBoundingClientRect();
        if(!width) {
          targets[i]=offsets[i]=0;
          return;
        }
        const dx = (left + width / 2 - point.x) / width;
        const dy = (top + radius - point.y) / width;
        const distance=dx*dx+dy*dy;
        const lift=distance<4 ? .35*Math.exp(-1.24*distance) : 0;
        targets[i]=lift;
        // Écarter les rangées voisines sans déplacer leur zone de clic.
        offsets[i]=Math.sign(dy)*Math.min(1,Math.abs(dy)*1.8)*.21*Math.exp(-.6*dx*dx-.22*dy*dy);
        if(item.matches('button:hover')) glint={item,dx,dy};
      });
      if(glint) {
        glint.item.style.setProperty('--glint-x',(50-100*glint.dx)+'%');
        glint.item.style.setProperty('--glint-y',(50-100*glint.dy)+'%');
      }
      point = null;
    }
    let pending = false;
    targets.forEach((target,i)=>{
      if (target === levels[i] && offsets[i]===shifts[i]) return;
      const gap=offsets[i]-shifts[i];
      if(Math.abs(gap)>.0005){shifts[i]+=gap*blend;pending=true}
      else shifts[i]=offsets[i];
      const delta = target - levels[i];
      if (Math.abs(delta) > .0005) {
        levels[i] += delta * blend;
        pending = true;
      } else {
        levels[i] = target;
      }
      const value=levels[i].toFixed(4);
      const style=items[i].style;
      const shift=shifts[i].toFixed(4);
      if(style.getPropertyValue('--shift')!==shift) style.setProperty('--shift',shift);
      if ((style.getPropertyValue('--lift') || '0.0000')!==value) style.setProperty('--lift',value);
    });
    frame = pending ? requestAnimationFrame(animate) : 0;
  }

  function follow(event) {
    if (!motion.matches || !event.isPrimary || span || panel.open) return;
    point = {x: event.clientX, y: event.clientY};
    if (!frame) frame = requestAnimationFrame(animate);
  }

  function rest() {
    point = null;
    targets.fill(0);
    offsets.fill(0);
    if (!frame) frame = requestAnimationFrame(animate);
  }

  let drag;
  nav.addEventListener('click',event=>{
    if(drag?.moved && event.detail){event.preventDefault();event.stopPropagation()}
    drag=null;
  },true);
  nav.onpointermove = event => {
    if(drag && event.buttons===1) {
      const dx=drag.x-event.clientX,dy=drag.y-event.clientY;
      if(drag.moved||Math.hypot(dx,dy)>6) {
        if(!drag.moved){nav.setPointerCapture(event.pointerId);rest()}
        drag.moved=true;
        viewport.scrollTo(drag.left+dx,drag.top+dy);
        return;
      }
    }
    if (event.pointerType === 'mouse' || event.buttons) follow(event);
  };
  nav.onpointerdown=event=>{
    drag=event.pointerType==='mouse' && magnification>1 && event.button===0 ?
      {x:event.clientX,y:event.clientY,left:viewport.scrollLeft,top:viewport.scrollTop}:null;
    follow(event);
  };
  nav.ondragstart=event=>{if(drag)event.preventDefault()};
  nav.onpointerup = event => { if (event.pointerType !== 'mouse'||drag?.moved) rest(); };
  nav.onpointerleave = nav.onpointercancel = rest;
  nav.onfocusin = event => { if (event.target.matches(':focus-visible')) rest(); };
  motion.onchange = rest;
  window.addEventListener('blur', rest);
  document.addEventListener('visibilitychange', rest);
  window.addEventListener('resize', rest);
  viewport.addEventListener('scroll', rest, {passive:true});
  function syncCenter(data) {
    const active=widgets.get(centerId)?.useDial?.(data);
    const next = active ? dial : shortcut;
    if (!next || next === center) return;
    const focused = document.activeElement === center;
    const i = items.indexOf(next);
    center.replaceWith(next);
    center = next;
    levels[i] = targets[i] = shifts[i] = offsets[i] = 0;
    next.style.removeProperty('--lift');
    next.style.removeProperty('--shift');
    if (focused) next.focus({ preventScroll: true });
  }
  function replaceDial(i,button) {
    button.firstElementChild.append(dials[i].querySelector('.orbit'));
    dials[i]=items[i]=button;
    bubbles[i]=button.firstElementChild;
    arrange();
    align(button);
  }
  return {rest,syncCenter,replaceDial,reveal};
}
