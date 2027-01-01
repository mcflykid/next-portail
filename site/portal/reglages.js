// Réglages privés du lot de raccord. Les cartes restent gérées par le cœur.
import {appliquerPositions} from './grille.js';
import {deverrouiller,valide} from './placement.js';
import {circuit} from './circuit.js';
import {node,action} from './components.js';

const materials = {plastique:'Plastique', metal_brosse:'Métal brossé', metal_texture:'Métal texturé', carbone:'Carbone'};
const lights = {pulse:'Pulse', balayage:'Balayage', balayage_libre:'Balayage libre', circuit:'Circuit', interieur:'Lueur intérieure', fixe:'Fixe'};
const glows = {jaune:'Jaune', bleu:'Bleu', rouge:'Rouge', vert:'Vert'};
const base = '/api/reglages';
const https = () => location.protocol === 'https:';
const opaque = s => typeof s === 'string' && /^[A-Za-z0-9_-]{43}$/.test(s);
// Sur les anciens WebKit, AbortSignal.timeout et AbortSignal.any manquent.
// Comme readPortal, garder le délai actif jusqu'à la fin du corps JSON.
function limite(ms,parent) {
  const controller=new AbortController();
  const stop=()=>controller.abort();
  if(parent?.aborted) stop();
  else parent?.addEventListener('abort',stop,{once:true});
  const timer=setTimeout(stop,ms);
  return {signal:controller.signal,fin(){
    clearTimeout(timer);
    parent?.removeEventListener('abort',stop);
  }};
}
// La liste de collections et leurs intitulés restent dans la réponse privée.
function catalogue(themes,selection) {
  if (!Array.isArray(themes)) throw new Error();
  const ids = new Set();
  const choix = themes.map(entry => {
    const {id,nom}=entry ?? {};
    if (typeof id!=='string' || !/^[a-z][a-z0-9-]{0,31}$/.test(id) || ids.has(id) ||
        typeof nom!=='string' || !nom.trim()) throw new Error();
    ids.add(id);
    return {id,nom};
  });
  if (ids.size ? !ids.has(selection) : selection !== null) throw new Error();
  return choix;
}
export function forPatch(valeurs,choixExplicite) {
  const champs = {...valeurs};
  if (!choixExplicite || champs.theme_decor===null) delete champs.theme_decor;
  return champs;
}
export function validate(data) {
  const values = data?.valeurs;
  if (!opaque(data?.revision) || !opaque(data.csrf) || !values || Object.keys(values).length !== 5 ||
      !valide(data) || !Number.isInteger(data.reste_ms) || data.reste_ms<1 || data.reste_ms>300000 ||
      typeof values.couleur_lueur !== 'string' || !Object.hasOwn(glows, values.couleur_lueur) ||
      typeof values.animations !== 'boolean' || typeof values.matiere_fond !== 'string' ||
      typeof values.animation_fond !== 'string' || !Object.hasOwn(materials, values.matiere_fond) ||
      !Object.hasOwn(lights, values.animation_fond)) throw new Error();
  const themes = catalogue(data.themes,values.theme_decor);
  return {valeurs:{...values},themes,positions:data.positions.slice(),libres:data.libres.slice(),
    csrf:data.csrf,revision:data.revision,reste_ms:data.reste_ms};
}

function apply({matiere_fond,animation_fond,couleur_lueur,theme_decor,animations}) {
  const detail = {matiere_fond,animation_fond,couleur_lueur,theme_decor,animations};
  window.dispatchEvent(new CustomEvent('portal-appearance',{detail}));
}

