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
    '<text x="50" y="64.5" font-size="24" font-weight="650"></text></svg>';
  const hours=node.querySelector('text');
  const calendar=button.querySelector('.caption');
  return now=>{
    const value=time.format(now);
    const label=day.format(now);
    const capitalized=label[0].toLocaleUpperCase('fr')+label.slice(1);
    if(hours.textContent!==value) hours.textContent=value;
    if(calendar.textContent!==capitalized) calendar.textContent=capitalized;
    return 'Horloge · '+value+' · '+date.format(now);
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
  let minute,label;
  tick=()=>{
    const now=Date.now(),current=Math.floor(now/60000);
    if(minute!==current){
      label=update(now);
      minute=current;
    }
    if(button.getAttribute('aria-label')!==label)button.setAttribute('aria-label',label);
  };
  resume();
}
