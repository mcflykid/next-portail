import {loadStyle} from '/portal/cache.js';

let sheet;
export function jacketStyles(owner) {
  if(!sheet?.isConnected) sheet=loadStyle('/portal/carousel.css',owner);
}

// Largeur / hauteur de chaque insert papier projeté depuis la caméra 3D.
const paper={bluray:.795302,box:.65105,album:.976442,book:.623861};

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
  if(Object.hasOwn(paper,kind)) {
    poster.classList.add('disc-case');
    poster.style.setProperty('--paper',paper[kind]);
  }
  poster.setAttribute('aria-hidden','true');
  const frame=part(poster,'support');
  if(kind==='album') part(frame,'disc');
  part(frame,'shell');
  return frame;
}

export function printCover(canvas,image) {
  canvas.getContext('2d').drawImage(image,0,0);
  const support=canvas.parentElement;
  const kind=support.parentElement.dataset.support;
  const ratio=image.width/image.height;
  // Ne pas changer le format du support pour une image panoramique.
  if(kind!=='album' && ratio>=.5 && ratio<=.9) support.style.setProperty('--ratio',ratio);
  if(!Object.hasOwn(paper,kind) || (kind==='album'?Math.abs(ratio-1)>.02:ratio<.5 || ratio>.9)) return;
  // Fond perdu sous la jaquette intacte. Retourner les bords comme un
  // rabat pour prolonger le motif sans étirer une ligne de pixels.
  const scale=ratio/paper[kind];
  const sides=scale<1;
  const edge=document.createElement('canvas');
  const w=edge.width=Math.round(144*paper[kind]);
  const h=edge.height=144;
  const ctx=edge.getContext('2d');
  if(sides) {
    const gap=Math.ceil(w*(1-scale)/2);
    ctx.setTransform(-1,0,0,1,w,0);
    ctx.drawImage(image,w-gap,0,w*scale,h);
    ctx.drawImage(image,gap-w*scale,0,w*scale,h);
  } else {
    const gap=Math.ceil(h*(1-1/scale)/2);
    ctx.setTransform(1,0,0,-1,0,h);
    ctx.drawImage(image,0,h-gap,w,h/scale);
    ctx.drawImage(image,0,gap-h/scale,w,h/scale);
  }
  support.querySelector('.shell').append(edge);
}

// Même échantillonnage pour Plex et les galeries, avant tout pli ou reflet.
// La clé contient la révision de la fiche et la place du visuel, jamais l’image.
const tints=new Map();

function swatch(image) {
  const tile=document.createElement('canvas');
  tile.width=tile.height=12;
  const ctx=tile.getContext('2d');
  ctx.drawImage(image,0,0,12,12);
  return ctx;
}

function sample(ctx) {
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

// Garder seulement la miniature avant la libération du bitmap. La lecture
// synchrone des pixels peut attendre la fin du mouvement de la fenêtre.
export function prepareColor(image,key) {
  const cacheable=typeof key==='string' && key.length>0 && key.length<=96;
  if(cacheable && tints.has(key)) {
    const color=tints.get(key);
    tints.delete(key);
    tints.set(key,color);
    return ()=>color;
  }
  let ctx;
  try {ctx=swatch(image)} catch {return ()=>null}
  return ()=>{
    let color;
    try {color=sample(ctx)} catch {return null}
    if(cacheable) {
      if(tints.size>=64) tints.delete(tints.keys().next().value);
      tints.set(key,color);
    }
    return color;
  };
}

export function artworkColor(image,key) {
  return prepareColor(image,key)();
}
