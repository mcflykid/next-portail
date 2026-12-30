// Une seule fenêtre, un historique local pour toute la durée de l'ouverture.
// La page et le choix de période survivent au remplacement des données.
import {action,node,pager} from './components.js';
import {motion} from './ui.js';

const sessions=new WeakMap();
const direct=el=>[...el.children];
const focus=el=>el?.focus({preventScroll:true});
const currentKey=()=>document.activeElement?.dataset.command;
const command=(root,key)=>[...root.querySelectorAll('[data-command]')].find(el=>el.dataset.command===key);

function stateFor(session) {
  let state=sessions.get(session);
  if(!state) {
    state={index:0,period:7,compare:false};
    sessions.set(session,state);
    session.signal.addEventListener('abort',()=>{state.release?.();sessions.delete(session)},{once:true});
  }
  return state;
}

export function fitPages(session) {
  sessions.get(session)?.fit?.();
}

export function forgetPages(session) {
  const state=sessions.get(session);
  if(!state) return;
  state.release?.();
  state.index=0;
  state.compare=false;
  state.entry=null;
  state.entryItem=null;
}

// Mesure au format réel (largeur personnalisée, orientation, police). Les
// hauteurs de mise en page ne changent pas pendant le vol d'ouverture.
function partition(section,rows) {
  if(!rows.length) return [[]];
  for(const item of rows) item.hidden=false;
  section.classList.remove('paged');
  if(section.scrollHeight<=section.clientHeight+1) return [rows];
  section.classList.add('paged');
  const css=getComputedStyle(section);
  const height=section.clientHeight-parseFloat(css.paddingTop)-parseFloat(css.paddingBottom);
  const pages=[[]];
  const columns=css.display==='grid'?css.gridTemplateColumns.split(' ').length:1;
  let used=0;
  for(let i=0;i<rows.length;i++) {
    const row=rows[i];
    if(columns>1) {
      const strip=rows.slice(i,i+columns);
      const size=Math.max(...strip.map(el=>el.offsetHeight));
      if(used && used+size>height+.5) {
        pages.push([]);
        used=0;
      }
      pages.at(-1).push(...strip);
      used+=size;
      i+=strip.length-1;
      continue;
    }
    const next=rows[i+1];
    const keep=next && row.classList.contains('section-title');
    const size=row.offsetHeight+(keep?next.offsetHeight:0);
    if(used && used+size>height+.5) {
      pages.push([]);
      used=0;
    }
    pages.at(-1).push(row);
    used+=row.offsetHeight;
  }
  return pages;
}

function tableControls(parent,tables,state,change) {
  const periods=[...new Set(tables.flatMap(table=>[...table.rows].map(row=>parseInt(row.cells[0].textContent,10))))].sort((a,b)=>a-b);
  if(!periods.includes(state.period)) state.period=periods[0];
  const choices=node(parent,'div','periods');
  choices.setAttribute('role','group');
  choices.setAttribute('aria-label','Période de comparaison');
  for(const days of periods) {
    const button=action(choices,days+' jours',()=>{
      state.period=days;
      state.index=0;
      change('days-'+days);
    });
    button.dataset.command='days-'+days;
    button.setAttribute('aria-pressed',String(state.period===days));
  }
  return choices;
}

