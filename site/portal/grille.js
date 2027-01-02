export const reference=Object.freeze([
  "cpu", "ram", "raid", "settings",
  "storage", "dockhand", null, "beszel", "freebox-delta",
  null, "homebridge", "myelectricaldata", "weather", "freetv", null,
  "dsm", "tautulli", "releases", "clock", "plex", "seerr", "bookorbit",
  "agregarr", "freshrss", "posterizarr", "radarr", "sonarr", "c411",
  null, "prowlarr", "deemix", "github", null,
  "cloudflare", "airvpn", "c411-site", "alerts"
]
);
export const longueurs=Object.freeze([4,5,6,7,6,5,4]);
const natifs=['clock','settings','alerts','weather'];
const ciel=['sun','moon','tonight'];
// Ces trois places conservent leur rang de décor pour les autres illustrations.
const libre=id=>id===null || id==='moon' || id==='tonight' || id==='date';
let positions=reference;
const disponibles=new Map(),retires=new Set();

// Le manifeste numérote les cases libres de la projection publique dans
// l’ordre de lecture. Les réservations des modules restent inchangées.
let decor='espace', ordre=null;
// Après une permutation, une même adresse peut désigner une autre image.
// Les navigateurs réutilisent les pixels déjà décodés dans le document,
// même avec Cache-Control: no-store. Seuls ces rangs exigent une relecture.
const reaffectes=new Set();
// Le prochain catalogue inchangé autorise une seule relecture par image
// manquante. Les cases remplacées ou retirées ne sont jamais réinsérées.
const manquants=new Map();
export function reprendreDecors() {
  for(const [url,image] of manquants) {
    if(image.isConnected)void relire(image,image.parentElement,url,true);
  }
  manquants.clear();
}
function interrompu(image,url) {
  if(image.isConnected)manquants.set(url,image);
}
async function relire(image,frame,url,reprise=false) {
  const controller=new AbortController();
  const timer=setTimeout(()=>controller.abort(),5000);
  try {
    const r=await fetch(url,{cache:'no-store',credentials:'omit',redirect:'error',signal:controller.signal});
    if(r.status>=500 || r.status===408 || r.status===429)throw Error();
    if(r.status!==200 || r.headers.get('content-type')!=='image/webp')return image.remove();
    const blob=await r.blob();
    if(!blob.size || blob.size>600*1024)return image.remove();
    if(frame.firstElementChild!==image || !frame.isConnected)return;
    const src=URL.createObjectURL(blob);
    image.onload=()=>{URL.revokeObjectURL(src);image.hidden=false};
    image.onerror=()=>{URL.revokeObjectURL(src);image.remove()};
    image.src=src;
  } catch {
    if(reprise)image.remove();
    else interrompu(image,url);
  } finally {clearTimeout(timer)}
}
export function numeroDecor(index,plan=disponibles.size?disposition(disponibles):positions) {
  if(!Number.isInteger(index) || index<0 || index>36 || index===18 || plan[index]!==null)return null;
  if(ordre?.[index])return String(ordre[index]).padStart(2,'0');
  let rang=0;
  for(let i=0;i<=index;i++)if(i!==18 && libre(plan[i]))rang++;
  return String(rang).padStart(2,'0');
}
function illustrer(box,index,plan) {
  const motif=numeroDecor(index,plan),frame=box.querySelector('.orbit');
  const url=decor && motif ? '/decors/'+decor+'/'+motif+'.webp' : null;
  if((frame.firstElementChild?.dataset.decor??null)===url)return;
  frame.replaceChildren();
  if(!url)return;
  const image=new Image();
  image.dataset.decor=url;
  image.alt='';
  image.hidden=true;
  image.draggable=false;
  image.onload=()=>{image.hidden=false};
  image.onerror=()=>interrompu(image,url);
  frame.append(image);
  if(reaffectes.has(motif))void relire(image,frame,url);
  else image.src=url;
}
export function appliquerDecor(nom) {
  const valide=nom===null || (typeof nom==='string' && /^[a-z][a-z0-9-]{0,31}$/.test(nom));
  const choix=valide?nom:null;
  if(choix===decor)return valide;
  manquants.clear();
  decor=choix;
  if(typeof document!=='undefined'){
    const plan=disposition(disponibles);
    for(const slot of document.querySelectorAll('nav .hex-decor[data-position]'))illustrer(slot,+slot.dataset.position,plan);
  }
  return valide;
}
function decoration(index,plan) {
  const box=document.createElement('span');
  box.className='hex-decor';
  box.setAttribute('aria-hidden','true');
  box.innerHTML='<span class="bubble"><span class="orbit"></span></span>';
  illustrer(box,index,plan);
  return box;
}

