export const center=true;
export const dynamicSymbol=true;
export const passive=true;

const timeZone=document.documentElement.dataset.zone;
const time=new Intl.DateTimeFormat('fr-FR',{timeZone,hour:'2-digit',minute:'2-digit',hourCycle:'h23'});
const day=new Intl.DateTimeFormat('fr-FR',{timeZone,weekday:'short',day:'numeric',month:'short'});
const date=new Intl.DateTimeFormat('fr-FR',{timeZone,dateStyle:'full'});

let timer, tick;

function face(button) {
  const node=button.querySelector('.dial');
  node.innerHTML='<svg viewBox="0 0 100 112" aria-hidden="true" fill="#fff" text-anchor="middle" font-family="-apple-system, system-ui, sans-serif">'+
    '<text x="50" y="59" font-size="24" font-weight="650"></text>'+
    '<text x="50" y="77" font-size="10.8" fill="#c6cad1"></text></svg>';
  const [hours,calendar]=node.querySelectorAll('text');
  return now=>{
    const value=time.format(now);
    const label=day.format(now);
    const capitalized=label[0].toLocaleUpperCase('fr')+label.slice(1);
    if(hours.textContent!==value) hours.textContent=value;
    if(calendar.textContent!==capitalized) calendar.textContent=capitalized;
  };
}

export function suspend() {
  clearInterval(timer);
  timer=null;
}

export function resume() {
  if(timer || document.hidden || !tick) return;
  tick();
  timer=setInterval(tick,1000);
}

export function dialView({button}) {
  if(tick) return;
  const update=face(button);
  tick=()=>{
    const now=new Date();
    update(now);
    button.setAttribute('aria-label','Horloge · '+time.format(now)+' · '+date.format(now));
  };
  resume();
}
