import {paint} from '../../portal/cadrans.js';

export const center=true;
export const dynamicSymbol=true;
export const passive=true;

const timeZone=document.documentElement.dataset.zone;
const time=new Intl.DateTimeFormat('fr-FR',{timeZone,hour:'2-digit',minute:'2-digit',hourCycle:'h23'});
const day=new Intl.DateTimeFormat('fr-FR',{timeZone,weekday:'short',day:'numeric',month:'short'});
const date=new Intl.DateTimeFormat('fr-FR',{timeZone,dateStyle:'full'});

// Les sept octets de chaque chiffre décrivent ses sept lignes de cinq points.
const digits=[
  '0e11131519110e','040c040404040e','0e11010204081f','1e01010e01011e','02060a121f0202',
  '1f10101e01011e','0608101e11110e','1f010204080808','0e11110e11110e','0e11110f01020c'
].map(rows=>rows.match(/../g).map(hex=>parseInt(hex,16)));
function matrix(value,pitch){
  const paths=['','',''];
  const glyphs=[...value].map(c=>c===':'?[1,[0,0,1,0,1,0,0]]:[5,digits[+c]]);
  const start=110-pitch*(glyphs.reduce((n,[width])=>n+width+1,0)-2)/2;
  // Deux demi-cercles pleins. Un trait quasi nul à bouts ronds disparaît sur Safari.
  const dot='m-.398 0a.398 .398 0 0 0 .796 0a.398 .398 0 0 0-.796 0z';
  let x=0;
  for(const [width,rows] of glyphs){
    for(let row=0;row<7;row++)for(let col=0;col<width;col++){
      const on=rows[row]&(1<<(width-1-col));
      paths[on?(width===1?2:1):0]+='M'+(x+col)+' '+(row-3)+dot;
    }
    x+=width+1;
  }
  // Trois chemins au maximum, sans nœud DOM par point.
  const colors=['#202129','#f8f2df','#ffc04c'];
  return '<g class="matrix" transform="translate('+start+' 123) scale('+pitch+')">'+
    paths.map((d,i)=>d?'<path fill="'+colors[i]+'" d="'+d+'"/>':'').join('')+'</g>';
}

function face(outline,content){
  return '<svg viewBox="0 0 220 246" aria-hidden="true" font-family="system-ui" text-anchor="middle" fill="#fbbb58">'+
    '<path transform="translate(110 123) scale(2)" fill="#080a0e" stroke="#303441" stroke-width="1.5" d="'+outline+'"/>'+
    content+'</svg>';
}

let timer,tick;
export function suspend(){
  clearInterval(timer);
  timer=null;
}
export function resume(){
  if(timer || document.hidden || !tick)return;
  tick();
  timer=setInterval(tick,1000);
}
export function dialView({button,calendar}){
  if(tick)return;
  let minute,full,hour,editing=false;
  tick=()=>{
    const now=Date.now(),current=Math.floor(now/60000);
    const placement=document.body.hasAttribute('data-placement');
    const restore=editing && !placement;
    editing=placement;
    if(minute===current && !restore && (placement ||
      button.getAttribute('aria-label')==='Horloge · '+hour &&
      (!calendar || calendar.getAttribute('aria-label')==='Date · '+full)))return;
    hour=time.format(now);
    paint(button,'Horloge',hour,outline=>face(outline,matrix(hour,7)));
    const label=date.format(now);
    if(calendar && (label!==full || restore ||
      (!placement && calendar.getAttribute('aria-label')!=='Date · '+label))){
      const parts=Object.fromEntries(day.formatToParts(now).map(({type,value})=>[type,value.toLocaleUpperCase('fr')]));
      paint(calendar,'Date',label,outline=>face(outline,
        '<text x="110" y="64" font-size="16" letter-spacing="2" font-weight="680">'+parts.weekday+'</text>'+
        matrix(parts.day,11)+'<text x="110" y="199" font-size="17" font-weight="600">'+parts.month+'</text>'));
    }
    full=label;
    minute=current;
  };
  resume();
}
