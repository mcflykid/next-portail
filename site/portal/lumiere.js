// Le SVG de la plaque fournit le pas et l’origine réels.
const palettes={jaune:[255,168,55],bleu:[62,165,255],vert:[55,236,163],rouge:[255,83,60]};
const graphite={plastique:1,metal_texture:.79,metal_brosse:.84,carbone:1.13};
// Dans le comparateur validé, une intensité de 65 % vaut une unité.
// Les trois intensités sont fixes. Diffusion et étalonnage sont systématiques.
const niveaux=Object.freeze({bevel:55/65,dust:100/65,hover:35/65});
export function apparence(theme,{material,glow}){
  const light=Object.hasOwn(palettes,glow)?palettes[glow]:palettes.jaune;
  const gain=.81*(Object.hasOwn(graphite,material)?graphite[material]:1);
  return {...niveaux,light:[...light],gain,shade:theme==='nature'?[9,39,35]:[15,23,55]};
}

function layout(options) {
  const mesh=document.querySelector('#plate-mesh'), m=mesh?.getCTM();
  if(!m||!mesh.childElementCount)return;
  const w=innerWidth,h=innerHeight,step=m.a*110;
  const clock=document.querySelector('nav [data-key=clock]')?.getBoundingClientRect();
  if(!clock?.width||step<=0)return;
  const cx=clock.x+clock.width*.5,cy=clock.y+clock.height*.5;
  const radius=Math.min(w,h)*.69, cells=[];
  // radial.js a déjà déplié les lignes en cellules et appliqué leur translation.
  for(const node of mesh.children){
    if(!node.getAttribute('href')?.startsWith('#plate-grain-'))continue;
    const x=m.e+m.a*node.x.baseVal.value, y=m.f+m.d*node.y.baseVal.value;
    if(x < -step*.65||x>w+step*.65||y < -step*.68||y>h+step*.68)continue;
    const t=Math.hypot(x-cx,y-cy)/radius;
    const intensity=.21+.79*Math.exp(-4.3*(t-.48)**2);
    cells.push(x,y,intensity);
  }
  if(!cells.length)return;
  const scale=Math.min(1,Math.sqrt(1000000/(w*h)));
  return {w,h,cx,cy,step,radius,scale,cells:new Float32Array(cells),...options};
}
function raster(c,s){
  const {w,h,scale}=s;
  const width=Math.round(w*scale),height=Math.round(h*scale);
  if(c.width!==width||c.height!==height){c.width=width;c.height=height}
}
function drawCanvas(canvas,s) {
  const c=canvas.getContext('2d'),{scale,w,h,cx,cy,step,radius:R,light:L,shade:S,cells,gain}=s;
  c.setTransform(scale,0,0,scale,0,0); c.clearRect(0,0,w,h);
  const rgba=(v,a)=>'rgba('+v.join(',')+','+a+')';
  function tint(x,y,r,from,stops){
    const g=c.createRadialGradient(x,y,0,x,y,r);
    for(const [t,a] of stops)g.addColorStop(t,rgba(from,a*gain));
    c.fillStyle=g;c.fillRect(0,0,w,h);
  }
  tint(cx,cy,Math.hypot(w,h)*.55,S,[[0,0],[.4,.09],[1,.49]]);
  tint(cx,cy,R,L,[[0,.054],[.75,0],[1,0]]);
  c.globalCompositeOperation='lighter';
  // Un timbre par taille et par couleur. Les pixels des widgets ne sont jamais lus.
  const n=Math.ceil(step*1.6*scale),p=document.createElement('canvas');
  p.width=p.height=n;
  const g=p.getContext('2d');g.translate(n/2,n/2);g.scale(step*scale/110,step*scale/110);
  const path=new Path2D(document.querySelector('#plate-cell').getAttribute('d'));
  for(const [width,a] of [[32,.018],[20,.034],[12,.057],[7,.09],[3,.055]]){
    g.strokeStyle=rgba(L,a*gain);g.lineWidth=width;g.stroke(path);
  }
  const size=n/scale;
  for(let i=0;i<cells.length;i+=3){
    c.globalAlpha=cells[i+2];c.drawImage(p,cells[i]-size/2,cells[i+1]-size/2,size,size);
  }
  c.globalAlpha=1;c.globalCompositeOperation='source-over';
}
// Une texture locale par couleur, avec rainures, biseaux, masque du survol
// et particule. Conserver une plaque statique pour les seuls pixels à rétablir.
function surface2D(canvas) {
  const view=canvas.getContext('2d');
  if(!view)throw Error('Contexte Canvas 2D indisponible');
  const layer=document.createElement('canvas'),wash=document.createElement('canvas');
  const still=layer.getContext('2d'), tint=wash.getContext('2d');
  let sheet, dust=[], oldHalo, dirty=[], cacheKey, hover, moved;
  const clip=x=>Math.min(1,Math.max(0,x));
  const ease=x=>x*x*(3-2*x);
  function field(s) {
    // Carte basse fréquence. Aucun accès aux pixels des widgets.
    const {w,h,cx,cy,radius:R,light:L,shade:S,gain}=s;
    const W=wash.width=Math.ceil(w/12),H=wash.height=Math.ceil(h/12);
    const image=tint.createImageData(W,H),v=image.data;
    const edge=[.008*255,.015*255,.029*255];
    for(let j=0;j<H;j++)for(let i=0;i<W;i++){
      const x=(i+.5)*w/W-cx,y=(j+.5)*h/H-cy;
      const r=Math.sqrt(x*x+y*y)/R;
      const darkness=gain*.58*ease(clip((Math.sqrt(x*x/(w*w)+y*y/(h*h))*1.46-.22)/.78));
      const vignetting=ease(clip((r-.62)/.72)), glow=gain*.044*Math.exp(-3.2*r*r);
      const alpha=darkness+glow*(1-darkness),k=(j*W+i)*4;
      for(let d=0;d<3;d++)v[k+d]=((S[d]+(edge[d]-S[d])*vignetting)*darkness+L[d]*glow)/alpha;
      v[k+3]=255*alpha;
    }
    tint.putImageData(image,0,0);
    still.drawImage(wash,0,0,layer.width,layer.height);
  }
  function prepare(s,source){
    const {cells,step,scale}=s;
    const W=canvas.width,H=canvas.height,P=step*scale,n=P*1.56;
    const signature=[W,H,s.w,s.h,s.cx,s.cy,step,cells.length,cells[0],cells[1],s.light,s.shade,s.gain,s.bevel].join();
    if(cacheKey!==signature || sheet!==source){
      sheet=source;
      if(layer.width!==W||layer.height!==H){layer.width=W;layer.height=H}
      else still.clearRect(0,0,W,H);
      still.globalAlpha=1;
      field(s);
      dust=[];
      for(let i=0;i<cells.length;i+=3){
        const x=cells[i]*scale,y=cells[i+1]*scale;
        still.globalAlpha=s.gain*cells[i+2];
        still.drawImage(sheet,0,0,256,256,x-n/2,y-n/2,n,n);
        const seed=((i/3+1)*.61803399)%1;
        if(seed>.78)dust.push([x+.489*P,y,seed]);
      }
      still.globalAlpha=s.bevel;
      for(let i=0;i<cells.length;i+=3)still.drawImage(sheet,0,256,256,256,cells[i]*scale-n/2,cells[i+1]*scale-n/2,n,n);
      cacheKey=signature;
    }
    view.setTransform(1,0,0,1,0,0);
    view.globalAlpha=1;
    view.clearRect(0,0,W,H);
    view.drawImage(layer,0,0);
    dirty=[];oldHalo=undefined;moved=undefined;
  }
  function halo(s,point){
    const {scale,step,cells}=s, P=step*scale;
    const x=point[0]*scale,y=point[1]*scale;
    if(moved?.[0]===x&&moved[1]===y)return;
    const n=P*1.56,r=Math.ceil(P*2),size=r*2;
    hover??=document.createElement('canvas');
    const g=hover.getContext('2d');
    if(hover.width!==size)hover.width=hover.height=size;
    g.clearRect(0,0,size,size);
    for(let i=0;i<cells.length;i+=3){
      const dx=cells[i]*scale-x,dy=cells[i+1]*scale-y;
      if(Math.abs(dx)>r+n/2||Math.abs(dy)>r+n/2)continue;
      g.drawImage(sheet,0,512,256,256,r+dx-n/2,r+dy-n/2,n,n);
    }
    const mask=g.createRadialGradient(r,r,0,r,r,r);
    for(let i=0;i<=12;i++)mask.addColorStop(i/12,'rgba(0,0,0,'+Math.exp(-1.8*(i/6)**2)+')');
    g.globalCompositeOperation='destination-in';
    g.fillStyle=mask;g.fillRect(0,0,size,size);
    g.globalCompositeOperation='source-over';
    moved=[x,y];
  }
  function draw(s,seconds,mouse){
    const {scale,step}=s;
    view.globalAlpha=1;
    // Copier seulement les rectangles mobiles depuis le fond non animé.
    if(oldHalo)dirty.push(oldHalo);
    // Le mode copy efface également ce qui est hors de la source sur certains moteurs.
    // Employer un découpage commun, puis rétablir le mode normal.
    if(dirty.length){
      view.save();view.beginPath();
      for(const [x,y,size] of dirty)view.rect(x,y,size,size);
      view.clip();
      view.globalCompositeOperation='copy';
      view.drawImage(layer,0,0);
      view.restore();
      dirty.length=0;
    }
    oldHalo=undefined;
    if(mouse[2]>0 && s.hover){
      halo(s,mouse);
      const wh=hover.width,x=moved[0]-wh/2,y=moved[1]-wh/2;
      view.globalAlpha=mouse[2]*s.hover;
      view.drawImage(hover,x,y);
      oldHalo=[Math.floor(x)-1,Math.floor(y)-1,wh+3];
    }
    const pitch=step*scale,r=12*scale,size=Math.ceil(r*2)+4;
    for(const [cx,cy,seed] of dust){
      const t=seconds*(.17+.18*seed)+seed*48.1;
      const f=.28+.72*(.5+.5*Math.cos(t*2.7))**3;
      const x=cx-r,y=cy+.197*pitch*Math.sin(t)-r;
      view.globalAlpha=clip(f*s.dust);
      view.drawImage(sheet,0,768,24,24,x,y,2*r,2*r);
      dirty.push([Math.floor(x)-2,Math.floor(y)-2,size]);
    }
    view.globalAlpha=1;
  }
  return {prepare,draw};
}
function activeSheets() {
  let key,image;
  return (name,queue)=>{
    if(!Object.hasOwn(palettes,name))name='jaune';
    if(name!==key){
      if(image)image.onload=null;
      key=name;image=new Image();
      image.onload=queue;
      image.src='/portal/relief-'+name+'.png';
    }
    return image.complete && image.naturalWidth===256 && image.naturalHeight===792 ? image : null;
  };
}

