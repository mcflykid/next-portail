import {modules,widgets} from './modules.js';
import {services,links,definitions} from './catalog.js';
import {panel} from './ui.js';
import {portalClock} from './cache.js';
import {complication} from './complications.js';
import {metric,energy,forecastView,paintForecast} from './cadrans.js';
const managed=new Set(modules.filter(m=>m.monitoring===true).map(m=>m.id));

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
  const {text,tone}=value;
  if(node.dataset.tone!==tone) node.dataset.tone=tone;
  if(b.dataset.value!==text) {
    b.dataset.value=text;
    b.classList.toggle('long',text.length>10);
    b.classList.toggle('dense',text.length>12);
    if(id==='ram' && text.endsWith(' Go libres')) {
      // Garder les chiffres ensemble. Sur deux lignes l’unité reste lisible.
      const amounts=document.createElement('span');
      const unit=document.createElement('span');
      unit.textContent='Go libres';
      amounts.textContent=text.slice(0,-unit.textContent.length-1);
      b.replaceChildren(amounts,' ',unit);
    } else b.textContent=text;
    node.setAttribute('aria-label',label+' · '+text);
  }
}

export function renderDials(d,dials,selected,only) {
  const now=portalClock.now();
  const zone=document.documentElement.dataset.zone || 'Europe/Paris';
  if(!only)links.forEach((link,i)=>{
    const {id,shortcut}=services[i];
    if(shortcut) return;
    try {
      // La Seedbox possède une alternance synchronisée avec sa fenêtre.
      if(id==='c411') return widgets.get(id)?.iconView?.({link,data:d});
      if(id==='myelectricaldata' && services[i].direct) return energy(link,d,now,zone);
      indicate(link,id,link.title,d,now,zone);
    } catch {console.warn('Indicateur indisponible',id)}
  });
  definitions.forEach(([id,name],index)=>{
    if(only && !only.has(id))return;
    const widget=widgets.get(id);
    const button=dials[index];
    if(button.hidden || widget?.refresh) return;
    // Alertes calcule son propre titre et sa propre échéance.
    if(id!=='alerts' || !widget?.dialView){
      const stale=d.stale?.[widget?.readingSource ?? id];
      button.classList.toggle('stale',!!stale);
      const title=stale?'Dernier relevé à '+new Date(stale*1000).toLocaleTimeString('fr-FR',{timeZone:zone}):'';
      if(button.title!==title)button.title=title;
    }
    try {
      // L’horloge et l’expiration du rapport ont leur propre cadence.
      if(id==='clock')return widget?.dialView?.({button,calendar:dials.find(n=>n.dataset.key==='date')});
      if(id==='alerts' && widget?.dialView) return widget.dialView({button,d});
      if(managed.has(id))return metric(button,id,d,portalClock);
      if(id==='weather' && managed.has('cpu'))return paintForecast(forecastView(null,now,zone));
      indicate(button,id,name,d,now,zone);
    } catch {console.warn('Cadran indisponible',id)}
    finally {
      if(selected===button) panel.style.setProperty('--hi',button.style.getPropertyValue('--module-color') || button.style.getPropertyValue('--hi'));
    }
  });
  return d;
}
