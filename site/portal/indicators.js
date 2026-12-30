import { widgets } from './modules.js';
import {services,links,definitions} from './catalog.js';
import {panel,motion} from './ui.js';
const green = '#60edb4', orange = '#ffae48', red = '#ff656d';
function countTo(node,next) {
  if(!node) return;
  if(node.dataset.goal===next)return;
  node.dataset.goal=next;
  cancelAnimationFrame(node.frame);
  const old=node.textContent, start=performance.now();
  if(!motion.matches || document.hidden || !/^\d+%?$/.test(old) ||
     !/^\d+%?$/.test(next) || old.endsWith('%')!==next.endsWith('%')) {
    node.textContent=next;
    return;
  }
  const from=parseInt(old,10),to=parseInt(next,10);
  function step(now) {
    const t=Math.min(1,Math.max(0,(now-start)/420));
    const text=Math.round(to+(from-to)*(1-t)**3)+(next.endsWith('%')?'%':'');
    if(node.textContent!==text) node.textContent=text;
    if(t<1)node.frame=requestAnimationFrame(step);
  }
  node.frame=requestAnimationFrame(step);
}
function usageColor(n) {
  return n >= 80 ? red : n >= 50 ? orange : green;
}


export function renderDials(d,dials,selected) {
  links.forEach((link,i)=>{
    const {id}=services[i];
    try {
      widgets.get(id)?.iconView?.({link,data:d});
    } catch {
      console.warn('Indicateur indisponible',id);
    }
  });
  definitions.forEach(([id,name,color],index)=>{
    const widget=widgets.get(id);
    if(widget?.refresh) return;
    const b=dials[index];
    if(b.hidden) return;
    const context={button:b, panel, d, data:d, green, orange, red, usageColor};
    const stale=d.stale?.[widget?.readingSource ?? id];
    b.classList.toggle('stale',!!stale);
    b.title=stale?'Dernier relevé à '+new Date(stale*1000).toLocaleTimeString('fr-FR',{timeZone:(document.documentElement.dataset.zone||'Europe/Paris')}):'';
    try {
      if(widget?.dialView) return widget.dialView(context);
      const reading=widget?.reading?.(context);
      const [value,part,accent] = Array.isArray(reading)?reading:[d[id]?.value ?? d[id]?.length];
      b.classList.toggle('idle',!!widget?.idleAtZero && value===0);
      b.style.setProperty('--hi',value==null?'#97a5b4':accent||color);
      b.style.setProperty('--part',(value==null?0:part??(value?100:0))+'%');
      countTo(b.querySelector('b'),String(value??'—'));
      b.setAttribute('aria-label',name+', '+(value??'indisponible')+
        (widget?.mergeItems && Number.isFinite(part)?', '+Math.round(part)+' %':'')+
        (stale?', '+b.title:''));
    } catch {
      countTo(b.querySelector('b'),'—');
      console.warn('Cadran indisponible',id);
    } finally {
      if(selected===b) panel.style.setProperty('--hi',b.style.getPropertyValue('--module-color') || b.style.getPropertyValue('--hi'));
    }
  });
  return d;
}
