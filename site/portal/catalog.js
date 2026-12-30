import { modules } from './modules.js';
import { retryLogo } from './cache.js';
import {shortcuts,personalize} from './preferences.js';
const services = [...modules.filter(m => m.url),...shortcuts];
const definitions = modules.filter(m => m.dial).map(m => m.dial);
const links = services.map(service => {
  const {id,name,url,icon,access:group}=service;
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
  } else {
    const logo = new Image();
    logo.alt = '';
    const fallback=document.createTextNode(name.slice(0,2).toUpperCase());
    logo.onerror=()=>{
      logo.style.display='none';
      face.prepend(fallback);
      retryLogo(id,logo);
    };
    logo.onload=()=>{
      fallback.remove();
      logo.style.removeProperty('display');
    };
    logo.src='/modules/'+id+'/'+icon;
    face.append(logo);
  }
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
