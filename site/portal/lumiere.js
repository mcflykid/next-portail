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
const common=`#version 300 es
precision highp float;
uniform vec2 size,center;
uniform vec3 light,shade;
uniform float span,stepPx,gain;
`;
const quad=`vec2 corner(){return vec2((gl_VertexID&1)==0?-1.:1.,gl_VertexID<2?-1.:1.);}`;
function webgl(canvas){
  const g=canvas.getContext('webgl2',{alpha:true,antialias:false,depth:false,stencil:false,powerPreference:'low-power',premultipliedAlpha:true});
  if(!g)return null;
  function program(vertex,fragment){
    const p=g.createProgram();
    function attach(type,src){
      const o=g.createShader(type);g.shaderSource(o,common+src);g.compileShader(o);
      if(!g.getShaderParameter(o,g.COMPILE_STATUS))throw Error(g.getShaderInfoLog(o));
      g.attachShader(p,o);g.deleteShader(o);
    }
    attach(g.VERTEX_SHADER,quad+vertex);attach(g.FRAGMENT_SHADER,'out vec4 color;\n'+fragment);
    g.linkProgram(p);if(!g.getProgramParameter(p,g.LINK_STATUS))throw Error(g.getProgramInfoLog(p));
    const loc=Object.fromEntries(['size','center','light','shade','span','stepPx','gain'].map(n=>[n,g.getUniformLocation(p,n)]));
    return s=>{
      g.useProgram(p);
      g.uniform2f(loc.size,s.w,s.h);g.uniform2f(loc.center,s.cx,s.cy);
      for(const name of ['light','shade'])g.uniform3fv(loc[name],s[name].map(v=>v/255));
      for(const [k,v] of Object.entries({span:s.radius,stepPx:s.step,gain:s.gain}))g.uniform1f(loc[k],v);
    };
  }
  const field=program(`out vec2 pos;
  void main(){vec2 q=corner();pos=(q+1.)*.5*size;gl_Position=vec4(q.x,-q.y,0.,1.);}`,
  `in vec2 pos;
  void main(){
    vec2 p=(pos-center)/span;
    float r=length(p);
    float dark=gain*.58*smoothstep(.22,1.,length((pos-center)/size)*1.46);
    vec3 tint=mix(shade,vec3(.008,.015,.029),smoothstep(.62,1.34,r));
    float glow=gain*.044*exp(-3.2*r*r);
    color=vec4(tint*dark+light*glow,dark+glow*(1.-dark));
  }`);
  const grooves=program(`layout(location=0) in vec3 cell;
  out vec2 local;out float power;
  void main(){local=corner()*.78;power=cell.z;
    vec2 q=(cell.xy+local*stepPx)/size*2.-1.;gl_Position=vec4(q.x,-q.y,0.,1.);}`,
  `in vec2 local;in float power;
  void main(){
    vec2 a=abs(local);
    float dist=abs(max(a.x,dot(a,vec2(.5,.8660254)))-.478);
    float d=dist*dist;
    float value=(.145*exp(-d*690.)+.083*exp(-d*125.)+.019*exp(-d*32.))*power*gain;
    color=vec4(light*value,value);
  }`);
  const buffer=g.createBuffer();
  g.bindBuffer(g.ARRAY_BUFFER,buffer);g.vertexAttribPointer(0,3,g.FLOAT,false,0,0);
  g.disable(g.DEPTH_TEST);g.disable(g.DITHER);g.enable(g.BLEND);g.blendFunc(g.ONE,g.ONE_MINUS_SRC_ALPHA);
  function paint(s){
    if(g.isContextLost())throw Error('Contexte perdu');
    g.viewport(0,0,canvas.width,canvas.height);g.clearColor(0,0,0,0);g.clear(g.COLOR_BUFFER_BIT);
    g.disableVertexAttribArray(0);g.vertexAttribDivisor(0,0);
    field(s);g.drawArrays(g.TRIANGLE_STRIP,0,4);
    grooves(s);
    g.bindBuffer(g.ARRAY_BUFFER,buffer);g.bufferData(g.ARRAY_BUFFER,s.cells,g.DYNAMIC_DRAW);
    g.enableVertexAttribArray(0);g.vertexAttribDivisor(0,1);
    g.drawArraysInstanced(g.TRIANGLE_STRIP,0,4,s.cells.length/3);
  }
  return {paint,g};
}