export function disposition(ids) {
  let plan=positions;
  // Démarrage sans /api/positions. Ne déplacer aucune réservation masquée.
  if(plan===reference && (ids.has('sun') || ids.has('date'))) {
    plan=reference.slice();
    const [moon,tonight,date]=plan.flatMap((id,i)=>id===null?[i]:[]);
    if(ids.has('sun')){
      plan[plan.indexOf('ram')]='sun';
      plan[moon]='moon';
      plan[tonight]='tonight';
    }
    if(ids.has('date'))plan[date]='date';
  }
  return plan.map(id=>id!==null && ids.has(id)?id:null);
}
function placer(node,i,source) {
  node.dataset.position=String(i);
  if(source && node!==source) {
    node.style.translate=source.style.translate;
    node.style.clipPath=source.style.clipPath;
  }
  return node;
}
function selection() {
  return disposition(disponibles).map((id,i,plan)=>placer(id?disponibles.get(id):decoration(i,plan),i));
}

export function construire(links,dials,centre) {
  disponibles.clear();
  for(const node of [...dials,...links,centre]){
    if(!node || node.hidden || retires.has(node.dataset.key)) continue;
    disponibles.set(node.dataset.key,node);
  }
  const slots=selection();
  return [{key:'hexagone',name:'Applications',rows:longueurs.map(n=>slots.splice(0,n))}];
}

export function remplacer(previous,node) {
  const id=node.dataset.key;
  if(!retires.has(id))disponibles.set(id,node);
  if(!previous?.isConnected || !previous.hasAttribute('data-position'))return;
  previous.replaceWith(placer(node,previous.dataset.position,previous));
}

function redistribuer() {
  if(typeof document==='undefined')return;
  const slots=[...document.querySelectorAll('nav > div > [data-position]')];
  if(slots.length!==37)return;
  const focused=document.activeElement;
  const plan=disposition(disponibles);
  const moved=[];
  for(const [i,old] of slots.entries()){
    if((old.dataset.key??null)===plan[i]){
      if(plan[i]===null)illustrer(old,i,plan);
      continue;
    }
    const mark=document.createComment('');
    const css={style:{translate:old.style.translate,clipPath:old.style.clipPath}};
    old.replaceWith(mark);
    moved.push({i,mark,css});
  }
  for(const {i,mark,css} of moved)mark.replaceWith(placer(disponibles.get(plan[i])??decoration(i,plan),i,css));
  if(focused?.isConnected && focused!==document.activeElement)focused.focus({preventScroll:true});
}

// Une absence explicite retire seulement sa propre tuile. Les relevés en échec
// n’entrent jamais dans la décision de placement.
export function retirer(id) {
  if(natifs.includes(id))return;
  ordre=null;
  retires.add(id);
  disponibles.delete(id);
  redistribuer();
}

// L’authentification et l’enregistrement appartiennent au client Réglages.
// Ici, aucune requête, uniquement l’affichage du tableau public ou de son aperçu.
export function appliquerPositions(value,rangs=null) {
  if(!Array.isArray(value) || value.length!==37 || value[18]!=='clock')return false;
  const seen=new Set();
  for(const id of value){
    if(id===null)continue;
    if((!reference.includes(id) && !ciel.includes(id) && id!=='date') || seen.has(id))return false;
    seen.add(id);
  }
  if(!natifs.every(id=>seen.has(id)))return false;
  if(ciel.some(id=>seen.has(id)) &&
    (seen.has('ram') || !seen.has('cpu') || !ciel.every(id=>seen.has(id))))return false;
  if(rangs!==null){
    if(!Array.isArray(rangs) || rangs.length!==37)return false;
    const total=value.filter(libre).length;
    const vus=new Set();
    for(const [i,n] of rangs.entries()){
      if(!libre(value[i])){if(n!==null)return false;continue}
      if(!Number.isInteger(n) || n<1 || n>total || vus.has(n))return false;
      vus.add(n);
    }
  }
  if(ordre && !rangs) {
    let rang=0;
    for(const [i,id] of value.entries()) {
      if(!libre(id))continue;
      rang++;
      if(ordre[i]!==rang)reaffectes.add(String(rang).padStart(2,'0'));
    }
  }
  ordre=rangs?.slice()??null;
  positions=value.slice();
  redistribuer();
  return true;
}
