import {appliquerDecor} from './grille.js';
import {installBackdrop} from './backdrop.js';
// Ce module ne lit que les champs publics du catalogue déjà chargé.
const root=document.documentElement;
const light=matchMedia('(prefers-color-scheme: light)');
const color=value=>/^#[0-9a-f]{6}$/i.test(value);
const id=value=>typeof value==='string' && /^[a-z0-9][a-z0-9-]{0,47}$/.test(value);
export const categories=[];
export const shortcuts=[];
export let samplePlayers=false;

export function configure(catalog,decor) {
  const clock=catalog.find(m=>m.id==='clock');
  const view=clock?.interface;
  samplePlayers=view?.apercu_lectures===true && catalog.some(m=>
    m.id==='plex' && m.url==='https://plex.example.invalid/');
  let settings=view?.apparence;
  // La grille autorise déjà le nouveau thème pendant la publication du catalogue.
  if(decor!==undefined)settings={...settings,theme_decor:decor};
  appliquerDecor(settings?.theme_decor===undefined?'espace':settings.theme_decor);
  if(settings) {
    if(typeof settings.titre==='string' && settings.titre.trim()) {
      document.title=settings.titre;
    }
    if(color(settings.fond)) root.style.setProperty('--bg',settings.fond);
    if(color(settings.accent)) root.style.setProperty('--accent',settings.accent);
    for(const [field,variable] of [['flou_px','--blur'],['espacement_px','--spacing']]) {
      const px=settings[field];
      if(Number.isInteger(px) && px>=0 && px<=64) root.style.setProperty(variable,px+'px');
    }
    if(settings.animations===false) root.dataset.motion='off';
  }
  const photo=clock?.background && '/modules/clock/'+clock.background;
  const preview=view?.apercu_matieres===true && !photo;
  // En démo uniquement, comparer les fonds sans toucher au YAML ni aux cartes.
  function background() {
    const choice=preview
      ? /^#(plastique|metal_brosse|metal_texture|carbone)(?:\/(pulse|balayage|balayage_libre|fixe))?$/.exec(location.hash)
      : null;
    installBackdrop({
      mode:choice?.[2]??settings?.animation_fond,
      material:choice?.[1]??settings?.matiere_fond,
      glow:settings?.couleur_lueur,
      image:photo
    });
  }
  background();
  // La grille fonctionne aussi en cas d'échec de cette couche facultative.
  window.addEventListener('portal-grid-ready',()=>{
    import('./identite.js').then(({identite})=>identite(clock?.brand))
      .catch(()=>console.warn('Signature indisponible'));
    import('./lumiere.js').then(({installer})=>installer(()=>settings?.theme_decor))
      .catch(()=>console.warn('Couche graphique indisponible'));
  },{once:true});
  if(preview) window.addEventListener('hashchange',background);
  window.addEventListener('portal-appearance',({detail})=>{
    if(!detail || typeof detail!=='object') return;
    if(detail.animations===false) root.dataset.motion='off';
    else if(detail.animations===true) delete root.dataset.motion;
    settings={...settings,...detail};
    if (typeof detail.titre === 'string' && detail.titre.trim()) document.title = detail.titre;
    theme();
    appliquerDecor(settings.theme_decor);
    background();
  });
  function theme() {
    root.dataset.theme=settings?.theme==='clair' || (settings?.theme==='auto' && light.matches)?'clair':'sombre';
  }
  theme();
  light.addEventListener('change',theme);
  if(!Array.isArray(view?.categories)) return;
  for(const entry of view.categories) {
    if(id(entry?.id) && typeof entry.nom==='string' && Number.isInteger(entry.ordre)) categories.push(entry);
  }
  categories.sort((a,b)=>a.ordre-b.ordre);
  const known=new Set(catalog.map(m=>m.id));
  for(const link of Array.isArray(view.raccourcis)?view.raccourcis:[]) {
    if(!id(link?.id) || known.has(link.id) || typeof link.nom!=='string' || !link.nom.trim() ||
        !categories.some(c=>c.id===link.categorie) || !Number.isInteger(link.ordre)) continue;
    try {
      const url=new URL(link.url);
      if(!['http:','https:'].includes(url.protocol) || url.username || url.password || url.search || url.hash) continue;
      shortcuts.push({id:link.id,name:link.nom,url:url.href,access:'web',category:link.categorie,
        order:link.ordre,portrait:link.portrait,short:link.compact,shortcut:true});
      known.add(link.id);
    } catch { /* Aucun lien défectueux dans la grille. */ }
  }
}

export function personalize(node,module) {
  node.dataset.key=module.id;
  if(color(module.color)) {
    node.style.setProperty('--module-color',module.color);
  }
}

const labels={fresh:'À jour',stale:'Relevé ancien',partial:'Données partielles',
  unavailable:'Données indisponibles',waiting:'En attente',unconfigured:'Non configuré'};
export function status(data,id,source=id,sample) {
  // Une rubrique n'hérite pas du bilan de ses voisines dans la même fiche.
  const info=data.status?.[id] ?? (sample ? undefined : data.status?.[source]);
  let state=info?.state;
  let success=info?.lastSuccess;
  // Garder aussi l'absence explicite de dernière réussite.
  const empty=state==='waiting' || state==='unconfigured' || state==='unavailable';
  if(!empty && sample) {
    success??=sample.at;
    if(sample.expired || sample.at==null) state='unavailable';
    else if(data.offline) state='stale';
    else if(state==='partial' || (sample.partial && state!=='stale')) state='partial';
    else if(sample.stale) state='stale';
    else state??='fresh';
  } else if(!empty) {
    success??=data.observed?.[source] ?? data.stale?.[source];
    if(data.expiredSamples?.has(source)) state='unavailable';
    else if(data.stale?.[source]!=null) state='stale';
  }
  const label=sample?.expired?'Relevé expiré':Object.hasOwn(labels,state)?labels[state]:'';
  return {label,state,success,attempt:info?.attempt};
}
