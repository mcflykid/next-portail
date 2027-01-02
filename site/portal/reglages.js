// Réglages privés du lot de raccord. Les cartes restent gérées par le cœur.
import {appliquerPositions} from './grille.js';
import {aLaReprise,debutPrive,restePrive,surDeconnexion} from './cache.js';
import {deverrouiller,valide} from './placement.js';
import {circuit} from './circuit.js';
import {node,action,title as sectionTitle} from './components.js';

const materials = {plastique:'Plastique', metal_brosse:'Métal brossé', metal_texture:'Métal texturé', carbone:'Carbone'};
const lights = {pulse:'Pulse', balayage:'Balayage', balayage_libre:'Balayage libre', circuit:'Circuit', interieur:'Lueur intérieure', fixe:'Fixe'};
const validTitle = value => typeof value === 'string' && value.trim() &&
  [...value].length <= 120 && !/\p{Cc}/u.test(value);
const glows = {jaune:'Jaune', bleu:'Bleu', rouge:'Rouge', vert:'Vert'};
const measures = {cpu:'CPU',ram:'RAM',stockage:'Stockage'};
const fixed = new Set(['clock','settings','alerts','weather','cpu','ram','storage','raid','additions']);
const base = '/api/reglages';
const validColor = value => typeof value === 'string' && /^#[0-9a-f]{6}$/i.test(value);
const validPixels = value => Number.isInteger(value) && value>=0 && value<=64;
const validStyle = ({fond,accent,flou_px,espacement_px}) =>
  validColor(fond) && validColor(accent) && validPixels(flou_px) && validPixels(espacement_px);

