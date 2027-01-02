import {detailView,initialise,grilleModifiee,grilleConfirmee} from './reglages.js';
import {completer} from './natifs.js';
import {reprendreDecors} from './grille.js';
import {readPortal,loadStyle,retryAssets} from './cache.js';
import {configure} from './preferences.js';
// Seuls les composants visuels publiés par le cœur sont chargés ici.
const decoder = new TextDecoder('utf-8', { fatal: true });

function validDial(id, dial) {
  if (!Array.isArray(dial) || dial.length !== 4 || dial[0] !== id) return false;
  const [, label, color, shape] = dial;
  if (typeof label !== 'string' || /[<>&]/.test(label) || !/^#[a-f0-9]{6}$/i.test(color)) return false;
  if (typeof shape !== 'string' || !shape || shape.length > 8192) return false;
  const svg = new DOMParser().parseFromString('<svg>' + shape + '</svg>', 'application/xml');
  return svg.documentElement.localName === 'svg' && [...svg.documentElement.childNodes].every(node =>
    ['path','circle','rect','ellipse'].includes(node.nodeName) && !node.childNodes.length &&
    [...node.attributes].every(a => /^(d|x|y|width|height|rx|ry|cx|cy|r|stroke-width|fill)$/.test(a.name) &&
      /^[a-z0-9., +#-]+$/i.test(a.value))) && !/[&!?:]/.test(shape);
}

function decode(line) {
  const [id, encoded] = line.split(' ');
  // Seule l'horloge porte aussi les catégories et liens du fichier de 128 Kio,
  // après conversion des champs publics en JSON puis encodage en base64.
  const limit=id==='clock' ? 512*1024 : 32768;
  if (!/^[a-z0-9][a-z0-9-]{0,47}$/.test(id) || !encoded || encoded.length > limit) return;
  const m = JSON.parse(decoder.decode(Uint8Array.from(atob(encoded), c => c.charCodeAt(0))));
  if (m.dial && !validDial(id, m.dial)) return;
  if (m.url) {
    const url = new URL(m.url);
    if (!['https:', 'http:'].includes(url.protocol) || url.username || url.password || url.search || url.hash ||
        !['lan','server','web'].includes(m.access) || typeof m.name !== 'string' || !m.name.trim() ||
        typeof m.icon !== 'string' || !/^[a-z0-9_-]+\.(png|svg)$/.test(m.icon)) return;
  } else if (!m.dial) return;
  if (typeof m.customIcon !== 'string' || !/^custom-[a-f0-9]{16}\.(png|svg)$/.test(m.customIcon)) delete m.customIcon;
  if (id !== 'clock' || typeof m.background !== 'string' ||
      !/^background-[a-f0-9]{16}\.(png|jpg)$/.test(m.background)) delete m.background;
  return { ...m, id };
}

async function readCatalog() {
  const {value:text} = await readPortal('/portal/modules.txt', {cache:'no-store',text:true});
  if (!text.startsWith('catalog-v1\n')) throw Error('Catalogue indisponible');
  return 'catalog-v1\n' + text.trim().split('\n').slice(1).sort().join('\n');
}

const [initial,decor] = await Promise.all([readCatalog().catch(() => ''),initialise()]);
const catalog = initial.trim().split('\n').slice(1).flatMap(line => {
  try { const spec=decode(line); return spec && spec.id!=='settings' && spec.id!=='date' ? spec : []; } catch { return []; }
});
// Réserver Réglages et Date aux composants locaux, jamais à un lien du catalogue.
const visibles=catalog.slice();
const locaux=new Map();
completer(visibles,locaux);
locaux.set('settings',{allowEmpty:true,refresh(){},detailView});
configure(visibles,decor);

// Un composant défectueux ne doit pas masquer le lien de son application.
export const modules=visibles;
export const widgets=locaux;
const missing=new Map(), pending=new Map(), retired=new Set(), styles=new Map(), attempts=new Map();
let mounted,unmounted;
export function watchWidgets(ready,removed) { mounted=ready; unmounted=removed }

async function load(id,url,retry=false,scheduled=false) {
  if(pending.has(id) || retired.has(id)) return;
  if(retry) {
    const count=attempts.get(id) || 0;
    if(count>=2 && !scheduled) return;
    attempts.set(id,count+1);
  }
  // Le délai autorise une nouvelle tentative. L'import initial peut encore
  // réussir, notamment si plusieurs galeries attendent la même dépendance.
  const request=import(retry ? url+'&retry='+attempts.get(id) : url);
  pending.set(id,request);
  function retryLater() {
    if(pending.get(id)!==request) return;
    pending.delete(id);
    if(!retired.has(id)) missing.set(id,url);
  }
  const timer=setTimeout(retryLater,5000);
  try {
    const widget=await request;
    if(retired.has(id) || widgets.has(id)) return;
    pending.delete(id);
    attempts.delete(id);
    widgets.set(id,widget);
    missing.delete(id);
  } catch {
    if(retired.has(id) || widgets.has(id)) return;
    retryLater();
    console.warn('Composant indisponible',id);
    return;
  } finally {
    clearTimeout(timer);
  }
  mounted?.(id);
}

const imports=Promise.all(catalog.map(({id,assets,revision})=>{
  const base='/modules/'+id+'/';
  const suffix='?v='+encodeURIComponent(revision || '');
  if(assets?.includes('style.css')) {
    styles.set(id,loadStyle(base+'style.css'+suffix));
  }
  if(assets?.includes('widget.js')) return load(id,base+'widget.js'+suffix);
}));
// Le délai borne seulement l'attente de la grille, jamais les imports en cours.
let timer;
await Promise.race([imports,new Promise(resolve=>{timer=setTimeout(resolve,1200)})]);
clearTimeout(timer);

// Le catalogue peut rattraper un ou plusieurs PATCH déjà appliqués à chaud.
// Accepter uniquement la même horloge, aux champs confirmés près. Toutes les
// autres lignes, révisions, ressources et déclarations restent comparées.
let baseline=initial,latest=initial;
const confirmed=decor===undefined?[]:[{theme_decor:decor}];
function appearanceOnly(next) {
  if(baseline===next)return true;
  if(!confirmed.length)return false;
  const before=baseline.split('\n'),after=next.split('\n');
  const i=before.findIndex(row=>row.startsWith('clock '));
  if(i<0 || before.length!==after.length || !after[i].startsWith('clock ') ||
    before.some((line,j)=>j!==i&&after[j]!==line))return false;
  try {
    const clock=decode(before[i]),candidate=decode(after[i]);
    if(!clock?.interface?.apparence || !candidate?.interface?.apparence)return false;
    const original=clock.interface.apparence;
    for(let n=confirmed.length-1;n>=0;n--){
      clock.interface.apparence={...original,...confirmed[n]};
      if(JSON.stringify(clock)!==JSON.stringify(candidate))continue;
      baseline=next;
      confirmed.splice(0,n+1);
      return true;
    }
  } catch { /* Une ligne invalide reste un changement de catalogue. */ }
  return false;
}
let checking=false,changed=false,gridTag=false;
window.addEventListener('portal-appearance',({detail})=>{
  if(!detail || typeof detail!=='object')return;
  confirmed.push(detail);
  if(confirmed.length>8)confirmed.shift();
  if(changed && !retired.size && appearanceOnly(latest))changed=false;
});
function applyCatalog() {
  if((changed || (gridTag && !grilleConfirmee(gridTag))) && !document.hidden &&
      !document.querySelector('dialog[open],dialog[data-placement],body[data-placement]')) location.reload();
}
async function checkModules(scheduled=false) {
  if(checking || document.hidden) return;
  checking=true;
  try {
    const next=await readCatalog();
    latest=next;
    const different=retired.size>0 || !appearanceOnly(next);
    gridTag=!different && await grilleModifiee();
    changed=different;
    const active=new Set(next.split('\n').slice(1).map(line=>line.split(' ')[0]));
    retryAssets(active,scheduled);
    if(changed || gridTag) {
      // Arrêter immédiatement les collectes, différer seulement la nouvelle grille.
      for(const {id} of catalog) {
        if(active.has(id) || retired.has(id)) continue;
        retired.add(id);
        styles.get(id)?.remove();
        styles.delete(id);
        pending.delete(id);
        missing.delete(id);
        attempts.delete(id);
        const widget=widgets.get(id);
        unmounted?.(id);
        widgets.delete(id);
        try { widget?.suspend?.() } catch { console.warn('Arrêt incomplet',id) }
      }
      applyCatalog();
    } else {
      reprendreDecors();
      for(const [id,url] of missing) void load(id,url,true,scheduled);
    }
  } catch { /* Conserver la grille en cas d’indisponibilité temporaire. */ }
  finally { checking=false }
}
window.addEventListener('online',()=>checkModules());
setInterval(()=>checkModules(true),initial ? 30000 : 5000);
document.addEventListener('visibilitychange',()=>checkModules());
document.addEventListener('close',applyCatalog,true);
document.addEventListener('portal-placement-end',applyCatalog);
