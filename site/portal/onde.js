// Une couche lumineuse unique, strictement derrière les faces opaques.
export function project(box,width,height) {
  const x=box.left+box.width/2,y=box.top+box.height/2;
  const far=Math.hypot(Math.max(x,width-x),Math.max(y,height-y));
  return {x,y,radius:Math.ceil(far/.8)};
}

let attempted=false;
export async function welcome(grid) {
  if(attempted) return;
  attempted=true;
  const motion=matchMedia('(prefers-reduced-motion:no-preference) and (forced-colors:none)');
  const visible=()=>motion.matches && !document.hidden && document.documentElement.dataset.motion!=='off';
  if(!visible()) return;
  // La grille est déjà interactive pendant le fondu d’entrée.
  await Promise.allSettled(grid.getAnimations().filter(a=>a.animationName==='grid-in').map(a=>a.finished));
  await new Promise(resolve=>requestAnimationFrame(resolve));
  const plate=document.getElementById('portal-backdrop');
  const clock=grid.querySelector('div:not([hidden]) > [data-key=clock]:not([hidden])');
  if(!visible() || !clock || !plate || plate.dataset.mode==='image' || document.querySelector('dialog[open]')) return;
  const box=clock.getBoundingClientRect();
  if(!box.width || !box.height) return;
  const {x,y,radius}=project(box,innerWidth,innerHeight);
  const duration=1040;
  const colors=getComputedStyle(plate,'::before').filter;
  // Une crête chaude et son écho plus faible. Les cartes au-dessus restent intactes.
  function ring() {
    const node=document.createElement('span');
    node.className='opening-wave';
    node.setAttribute('aria-hidden','true');
    Object.assign(node.style,{position:'absolute',pointerEvents:'none',opacity:'0',filter:colors,
      width:2*radius+'px',height:2*radius+'px',left:x-radius+'px',top:y-radius+'px',
      background:'radial-gradient(circle closest-side, #ffc55b00 40%, #ea821629 51%, #ffc55b63 57%, #ffc55b00 64%, #ef831b20 68%, #ffad4270 75%, #ffcb68 80%, #ffb53c40 83%, #fd9d2100 89%)'});
    plate.querySelector('svg').before(node);
    const strength=.69;
    const steps=[[0,0],[.09,.86],[.27,1],[.55,.91],[.78,.57],[.92,.2],[1,0]];
    const motion=node.animate(steps.map(([t,alpha])=>({
      offset:t,transform:'scale('+(1.13*t)+')',opacity:alpha*strength
    })),{duration,easing:'cubic-bezier(.27,.31,.63,.89)',fill:'both',iterations:1});
    return {node,motion};
  }
  const rings=[ring()];
  const close=()=>{
    for(const {node,motion} of rings) {motion.cancel();node.remove()}
    for(const [target,key] of events)target.removeEventListener(key,close);
  };
  const events=[[window,'pagehide'],[window,'resize'],[motion,'change'],[document,'visibilitychange'],
    [window,'portal-appearance'],[window,'portal-geometry']];
  for(const [target,key] of events)target.addEventListener(key,close,{once:true});
  Promise.allSettled(rings.map(({motion})=>motion.finished)).then(close);
  return {x,y,radius,duration,rings};
}
