import {readingDay} from '/portal/media.js';

export const showReading = true;
export const allowEmpty = true;

export const openLabel = 'Ouvrir Tautulli';

const day=86400000;
const iso=date=>new Date(date).toISOString().slice(0,10);
const month=new Intl.DateTimeFormat('fr-FR',{month:'short',timeZone:'UTC'});
const full=new Intl.DateTimeFormat('fr-FR',{dateStyle:'long',timeZone:'UTC'});
const plays=n=>n.toLocaleString('fr-FR')+(n>1?' lectures':' lecture');

export function detailView({x,list,element,content,data}) {
  const history=x??{};
  const end=Object.keys(history).sort().at(-1);
  const date=new Date(end ?? readingDay(data?.timestamp) ?? readingDay(Math.floor(Date.now()/1000)));
  const start=i=>Date.UTC(date.getUTCFullYear(),date.getUTCMonth()-11+i,1);
  const values=Object.entries(history).filter(([key])=>key>=iso(start(0))).map(([,n])=>n);
  const peak=Math.max(0,...values);
  const box=element(list,'div');
  box.className='watch-history';
  const top=element(box,'div');
  element(top,'span','12 derniers mois');
  const days=[];
  const selected=content.querySelector('.watch-history button:focus')?.dataset.date;
  let current;
  function activate(cell) {
    if(current) current.tabIndex=-1;
    current=cell;
    cell.tabIndex=0;
  }
  for(const half of [0,6]) {
    const months=element(box,'div');
    months.className='watch-months';
    const grid=element(box,'div');
    grid.className='watch-days';
    const first=start(half),last=start(half+6);
    const offset=(new Date(first).getUTCDay()+6)%7;
    const columns=Math.ceil(((last-first)/day+offset)/7);
    for(let i=half;i<half+6;i++) element(months,'span',month.format(start(i)));
    grid.style.gridTemplateColumns='repeat('+columns+',1fr)';
    for(let i=-offset;first+i*day<last;i++) {
      if(i<0) {element(grid,'span');continue}
      const t=first+i*day,key=iso(t),n=history[key];
      if(n==null) {element(grid,'span').className='watch-empty';continue}
      const cell=element(grid,'button');
      cell.dataset.date=key;
      cell.dataset.level=n?Math.ceil(4*Math.sqrt(n/peak)):0;
      cell.tabIndex=-1;
      const label=full.format(t)+' · '+plays(n);
      cell.setAttribute('aria-label',label);
      const position=days.length;
      days.push(cell);
      cell.onkeydown=e=>{
        const step={ArrowLeft:-7,ArrowRight:7,ArrowUp:-1,ArrowDown:1}[e.key];
        if(!step) return;
        e.preventDefault();
        days[position+step]?.focus({preventScroll:true});
      };
      cell.onfocus=cell.onclick=()=>{activate(cell);detail.textContent=label};
      cell.onmouseenter=()=>{detail.textContent=label};
      cell.onmouseleave=cell.onblur=()=>{detail.textContent=box.querySelector('button:focus')?.getAttribute('aria-label')||record};
    }
  }
  if(!days.length) {
    element(top,'span','Historique indisponible');
    if(selected) queueMicrotask(()=>content.focus({preventScroll:true}));
    return;
  }
  element(top,'strong',plays(values.reduce((a,b)=>a+b,0)));
  const bottom=element(box,'div');
  bottom.className='watch-summary';
  const record='Record · '+plays(peak);
  const detail=element(bottom,'span',record);
  const scale=element(bottom,'span','Moins');
  for(let n=0;n<5;n++) element(scale,'i').dataset.level=n;
  scale.append('Plus');
  const target=days.find(b=>b.dataset.date===selected)||days.at(-1);
  if(target) {
    activate(target);
    if(selected) queueMicrotask(()=>target.focus({preventScroll:true}));
  }
}
