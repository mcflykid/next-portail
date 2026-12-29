export const slot=10;
export const showReading = true;

function currentWeek(d) {
  const stamp=d.stale?.releases ?? d.observed?.releases ?? d.timestamp;
  return Number.isFinite(stamp) && parisDay({timestamp:stamp})===parisDay(d);
}
export function reading({ d }) {
  if(!currentWeek(d)) return [null];
  return [d.releases?.count ?? d.releases?.length];
}

export function detailView({ x, detail, view }) {
  calendar(x,view,detail);
}

import {element,fit,content,paint} from '/portal/ui.js';
let releaseDay;
export function resetDay() { releaseDay=null }
export function parisDay(data){
  return new Intl.DateTimeFormat('sv-SE',{timeZone:(document.documentElement.dataset.zone||'Europe/Paris')}).format(new Date((data.consultedAt ?? data.timestamp)*1000));
}
export function calendar(x,{list,line,summary,data},detail) {
  fit.disconnect();
  if(!currentWeek(data)) {
    releaseDay=null;
    line('Calendrier en attente d’actualisation');
    return;
  }
  const paris=parisDay(data);
  const start=Date.parse(paris+'T12:00:00Z');
  const dayName=(day,options)=>new Date(day+'T12:00:00Z').toLocaleDateString('fr-FR',{...options,timeZone:'UTC'});
  const dates=Array.from({length:7},(_,i)=>new Date(start+i*86400000).toISOString().slice(0,10));
  x=x.filter(([day])=>dates.includes(day));
  if(!x.some(([day])=>day===releaseDay)) releaseDay=null;
  const week=element(list,'div');
  week.className='week';
  const month=day=>dayName(day,{month:'long'});
  summary.textContent=month(paris)+(month(dates[6])!==month(paris)?' – '+month(dates[6]):'');
  dates.forEach((day,i)=>{
    const types=new Set(x.filter(item=>item[0]===day).map(item=>item[1]));
    const button=element(week,'button');
    button.dataset.day=day;
    button.disabled=!types.size;
    button.setAttribute('aria-label',dayName(day,{weekday:'long',day:'numeric',month:'long'}));
    button.setAttribute('aria-pressed',String(day===releaseDay));
    if(!i) button.setAttribute('aria-current','date');
    element(button,'span',dayName(day,{weekday:'short'}).replace('.',''));
    element(button,'b',Number(day.slice(-2)));
    const dots=element(button,'span');
    for(const type of types) element(dots,'i').className=type==='Film'?'movie':'series';
    button.onclick=()=>{
      releaseDay=releaseDay===day?null:day;
      detail('releases');
      content.scrollTop=0;
      content.querySelectorAll('.week button')[i].focus({preventScroll:true});
    };
  });
  if(!x.length) line('Aucune sortie sur les 7 prochains jours');
  let lastDay;
  for(const [day,type,title,cover] of x) {
    if(releaseDay && releaseDay!==day) continue;
    if(lastDay!==day){
      const relative=day===paris?'Aujourd’hui':day===dates[1]?'Demain':dayName(day,{weekday:'long'});
      const label=element(list,'h3',relative+' · '+dayName(day,{day:'numeric',month:'long'}));
      if(day===paris) label.className='today';
      lastDay=day;
    }
    const movie=type==='Film';
    const row=line('',movie?'Film':'Série');
    const heading=row.querySelector('strong');
    element(heading,'span',title);
    fit.observe(heading);
    if(cover){
      const image=element(row,'canvas');
      image.hidden=true;
      image.className='release-cover';
      paint(image,cover);
    }
    row.className=movie?'movie':'series';
  }
}

export const itemList=true;
export const onClose=resetDay;
export const sheetDay=data=>currentWeek(data)?parisDay(data):null;
export const reuseSheet=(data,sheet)=>sheet.day===sheetDay(data);