// La première passe est mise en cache. Seule la surface est animée.
function surface(base){
  const gl=base.g;
  const program=gl.createProgram();
  function shader(kind,source){
    const sh=gl.createShader(kind);
    gl.shaderSource(sh,'#version 300 es\nprecision highp float;\n'+source);
    gl.compileShader(sh);
    if(!gl.getShaderParameter(sh,gl.COMPILE_STATUS))throw Error(gl.getShaderInfoLog(sh));
    gl.attachShader(program,sh);gl.deleteShader(sh);
  }
  shader(gl.VERTEX_SHADER,`
  layout(location=0) in vec3 cell;
  uniform vec2 size;
  uniform float pitch,time;
  out vec2 local,world;
  flat out vec2 point;
  flat out float flicker;
  void main(){
    vec2 quad=vec2((gl_VertexID&1)==0?-1.:1.,gl_VertexID<2?-1.:1.);
    local=quad*.67;
    world=cell.xy+local*pitch;
    vec2 q=world/size*2.-1.;
    gl_Position=vec4(q.x,-q.y,0.,1.);
    float seed=fract(float(gl_InstanceID+1)*.61803399);
    float t=time*(.17+.18*seed)+seed*48.1;
    // Un seul côté par cellule pour éviter les doublons sur une rainure commune.
    point=vec2(.489,.197*sin(t));
    flicker=seed>.78?(.28+.72*pow(.5+.5*cos(t*2.7),3.)):0.;
  }`);
  shader(gl.FRAGMENT_SHADER,`
  in vec2 local,world;
  flat in vec2 point;
  flat in float flicker;
  uniform float pitch,hover;
  uniform vec3 light,mouse;
  uniform vec2 levels;
  out vec4 color;
  float hex(vec2 v){
    // Même apothème et même congé que la plaque SVG, en fractions de pas.
    vec2 p=abs(v.yx);
    const vec2 k=vec2(-.8660254,.5);
    p-=2.*min(dot(p,k),0.)*k;
    p-=vec2(clamp(p.x,-.2052,.2052),.35545);
    return length(p)*sign(p.y)-.1;
  }
  float bell(float v){return exp(-v*v);}
  void main(){
    float d=hex(local);

    float inside=1.-smoothstep(-.032,-.002,d);
    vec3 pearl=mix(vec3(.77,.87,1.),light,.16);
    float white=0.,shadow=0.,gold=0.;
    if(levels.x>0.&&abs(d)<.09){
      vec2 n=normalize(vec2(hex(local+vec2(.002,0))-d,hex(local+vec2(0,.002))-d)+vec2(1e-6));
      float side=dot(n,vec2(-.478,-.878));
      // Lèvre biseautée, revers sombre et occlusion du joint.
      white+=levels.x*(.045+.32*max(0.,side))*bell((d+.013)/.010);
      shadow+=levels.x*((.14+.43*max(0.,-side))*bell((d+.012)/.018)+.19*bell((d-.004)/.009));
      gold+=levels.x*.062*bell((d+.036)/.028);
    }
    if(mouse.z>0.&&hover>0.){
      vec2 q=(world-mouse.xy)/pitch;
      float halo=hover*mouse.z*exp(-dot(q,q)*1.8);
      gold+=halo*(.48*bell((d-.022)/.043)+.087*inside);
      white+=halo*.12*inside*bell((local.y+.19*local.x+.17)*6.);
    }
    if(flicker>0.&&levels.y>0.&&local.x>.38&&abs(local.y)<.31){
      float px=length(local-point)*pitch;
      float alpha=flicker*levels.y;
      white+=alpha*.99*bell(px/1.26);
      gold+=alpha*(.54*bell(px/2.5)+.19*bell(px/5.6));
    }
    float alpha=min(.92,shadow+white+gold);
    color=vec4(min(vec3(alpha),pearl*white+light*gold),alpha);
  }`);
  gl.linkProgram(program);
  if(!gl.getProgramParameter(program,gl.LINK_STATUS))throw Error(gl.getProgramInfoLog(program));
  const names=['size','pitch','time','levels','hover','mouse','light'];
  const u=Object.fromEntries(names.map(k=>[k,gl.getUniformLocation(program,k)]));
  const vao=gl.createVertexArray(),instances=gl.createBuffer();
  gl.bindVertexArray(vao);gl.bindBuffer(gl.ARRAY_BUFFER,instances);
  gl.vertexAttribPointer(0,3,gl.FLOAT,false,0,0);gl.vertexAttribDivisor(0,1);gl.enableVertexAttribArray(0);
  gl.bindVertexArray(null);
  const buffer=gl.createFramebuffer(),color=gl.createRenderbuffer();
  let width=0,height=0,count=0;
  function prepare(s){
    const c=gl.canvas;
    gl.bindFramebuffer(gl.FRAMEBUFFER,buffer);
    try{
      if(width!==c.width||height!==c.height){
        width=c.width;height=c.height;
        gl.bindRenderbuffer(gl.RENDERBUFFER,color);
        gl.renderbufferStorage(gl.RENDERBUFFER,gl.RGBA8,width,height);
        gl.framebufferRenderbuffer(gl.FRAMEBUFFER,gl.COLOR_ATTACHMENT0,gl.RENDERBUFFER,color);
        if(gl.checkFramebufferStatus(gl.FRAMEBUFFER)!==gl.FRAMEBUFFER_COMPLETE)throw Error('Mémoire de plaque insuffisante');
      }
      base.paint(s);
    }finally{gl.bindFramebuffer(gl.FRAMEBUFFER,null)}
    gl.bindVertexArray(vao);gl.bindBuffer(gl.ARRAY_BUFFER,instances);
    gl.bufferData(gl.ARRAY_BUFFER,s.cells,gl.STATIC_DRAW);count=s.cells.length/3;gl.bindVertexArray(null);
    gl.useProgram(program);
    gl.uniform2f(u.size,s.w,s.h);gl.uniform1f(u.pitch,s.step);
    gl.uniform3fv(u.light,s.light.map(v=>v/255));
  }
  function draw(s,seconds,mouse){
    if(gl.isContextLost())return;
    // Commencer explicitement la nouvelle image avant la copie. Le navigateur
    // peut effacer le tampon de présentation après la composition précédente.
    gl.clear(gl.COLOR_BUFFER_BIT);
    gl.bindFramebuffer(gl.READ_FRAMEBUFFER,buffer);
    gl.blitFramebuffer(0,0,width,height,0,0,width,height,gl.COLOR_BUFFER_BIT,gl.NEAREST);
    gl.bindFramebuffer(gl.READ_FRAMEBUFFER,null);
    gl.useProgram(program);gl.bindVertexArray(vao);
    gl.uniform1f(u.time,seconds);
    gl.uniform2f(u.levels,s.bevel,s.dust);
    gl.uniform3fv(u.mouse,mouse);gl.uniform1f(u.hover,s.hover);
    gl.drawArraysInstanced(gl.TRIANGLE_STRIP,0,4,count);gl.bindVertexArray(null);
  }
  return {prepare,draw};
}

