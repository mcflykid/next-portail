import { modules } from './modules.js';
import { retryLogo } from './cache.js';
import {shortcuts,personalize} from './preferences.js';
const services = [...modules.filter(m => m.url),...shortcuts];
const definitions = modules.filter(m => m.dial && !(m.id==='ram' && m.monitoring===true)).map(m => m.dial);
// Une image personnelle défaillante laisse la ressource intégrée disponible.
// La forme du nom public est vérifiée au chargement du catalogue.
export function addLogo(face,{id,icon,customIcon,name}) {
  const logo=new Image();
  logo.alt='';
  const builtin=icon && '/modules/'+id+'/'+icon;
  const fallback=document.createTextNode((name || id).slice(0,2).toUpperCase());
  // Le lien C411 autorisé peut déjà fournir la marque de la Seedbox.
  // Une personnalisation propre au module garde la priorité.
  const source=id==='c411' && !customIcon ? modules.find(m=>m.id==='c411-site') : null;
  const image=source?.customIcon ? '/modules/c411-site/'+source.customIcon :
    customIcon ? '/modules/'+id+'/'+customIcon : null;
  let personal=Boolean(image);
  logo.hidden=true;
  logo.onerror=()=>{
    if(personal && builtin) {
      personal=false;
      logo.src=builtin;
      return;
    }
    logo.hidden=true;
    if(!face.querySelector('svg')) face.prepend(fallback);
    retryLogo(id,logo);
  };
  logo.onload=()=>{
    fallback.remove();
    logo.hidden=false;
  };
  face.append(logo);
  logo.src=image || builtin;
}

const links = services.map(service => {
  const {id,url,access:group}=service;
  const name=id==='freebox-delta' && !service.shortcut?'Freebox':service.name;
  const item = document.createElement('a');
  personalize(item,service);
  item.href = url;
  item.target = '_blank';
  item.rel = 'noopener noreferrer';
  const bubble = document.createElement('span');
  bubble.className = 'bubble';
  const face = document.createElement('span');
  face.className = 'face';
  if(service.shortcut) {
    const words=name.trim().split(/\s+/);
    face.textContent=(words.length>1 ? words.slice(0,2).map(w=>[...w][0]).join('') :
      [...words[0]].slice(0,2).join('')).toLocaleUpperCase('fr');
    const hue=[...id].reduce((n,c)=>(n*31+c.charCodeAt(0)*137)%360,0);
    face.classList.add('monogram');
    item.style.setProperty('--module-color','hsl('+hue+' 80% 75%)');
  } else addLogo(face,service);
  bubble.append(face);
  item.append(bubble);
  const label = document.createElement('span');
  label.className = 'caption';
  label.textContent=name;
  item.append(label);
  item.dataset.access = group;
  const access = group === 'web' ? 'lien Internet' : group === 'lan' ? 'réseau local uniquement' : 'service du serveur';
  item.title = `${name} — ${access}`;
  item.setAttribute('aria-label', item.title);

  return item;
});

export { services, links, definitions };
