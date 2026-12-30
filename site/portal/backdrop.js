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
  align({x:innerWidth/2,y:innerHeight/2,step:110,pitch:95});
  window.addEventListener('portal-geometry',({detail})=>align(detail??{}));
  const pause=()=>layer.toggleAttribute('data-paused',document.hidden);
  document.addEventListener('visibilitychange',pause);
  pause();
  document.body.prepend(layer);
  return layer;
}

export function installBackdrop({mode='pulse',image}={}) {
  const layer=document.getElementById('portal-backdrop')??makeBackdrop();
  layer.dataset.mode=['fixe','balayage'].includes(mode)?mode:'pulse';
  layer.querySelector('img')?.remove();
  if(typeof image!=='string' || !image.trim()) return;
  let url;
  try { url=new URL(image,document.baseURI) } catch { return }
  if(url.origin!==location.origin || url.protocol!==location.protocol || url.username || url.password) return;
  // Le motif reste en place jusqu'au chargement réussi du fond personnel.
  const photo=new Image();
  photo.alt='';
  photo.hidden=true;
  photo.onload=()=>{
    if(!photo.isConnected) return;
    layer.dataset.mode='image';
    photo.hidden=false;
  };
  photo.onerror=()=>photo.remove();
  layer.append(photo);
  photo.src=url.href;
}