export function mountPages(panel,section,session,priorFocus) {
  if(!session?.signal || session.signal.aborted) return;
  const state=stateFor(session);
  state.release?.();
  const footer=panel.querySelector(':scope > .readings');
  if(!footer) return;
  const tables=[...section.querySelectorAll('table.comparisons')];
  for(const table of tables) table.remove();
  const rows=direct(section);
  if(!rows.length) return;
  const energy=section.querySelector('.energy-card');
  const entries=rows.filter(el=>el.dataset.entry!=null);
  const controls=document.createElement('div');
  controls.className='frame-actions';
  if(!tables.length) state.compare=false;
  // La liste publique n'expose aucun identifiant de demande. Suivre la
  // combinaison titre/type seulement si elle reste unique dans les deux listes.
  const matching=key=>entries.filter(el=>el.dataset.item===key);
  if(state.entry!=null) {
    const same=matching(state.entryItem);
    if(same.length===1) state.entry=same[0].dataset.entry;
    else {
      state.entry=state.entryItem=null;
      state.index=state.origin??0;
    }
  }
  section.classList.toggle('flow',!energy);
  const periods=tables.length?tableControls(section,tables,state,change):null;
  if(tables.length) section.append(...tables);
  let frame=0,lastWidth,lastHeight;
  const observer=new ResizeObserver(()=>{
    if(!frame) frame=requestAnimationFrame(()=>{
      frame=0;
      if(rows[0].parentNode===section && !session.signal.aborted) state.fit?.();
    });
  });
  state.fit=()=>{
    if(section.clientHeight!==lastHeight || section.clientWidth!==lastWidth) draw();
  };
  state.release=()=>{
    observer.disconnect();
    cancelAnimationFrame(frame);
    controls.remove();
    section.classList.remove('flow','paged','comparing','item-detail');
    state.fit=state.release=null;
  };
  function change(key) {
    draw(key);
    const target=command(panel,key)??controls.querySelector('button:enabled')??section;
    focus(target);
    if(motion.matches && !document.hidden)
      section.animate([{opacity:.55},{opacity:1}],{duration:145,easing:'ease-out'});
  }
  function draw(preferred) {
    const before=currentKey();
    const detail=state.entry!=null;
    const comparing=state.compare;
    section.classList.toggle('comparing',comparing);
    section.classList.toggle('item-detail',detail);
    for(const row of rows) {
      row.hidden=comparing?row!==energy:detail && row.dataset.entry!==state.entry;
      const button=row.querySelector('button[data-entry-open]');
      if(button) button.hidden=detail;
    }
    const visible=[];
    if(periods) {
      periods.hidden=!comparing;
      if(comparing) visible.push(periods);
      for(const button of periods.children)
        button.setAttribute('aria-pressed',String(button.dataset.command==='days-'+state.period));
      for(const table of tables) {
        let any=false;
        for(const row of table.rows) {
          row.hidden=parseInt(row.cells[0].textContent,10)!==state.period;
          if(!row.hidden) any=true;
        }
        table.hidden=!comparing||!any;
        if(!table.hidden) visible.push(table);
      }
    }
    if(!comparing) visible.push(...rows.filter(el=>!el.hidden));
    controls.replaceChildren();
    if(comparing || detail) {
      const back=action(controls,'Retour',()=>{
        const key=detail?'entry-'+state.entry:'compare';
        state.compare=false;
        state.entry=null;
        state.entryItem=null;
        state.index=state.origin??0;
        change(key);
      });
      back.dataset.command='back';
    } else if(tables.length) {
      action(controls,'Écarts',()=>{
        state.origin=state.index;
        state.index=0;
        state.compare=true;
        change('days-'+state.period);
      }).dataset.command='compare';
    }
    if(controls.childElementCount) footer.prepend(controls);
    else controls.remove();
    // L'espace attribué aux commandes est pris en compte avant la coupe.
    let pages=partition(section,visible);
    if(pages.length>1) {
      footer.prepend(controls);
      const show=i=>{
        const buttons=pager(controls,{index:i,count:pages.length,label:'Pages',select:next=>{
          state.index=next;
          change(next===pages.length-1 || next<i && next!==0?'prev':'next');
        }});
        if(buttons) {
          buttons.firstElementChild.dataset.command='prev';
          buttons.lastElementChild.dataset.command='next';
        }
      };
      show(Math.min(state.index,pages.length-1));
      pages=partition(section,visible);
      controls.querySelector('.pager')?.remove();
      // Une alerte qui disparaît, un changement de police ou une rotation
      // peuvent déplacer la ligne. La retrouver après la coupe définitive.
      if(!detail && !comparing && entries.length) {
        const key=preferred??before;
        const origin=entries.find(row=>'entry-'+row.dataset.entry===key);
        const index=origin?pages.findIndex(group=>group.includes(origin)):-1;
        if(index!==-1) state.index=index;
      }
      show(Math.min(state.index,pages.length-1));
    }
    state.index=Math.min(state.index,pages.length-1);
    lastWidth=section.clientWidth;
    lastHeight=section.clientHeight;
    const onPage=new Set(pages[state.index]);
    for(const row of visible) row.hidden=!onPage.has(row);
    section.scrollTop=0;
    if(before && !command(panel,before)?.matches(':focus')) {
      const target=command(panel,before);
      if(target && !target.disabled && target.getClientRects().length) focus(target);
      else if(controls.contains(document.activeElement) || document.activeElement===document.body) focus(section);
    }
  }
  for(const entry of entries) {
    const button=entry.querySelector('button[data-entry-open]');
    if(!button) continue;
    button.dataset.command='entry-'+entry.dataset.entry;
    button.onclick=()=>{
      state.origin=state.index;
      state.index=0;
      state.entry=entry.dataset.entry;
      state.entryItem=matching(entry.dataset.item).length===1?entry.dataset.item:null;
      change('back');
    };
  }
  draw(priorFocus);
  observer.observe(section);
  if(priorFocus) {
    const next=command(panel,priorFocus);
    focus(next?.getClientRects().length && !next.disabled?next:section);
  }
}

