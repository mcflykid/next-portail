// Composants communs des fenêtres. Pas de donnée globale ni d'accès au réseau.
// Une valeur absente garde son propre état, même si les autres sont mesurées.
export const colors=Object.freeze({
  good:'#69e6c1',warning:'#ffcf84',critical:'#ff948f',unknown:'#b1bfd0',neutral:'#91cfff'
});

export function toneAt(value,thresholds,stale=false) {
  if(stale || !Number.isFinite(value)) return 'unknown';
  if(!thresholds) return 'neutral';
  return value>=thresholds[1]?'critical':value>=thresholds[0]?'warning':'good';
}

// Le domaine des ordonnées peut dépasser 100 °C. Placer les changements
// de couleur à leur valeur physique, même si le maximum observé change.
export function domain(values,thermal) {
  const peak=Math.max(...values);
  const ceiling=peak>=100?peak:Math.max(20,Math.ceil((peak+(thermal?4:2))/10)*10);
  const floor=thermal?Math.min(ceiling-20,Math.max(0,Math.floor((Math.min(...values)-4)/10)*10)):0;
  return [floor,ceiling];
}
export function curveStops(ceiling,thresholds,stale,floor=0) {
  const color=n=>colors[toneAt(n,thresholds,stale)];
  const stops=[[0,color(floor)]];
  if(thresholds && !stale) for(const n of thresholds) {
    if(n<=floor || n>ceiling) continue;
    const edge=(n-floor)/(ceiling-floor);
    stops.push([edge,stops.at(-1)[1]],[edge,color(n)]);
  }
  stops.push([1,color(ceiling)]);
  return stops;
}

export function node(parent,tag,className,text) {
  const el=document.createElement(tag);
  if(className) el.className=className;
  if(text!=null) el.textContent=text;
  parent.append(el);
  return el;
}

export function action(parent,label,handler,kind='action') {
  const button=node(parent,'button',kind,label);
  button.type='button';
  button.onclick=handler;
  return button;
}

export function pager(parent,{index,count,label,select}) {
  if(count<2) return null;
  const group=node(parent,'div','pager');
  group.setAttribute('role','group');
  group.setAttribute('aria-label',label);
  const step=(title,direction)=>{
    const button=action(group,direction<0?'‹':'›',()=>{
      const next=index+direction;
      if(next<0 || next>=count) return;
      select(next);
      // Si l'appelant a remplacé ses commandes, continuer au même endroit.
      if(group.isConnected || !parent.isConnected) return;
      const replacement=[...parent.querySelectorAll('.pager')].find(p=>p.getAttribute('aria-label')===label);
      const buttons=replacement?.querySelectorAll('button');
      if(!buttons) return;
      const preferred=buttons[direction<0?0:1];
      (preferred?.disabled?replacement.querySelector('button:enabled'):preferred)?.focus({preventScroll:true});
    },'step');
    button.setAttribute('aria-label',title+' · '+label);
    button.disabled=direction<0?index===0:index===count-1;
  };
  step('Précédent',-1);
  node(group,'span','page-number',(index+1)+' / '+count).setAttribute('aria-live','polite');
  step('Suivant',1);
  return group;
}

const decimal=new Intl.NumberFormat('fr-FR',{maximumFractionDigits:2});
export function decimalBytes(bytes) {
  if(!Number.isFinite(bytes) || bytes<0) return 'Indisponible';
  if(bytes>=1e9) return decimal.format(bytes/1e9)+' Go';
  if(bytes>=1e6 || !bytes) return decimal.format(bytes/1e6)+' Mo';
  if(bytes>=1000) return decimal.format(bytes/1000)+' ko';
  return decimal.format(bytes)+' o';
}

// Seulement pour une partie et un total de même périmètre et de même unité.
export function percentage(part,total) {
  return Number.isFinite(part) && Number.isFinite(total) && total>0 && part>=0 && part<=total
    ? part/total*100 : null;
}

export function hourMinute(stamp,zone) {
  if(!Number.isSafeInteger(stamp) || stamp<0 || stamp>8640000000000) return null;
  return new Date(stamp*1000).toLocaleTimeString('fr-FR',{
    hour:'2-digit',minute:'2-digit',timeZone:zone||document.documentElement.dataset.zone||'Europe/Paris'
  });
}