function attach(){
  const c=document.createElement('canvas');
  c.setAttribute('aria-hidden','true');
  Object.assign(c.style,{position:'absolute',inset:'0',width:'100%',height:'100%',pointerEvents:'none'});
  document.querySelector('#portal-backdrop').append(c);return c;
}

export function installer(getTheme){
  let gpu,glCanvas,canvas,pass,scene,frame=0,timer=0,previous=0,seconds=0;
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
    frame=0;if(!pass||!scene||blocked()||light())return;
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
      if(glCanvas)glCanvas.hidden=true;
      if(canvas)canvas.hidden=true;
      scene=null;
      return;
    }
    scene=s;
    if(!light()){
      if(!glCanvas){
        glCanvas=attach();glCanvas.dataset.renderer='webgl';
        glCanvas.addEventListener('webglcontextlost',e=>{e.preventDefault();gpu=null;pass=null;queue()});
        glCanvas.addEventListener('webglcontextrestored',()=>{gpu=undefined;pass=null;queue()});
      }
      try{
        if(gpu===undefined)gpu=webgl(glCanvas);
        if(gpu){
          glCanvas.hidden=false;raster(glCanvas,s);
          pass??=surface(gpu);pass.prepare(s);
          if(canvas)canvas.hidden=true;
          // Un dialogue ou l’édition suspend le mouvement, pas l’alignement.
          if(blocked())pass.draw(s,layer.dataset.mode==='fixe'?0:seconds,point);
          else tick(performance.now());
          return;
        }
      }catch{gpu=null;pass=null}
    }
    if(glCanvas)glCanvas.hidden=true;
    try{
      canvas??=attach();canvas.dataset.renderer='canvas';canvas.hidden=false;
      raster(canvas,s);drawCanvas(canvas,s);
    }catch{if(canvas)canvas.hidden=true}
  }
  function queue(){
    stop();
    if(!blocked())frame=requestAnimationFrame(render);
  }
  function visibility(){
    point.fill(0);target.fill(0);queue();
  }
  function wake(){
    if(!timer&&!frame&&pass&&scene&&!glCanvas.hidden&&!blocked()&&!light()){
      frame=requestAnimationFrame(tick);
    }
  }
  function leave(){
    if(!target[2])return;
    target[2]=0;
    wake();
  }
  addEventListener('pointermove',event=>{
    if(event.pointerType!=='mouse'||!pass||!scene||glCanvas.hidden||light()||blocked())return;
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
