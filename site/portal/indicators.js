import {modules,widgets} from './modules.js';
import {services,links,definitions} from './catalog.js';
import {panel} from './ui.js';
import {portalClock} from './cache.js';
import {complication} from './complications.js';

const plexInterval=modules.find(m=>m.id==='plex')?.refreshSeconds;
function indicate(node,id,label,d,now,zone) {
  const value=complication(id,d,now,zone,plexInterval);
  const face=node.firstElementChild.firstElementChild;
  const previous=face.querySelector('b');
  if(!value) {
    previous?.remove();
    delete node.dataset.tone;
    if(node.getAttribute('aria-label')!==label) node.setAttribute('aria-label',label);
    return;
  }
  const b=previous || document.createElement('b');
  if(!previous) face.append(b);
  const {text,detail,tone}=value;
  if(node.dataset.tone!==tone) node.dataset.tone=tone;
  const summary=detail ? text+' · '+detail : text;
  if(b.dataset.value!==summary) {
    b.dataset.value=summary;
    b.classList.toggle('long',text.length>10);
    if(id==='ram' && text.endsWith(' Go libres')) {
      // Garder les chiffres ensemble. Sur deux lignes l’unité reste lisible.
      const amounts=document.createElement('span');
      const unit=document.createElement('span');
      unit.textContent='Go libres';
      amounts.textContent=text.slice(0,-unit.textContent.length-1);
      b.replaceChildren(amounts,' ',unit);
    } else b.textContent=text;
    if(detail) {
      const date=document.createElement('small');
      date.textContent=detail;
      b.append(date);
    }
    node.setAttribute('aria-label',label+' · '+summary);
  }
}

export function renderDials(d,dials,selected) {
  const now=portalClock.now();
  const zone=document.documentElement.dataset.zone || 'Europe/Paris';
  links.forEach((link,i)=>{
    const {id,shortcut}=services[i];
    if(shortcut) return;
    try {
      // La Seedbox possède une alternance synchronisée avec sa fenêtre.
      if(id==='c411') return widgets.get(id)?.iconView?.({link,data:d});
      indicate(link,id,link.title,d,now,zone);
    } catch {console.warn('Indicateur indisponible',id)}
  });
  definitions.forEach(([id,name],index)=>{
    const widget=widgets.get(id);
    const button=dials[index];
    if(button.hidden || widget?.refresh) return;
    const stale=d.stale?.[widget?.readingSource ?? id];
    button.classList.toggle('stale',!!stale);
    button.title=stale?'Dernier relevé à '+new Date(stale*1000).toLocaleTimeString('fr-FR',{timeZone:zone}):'';
    try {
      // L’horloge et l’expiration du rapport ont leur propre cadence.
      if((id==='clock' || id==='alerts') && widget?.dialView) return widget.dialView({button,d});
      indicate(button,id,name,d,now,zone);
    } catch {console.warn('Cadran indisponible',id)}
    finally {
      if(selected===button) panel.style.setProperty('--hi',button.style.getPropertyValue('--module-color') || button.style.getPropertyValue('--hi'));
    }
  });
  return d;
}