export function duration(seconds,{showSeconds=false}={}) {
  if(!Number.isSafeInteger(seconds) || seconds<0) return null;
  const days=Math.floor(seconds/86400),hours=Math.floor(seconds/3600)%24;
  if(days) return days+' j '+hours+' h';
  const minutes=Math.floor(seconds/60)%60;
  if(hours) return hours+' h '+minutes+' min';
  if(minutes) return minutes+' min';
  return showSeconds?seconds+' s':'< 1 min';
}

export function bar(parent,{value,max=100,unit='%',label,thresholds,stale,tone,style=1}) {
  if(!Number.isFinite(value) || !Number.isFinite(max) || max<=0) return null;
  const meter=node(parent,'progress','level');
  meter.dataset.bar=style===1?String(style):'1';
  meter.dataset.tone=toneAt(value,thresholds,stale);
  if(tone && !stale && Object.hasOwn(colors,tone)) meter.dataset.tone=tone;
  meter.max=max;
  meter.value=Math.min(max,Math.max(0,value));
  meter.setAttribute('aria-label',label);
  meter.setAttribute('aria-valuetext',decimal.format(value)+(unit?' '+unit:''));
  return meter;
}

export function title(parent,label,note) {
  const row=node(parent,'div','section-title');
  node(row,'h3','',label);
  if(note) node(row,'span','note',note);
  return row;
}

export function indicators(parent,items,{variant='number',stale=false,period,note}={}) {
  const row=node(parent,'div','indicators');
  row.dataset.variant=variant;
  for(const {label,value,total,unit,thresholds,tone,field} of items) {
    const cell=node(row,'div','metric');
    const ink=node(cell,'strong','figure');
    ink.dataset.tone=stale?'unknown':tone??toneAt(value,thresholds);
    const number=n=>typeof n==='number'?(Number.isFinite(n)?decimal.format(n):'—'):n??'—';
    node(ink,'span','magnitude',number(value));
    if(total!=null) {
      node(ink,'span','separator',' / ');
      node(ink,'span','magnitude',number(total));
    }
    if(unit && value!=null) node(ink,'span','unit',' '+unit);
    if(field) ink.dataset.field=field;
    node(cell,'span','metric-title',label);
  }
  if(period) title(parent,period,note);
  return row;
}

export function fact(parent,{label,value,tone,field,detail}) {
  const row=node(parent,'article','fact');
  const term=node(row,'div','fact-label');
  node(term,'strong','',label);
  if(detail) node(term,'span','note',detail);
  const result=node(row,'b','fact-value',value??'Indisponible');
  if(tone) result.dataset.tone=tone;
  if(field) result.dataset.field=field;
  return row;
}

// Garder les lignes directement dans le fragment pour la pagination du cœur.
export function facts(parent,items,{stale=false}={}) {
  for(const item of items) fact(parent,stale || item.value==null?{...item,tone:'unknown'}:item);
}

export function capacity(parent,{label,value,used,free,thresholds,stale,tone:level}) {
  const row=node(parent,'article','capacity');
  const head=node(row,'div','capacity-head');
  node(head,'strong','',label);
  const tone=!stale && Object.hasOwn(colors,level)?level:toneAt(value,thresholds,stale);
  node(head,'b','',value==null?'—':decimal.format(value)+' %').dataset.tone=tone;
  bar(row,{value,label,thresholds,stale,tone});
  const legend=node(row,'div','keys');
  node(legend,'span','',used);
  node(legend,'b','',free);
  const hint={good:'Espace suffisant',warning:'Espace limité',critical:'Presque plein',
    unknown:stale?'Dernier relevé connu':'Mesure indisponible'};
  node(row,'div','scale-label',hint[tone]).dataset.tone=tone;
  return row;
}

export function legend(parent,[warning,critical],unit='%') {
  const row=node(parent,'div','legend');
  node(row,'span','','Remplissage');
  for(const [tone,value] of [['warning',warning],['critical',critical]]) {
    node(row,'b','scale-label','Dès '+decimal.format(value)+' '+unit).dataset.tone=tone;
  }
  return row;
}

