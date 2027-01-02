import {reference,appliquerPositions} from './grille.js';

const same=(a,b)=>a.length===b.length && a.every((v,i)=>v===b[i]);
const copy=plan=>({positions:plan.positions.slice(),libres:plan.libres.slice()});
export function valide(plan) {
  const {positions:p,libres:l}=plan??{};
  return Array.isArray(p) && p.length===37 && p[18]==='clock' &&
    reference.every(id=>id===null || p.includes(id)) &&
    Array.isArray(l) && l.length===5 && new Set(l).size===5 &&
    Array.from(l).every(i=>Number.isInteger(i) && i>=0 && i<37 && p[i]===null);
}

// L'identité de la case libre est son indice dans libres. Le numéro public
// d'une image reste son rang parmi les null visibles avant cette édition.
export function edition(plan,visible) {
  if(!valide(plan) || !Array.isArray(visible) || visible.length!==37)return;
  const active=new Set(visible.filter(Boolean));
  const ciel=active.has('sun');
  if(ciel) active.add('ram');
  if(!['clock','settings','alerts','weather'].every(k=>active.has(k)))return;
  const original=copy(plan);
  let draft=copy(plan),rank=0;
  const ranks=original.positions.map(k=>active.has(k)?null:++rank);
  function project(p=draft) {
    const positions=p.positions.map(k=>active.has(k)?k:null);
    const ordre=positions.map((id,i)=>{
      if(id!==null)return null;
      const libre=p.libres.indexOf(i);
      return ranks[libre<0?i:original.libres[libre]];
    });
    if(ciel){
      positions[positions.indexOf('ram')]='sun';
      positions[p.libres[0]]='moon';
      positions[p.libres[1]]='tonight';
    }
    if(active.has('date'))positions[p.libres[2]]='date';
    return {positions,ordre};
  }
  if(!same(project().positions,visible))return;
  const movable=i=>Number.isInteger(i)&&i>=0&&i<37&&i!==18&&
    (original.positions[i]===null||active.has(original.positions[i]));
  function swap(i,j){
    if(!movable(i)||!movable(j)||i===j)return;
    const {positions,libres}=copy(draft);
    [positions[i],positions[j]]=[positions[j],positions[i]];
    return {positions,libres:libres.map(k=>k===i?j:k===j?i:k)};
  }
  function accept(next){
    if(!valide(next)||next.positions.some((v,i)=>!movable(i)&&v!==original.positions[i]))return false;
    draft=copy(next);
    return true;
  }
  return {movable,swap,accept,project,current:()=>copy(draft),
    changed:()=>!same(original.positions,draft.positions)||!same(original.libres,draft.libres),
    restore:()=>{draft=copy(original);return project()}};
}

const selector='nav.ready > div:not([hidden]) > [data-position]';
const slots=()=>Array.from(document.querySelectorAll(selector)).sort((a,b)=>index(a)-index(b));
const index=el=>el?Number(el.dataset.position):-1;
const read=()=>slots().map(el=>el.dataset.key||null);
const opaque=s=>typeof s==='string' && /^[A-Za-z0-9_-]{43}$/.test(s);

// Appelé depuis le dialogue Réglages, après lecture authentifiée.
// Le serveur reste seul habilité à accepter et à enregistrer une révision.
export function deverrouiller(session,enregistrer,dialog) {
  if(!opaque(session?.csrf)||!opaque(session.revision)||!(session.signal instanceof AbortSignal)||
    session.signal.aborted||typeof enregistrer!=='function'||!dialog?.open||
    dialog.dataset.module!=='settings'||dialog.dataset.placement||document.body.hasAttribute('data-placement'))return false;
  const model=edition(session,read());
  const close=dialog.querySelector('header button[aria-label="Fermer"]');
  if(!model || !close)return false;
  const {revision,csrf,signal,fin}=session;
  // Le catalogue capte close avant le dialogue. Marquer la transition ici,
  // sans avancer les marges d'édition du body pendant la fermeture.
  dialog.dataset.placement='pending';
  dialog.addEventListener('close',()=>{
    delete dialog.dataset.placement;
    if(!signal.aborted && same(read(),model.project().positions)) edit(model,revision,csrf,signal,enregistrer,fin);
    else {
      fin?.();
      document.dispatchEvent(new Event('portal-placement-end'));
    }
  },{once:true});
  close.click();
  return true;
}