export function detailView({list, signal, content}) {
  const view = node(list, 'div', 'reg-view');
  const body = node(view, 'div', 'reg-body');
  const status = node(view, 'div', 'reg-status');
  status.setAttribute('role','status');
  status.setAttribute('aria-live','polite');
  const live = () => !signal.aborted && view.isConnected;
  let busy = false;

  function clear(message = '') {
    body.replaceChildren();
    content.scrollTop = 0;
    status.textContent = message;
  }

  function help(disabled) {
    clear();
    const card = node(body,'div','reg-intro');
    node(card,'div','reg-lock').setAttribute('aria-hidden','true');
    if (!disabled && !https()) {
      node(card,'h3','','HTTPS requis');
      node(card,'p','','Ouvrez le portail en HTTPS pour accéder aux réglages.');
      return;
    }
    node(card,'h3','',disabled ? 'Accès non configuré' : 'Réglages indisponibles');
    node(card,'p','',disabled ? 'Demandez au propriétaire du portail de configurer l’accès aux réglages.' :
      'Impossible de vérifier l’accès. Réessayez dans un instant.');
    if (!disabled) action(card,'Réessayer',() => request('GET'),'reg-btn reg-main').focus();
  }

  function login(message) {
    clear(message);
    const form = node(body,'form','reg-login');
    form.method = 'post';
    form.autocomplete = 'off';
    const intro = node(form,'div','reg-intro');
    node(intro,'div','reg-lock').setAttribute('aria-hidden','true');
    node(intro,'h3','','Connexion');
    node(intro,'p','','Connectez-vous pour personnaliser le portail.');
    function field(name,type) {
      const label = node(form,'label','reg-field',name);
      const input = node(label,'input');
      input.type = type;
      input.required = true;
      input.autocomplete = 'off';
      input.autocapitalize = 'none';
      input.spellcheck = false;
      return input;
    }
    const user = field('Identifiant','text');
    const passwordField = field('Mot de passe','password');
    const submit = node(form,'button','reg-btn reg-main','Se connecter');
    submit.type = 'submit';
    form.onsubmit = event => {
      event.preventDefault();
      if (busy) return;
      const payload = JSON.stringify({utilisateur:user.value,mot_de_passe:passwordField.value});
      form.reset();
      request('POST','/login',payload);
    };
    user.focus({preventScroll:true});
  }

  function appearance({valeurs,themes,positions,libres,csrf,revision,reste_ms}, message, debut) {
    clear(message);
    const form = node(body,'form','reg-appearance');
    const next = {...valeurs};
    let choixExplicite=false;
    function choices(key,title,options) {
      const field = node(form,'fieldset','reg-group');
      node(field,'legend','',title);
      const group = node(field,'div','reg-options reg-'+key);
      for (const [value,name] of Object.entries(options)) {
        const label = node(group,'label','reg-option');
        const input = node(label,'input');
        input.type = 'radio';
        input.name = key;
        input.value = value;
        input.checked = next[key] === value;
        input.onchange = () => {next[key] = value};
        node(label,'i','reg-'+value).setAttribute('aria-hidden','true');
        node(label,'span','',name);
      }
    }
    choices('matiere_fond','Matière du fond',materials);
    if (themes.length) {
      const field = node(form,'label','reg-field','Décor des cases libres');
      field.style.minWidth = '0';
      const select = node(field,'select','reg-btn reg-logout');
      select.name = 'theme_decor';
      Object.assign(select.style,{display:'block',width:'100%',colorScheme:'dark'});
      for (const {id,nom} of themes) {
        const option = node(select,'option');
        option.textContent = nom;
        option.value = id;
        option.selected = next.theme_decor === id;
      }
      select.onchange = () => {
        next.theme_decor=select.value;
        choixExplicite=select.value!==valeurs.theme_decor;
      };
    }
    choices('animation_fond','Éclairage du fond',lights);
    choices('couleur_lueur','Couleur de la lueur',glows);
    const motion = node(form,'label','reg-motion');
    node(motion,'span','','Animations du portail');
    const enabled = node(motion,'input');
    enabled.type = 'checkbox';
    enabled.setAttribute('role','switch');
    enabled.checked = next.animations;
    enabled.onchange = () => {next.animations = enabled.checked};
    const edit = action(form,'Déverrouiller la grille',()=>{
      if(busy)return;
      if(!save.disabled){
        status.textContent='Enregistrez d’abord les changements d’apparence.';
        save.focus();
        return;
      }
      // La fermeture de la fiche lance l'édition. Sa durée de vie est celle
      // de la session confirmée, distincte du signal de cette fenêtre.
      const reste=delai(reste_ms,debut);
      if(!reste) return request('GET');
      const session={positions,libres,revision,csrf,...limite(reste)};
      if(!deverrouiller(session,enregistrer,view.closest('dialog'))) {
        session.fin();
        status.textContent='La grille a changé. Rechargez la page pour la modifier.';
      } else edit.disabled=true;
    },'reg-btn reg-unlock');
    const buttons = node(form,'div','reg-actions');
    action(buttons,'Se déconnecter',() => request('POST','/logout','{}',csrf),'reg-btn reg-logout');
    const save = node(buttons,'button','reg-btn reg-main','Enregistrer');
    save.type = 'submit';
    save.disabled = true;
    form.onchange = () => {
      save.disabled = Object.keys(next).every(k => next[k] === valeurs[k]);
      status.textContent = '';
    };
    form.onsubmit = event => {
      event.preventDefault();
      if (!busy && !save.disabled) request('PATCH','',JSON.stringify({valeurs:forPatch(next,choixExplicite),revision}),csrf);
    };
    form.querySelector('input:checked').focus({preventScroll:true});
  }

  async function request(method, route = '', payload, csrf, notice = '') {
    if (busy || signal.aborted) return;
    // En HTTP, seul le GET anonyme du diagnostic « accès non configuré » est utile.
    const secure = https();
    if (!secure && (location.protocol !== 'http:' || method !== 'GET' || route || payload || csrf)) return help(false);
    busy = true;
    body.inert = true;
    status.textContent = method === 'PATCH' ? 'Enregistrement…' : 'Vérification…';
    const headers = {Accept:'application/json'};
    if (payload) headers['Content-Type'] = 'application/json';
    if (csrf) headers['X-CSRF-Token'] = csrf;
    let result, data;
    const debut={mur:Date.now(),mono:performance.now()};
    const attente=limite(10000,signal);
    try {
      result = await fetch(base + route, {
        method, headers, body:payload, cache:'no-store',
        ...(secure ? {credentials:'same-origin'} : {credentials:'omit',referrerPolicy:'no-referrer'}),
        redirect:'error', signal:attente.signal
      });
      if (secure && result.status === 200 && route !== '/logout') data = validate(await result.json());
    } catch {
      result = null;
    } finally {
      attente.fin();
      busy = false;
      body.inert = false;
    }
    if (!live()) return;
    if (result?.status === 404) return help(true);
    if (!secure) return help(false);
    if (result?.status === 429) {
      if (!body.children.length) help(false);
      status.textContent = 'Trop de tentatives. Réessayez plus tard.';
      return;
    }
    if (result?.status === 401) return login(route === '/login' ? 'Connexion refusée.' :
      csrf ? 'Session expirée. Reconnectez-vous.' : '');
    if (result?.status === 204 && route === '/logout') return login('Déconnexion réussie.');
    if (result?.status === 409 && method === 'PATCH') {
      return request('GET','',undefined,undefined,'Les réglages ont changé. Vérifiez les valeurs actualisées.');
    }
    if (!data || !delai(data.reste_ms,debut)) return help(false);
    if (method === 'PATCH') apply(data.valeurs);
    appearance(data,method === 'PATCH' ? 'Réglages enregistrés.' : notice,debut);
  }
  signal.addEventListener('abort',() => {
    body.querySelectorAll('input[type=text],input[type=password]').forEach(input => {input.value = ''});
    body.inert = true;
  },{once:true});
  request('GET');
}