export function posterList(parent,entries,picture) {
  for(const entry of entries) {
    const row=node(parent,'article','request');
    picture(row,entry.image);
    const info=node(row,'div','poster-info');
    node(info,'strong','',entry.title);
    node(info,'p','',entry.subtitle);
    const status=node(info,'span','request-status '+entry.status,entry.label);
    if(Number.isFinite(entry.percent)) {
      status.append(' · ');
      node(status,'span','quantity',entry.percent+' %');
    }
    if(entry.warning) node(info,'p','blocked',entry.warning);
  }
}

const day=86400000;
const iso=date=>new Date(date).toISOString().slice(0,10);
const month=new Intl.DateTimeFormat('fr-FR',{month:'short',timeZone:'UTC'});
const full=new Intl.DateTimeFormat('fr-FR',{dateStyle:'long',timeZone:'UTC'});

// Calendrier de présence. Un jour manquant n'est pas une valeur nulle.
export function activityMap({list,element,content,history,date,formatCount}) {
  const start=i=>Date.UTC(date.getUTCFullYear(),date.getUTCMonth()-11+i,1);
  const firstDay=iso(start(0));
  let peak=0;
  for(const key of Object.keys(history)) if(key>=firstDay) peak=Math.max(peak,history[key]);
  const box=element(list,'div');
  box.className='watch-history';
  const days=[];
  const selected=content.querySelector('.watch-history button:focus')?.dataset.date;
  let current;
  function activate(cell) {
    if(current) current.tabIndex=-1;
    current=cell;
    cell.tabIndex=0;
  }
  for(const half of [0,6]) {
    const period=element(box,'div');
    const months=element(period,'div');
    months.className='watch-months';
    const grid=element(period,'div');
    grid.className='watch-days';
    const first=start(half),last=start(half+6);
    const offset=(new Date(first).getUTCDay()+6)%7;
    const count=(last-first)/day,columns=Math.ceil((count+offset)/7);
    for(let i=half;i<half+6;i++) element(months,'span',month.format(start(i)));
    grid.style.gridTemplateColumns='repeat('+columns+',1fr)';
    for(let i=-offset;i<columns*7-offset;i++) {
      if(i<0 || i>=count) {
        const pad=element(grid,'span');
        pad.className='watch-padding';
        pad.setAttribute('aria-hidden','true');
        continue;
      }
      const t=first+i*day,key=iso(t),n=history[key];
      if(n==null) {
        days.push(null);
        element(grid,'span').className='watch-empty';
        continue;
      }
      const cell=element(grid,'button');
      cell.dataset.date=key;
      cell.dataset.level=n?Math.ceil(4*Math.sqrt(n/peak)):0;
      cell.tabIndex=-1;
      const label=full.format(t)+' · '+formatCount(n);
      cell.setAttribute('aria-label',label);
      const position=days.length;
      days.push(cell);
      cell.onkeydown=e=>{
        const step={ArrowLeft:-7,ArrowRight:7,ArrowUp:-1,ArrowDown:1}[e.key];
        if(!step) return;
        e.preventDefault();
        // Un pas horizontal reste sur le même jour de la semaine.
        let next=position+step;
        while(days[next]===null) next+=step;
        days[next]?.focus({preventScroll:true});
      };
      cell.onfocus=cell.onclick=()=>{activate(cell);detail.textContent=label};
      cell.onmouseenter=()=>{detail.textContent=label};
      cell.onmouseleave=cell.onblur=()=>{detail.textContent=box.querySelector('button:focus')?.getAttribute('aria-label')||record};
    }
  }
  const bottom=element(box,'div');
  bottom.className='watch-summary';
  const target=(selected&&days.find(b=>b?.dataset.date===selected))||days.findLast(Boolean);
  if(!target) {
    element(bottom,'span','Historique indisponible');
    if(selected) queueMicrotask(()=>content.focus({preventScroll:true}));
    return;
  }
  const record='Record · '+formatCount(peak);
  const detail=element(bottom,'span',record);
  const scale=element(bottom,'span','Moins');
  for(let n=0;n<5;n++) element(scale,'i').dataset.level=n;
  scale.append('Plus');
  activate(target);
  if(selected) queueMicrotask(()=>target.focus({preventScroll:true}));
}
