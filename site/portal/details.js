import { modules, widgets } from './modules.js';
import { panel, content, element, format, rate, picture, clock } from './ui.js';
import {makeChart,comparisons} from './media.js';
import {bar} from './components.js';
import {mountPages,forgetPages} from './navigation.js';

let ticker;
export function stopTicker() { clearInterval(ticker) }
export function renderDetail(moduleId,data,currentSheet,sampleAt,detail,session,now) {
  const widget=widgets.get(moduleId);
  const priorFocus=panel.contains(document.activeElement)?document.activeElement?.dataset.command:undefined;
  const id=widget?.detailKey ?? moduleId;
  const list=document.createDocumentFragment();
  const source=widget?.readingSource ?? id;
  let x=data[source];
  const items=currentSheet?.items;
  if(widget?.itemList) x=items ?? (x && !Array.isArray(x)?[]:x);
  if(items && widget?.mergeItems) x=x.map((live,i)=>({...items[i],...live}));
  const focusDay=content.querySelector('.week button:focus,.energy-bar:focus')?.dataset.day;
  const charts=[...content.querySelectorAll('.chart canvas')].map(c=>({
    metric:c.parentElement.dataset.metric,selected:c.dataset.selected,focused:c.matches(':focus')
  }));
  function line(title,info) {
    const row = document.createElement('article');
    const strong = document.createElement('strong');
    strong.textContent = title;
    row.append(strong);
    if(info) {
      const sub = document.createElement('div');
      sub.textContent = info;
      row.append(sub);
    }
    list.append(row);
    return row;
  }
  function highlight(title,info,part) {
    const row=line(title,info);
    row.className='highlight';
    bar(row,{value:part,label:title});
    return row;
  }
  clearInterval(ticker);
  const ticks=[];
  let retained=false;
  const summary = panel.querySelector('small');
  summary.textContent = '';
  panel.dataset.view = id;
  const refreshSeconds=Math.max(5,Math.min(1800, ...modules
    .filter(m=>(widgets.get(m.id)?.readingSource ?? m.id)===(widget?.readingSource ?? id))
    .map(m=>Number.isInteger(m.refreshSeconds)?m.refreshSeconds:30)));
  const view={list,data,ticks,summary,sampleAt,line,refreshSeconds};
  if(x == null && !widget?.allowEmpty) line('Données indisponibles');
  else {
    if (widget?.detailView) {
      try {
        const result = widget.detailView({ ...view, id, x, items, view, detail, highlight,
          source:modules.find(m=>m.id===moduleId),now,
          paginate:rows=>rows ? mountPages(panel,rows,session) : forgetPages(session),
          signal:session?.signal,openDetail:session?.openDetail,canOpenDetail:session?.canOpenDetail,
          chart: makeChart(id, view, refreshSeconds),
          compare: (parent,options)=>comparisons(parent,data,source,options),
          element, format, rate, picture, clock, panel, content });
        retained=result===true;
      } catch {
        line('Détails indisponibles');
      }
    } else line(String(x?.value ?? x ?? 'Indisponible'));
  }
  if(ticks.length && !document.hidden) ticker=setInterval(()=>ticks.forEach(fn=>fn()),1000);
  if(retained) return;
  const y = content.scrollTop;
  content.replaceChildren(list);
  if(!['weather','plex','releases','additions','alerts','settings'].includes(id)) mountPages(panel,content,session,priorFocus);
  else content.scrollTop = y;
  for(const {metric,selected,focused} of charts) {
    const canvas=content.querySelector('[data-metric="'+metric+'"] canvas');
    if(selected)canvas?.restorePoint?.(Number(selected));
    if(focused)canvas?.focus({preventScroll:true});
  }
  if(focusDay) {
    const days=[...content.querySelectorAll('.week button:enabled,.energy-bar:enabled')];
    (days.find(button=>button.dataset.day===focusDay)||days[0]||content).focus({preventScroll:true});
  }
}