// Quand un texte dépasse l’espace de la fiche, le navigateur le répartit
// en colonnes. Paginer les colonnes laisse le texte et les dates intacts.
export function fitMessages(entries) {
  for(const {target:box} of entries) {
    if(!box.clientWidth) continue;
    const text=box.firstElementChild,controls=box.nextElementSibling.lastElementChild;
    const count=Math.max(1,Math.round(text.scrollWidth/box.clientWidth));
    if(count===Number(controls.dataset.count)) continue;
    controls.dataset.count=String(count);
    function select(index) {
      controls.dataset.index=String(index);
      text.style.transform='translateX('+(-100*index)+'%)';
      controls.replaceChildren();
      pager(controls,{index,count,label:'Texte de la fiche',select});
    }
    select(Math.min(Number(controls.dataset.index)||0,count-1));
  }
}

export function reportList(root,{sections,labels,primary,summary,showPreview,canOpenDetail,openDetail,observer}) {
  observer.disconnect();
  const previous=root.dataset.page;
  const selected=new Map([...root.querySelectorAll('[data-group]')].map(group=>
    [group.dataset.group,group.querySelector('article:not([hidden])')?.dataset.item]));
  const focusKey=root.contains(document.activeElement)?document.activeElement.dataset.focus:null;
  const pages=new Map(),buttons=new Map();
  const fragment=document.createDocumentFragment();
  const index=node(fragment,'div','report-index');
  function show(key,move=true) {
    const back=buttons.get(root.dataset.page);
    root.dataset.page=key;
    index.hidden=!!key || !buttons.size;
    for(const [id,group] of pages) group.hidden=id!==(key||primary);
    if(move) {
      focus(key?pages.get(key).querySelector('.report-back'):back);
      if(motion.matches && !document.hidden) root.animate([{opacity:.55},{opacity:1}],{duration:145,easing:'ease-out'});
    }
  }
  for(const [key,rows] of sections) {
    const label=labels[key];
    const group=node(fragment,'div','report-group');
    pages.set(key,group);
    group.dataset.group=key;
    group.toggleAttribute('data-primary',key===primary);
    const heading=node(group,'div','report-navigation');
    if(key!==primary) {
      const button=action(index,'',()=>show(key),'report-choice');
      buttons.set(key,button);
      button.dataset.target=button.dataset.focus=key;
      node(button,'span','',label);
      node(button,'b','',rows.length);
      node(button,'i','report-list-icon').setAttribute('aria-hidden','true');
      if(showPreview) {
        node(button,'small','',rows.map(r=>r.title).join(' · ')).setAttribute('aria-hidden','true');
      }
      const back=action(heading,'Retour',()=>show(''),'action report-back');
      back.setAttribute('aria-label','Retour au bilan');
      back.dataset.focus='back-'+key;
    }
    node(heading,'strong','',label);
    const controls=node(heading,'div','report-controls');
    const articles=rows.map(row=>{
      const article=node(group,'article','report-entry');
      article.dataset.level=row.level;
      article.dataset.item=JSON.stringify([row.module,row.title]);
      const meta=node(article,'div','report-meta');
      if(key===primary) node(meta,'b','',row.level==='critical'?'Critique':'Attention');
      node(meta,'span','report-times');
      node(article,'h4','',row.title);
      const box=node(article,'div','report-message');
      const text=node(box,'div','report-copy');
      if(row.text!==summary) node(text,'p','',row.text);
      if(row.advice) node(text,'aside','',row.advice);
      const actions=node(article,'div','report-actions');
      if(canOpenDetail?.(row.module)) {
        const button=action(actions,'Voir la fiche',()=>openDetail(row.module),'report-link');
        button.dataset.focus=key+'-'+row.module+'-'+row.title;
        button.setAttribute('aria-label','Voir la fiche · '+row.title);
      }
      node(actions,'div','report-more');
      observer.observe(box);
      return article;
    });
    function select(index) {
      articles.forEach((article,i)=>{article.hidden=i!==index});
      controls.replaceChildren();
      const group=pager(controls,{index,count:articles.length,label,select});
      for(const button of group?.querySelectorAll('button')??[]) button.dataset.focus=button.getAttribute('aria-label');
    }
    select(Math.max(0,articles.findIndex(a=>a.dataset.item===selected.get(key))));
  }
  fragment.append(index);
  root.replaceChildren(fragment);
  show(buttons.has(previous)?previous:'',false);
  if(focusKey) {
    const target=[...root.querySelectorAll('[data-focus]:enabled')].find(n=>n.dataset.focus===focusKey && !n.closest('[hidden]'));
    (target || root.closest('section')).focus({preventScroll:true});
  }
}
