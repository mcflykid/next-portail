import {widgets} from './modules.js';
import { arrangeRows } from './layout.js';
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
    const rows = arrangeRows(mode, services, links, dials.filter(b=>!b.hidden), center);
    nav.replaceChildren(...rows.map(nodes => {
      const row = document.createElement('div');
      row.append(...nodes);
      return row;
    }));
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
    const after=nav.getBoundingClientRect();
    if(scale<=1)viewport.scrollTo(0,0);
    else viewport.scrollBy(after.left-x+(x-before.left)*after.width/before.width,
                         after.top-y+(y-before.top)*after.height/before.height);
    rest();
  }
  window.addEventListener('wheel',event=>{
    if(event.metaKey || panel.open || !event.deltaY || event.shiftKey) return;
    const overflow=viewport.scrollHeight>viewport.clientHeight+1;
    if(!event.ctrlKey && overflow && !(magnification>1 && event.deltaY>0)) return;
    event.preventDefault();
    const delta=event.deltaY*(event.deltaMode===1?16:1);
    zoomTo(magnification*Math.exp(-Math.max(-100,Math.min(100,delta))*(event.ctrlKey ? .009:.0026)),event.clientX,event.clientY);
  },{passive:false});
  const separation=touches=>Math.hypot(touches[1].clientX-touches[0].clientX,touches[1].clientY-touches[0].clientY);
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
    if(panel.open || event.metaKey || event.ctrlKey || event.altKey) return;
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
      const first=items.findIndex(item=>item.isConnected);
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
  return {rest,syncCenter,replaceDial};
}
