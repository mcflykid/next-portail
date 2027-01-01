import {nav,panel,element} from './ui.js';
import {services,links} from './catalog.js';
import {widgets} from './modules.js';
import {categories,shortcuts,status} from './preferences.js';

const menu=element(document.body,'div');
menu.id='actions';
menu.setAttribute('role','menu');
menu.hidden=true;
const target=e=>e.target.closest('nav [data-key]');
const date=new Intl.DateTimeFormat('fr-FR',{dateStyle:'short',timeStyle:'short',
  timeZone:document.documentElement.dataset.zone || 'Europe/Paris'});

export function installMenu(refresh,getData) {
  let anchor,hold,start,ignore;
  function cancel() {
    clearTimeout(hold);
    start=null;
  }
  function hide(focus=true) {
    if(menu.hidden) return;
    menu.hidden=true;
    menu.replaceChildren();
    if(focus && anchor?.isConnected) anchor.focus({preventScroll:true});
    anchor=null;
  }
  function show(node,point) {
    if(panel.open || !node?.isConnected) return;
    cancel();
    hide(false);
    anchor=node;
    const id=node.dataset.key;
    const name=node.querySelector('.caption').textContent;
    const service=services.findIndex(m=>m.id===id);
    const link=links[service];
    const rect=node.getBoundingClientRect();
    const x=point?.x ?? rect.x+rect.width/2;
    const y=point?.y ?? rect.y+rect.height/2;
    function place() {
      menu.style.left=Math.max(8,Math.min(x,innerWidth-menu.offsetWidth-8))+'px';
      menu.style.top=Math.max(8,Math.min(y,innerHeight-menu.offsetHeight-8))+'px';
    }
    function action(text,fn) {
      const entry=element(menu,fn?'button':'a',text);
      entry.setAttribute('role','menuitem');
      entry.onclick=()=>{hide();fn?.()};
      return entry;
    }
    menu.setAttribute('aria-label',name);
    element(menu,'strong',name);
    if(node.hasAttribute('aria-haspopup')) action('Ouvrir la fiche',()=>node.click());
    if(widgets.has(id) && !widgets.get(id).passive) action('Actualiser la vue',refresh);
    function openLink(label,href) {
      const entry=action(label+' ↗');
      entry.href=href;
      entry.target='_blank';
      entry.rel='noopener noreferrer';
    }
    if(link) openLink('Ouvrir le lien',link.href);
    // Garder uniquement les liens déjà validés par le catalogue public.
    if(id==='settings' && shortcuts.length) {
      const mode=matchMedia('(max-width: 600px) and (orientation: portrait)').matches?'portrait':
        matchMedia('(max-height: 530px) and (orientation: landscape)').matches?'short':'order';
      const rank=s=>s[mode] ?? s.order;
      const names=new Set(),duplicates=new Set(),groups=new Map();
      for(const entry of shortcuts) {
        if(entry.access!=='web') continue;
        if(!groups.has(entry.category)) groups.set(entry.category,[]);
        groups.get(entry.category).push(entry);
        if(names.has(entry.name)) duplicates.add(entry.name);
        names.add(entry.name);
      }
      for(const category of categories) {
        const entries=groups.get(category.id) ?? [];
        for(const entry of entries.sort((a,b)=>rank(a)-rank(b))) {
          const label=duplicates.has(entry.name)?entry.name+' · '+category.nom+' · '+rank(entry):entry.name;
          openLink(label,entry.url);
        }
      }
    }
    const info=action('Informations',()=>{});
    info.onclick=()=>{
      const widget=widgets.get(id);
      const data=getData();
      const sample=status(data,id,widget?.readingSource ?? widget?.detailKey,widget?.detailView?.sample?.(data));
      const block=element(menu,'div');
      if(link) element(block,'p',new URL(link.href).hostname);
      element(block,'p',sample.label || node.getAttribute('aria-label') || name);
      for(const [label,stamp] of [['Dernière réussite',sample.success],['Dernière tentative',sample.attempt]]) {
        if(Number.isFinite(stamp) && stamp>0 && stamp<8640000000000) element(block,'p',label+' · '+date.format(stamp*1000));
      }
      info.remove();
      action('Fermer',()=>{}).focus({preventScroll:true});
      place();
    };
    menu.hidden=false;
    menu.scrollTop=0;
    place();
    menu.querySelector('[role=menuitem]').focus({preventScroll:true});
  }
  nav.addEventListener('contextmenu',e=>{
    const node=target(e);
    if(!node) return;
    e.preventDefault();
    show(node,e.clientX||e.clientY?{x:e.clientX,y:e.clientY}:null);
  });
  document.addEventListener('keydown',e=>{
    if(panel.open) return;
    if(menu.hidden) {
      if((e.key==='ContextMenu' || (e.shiftKey && e.key==='F10')) && target(e)) {
        e.preventDefault();
        show(target(e));
      }
      return;
    }
    if(e.key==='Tab') return hide();
    if(e.key==='Escape') {
      e.preventDefault();
      e.stopPropagation();
      return hide();
    }
    const entries=[...menu.querySelectorAll('[role=menuitem]')];
    const i=entries.indexOf(document.activeElement);
    const next={Home:0,End:entries.length-1,ArrowDown:i+1,ArrowUp:i-1}[e.key];
    if(next!==undefined) {
      e.preventDefault();
      entries[(next+entries.length)%entries.length].focus();
    }
  },true);
  document.addEventListener('pointerdown',e=>{
    cancel();
    ignore=null;
    if(menu.contains(e.target)) return;
    hide(false);
    const node=target(e);
    if(!node || e.pointerType!=='touch' || !e.isPrimary || panel.open) return;
    start={x:e.clientX,y:e.clientY};
    hold=setTimeout(()=>{ignore=node;show(node,start)},550);
  },true);
  document.addEventListener('pointermove',e=>{
    if(start && Math.hypot(e.clientX-start.x,e.clientY-start.y)>9) cancel();
  });
  for(const event of ['pointerup','pointercancel']) document.addEventListener(event,cancel);
  nav.addEventListener('click',e=>{
    if(ignore && e.detail && ignore===target(e)) {
      e.preventDefault();
      e.stopImmediatePropagation();
      ignore=null;
    }
  },true);
  window.addEventListener('resize',()=>{cancel();hide()});
  document.addEventListener('visibilitychange',()=>{cancel();hide()});
}