function attach(){
  const c=document.createElement('canvas');
  c.setAttribute('aria-hidden','true');
  Object.assign(c.style,{position:'absolute',inset:'0',width:'100%',height:'100%',pointerEvents:'none'});
  document.querySelector('#portal-backdrop').append(c);return c;
}

export function installer(getTheme){
  const sheet=activeSheets();
  let canvas,pass,scene,frame=0,timer=0,previous=0,seconds=0;
  const point=new Float32Array(3),target=new Float32Array(3);
  const root=document.documentElement;
  const layer=document.getElementById('portal-backdrop');
  const reduced=matchMedia('(prefers-reduced-motion: reduce)');
  const contrast=matchMedia('(forced-colors: active)');
  const light=()=>reduced.matches||root.dataset.motion==='off';
  const blocked=()=>document.hidden||document.body.hasAttribute('data-placement')||
    Boolean(document.querySelector('dialog[open]'));
  function stop(){
    clearTimeout(timer);cancelAnimationFrame(frame);frame=timer=previous=0;
  }
  function tick(t){
    frame=0;
    if(!pass||!scene||blocked())return;
    // La préférence peut être lisible avant la notification de changement.
    if(light()){render();return}
    const dt=previous?Math.min(.11,(t-previous)/1000):.044;
    // Fixe garde la surface et les particules à phase constante. Le survol
    // n'anime que sa transition, puis le fond ne programme plus de trame.
    const fixed=layer.dataset.mode==='fixe';
    previous=t;
    if(!fixed)seconds+=dt;
    const k=1-Math.exp(-dt*8);
    for(let i=0;i<3;i++){
      point[i]+=(target[i]-point[i])*k;
      if(Math.abs(target[i]-point[i])<(i===2?.003:.08))point[i]=target[i];
    }
    pass.draw(scene,fixed?0:seconds,point);
    if(fixed&&point.every((value,i)=>value===target[i])){
      previous=0;
      return;
    }
    timer=setTimeout(()=>{timer=0;frame=requestAnimationFrame(tick)},innerWidth<=760?60:38);
  }
  function render(){
    stop();
    if(document.hidden)return;
    const s=layout(apparence(getTheme(),layer.dataset));
    if(!s||contrast.matches||layer.dataset.mode==='image'){
      if(canvas)canvas.hidden=true;
      scene=pass=null;
      return;
    }
    scene=s;
    if(!canvas){
      canvas=attach();
      canvas.addEventListener('contextlost',()=>{
        stop();pass=null;canvas.hidden=true;
      });
      canvas.addEventListener('contextrestored',render);
    }
    canvas.hidden=false;
    raster(canvas,s);
    const texture=!light()&&sheet(layer.dataset.glow,render);
    if(texture){
      try{
        pass??=surface2D(canvas);
        pass.prepare(s,texture);
        canvas.dataset.renderer='texture2d';
        // Un dialogue ou l’édition suspend le mouvement, pas l’alignement.
        if(blocked())pass.draw(s,layer.dataset.mode==='fixe'?0:seconds,point);
        else tick(performance.now());
        return;
      }catch{pass=null}
    }
    // Même surface statique en mouvement réduit ou sans texture exploitable.
    pass=null;
    canvas.dataset.renderer='canvas';
    try{drawCanvas(canvas,s)}catch{canvas.hidden=true}
  }
  function queue(){
    stop();
    if(!blocked())frame=requestAnimationFrame(render);
  }
  function visibility(){
    point.fill(0);target.fill(0);queue();
  }
  function wake(){
    if(!timer&&!frame&&pass&&scene&&!canvas.hidden&&!blocked()&&!light()){
      frame=requestAnimationFrame(tick);
    }
  }
  function leave(){
    if(!target[2])return;
    target[2]=0;
    wake();
  }
  addEventListener('pointermove',event=>{
    if(event.pointerType!=='mouse'||!pass||!scene||canvas.hidden||light()||blocked())return;
    if(!event.target.closest?.('nav [data-key]')){leave();return}
    if(!point[2]){point[0]=event.clientX;point[1]=event.clientY}
    target.set([event.clientX,event.clientY,1]);
    wake();
  },{passive:true});
  document.addEventListener('pointerleave',leave);addEventListener('blur',leave);
  document.addEventListener('visibilitychange',visibility);
  addEventListener('pagehide',stop);addEventListener('pageshow',visibility);
  reduced.addEventListener('change',visibility);
  contrast.addEventListener('change',visibility);
  const observer=new MutationObserver(visibility);
  observer.observe(document.querySelector('dialog'),{attributes:true,attributeFilter:['open']});
  observer.observe(document.body,{attributes:true,attributeFilter:['data-placement']});
  observer.observe(root,{attributes:true,attributeFilter:['data-motion']});
  observer.observe(layer,{attributes:true,attributeFilter:['data-material','data-mode','data-glow']});
  addEventListener('portal-appearance',visibility);
  // Le cœur a déjà regroupé les changements de taille et de défilement.
  // Une deuxième attente étirerait la plaque précédente sur la nouvelle grille.
  addEventListener('portal-geometry',render);
  visibility();
}
