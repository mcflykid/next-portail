// Le vol est calculé une seule fois, uniquement pour la variante animée.
export function flight(){
  let seed=501,angle=0;
  const random=()=>((seed=Math.imul(seed,1664525)+1013904223>>>0)/4294967296);
  const clip=([x,y])=>{
    const a=Math.abs(x-110),b=Math.abs(y-123);
    const k=Math.min(1,78.5/Math.max(a,.5*a+.8660254*b));
    return [110+(x-110)*k,123+(y-123)*k];
  };
  const path=[];
  // La première excursion se referme à 10 s.
  const start=[34,108];
  let prev=start;
  function segment(to,c1,c2,dt){
    const p0=prev,p1=clip(c1),p2=clip(c2),p3=clip(to);
    const count=Math.ceil(dt*6);
    for(let i=0;i<count;i++){
      const t=i/count,u=1-t;
      const [x,y]=p0.map((v,k)=>u*u*u*v+3*u*u*t*p1[k]+3*u*t*t*p2[k]+t*t*t*p3[k]);
      const [dx,dy]=p0.map((v,k)=>u*u*(p1[k]-v)+2*t*u*(p2[k]-p1[k])+t*t*(p3[k]-p2[k]));
      const heading=Math.atan2(dx,-dy)*180/Math.PI;
      angle+=((heading-angle+5400+180)%360)-180;
      path.push({x,y,angle,dt:dt/count});
    }
    prev=p3;
  }
  segment([69,65],[34,78],[54,65],1.15);
  segment([96,103],[85,65],[73,102],1.15);
  segment([148,48],[119,104],[121,47],1.50);
  segment([167,116],[175,49],[194,105],1.30);
  segment([164,172],[145,125],[147,157],1.10);
  segment([104,193],[180,187],[126,211],1.20);
  segment([51,158],[82,175],[73,157],1.25);
  segment(start,[35,162],[34,138],1.35);
  // Courbes successives de durées, rayons et sens différents. Les points de contrôle
  // restent eux aussi dans le polygone intérieur, marge de sécurité comprise.
  let a=Math.PI+.18,dir=1;
  const knots=[start];
  for(let n=1;n<52;n++){
    if(n>1&&random()<.22)dir=-dir;
    a+=dir*(.53+random()*.83);
    const r=45+random()*48;
    knots.push(clip([110+r*Math.cos(a),123+r*1.07*Math.sin(a)]));
  }
  knots.push([49,173],start);
  const vectors=knots.map((p,i)=>{
    if(!i||i===knots.length-1)return [0,-19];
    const v=p.map((_,k)=>knots[i+1][k]-knots[i-1][k]);
    const q=(8+random()*14)/Math.max(1,Math.hypot(...v));
    return v.map(d=>q*d);
  });
  const spans=knots.slice(1).map((p,i)=>.42+Math.hypot(...p.map((v,j)=>v-knots[i][j]))/(48+random()*32));
  const sum=spans.reduce((a,b)=>a+b,0);
  for(let i=1;i<knots.length;i++){
    segment(knots[i],knots[i-1].map((v,k)=>v+vectors[i-1][k]),knots[i].map((v,k)=>v-vectors[i][k]),80*spans[i-1]/sum);
  }
  path.push({...path[0],angle:Math.round(angle/360)*360,dt:0});
  // L'orientation anticipe les demi-tours sans pivoter brusquement à faible vitesse.
  const headings=path.map(p=>p.angle);
  for(let i=1;i<path.length-1;i++){
    let sum=0;
    for(let k=-3;k<=3;k++){
      sum+=(4-Math.abs(k))*headings[Math.max(0,Math.min(i+k,headings.length-1))];
    }
    path[i].angle=sum/16;
  }
  let t=0;
  const css=path.map(({x,y,angle,dt})=>{
    const pct=(t/90*100).toFixed(5);t+=dt;
    return pct+'%{transform:translate('+x.toFixed(2)+'px,'+y.toFixed(2)+'px) rotate('+angle.toFixed(2)+'deg)}';
  }).join('\n');
  if(Math.abs(t-90)>.001)throw Error('durée');
  return '@keyframes vol-libre{\n'+css+'\n}';
}

export function sourceLogo(name){
  return typeof name==='string' && /^logo-[a-f0-9]{16}\.png$/.test(name)
    ? '/modules/clock/'+name : null;
}

export function identite(brand){
  const logo=document.querySelector('#signature');
  function show(variant,label){
    logo.dataset.style=variant;
    logo.setAttribute('aria-label',label);
  }
  const src=sourceLogo(brand);
  if(src){
    const image=logo.querySelector('#image-locale');
    image.onload=()=>show('perso','Logo');
    image.onerror=()=>show('neutre','Votre logo ici');
    image.setAttribute('href',src);
  }else if(brand==='next'){
    const style=document.createElement('style');
    style.textContent=flight();
    document.head.append(style);
    show('maison','NEXT PORTAIL');
  }
  // Le placement ne dépend ni du chargement des effets ni du lecteur WebGL.
  let frame;
  function queue(){
    cancelAnimationFrame(frame);
    if(!document.hidden)frame=requestAnimationFrame(()=>position(logo));
  }
  addEventListener('portal-geometry',queue);
  addEventListener('resize',queue);
  addEventListener('pageshow',queue);
  document.addEventListener('visibilitychange',queue);
  document.querySelector('main').addEventListener('scroll',queue,{passive:true});
  queue();
}

function position(logo){
  const grid=document.querySelector('#plate-mesh'),mesh=grid?.getCTM();
  if(!mesh||!grid.childElementCount){logo.removeAttribute('data-placed');return}
  const step=110*mesh.a,w=innerWidth,h=innerHeight;
  // Le tracé se trouve à deux unités de dessin par unité de la plaque.
  const halfW=55*mesh.a,halfH=61.5*mesh.d;
  const boxes=[...document.querySelectorAll('nav [data-position]')].map(n=>n.getBoundingClientRect()).filter(r=>r.width);
  const l=Math.max(2,Math.min(16,w*.013-5)),t=Math.max(1,Math.min(12,w*.01-4));
  const oldH=Math.max(46.64,Math.min(85.51,w*.0583));
  const aimX=l+oldH*232/206,aimY=t+oldH/2;
  const placements=[];
  for(const node of grid.children){
    if(!node.getAttribute('href')?.startsWith('#plate-grain-'))continue;
    const x=mesh.e+mesh.a*node.x.baseVal.value,y=mesh.f+mesh.d*node.y.baseVal.value;
    if(x-halfW<1||y-halfH<1||x+halfW>w-1||y+halfH>h-1||x>w*.5||y>h*.5)continue;
    let gap=Infinity,boxGap=Infinity;
    for(const r of boxes){
      const dx=Math.abs(r.left+r.width*.5-x),dy=Math.abs(r.top+r.height*.5-y);
      gap=Math.min(gap,Math.max(dx,.5*dx+dy*.8660254)-step*.957);
      boxGap=Math.min(boxGap,Math.max(dx-r.width*.5-halfW,dy-r.height*.5-halfH));
    }
    if(gap<1)continue;
    const cost=Math.hypot(x-aimX,y-aimY)+(boxGap<0?.36*step:0);
    placements.push({x,y,cost,gap});
  }
  const best=placements.sort((a,b)=>a.cost-b.cost)[0];
  logo.toggleAttribute('data-placed',!!best);
  if(!best)return;
  Object.assign(logo.style,{width:2*halfW+'px',height:2*halfH+'px',left:best.x-halfW+'px',top:best.y-halfH+'px'});
}