export function delai(duree,debut) {
  const age=Math.max(0,Date.now()-debut.mur,performance.now()-debut.mono);
  return Math.max(0,Math.floor(duree-age));
}

// undefined tant que l'ordre public n'a pas été chargé. Une démo statique
// peut avoir une projection valide sans fournir le repère du service.
let repere;
function reperePublic(response) {
  const value=response.headers?.get('X-Portal-Grid');
  return /^[a-f0-9]{64}$/.test(value) ? value : null;
}

export async function enregistrer(plan,{csrf,signal}) {
  if(!https() || !valide(plan) || !opaque(plan.revision) || !opaque(csrf) || signal.aborted) throw new Error();
  const positions=plan.positions.slice(),libres=plan.libres.slice();
  const attente=limite(10000,signal);
  try {
    const response=await fetch(base,{
      method:'PATCH',credentials:'same-origin',cache:'no-store',redirect:'error',
      headers:{Accept:'application/json','Content-Type':'application/json','X-CSRF-Token':csrf},
      signal:attente.signal,body:JSON.stringify({positions,libres,revision:plan.revision})
    });
    if(response.status!==200 || attente.signal.aborted) throw new Error();
    const saved=validate(await response.json());
    if(attente.signal.aborted || positions.some((v,i)=>v!==saved.positions[i]) ||
       libres.some((v,i)=>v!==saved.libres[i])) throw new Error();
    repere=reperePublic(response);
    return {positions:saved.positions,libres:saved.libres};
  } finally {attente.fin()}
}

export async function initialise() {
  let scheduled;
  function refreshCircuit(){
    cancelAnimationFrame(scheduled);
    scheduled=requestAnimationFrame(()=>{
      const host=document.getElementById('portal-backdrop');
      if(host?.dataset.mode!=='circuit'){
        host?.querySelector('#pistes')?.remove();
        return;
      }
      circuit();
    });
  }
  window.addEventListener('portal-grid-ready',()=>{
    window.addEventListener('portal-geometry',refreshCircuit);
    window.addEventListener('portal-appearance',refreshCircuit);
    refreshCircuit();
  },{once:true});
  return lirePositions();
}

async function lirePositions() {
  const attente=limite(2500);
  try {
    const response=await fetch('/api/positions',{credentials:'omit',cache:'no-store',redirect:'error',
      signal:attente.signal,headers:{Accept:'application/json'}});
    // Les anciennes projections statiques n'ont pas de service de placement.
    // Une indisponibilité temporaire (réseau, 5xx) conserve la prochaine tentative.
    if(response.status===404 && !attente.signal.aborted && repere===undefined)repere=null;
    if(response.status!==200) return false;
    const data=await response.json();
    if(attente.signal.aborted || repere!==undefined || document.querySelector('dialog[open],dialog[data-placement],body[data-placement]') ||
       !data || Object.keys(data).length!==1 || !appliquerPositions(data.positions))return false;
    repere=reperePublic(response);
    return true;
  } catch {return false} // L'ordre de référence demeure utilisable sans projection publique.
  finally {attente.fin()}
}

export async function grilleModifiee() {
  if(repere===undefined) {
    await lirePositions();
    return false;
  }
  if(!repere || document.querySelector('dialog[data-placement],body[data-placement]'))return false;
  const courant=repere;
  const attente=limite(2500);
  try {
    const response=await fetch('/api/positions',{method:'HEAD',credentials:'omit',cache:'no-store',
      redirect:'error',signal:attente.signal});
    const next=reperePublic(response);
    return !attente.signal.aborted && response.status===200 && !!next && repere===courant &&
      next!==courant && !document.querySelector('dialog[data-placement],body[data-placement]');
  } catch {return false}
  finally {attente.fin()}
}
