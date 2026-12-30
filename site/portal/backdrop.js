// Même profil arrondi pour la plaque et les tuiles actives.
export const cellOutline='M-5.5 -54.7a11 11 0 0 1 11 0l39.1 22.575a11 11 0 0 1 5.5 9.525 v45.2a11 11 0 0 1-5.5 9.525L5.5 54.7a11 11 0 0 1-11 0l-39.1-22.575 a11 11 0 0 1-5.5-9.525v-45.2a11 11 0 0 1 5.5-9.525Z';

// Les faces opaques se répètent au-dessus de la lumière, sans animation
// ni filtre sur les alvéoles. Un seul tracé pour toute la plaque.
function makeBackdrop() {
  const layer=document.createElement('div');
  layer.id='portal-backdrop';
  layer.setAttribute('aria-hidden','true');
  layer.innerHTML=`<svg width="100%" height="100%" focusable="false">
    <defs>
      <linearGradient id="plate-face" x1=".35" y1="0" x2=".65" y2="1">
        <stop stop-color="#23262b"/>
        <stop offset=".45" stop-color="#1d2025"/>
        <stop offset="1" stop-color="#191c20"/>
      </linearGradient>
      <linearGradient id="plate-edge" x1="0" y1="0" x2="0" y2="1">
        <stop stop-color="#393d43"/>
        <stop offset=".34" stop-color="#26292f"/>
        <stop offset="1" stop-color="#111316"/>
      </linearGradient>
      <path id="plate-cell" fill="url(#plate-face)" stroke="url(#plate-edge)"
        d="${cellOutline}"/>
      <g id="plate-row"></g>
    </defs>
    <g id="plate-mesh"></g>
  </svg>`;
  const row=layer.querySelector('#plate-row');
  const mesh=layer.querySelector('#plate-mesh');
  // WebKit arrondit chaque répétition d'un <pattern> à pas fractionnaire.
  // Placer les rangées en unités entières, puis ajuster la plaque d'un bloc.
  function align({x,y,step,pitch}) {
    if(![x,y,step,pitch].every(Number.isFinite) || step<1 || pitch<1) return;
    const columns=Math.ceil(innerWidth/step)+3;
    const rows=Math.ceil(innerHeight/pitch)+4;
    if(row.childElementCount!==columns) row.innerHTML=Array.from({length:columns},
      (_,i)=>`<use href="#plate-cell" x="${110*i}"/>`).join('');
    if(mesh.childElementCount!==rows) mesh.innerHTML=Array.from({length:rows},
      (_,i)=>`<use href="#plate-row" x="${55*(i%2)}" y="${95*i}"/>`).join('');
    const left=x%step-step, top=y%(2*pitch)-2*pitch;
    mesh.setAttribute('transform',`translate(${left} ${top}) scale(${step/110} ${pitch/95})`);
  }
  window.addEventListener('portal-geometry',({detail})=>align(detail??{}));
  const pause=()=>layer.toggleAttribute('data-paused',document.hidden);
  document.addEventListener('visibilitychange',pause);
  pause();
  document.body.prepend(layer);
  return layer;
}

const textures=new Map([
  ['metal_brosse','/portal/metal-brosse.png'],
  ['metal_texture','/portal/metal-texture.png']
]);

// L’image opaque remplit le tracé existant. Les rainures, l’éclairage et
// les cartes sont sur d’autres couches. Aucun calcul de pixels à l’ouverture.
function nativePlate(layer,mode,material) {
  layer.dataset.mode=['fixe','balayage'].includes(mode)?mode:'pulse';
  const file=textures.get(material);
  if(!file) return;
  const defs=layer.querySelector('defs');
  defs.insertAdjacentHTML('beforeend',`<pattern id="plate-material" patternUnits="userSpaceOnUse"
    x="-60" y="-60" width="120" height="120" viewBox="0 0 192 192">
    <image width="192" height="192" />
  </pattern>`);
  const sample=defs.querySelector('#plate-material image');
  return new Promise(resolve=>{
    sample.onload=()=>{
      if(sample.isConnected) {
        defs.querySelector('#plate-cell').setAttribute('fill','url(#plate-material)');
        layer.dataset.material=material;
      }
      resolve();
    };
    sample.onerror=()=>{sample.parentElement?.remove();resolve()};
    sample.setAttribute('href',file);
  });
}

export let backdropReady;
export function installBackdrop({mode,material,image}={}) {
  const layer=document.getElementById('portal-backdrop')??makeBackdrop();
  layer.querySelector('img')?.remove();
  layer.querySelector('#plate-cell').setAttribute('fill','url(#plate-face)');
  layer.querySelector('#plate-material')?.remove();
  layer.dataset.material='plastique';
  const native=()=>nativePlate(layer,mode,material);
  let url;
  if(typeof image==='string' && image.trim()) {
    try {url=new URL(image,document.baseURI)} catch { /* Repli sur la plaque. */ }
  }
  if(!url || url.origin!==location.origin || url.protocol!==location.protocol || url.username || url.password) {
    backdropReady=native();
    return;
  }
  // Une photo personnelle désactive toute lumière et évite même de lire le métal.
  layer.dataset.mode='image';
  const photo=new Image();
  photo.alt='';
  photo.hidden=true;
  backdropReady=new Promise(resolve=>{
    photo.onload=()=>{photo.hidden=false;resolve()};
    photo.onerror=()=>{
      const current=photo.isConnected;
      photo.remove();
      resolve(current ? native() : undefined);
    };
  });
  layer.append(photo);
  photo.src=url.href;
}