function validThreshold(row) {
  return row && Object.hasOwn(measures,row.mesure) &&
    Number.isInteger(row.avertissement) && Number.isInteger(row.critique) &&
    row.avertissement >= 0 && row.avertissement < row.critique && row.critique <= 100;
}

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
  return {signal:controller.signal,stop,fin(){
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
  delete champs.theme;
  if (!choixExplicite || champs.theme_decor===null) delete champs.theme_decor;
  return champs;
}
export function validate(data) {
  const values = data?.valeurs;
  const count = values && Object.keys(values).length;
  if (!opaque(data?.revision) || !opaque(data.csrf) || ![5,7,11].includes(count) ||
      (count === 11 && !validStyle(values)) ||
      (count >= 7 && (!validTitle(values.titre) || !['auto','clair','sombre'].includes(values.theme))) ||
      (Object.hasOwn(data,'raid_declare') && typeof data.raid_declare !== 'boolean') ||
      !valide(data) || !Number.isInteger(data.reste_ms) || data.reste_ms<1 || data.reste_ms>300000 ||
      typeof values.couleur_lueur !== 'string' || !Object.hasOwn(glows, values.couleur_lueur) ||
      typeof values.animations !== 'boolean' || typeof values.matiere_fond !== 'string' ||
      typeof values.animation_fond !== 'string' || !Object.hasOwn(materials, values.matiere_fond) ||
      !Object.hasOwn(lights, values.animation_fond)) throw new Error();
  const themes = catalogue(data.themes,values.theme_decor);
  const thresholds = data.seuils_alertes === undefined ? [] : data.seuils_alertes;
  const modules = data.affichage === undefined ? [] : data.affichage;
  if (!Array.isArray(thresholds) || !thresholds.every(validThreshold) ||
      new Set(thresholds.map(row=>row.mesure)).size !== thresholds.length ||
      !Array.isArray(modules) || !modules.every(row=>row && typeof row.afficher==='boolean' &&
        typeof row.id==='string' && data.positions.includes(row.id) && !fixed.has(row.id)) ||
      new Set(modules.map(row=>row.id)).size !== modules.length) throw new Error();
  const valeurs = {...values};
  if (Object.hasOwn(valeurs,'theme')) valeurs.theme='sombre';
  return {valeurs,themes,positions:data.positions.slice(),libres:data.libres.slice(),
    thresholds,raidDeclare:data.raid_declare,csrf:data.csrf,revision:data.revision,reste_ms:data.reste_ms};
}

function apply(valeurs) {
  const detail = {...valeurs};
  delete detail.theme;
  window.dispatchEvent(new CustomEvent('portal-appearance',{detail}));
}

export function detailView({list, signal, panel, content, paginate}) {
  const view = node(list, 'div', 'reg-view');
  const body = node(view, 'div', 'reg-body');
  const status = node(view, 'div', 'reg-status');
  status.setAttribute('role','status');
  status.setAttribute('aria-live','polite');
  const live = () => !signal.aborted && view.isConnected;
  let busy = false, expiry, checkAge, generation=0;
  const canal = https() && surDeconnexion(signal,()=>{
    if(!live())return;
    generation++;
    login('Session terminée dans une autre fenêtre.');
  });
  aLaReprise(signal,()=>checkAge?.());

  function clear(message = '') {
    clearTimeout(expiry);
    checkAge=undefined;
    paginate?.();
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
    const device = node(form,'label','reg-device');
    const remember = node(device,'input');
    remember.type = 'checkbox';
    remember.autocomplete = 'off';
    remember.checked = false;
    node(device,'span','','Rester connecté 7 jours sur cet appareil privé');
    const submit = node(form,'button','reg-btn reg-main','Se connecter');
    submit.type = 'submit';
    form.onsubmit = event => {
      event.preventDefault();
      if (busy) return;
      const payload = JSON.stringify({utilisateur:user.value,mot_de_passe:passwordField.value,
        ...(remember.checked ? {appareil_prive:true} : {})});
      form.reset();
      request('POST','/login',payload);
    };
    user.focus({preventScroll:true});
  }

  function appearance({valeurs,themes,positions,libres,thresholds,csrf,revision,reste_ms}, message, debut) {
    clear(message);
    const form = node(body,'form','reg-appearance');
    const rows = node(form,'div','reg-rows');
    rows.tabIndex = -1;
    rows.setAttribute('role','group');
    rows.setAttribute('aria-label','Paramètres du portail');
    sectionTitle(rows,'Apparence');
    const next = {...valeurs};
    let choixExplicite=false;
    function choices(key,title,options) {
      const field = node(rows,'fieldset','reg-group');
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
    if (Object.hasOwn(next,'titre')) {
      const field = node(rows,'label','reg-field','Titre du portail');
      const title = node(field,'input','reg-btn');
      title.type = 'text';
      title.name = 'titre';
      title.required = true;
      title.value = next.titre;
      title.oninput = () => {
        next.titre = title.value;
        title.setCustomValidity(validTitle(title.value) ? '' : 'Saisissez un titre valide de 120 caractères maximum.');
        updateSave();
      };
    }
    const edit = action(node(rows,'div','reg-grid'),'Déverrouiller la grille',()=>{
      if(busy)return;
      if(!changes()) return updateSave();
      if(!save.disabled){
        status.textContent='Enregistrez d’abord les réglages modifiés.';
        save.focus();
        return;
      }
      // La fermeture de la fiche lance l'édition. Sa durée de vie est celle
      // de la session confirmée, distincte du signal de cette fenêtre.
      const reste=delai(reste_ms,debut);
      if(!reste) return mask();
      const duree=limite(reste);
      surDeconnexion(duree.signal,duree.stop);
      aLaReprise(duree.signal,()=>{if(!delai(reste_ms,debut))duree.stop()});
      const session={positions,libres,revision,csrf,signal:duree.signal,fin(){
        duree.fin();
        duree.stop();
      }};
      if(!deverrouiller(session,enregistrer,view.closest('dialog'))) {
        session.fin();
        status.textContent='La grille a changé. Rechargez la page pour la modifier.';
      } else edit.disabled=true;
    },'reg-btn reg-unlock');
    choices('matiere_fond','Matière du fond',materials);
    if (themes.length) {
      const field = node(rows,'label','reg-field','Décor des cases libres');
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
    const motion = node(rows,'label','reg-motion');
    node(motion,'span','','Animations du portail');
    const enabled = node(motion,'input');
    enabled.type = 'checkbox';
    enabled.setAttribute('role','switch');
    enabled.checked = next.animations;
    enabled.onchange = () => {next.animations = enabled.checked};
    const styles = Object.hasOwn(next,'fond');
    if (styles) {
      function pair(type,labels) {
        const row = node(rows,'div','reg-pair');
        for (const [key,label] of Object.entries(labels)) {
          const field = node(row,'label','reg-field',label);
          const input = node(field,'input');
          input.type = type;
          input.name = key;
          input.required = true;
          if (type === 'number') Object.assign(input,{min:'0',max:'64',step:'1'});
          input.value = String(next[key]);
          input.oninput = () => {
            next[key] = type === 'number' ? input.valueAsNumber : input.value;
            updateSave();
          };
        }
      }
      pair('color',{fond:'Fond',accent:'Accent des commandes'});
      pair('number',{flou_px:'Flou (px)',espacement_px:'Espacement (px)'});
    }
    sectionTitle(rows,'Alertes');
    if (!thresholds.length) node(rows,'p','','Aucun seuil configuré.');
    const limits = thresholds.map(row => {
      const group = node(rows,'fieldset','reg-group');
      node(group,'legend','',measures[row.mesure]);
      const fields = node(group,'div','reg-thresholds');
      function percent(key,title) {
        const label = node(fields,'label','reg-field',title+' (%)');
        const input = node(label,'input');
        input.type = 'number';
        input.name = row.mesure+'-'+key;
        input.min = '0';
        input.max = '100';
        input.step = '1';
        input.required = true;
        input.value = String(row[key]);
        return input;
      }
      return {row,warning:percent('avertissement','Avertissement'),critical:percent('critique','Critique')};
    });
    const buttons = node(form,'div','reg-actions');
    action(buttons,'Se déconnecter',() => request('POST','/logout','{}',csrf),'reg-btn reg-logout');
    action(buttons,'Annuler',()=>panel.querySelector('header button').click(),'reg-btn reg-cancel');
    const save = node(buttons,'button','reg-btn reg-main','Enregistrer');
    save.type = 'submit';
    save.disabled = true;
    function changes() {
      if ((styles && !validStyle(next)) || (Object.hasOwn(next,'titre') && !validTitle(next.titre))) return null;
      const patch = {revision};
      if (Object.keys(next).some(k => next[k] !== valeurs[k])) patch.valeurs = forPatch(next,choixExplicite);
      const updates = [];
      for (const {row,warning,critical} of limits) {
        const entry = {mesure:row.mesure,avertissement:warning.valueAsNumber,critique:critical.valueAsNumber};
        if (!validThreshold(entry)) return null;
        if (row.avertissement !== entry.avertissement || row.critique !== entry.critique) updates.push(entry);
      }
      if (updates.length) patch.seuils_alertes = updates;
      return patch;
    }
    function updateSave() {
      const patch = changes();
      save.disabled = !patch || Object.keys(patch).length === 1;
      status.textContent = patch ? '' : Object.hasOwn(next,'titre') && !validTitle(next.titre)
        ? 'Saisissez un titre valide de 120 caractères maximum.'
        : styles && !validStyle(next) ? 'Choisissez deux couleurs et des valeurs entières de 0 à 64 px.'
        : 'De 0 à 100 %, seuil critique plus élevé.';
    }
    // Le cookie peut encore être valable sur un appareil mémorisé.
    // Ne rattacher le brouillon qu'après relecture de la même session.
    function mask() {
      if (!live() || body.children[0]!==form) return;
      clear('Réglages masqués après inactivité.');
      const card = node(body,'div','reg-intro');
      const resume = (data,start) => {
        if (data.csrf!==csrf || data.revision!==revision) return false;
        clear();
        body.append(form);
        protect(data,start);
        updateSave();
        paginate?.(rows);
        panel?.querySelector('header button').focus({preventScroll:true});
        return true;
      };
      action(card,'Vérifier la session',()=>request('GET','',undefined,undefined,
        'Vérifiez les réglages actualisés.',false,resume),'reg-btn reg-main').focus();
    }
    function protect(data,start) {
      if (data) ({valeurs,revision,csrf,reste_ms}=data);
      debut=start;
      clearTimeout(expiry);
      checkAge=()=>{if(!delai(reste_ms,debut)) mask()};
      expiry=setTimeout(mask,delai(reste_ms,debut));
    }
    // Un changement de lumière seul garde le formulaire et la page.
    // Employer la nouvelle révision et le nouveau délai pour la suite.
    function keepLight(data,start) {
      if (body.children[0]!==form || next.animation_fond === valeurs.animation_fond ||
          Object.keys(next).some(k=>next[k]!==data.valeurs[k] || (k!=='animation_fond' && next[k]!==valeurs[k]))) return false;
      protect(data,start);
      updateSave();
      return true;
    }
    form.oninput = updateSave;
    form.onchange = updateSave;
    form.onsubmit = event => {
      event.preventDefault();
      if(body.children[0]!==form)return;
      if(!delai(reste_ms,debut))return mask();
      const patch = changes();
      if (!patch) return updateSave();
      if (!busy && !save.disabled) request('PATCH','',JSON.stringify(patch),csrf,
        '',!!patch.valeurs,patch.valeurs && !patch.seuils_alertes ? keepLight : null);
    };
    protect(null,debut);
    // Le formulaire reste monté. Seules ses lignes changent de page.
    paginate?.(rows);
    if (panel && !panel.contains(document.activeElement)) panel.querySelector('header button').focus({preventScroll:true});
  }

  async function request(method, route = '', payload, csrf, notice = '', appearanceChanged = false, keep) {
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
    const debut=debutPrive();
    const attente=limite(10000,signal);
    const depart=generation;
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
    if (!live() || depart!==generation) return;
    if (result?.status === 404) return help(true);
    if (!secure) return help(false);
    if (result?.status === 429) {
      if (!body.children.length) help(false);
      status.textContent = 'Trop de tentatives. Réessayez plus tard.';
      return;
    }
    if (result?.status === 401) return login(route === '/login' ? 'Connexion refusée.' :
      csrf ? 'Session expirée. Reconnectez-vous.' : '');
    if (result?.status === 204 && route === '/logout') {
      canal?.postMessage('logout');
      return login('Déconnexion réussie.');
    }
    if (result?.status === 409 && method === 'PATCH') {
      return request('GET','',undefined,undefined,'Les réglages ont changé. Vérifiez les valeurs actualisées.');
    }
    if (!data || !delai(data.reste_ms,debut)) return help(false);
    if (method === 'GET' && keep?.(data,debut)) return;
    if (method === 'PATCH' && appearanceChanged) {
      const stamp=reperePublic(result);
      if(stamp)repere=stamp;
      apply(data.valeurs);
      if (keep?.(data,debut)) {
        status.textContent='Réglages enregistrés.';
        return;
      }
    }
    appearance(data,notice || (method === 'PATCH' ? 'Réglages enregistrés.' : ''),debut);
  }
  signal.addEventListener('abort',() => {
    clearTimeout(expiry);
    checkAge=undefined;
    body.querySelectorAll('input[type=text],input[type=password]').forEach(input => {input.value = ''});
    body.inert = true;
  },{once:true});
  request('GET');
}

export function delai(duree,debut) {
  return restePrive(duree,debut);
}

// undefined tant que l'ordre public n'a pas été chargé. Une démo statique
// peut avoir une projection valide sans fournir le repère du service.
let repere;
export function grilleConfirmee(tag) {
  return repere===tag;
}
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
  function refreshCircuit(){
    const host=document.getElementById('portal-backdrop');
    if(host?.dataset.mode!=='circuit'){
      host?.querySelector('#pistes')?.remove();
      return;
    }
    circuit();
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
    if(response.status!==200) return;
    const data=await response.json();
    if(attente.signal.aborted || repere!==undefined || document.querySelector('dialog[open],dialog[data-placement],body[data-placement]') ||
       !data || Object.keys(data).length!==1 || !appliquerPositions(data.positions))return;
    repere=reperePublic(response);
    if(!repere)return;
    const decor=response.headers.get('X-Portal-Decor');
    // Un tiret indique une collection vide. Une ancienne API ne fournit aucun en-tête.
    if(decor==='-')return null;
    if(decor && /^[a-z][a-z0-9-]{0,31}$/.test(decor))return decor;
  } catch {} // L'ordre de référence demeure utilisable sans projection publique.
  finally {attente.fin()}
}

export async function grilleModifiee() {
  if(repere===undefined) {
    const decor=await lirePositions();
    if(decor!==undefined)apply({theme_decor:decor});
    return false;
  }
  if(!repere || document.querySelector('dialog[data-placement],body[data-placement]'))return false;
  const courant=repere;
  const attente=limite(2500);
  try {
    const response=await fetch('/api/positions',{method:'HEAD',credentials:'omit',cache:'no-store',
      redirect:'error',signal:attente.signal});
    const next=reperePublic(response);
    // Le PATCH local peut être confirmé après cette lecture, avant la fermeture.
    if(!attente.signal.aborted && response.status===200 && next && repere===courant &&
       next!==courant && !document.querySelector('dialog[data-placement],body[data-placement]'))return next;
    return false;
  } catch {return false}
  finally {attente.fin()}
}
