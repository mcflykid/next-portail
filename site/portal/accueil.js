import radial from './radial.js';
import {cellOutline} from './backdrop.js';
import {welcome} from './onde.js';

export function accueil(grid) {
  // Garde le trait et son halo vers l’extérieur du chemin. Aucun voile intérieur.
  const defs=document.querySelector('#portal-backdrop defs');
  const svg='http://www.w3.org/2000/svg';
  const clip=document.createElementNS(svg,'clipPath');
  clip.id='halo-exterieur';
  clip.setAttribute('clipPathUnits','objectBoundingBox');
  const path=document.createElementNS(svg,'path');
  path.setAttribute('clip-rule','evenodd');
  path.setAttribute('d','M-150-150H150V150H-150Z '+cellOutline);
  path.setAttribute('transform','translate(.5 .5) scale('+(.991/104)+' '+(.991/116)+')');
  clip.append(path);
  defs.append(clip);
  const decoration=clip.cloneNode(false);
  decoration.id='hex-decoupe';
  const face=path.cloneNode(false);
  face.setAttribute('d',cellOutline);
  face.setAttribute('transform','translate(.5 .5) scale('+(.980/104)+' '+(.980/116)+')');
  decoration.append(face);
  defs.append(decoration);
  radial(true);
  window.addEventListener('portal-geometry',()=>radial(true));
  window.dispatchEvent(new Event('portal-grid-ready'));
  return welcome(grid);
}