function edit(model,revision,csrf,session,enregistrer,fin) {
  const controller=new AbortController(), {signal}=controller;
  const listen=(target,type,fn)=>target.addEventListener(type,fn,{capture:true,passive:false,signal});
  const stop=e=>{if(e.cancelable)e.preventDefault();e.stopImmediatePropagation()};
  const nav=document.querySelector('nav.ready');
  let chosen=-1,focus=0,pointer,busy=false,closed=false;
  const attrs=['href','target','role','aria-hidden','aria-haspopup','aria-pressed','aria-describedby',
    'aria-label','tabindex','draggable'];
  const originals=new Map();
  const area=document.createElement('div');
  area.className='order-tools';
  area.innerHTML='<span id="order-status" role="status" aria-live="polite"></span>'+
    '<footer><button type="button" class="order-cancel">Annuler</button>'+
    '<button type="button" class="order-save">'+
    '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true" focusable="false">'+
    '<path d="M7 10V7a5 5 0 0 1 10 0v3"/><rect x="4" y="10" width="16" height="12" rx="3"/><path d="M12 15v2"/></svg>'+
    'Verrouiller et enregistrer</button></footer>'+
    '<span class="order-ghost" hidden aria-hidden="true"></span>';
  const message=area.querySelector('[role=status]'),ghost=area.querySelector('.order-ghost');
  const cancel=area.querySelector('.order-cancel'),save=area.querySelector('.order-save');
  const help='Faites glisser une tuile ou choisissez deux cases.';
  const say=text=>{message.textContent=text};
  const get=i=>nav.querySelector('[data-position="'+i+'"]');
  const name=i=>get(i)?.querySelector('.caption')?.textContent?.trim()||'Case libre';
  const position=(x,y)=>index(document.elementFromPoint(x,y)?.closest(selector));
  const isTile=e=>nav.contains(e.target);
  const mark=(node,key,value)=>{
    if(!node)return;
    if(value===null)node.removeAttribute(key); else node.setAttribute(key,value);
  };
  function decorate(){
    const draft=model.current().positions;
    for(const node of slots()){
      const i=index(node),allowed=model.movable(i);
      if(!originals.has(node)) originals.set(node,attrs.map(k=>node.getAttribute(k)));
      node.tabIndex=allowed&&i===focus?0:-1;
      node.removeAttribute('href');
      node.removeAttribute('target');
      node.removeAttribute('aria-haspopup');
      node.setAttribute('draggable','false');
      if(!allowed)continue;
      node.dataset.modifiable=draft[i]?'widget':'libre';
      node.removeAttribute('aria-hidden');
      node.setAttribute('role','button');
      if(!draft[i] && !node.dataset.key) node.setAttribute('aria-label','Case libre '+(i+1));
      node.setAttribute('aria-pressed',String(i===chosen));
      node.setAttribute('aria-describedby','order-status');
    }
  }
  // Mesurer seulement à l’entrée et lors d’un changement de géométrie.
  // Les commandes se déplacent, la surface de calcul de la ruche reste fixe.
  function dock(){
    const boxes=slots().map(n=>n.getBoundingClientRect());
    const overlaps=node=>{
      const b=node.getBoundingClientRect();
      return boxes.some(r=>r.right>b.left && r.left<b.right && r.bottom>b.top && r.top<b.bottom);
    };
    for(const mode of ['centre','droite','colonne','coins','compact']){
      area.dataset.dock=mode;
      if(!overlaps(cancel) && !overlaps(save))break;
    }
  }
  function focusAt(i){
    const target=get(i);
    if(!target||!model.movable(i))return;
    mark(get(focus),'tabindex','-1');
    focus=i;
    target.tabIndex=0;
    target.focus({preventScroll:true});
  }
  function pick(i){
    if(!model.movable(i)||busy)return;
    if(chosen>=0 && chosen!==i) return exchange(chosen,i);
    chosen=chosen===i?-1:i;
    decorate();
    focusAt(i);
    say(chosen<0?help:name(i)+' sélectionné. Choisissez sa destination.');
  }
  function exchange(a,b){
    const next=model.swap(a,b);
    if(!next)return;
    const first=name(a),second=name(b);
    if(!paint(model.project(next))||!model.accept(next))return finish(false,'Disposition précédente rétablie.');
    focus=b;
    chosen=-1;
    decorate();
    focusAt(b);
    say(next.positions[a]?first+' et '+second+' ont échangé leurs places.':first+' déplacé en case '+(b+1)+'.');
  }
  function paint({positions,ordre}){
    try {return appliquerPositions(positions,ordre) && same(read(),positions)}
    catch {return false}
  }
  function release(){
    const old=pointer;
    pointer=null;
    if(old && nav.hasPointerCapture(old.id))nav.releasePointerCapture(old.id);
    nav.querySelectorAll('[data-drag],[data-drop]').forEach(n=>{
      delete n.dataset.drag;delete n.dataset.drop;
    });
    ghost.hidden=true;
    ghost.textContent='';
  }
  function finish(ok,text,leaving=false){
    if(closed)return;
    closed=true;
    release();
    controller.abort();
    fin?.();
    if(!ok && !paint(model.restore()))text='Rechargez la page pour retrouver la disposition enregistrée.';
    for(const [node,values] of originals){
      // Seuls les décors ont reçu un nom temporaire. Un relevé peut avoir renommé la tuile.
      attrs.forEach((key,i)=>{
        if(key!=='aria-label' || !node.dataset.key)mark(node,key,values[i]);
      });
      delete node.dataset.modifiable;
    }
    delete document.body.dataset.placement;
    area.remove();
    document.querySelector('nav [data-key=settings]')?.focus({preventScroll:true});
    const note=document.createElement('div');
    note.className='order-result';note.setAttribute('role','status');
    note.textContent=text;
    document.body.append(note);
    setTimeout(()=>note.remove(),3200);
    if(!leaving)document.dispatchEvent(new Event('portal-placement-end'));
  }
  function abort(){
    if(!busy)finish(false,'Modification annulée.');
  }
  async function commit(){
    if(busy||closed)return;
    if(session.aborted)return finish(false,'Session terminée.');
    if(!model.changed())return finish(true,'Grille verrouillée.');
    const plan=model.current();
    if(!same(model.project().positions,read()))return finish(false,'Grille modifiée. Disposition précédente rétablie.');
    busy=true;
    release();
    save.disabled=cancel.disabled=true;
    area.setAttribute('aria-busy','true');
    say('Enregistrement en cours…');
    try{
      const saved=await enregistrer({...copy(plan),revision},{csrf,signal:session});
      if(closed)return;
      if(session.aborted || !valide(saved) || !same(saved.positions,plan.positions) ||
         !same(saved.libres,plan.libres))throw Error();
      // Le serveur a confirmé la nouvelle correspondance des rangs.
      appliquerPositions(model.project().positions);
      finish(true,'Grille verrouillée et enregistrée.');
    }catch{finish(false,'Enregistrement non confirmé. Disposition précédente rétablie.')}
  }

  function neighbour(i,key){
    const candidates=slots().filter(n=>model.movable(index(n)));
    if(key==='Home'||key==='End')return index(key==='Home'?candidates[0]:candidates.at(-1));
    const b=get(i).getBoundingClientRect();
    const horizontal=key==='ArrowLeft'||key==='ArrowRight';
    const direction=key==='ArrowLeft'||key==='ArrowUp'?-1:1;
    let best=i,score=Infinity;
    for(const slot of candidates){
      const r=slot.getBoundingClientRect();
      const dx=r.x-b.x,dy=r.y-b.y;
      const along=direction*(horizontal?dx:dy),cross=Math.abs(horizontal?dy:dx);
      if(along<b.width*.3 || (horizontal&&cross>b.height*.4))continue;
      const cost=along+cross*.85;
      if(cost<score){score=cost;best=index(slot)}
    }
    return best;
  }
  listen(window,'keydown',e=>{
    if(e.key==='Escape'){stop(e);abort();return}
    if(!isTile(e))return;
    const i=index(e.target.closest(selector));
    if(e.key==='Tab')return;
    if(e.key===' '||e.key==='Enter'||e.key==='ContextMenu'||e.key==='F10'){
      stop(e);
      if(!busy&&!e.repeat&&(e.key===' '||e.key==='Enter'))pick(i);
    }else if(/^(Arrow(Left|Right|Down|Up)|Home|End|PageUp|PageDown)$/.test(e.key)){
      stop(e);
      if(!busy&&model.movable(i)&&!e.key.startsWith('Page'))focusAt(neighbour(i,e.key));
    }
  });
  listen(window,'pointerdown',e=>{
    if(!isTile(e))return;
    stop(e);
    const i=index(e.target.closest(selector));
    if(!e.isPrimary){release();return}
    if(!model.movable(i)||busy||e.button!==0)return;
    focusAt(i);
    pointer={id:e.pointerId,i,x:e.clientX,y:e.clientY,moved:false};
    if(nav.setPointerCapture)nav.setPointerCapture(e.pointerId);
  });
  listen(window,'pointermove',e=>{
    if(!pointer||e.pointerId!==pointer.id)return;
    stop(e);
    if(!pointer.moved && Math.hypot(e.clientX-pointer.x,e.clientY-pointer.y)>6){
      pointer.moved=true;
      if(model.movable(pointer.i)){
        chosen=-1;
        decorate();
        get(pointer.i).dataset.drag='';
        ghost.textContent=name(pointer.i);
        ghost.hidden=false;
      }
    }
    if(!pointer.moved || ghost.hidden)return;
    const target=position(e.clientX,e.clientY);
    nav.querySelector('[data-drop]')?.removeAttribute('data-drop');
    if(model.movable(target)&&target!==pointer.i)get(target).dataset.drop='';
    ghost.style.transform='translate('+e.clientX+'px,'+e.clientY+'px) translate(-50%, -145%)';
  });
  listen(window,'pointerup',e=>{
    if(!pointer||e.pointerId!==pointer.id)return;
    stop(e);
    const {i,moved}=pointer;
    const target=position(e.clientX,e.clientY);
    release();
    if(moved&&model.movable(target)&&i!==target)exchange(i,target);
    else if(!moved&&i===target)pick(i);
  });
  for(const type of ['pointercancel','lostpointercapture'])listen(window,type,e=>{
    if(pointer?.id===e.pointerId)release();
  });
  listen(window,'blur',e=>{if(e.target===window)release()});
  for(const type of ['click','auxclick','contextmenu','dblclick','dragstart','selectstart']){
    listen(window,type,e=>{
      if(!isTile(e))return;
      stop(e);
      if(type==='click' && e.detail===0 && !busy)pick(index(e.target.closest(selector)));
    });
  }
  for(const type of ['touchstart','touchend','touchmove'])listen(window,type,e=>{
    if(isTile(e))e.stopImmediatePropagation();
  });
  session.addEventListener('abort',()=>finish(false,'Session terminée.'),{once:true,signal});
  listen(window,'portal-geometry',()=>{
    if(!same(model.project().positions,read()))return finish(false,'La grille a changé.');
    decorate();
    dock();
  });
  listen(window,'pagehide',()=>finish(false,'Édition interrompue.',true));
  cancel.addEventListener('click',abort,{signal});
  save.addEventListener('click',commit,{signal});
  document.querySelectorAll('.order-result').forEach(el=>el.remove());
  document.body.dataset.placement='editing';
  document.body.append(area);
  say(help);
  const first=slots().find(el=>model.movable(index(el))&&el.dataset.key);
  focus=index(first);
  decorate();
  dock();
  focusAt(focus);
}
