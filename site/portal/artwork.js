import {loadStyle} from '/portal/cache.js';

let sheet;
export function jacketStyles(owner) {
  if(!sheet?.isConnected) sheet=loadStyle('/portal/carousel.css',owner);
}

// Une seule géométrie pour une jaquette de galerie et une lecture Plex.
// Le canevas de la fiche vient au-dessus de la coque vide, sans réencodage.
export function jacket(parent,kind) {
  const part=(owner,name)=>{
    const node=document.createElement('div');
    node.className=name;
    owner.append(node);
    return node;
  };
  if(!sheet?.isConnected) jacketStyles('plex');
  const poster=part(parent,'poster');
  poster.dataset.support=kind;
  if(['bluray','box','album'].includes(kind)) poster.classList.add('disc-case');
  poster.setAttribute('aria-hidden','true');
  const frame=part(poster,'support');
  if(kind==='album') part(frame,'disc');
  part(frame,'shell');
  return frame;
}

// Même échantillonnage pour Plex et les galeries, avant tout pli ou reflet.
// La clé contient la révision de la fiche et la place du visuel, jamais l’image.
const tints=new Map();

function sample(image) {
  const tile=document.createElement('canvas');
  tile.width=tile.height=12;
  const ctx=tile.getContext('2d');
  ctx.drawImage(image,0,0,12,12);
  const pixels=ctx.getImageData(0,0,12,12).data;
  const bins=new Map();
  for(let i=0;i<pixels.length;i+=4) {
    const [r,g,b]=pixels.subarray(i,i+3);
    const chroma=Math.max(r,g,b)-Math.min(r,g,b);
    if(chroma<24) continue;
    const key=(r>>6)*16+(g>>6)*4+(b>>6);
    const bin=bins.get(key)||[0,0,0,0];
    bin[0]+=chroma; bin[1]+=r*chroma; bin[2]+=g*chroma; bin[3]+=b*chroma;
    bins.set(key,bin);
  }
  const best=[...bins.values()].sort((a,b)=>b[0]-a[0])[0];
  if(!best) return null;
  const rgb=best.slice(1).map(v=>Math.min(255,Math.round(95+v/best[0]*.63)));
  return 'rgb('+rgb.join(' ')+')';
}

export function artworkColor(image,key) {
  const cacheable=typeof key==='string' && key.length>0 && key.length<=96;
  if(cacheable && tints.has(key)) {
    const color=tints.get(key);
    tints.delete(key);
    tints.set(key,color);
    return color;
  }
  let color;
  try {color=sample(image)} catch {return null}
  if(cacheable) {
    if(tints.size>=64) tints.delete(tints.keys().next().value);
    tints.set(key,color);
  }
  return color;
}
