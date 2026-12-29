import { modules } from './modules.js';
import { retryLogo } from './cache.js';
const services = modules.filter(m => m.url);
const definitions = modules.filter(m => m.dial).map(m => m.dial);
const links = services.map(({ id, name, url, icon, access: group }) => {
  const item = document.createElement('a');
  item.href = url;
  item.target = '_blank';
  item.rel = 'noopener noreferrer';
  const bubble = document.createElement('span');
  bubble.className = 'bubble';
  const logo = new Image();
  logo.alt = '';
  const face = document.createElement('span');
  face.className = 'face';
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
