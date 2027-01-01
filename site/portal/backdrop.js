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
      <linearGradient id="plate-face" x1=".32" y1=".025" x2=".68" y2=".975">
        <stop stop-color="#25282d"/>
        <stop offset=".39" stop-color="#1d2025"/>
        <stop offset="1" stop-color="#181b1f"/>
      </linearGradient>
      <linearGradient id="plate-edge" x1="0" y1="0" x2="0" y2="1">
        <stop stop-color="#393d43"/>
        <stop offset=".34" stop-color="#26292f"/>
        <stop offset="1" stop-color="#111316"/>
      </linearGradient>
      <path id="plate-cell" fill="url(#plate-face)" stroke="url(#plate-edge)"
        d="${cellOutline}"/>
      <path id="plate-finish" d="${cellOutline}" transform="scale(.985)"/>
      ${[0,1,2,3].map(i=>`<g id="plate-grain-${i}">
        <use href="#plate-cell" fill="url(#plate-tile-${i})"/>
        <use href="#plate-finish"/>
      </g>`).join('')}
      <radialGradient id="plate-halo" cx="0" cy="0" r="1">
        <stop stop-color="#b9c9d0" stop-opacity=".052"/>
        <stop offset=".56" stop-color="#363b41" stop-opacity=".02"/>
        <stop offset="1" stop-color="#05070a" stop-opacity=".17"/>
      </radialGradient>
      <radialGradient id="plate-soft" cx="0" cy="0" r="1">
        <stop stop-color="#bebcba" stop-opacity=".033"/>
        <stop offset=".55" stop-color="#22252a" stop-opacity=".012"/>
        <stop offset="1" stop-color="#07080a" stop-opacity=".14"/>
      </radialGradient>
      <radialGradient id="plate-a" href="#plate-halo" gradientTransform="translate(.25 .27) rotate(-32) scale(.8 1.05)"/>
      <radialGradient id="plate-b" href="#plate-soft" gradientTransform="translate(1.05 .66) rotate(37) scale(.78 1.25)"/>
      <radialGradient id="plate-c" href="#plate-halo" gradientTransform="translate(.57 -.21) rotate(15) scale(1.2 .78)"/>
      <radialGradient id="plate-d" href="#plate-soft" gradientTransform="translate(.43 .4) rotate(-38) scale(.96 1.1)"/>
      <radialGradient id="plate-e" href="#plate-halo" gradientTransform="translate(.86 .16) rotate(8) scale(.57 1.04)"/>
      <radialGradient id="plate-f" href="#plate-soft" gradientTransform="translate(-.14 .17) rotate(12) scale(.67 .92)"/>
      <radialGradient id="plate-g" href="#plate-soft" gradientTransform="translate(.17 .82) rotate(-23) scale(1.03 .68)"/>
      <radialGradient id="plate-h" href="#plate-halo" gradientTransform="translate(.68 .32) rotate(31) scale(1.15 .82)"/>
      <radialGradient id="plate-i" href="#plate-halo" gradientTransform="translate(.32 .01) rotate(27) scale(.47 1.25)"/>
      <radialGradient id="plate-j" href="#plate-soft" gradientTransform="translate(.53 .05) rotate(-14) scale(.89 1.25)"/>
      <radialGradient id="plate-k" href="#plate-halo" gradientTransform="translate(-.07 .58) rotate(-38) scale(.46 1.26)"/>
      <radialGradient id="plate-l" href="#plate-soft" gradientTransform="translate(.86 -.12) rotate(16) scale(1.21 .88)"/>
      <g id="plate-row"></g>
    </defs>
    <g id="plate-mesh"></g>
  </svg>`;
  const lines=layer.querySelector('#plate-row');
  const mesh=layer.querySelector('#plate-mesh');
  // Répartition stable sur 23 colonnes et 14 rangées. Chaque paire désigne
  // un grain (0 à 3) et un reflet fixe (a à l). Le plastique partage les
  // mêmes reflets. Aucun tirage à l’ouverture ni à chaque déplacement.
  const layout=[
    '3e0f2b3h1j0l3k2d3g0h1d0b2k1a3l1b0a1c3i1e2c0g1h',
    '1l3g0c2i3b2e1h0e1f2a3l1i3j0d2a3e2h0g2k0a3j2a0i',
    '3d0j2d3a1g0c3i2l3a0l1b2f0e2c3i1k0j3l1j3d2l1f0k',
    '2g3f1e2k3h1k0b1j2i3c0d1h3k0b2f3g2c0i2f1c0b3e1a',
    '3c1i2l3c0j2d3l2h3d1g2e3f2d1l3j0k1d3f1k0h3a2i0g',
    '2j3b0h1f3a1g0c1a0l3k1b0h3g0a2h3a2e0b2j1d0l3h1d',
    '0e1l2d3g2b0i3b2j3c2i0j2c1k2j3f0i1f3d1g0k3b2f2g',
    '3k0f1h0e1c2k1e0f1d3l1i3d0f1e2l3e2g0c3a1e0a1i3j',
    '1c2a3e2j3i0d3h2b3k0g2h0a2i3b0g1a0k3j2f0i2d3h0b',
    '0l1i0d1b2l1j0a1g2j1k3e1g0k2e3d2c1l0g1c3f1k2a3i',
    '1f2b3c2f3k0c3l2e0c3l0f2b3j1i0j1f3i2h3d2l0g3b0e',
    '0j1e0g1l2i1a0f1i2h1a3d0i2k3c2g0h1a0j1h3a1l2g3h',
    '1d2k3d2h0e3b2g3j0b3k2c1e3f1g0d1j2l3f2k0d2j0k0a',
    '1b3c1a0d2c1f0h1c2e0f3a2g0l2h0i3h2e0b2a3h1f3c2f'
  ].map(row=>row.match(/../g));
  const wrap=(index,length)=>(index%length+length)%length;
  let firstColumn, firstRow;
  // WebKit arrondit chaque répétition d'un <pattern> à pas fractionnaire.
  // Placer les rangées en unités entières, puis ajuster la plaque d'un bloc.
  function align({x,y,step,pitch}) {
    if(![x,y,step,pitch].every(Number.isFinite) || step<1 || pitch<1) return;
    const columns=Math.ceil(innerWidth/step)+3;
    const rows=Math.ceil(innerHeight/pitch)+4;
    // Le modulo de la translation retire des colonnes et des paires de
    // rangées entières. Garder leur indice dans le choix de l’échantillon.
    const column=-Math.trunc(x/step);
    const row=-2*Math.trunc(y/(2*pitch));
    if(lines.firstElementChild?.childElementCount!==columns || column!==firstColumn) {
      firstColumn=column;
      lines.innerHTML=layout.map((order,line)=>{
        const cells=Array.from({length:columns},(_,i)=>{
          const [grain,finish]=order[wrap(i+column,order.length)];
          return `<use href="#plate-grain-${grain}" x="${110*i}" fill="url(#plate-${finish})"/>`;
        });
        return `<g id="plate-line-${line}">${cells.join('')}</g>`;
      }).join('');
    }
    if(mesh.childElementCount!==rows || row!==firstRow) {
      firstRow=row;
      mesh.innerHTML=Array.from({length:rows},(_,i)=>
        `<use href="#plate-line-${wrap(i+row,layout.length)}" x="${55*(i%2)}" y="${95*i}"/>`).join('');
    }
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
  ['metal_texture','/portal/metal-texture.png'],
  ['carbone','/portal/carbone.png']
]);

// L’image opaque remplit le tracé existant. Les rainures, l’éclairage et
// les cartes sont sur d’autres couches. Aucun calcul de pixels à l’ouverture.
function nativePlate(layer,mode,material) {
  layer.dataset.mode=['fixe','balayage','balayage_libre','circuit','interieur'].includes(mode)?mode:'pulse';
  const file=textures.get(material);
  // Un changement de lumière ou de mouvement conserve la matière déjà chargée.
  if(file && layer.dataset.material===material) return;
  const cell=layer.querySelector('#plate-cell');
  cell.setAttribute('fill','url(#plate-face)');
  layer.querySelector('#plate-material')?.remove();
  layer.dataset.material='plastique';
  if(!file) return;
  // Circuit peut insérer un autre SVG avant la plaque.
  const defs=cell.closest('defs');
  const tiles=[0,1,2,3].map(i=>`<pattern id="plate-tile-${i}" patternUnits="userSpaceOnUse"
    x="-60" y="-60" width="120" height="120" viewBox="${i%2*176} ${i>1?176:0} 176 176">
    <use href="#plate-sample"/>
  </pattern>`);
  defs.insertAdjacentHTML('beforeend',`<g id="plate-material">
    <image id="plate-sample" width="352" height="352"/>${tiles.join('')}
  </g>`);
  const sample=defs.querySelector('#plate-sample');
  return new Promise(resolve=>{
    sample.onload=()=>{
      if(sample.isConnected) {
        // Le tracé hérite de sa case uniquement lorsque l’image est lisible.
        cell.removeAttribute('fill');
        layer.dataset.material=material;
      }
      resolve();
    };
    sample.onerror=()=>{sample.parentElement?.remove();resolve()};
    sample.setAttribute('href',file);
  });
}

export let backdropReady;
export function installBackdrop({mode,material,image,glow}={}) {
  const layer=document.getElementById('portal-backdrop')??makeBackdrop();
  layer.dataset.glow=['bleu','rouge','vert'].includes(glow)?glow:'jaune';
  const native=()=>nativePlate(layer,mode,material);
  let url;
  if(typeof image==='string' && image.trim()) {
    try {url=new URL(image,document.baseURI)} catch { /* Repli sur la plaque. */ }
  }
  const current=layer.querySelector('img');
  if(current && !current.hidden && current.src===url?.href) return;
  current?.remove();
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
