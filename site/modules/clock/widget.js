export const center=true;
export const dynamicSymbol=true;
export const passive=true;

const timeZone=document.documentElement.dataset.zone;
const partsFormat=new Intl.DateTimeFormat('fr-FR',{timeZone,day:'2-digit',hour:'2-digit',minute:'2-digit',hourCycle:'h23'});
const day=new Intl.DateTimeFormat('fr-FR',{timeZone,weekday:'short'});
const date=new Intl.DateTimeFormat('fr-FR',{timeZone,dateStyle:'full'});

let timer, tick;

function face(button) {
  const node=button.querySelector('.dial');
  node.innerHTML=`<svg viewBox="0 0 100 100" aria-hidden="true" fill="#fff" text-anchor="middle" font-family="-apple-system, system-ui, sans-serif" font-weight="300">
    <path d="M50 28v44" stroke="white" stroke-opacity=".75" stroke-width=".65"/>
    <g font-size="24"><text x="31" y="56"></text><text x="69" y="56"></text></g>
    <g font-size="9" opacity=".8" font-weight="500"><text x="36" y="72"></text><text x="61" y="72"></text></g>
  </svg>`;
  const parts=node.querySelectorAll('text');
  return now=>{
    button.style.setProperty('--part',now.getSeconds()/60*100+'%');
    const valuesByName=Object.fromEntries(partsFormat.formatToParts(now).map(p=>[p.type,p.value]));
    const values=[valuesByName.hour,valuesByName.minute,day.format(now).replace('.','').toUpperCase(),valuesByName.day];
    parts.forEach((part,i)=>{if(part.textContent!==values[i]) part.textContent=values[i]});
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
    button.setAttribute('aria-label','Horloge · '+now.toLocaleTimeString('fr-FR',{timeZone,hour:'2-digit',minute:'2-digit'})+' · '+date.format(now));
  };
  resume();
}
