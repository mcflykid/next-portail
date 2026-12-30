'use strict';
// Illustrations originales de la démonstration. Aucune image ni police téléchargée.
// node scripts/illustrate.cjs DOSSIER_NEUF — Chromium de la recette, sans réseau.
const {chromium}=require('playwright');
const fs=require('node:fs');
const path=require('node:path');
const assert=require('node:assert/strict');

function paint({series,edition,width,height}) {
  const scale=3;
  const canvas=document.createElement('canvas');
  canvas.width=scale*width;
  canvas.height=scale*height;
  const c=canvas.getContext('2d',{alpha:false});
  const w=400,h=w*height/width,tau=2*Math.PI;
  c.scale(canvas.width/w,canvas.width/w);
  let seed=series*12573+edition*7739;
  const random=()=>((seed=Math.imul(seed,1664525)+1013904223>>>0)/4294967296);
  // Encre, ciel, accent et papier. Les quatre tirages font aussi varier la teinte.
  const palettes=[
    ['#111428','#163959','#f5533f','#ffeaca'],
    ['#0c1826','#12434b','#4fd6a7','#ffefbc'],
    ['#1d122d','#693576','#ff857a','#fff2c9'],
    ['#161331','#3e40a5','#73cfff','#ffde7c'],
    ['#142031','#355776','#ed8c46','#fcf1d0'],
    ['#221626','#d34a37','#f9af42','#fff2cb'],
    ['#161330','#43266c','#ed75ae','#ffbe71']
  ];
  let [ink,sky,main,paper]=palettes[(series-1+[0,3,5,1][edition])%palettes.length];
  const box=(x,y,b,d,color)=>{c.fillStyle=color;c.fillRect(x,y,b,d)};
  const disc=(x,y,r,color)=>{c.fillStyle=color;c.beginPath();c.arc(x,y,r,0,tau);c.fill()};
  const line=(points,color,size=1,fill=false)=>{
    c.beginPath();c.moveTo(...points[0]);for(const p of points.slice(1))c.lineTo(...p);
    if(fill){c.closePath();c.fillStyle=color;c.fill()}
    else {c.strokeStyle=color;c.lineWidth=size;c.stroke()}
  };
  const path=(p,col,size=0)=>{
    if(size){c.strokeStyle=col;c.lineWidth=size;c.stroke(new Path2D(p))}
    else {c.fillStyle=col;c.fill(new Path2D(p))}
  };
  function gradient(y,end,...colors){
    const g=c.createLinearGradient(0,y,0,end);
    colors.forEach((v,i)=>g.addColorStop(i/(colors.length-1),v));
    return g;
  }
  function stars(n){
    for(let i=0;i<n;i++){
      const x=random()*w,y=random()*h*.62,r=.6+random()*1.75;
      disc(x,y,r,paper);
      if(i%16===0) {box(x-.5,y-6,1,12,paper);box(x-5,y-.5,10,1,paper)}
    }
  }
  function type(text,x,y,size,color,weight=700,tracking=0,style='sans-serif'){
    c.save();c.fillStyle=color;c.textAlign='center';c.font=weight+' '+size+'px '+style;
    c.letterSpacing=tracking+'px';c.fillText(text,x+tracking/2,y,354);c.restore();
  }
  function mountains(y,color,variation,fold){
    let edge=Array.from({length:13},(_,i)=>[-20+i*37,y+random()*variation]);
    line([...edge,[440,h],[-20,h]],color,0,true);
    if(fold) {
      for(let i=1;i<edge.length;i++) {
        const [x,t]=edge[i], [xx,tt]=edge[i-1];
        if(tt>t)line([[x,t],[xx,tt],[xx-18,tt+26],[x-8,t+14]],fold,0,true);
      }
    }
  }
  function rays(x,y,color,n=28){
    for(let i=0;i<n;i++) {
      const a=i*tau/n;
      line([[x,y],[x+800*Math.cos(a),y+800*Math.sin(a)],
        [x+800*Math.cos(a+.05),y+800*Math.sin(a+.05)]],color,0,true);
    }
  }
  const mid=200+[-18,60,-54,18][edition];
  const horizon=h*.62;
  box(0,0,w,h,gradient(0,h,ink,sky,main,paper));
  switch(series){
    case 1: { // Manga · une vague au clair de lune
      disc(190,224,145,main);
      for(let i=0;i<24;i++)box(0,205+7*i,w,.8+.18*i,sky+'90');
      for(let i=0;i<4;i++){
        c.save();c.translate(i%2?-40:10,14*i);c.scale(1,.92);
        path('M-80 452 C95 427 30 157 226 184 Q312 196 350 280 Q268 214 245 311 Q217 411 504 390 L510 660 L-80 660Z',i%2?ink:sky);
        path('M-80 452 C95 427 30 157 226 184 Q312 196 350 280 Q288 225 256 238 Q274 230 263 209 Q118 169 66 367 Q56 385 -80 452',paper);
        for(let j=0;j<11;j++)path('M-20 '+(497+j*6)+' C'+(135+j*9)+' 362 '+(100+j*6)+' 205 237 '+(206+j*3),paper+'a0',1.8);
        c.restore();
      }
      for(let i=0;i<46;i++){const a=random()*3.2;disc(217+143*Math.cos(a),309-154*Math.sin(a),1+random()*5,paper)}
      box(326,42,45,95,main);
      type('N',349,75,25,ink,800);type('0'+edition,349,115,22,ink,800);
      box(0,h-127,w,128,ink);type('HORIZON',200,h-48,68,paper,900,-3);
      break;
    }
    case 2: { // Comics · perspective des immeubles et trame imprimée
      box(0,0,w,h,main);rays(216,291,paper+'80');
      for(let row=0;row<63;row++)for(let col=0;col<45;col++)
        disc(col*10+(row%2)*5,row*9,Math.max(1,3-Math.abs(290-row*9)/105),sky+'66');
      for(let j=0;j<17;j++){
        const x=j*29-48,y=235+random()*147;
        line([[x,y],[x+52,y+13],[180+1.6*(x+52-180),h],[180+1.6*(x-180),h]],ink,0,true);
        for(let k=0;k<15;k++)if(random()>.2)box(x+8+(x-182)*k/34,y+33+k*16,12,5,paper+'bb');
      }
      const bolt='M268 126 L102 336 L197 317 L115 496 L327 254 L231 271 L337 126 Z';
      path(bolt,ink,19);path(bolt,paper);
      c.save();c.transform(1,-.1,-.18,1,14,30);
      type('HORIZON',210,104,97,ink,900,-5);type('HORIZON',205,96,97,paper,900,-5);c.restore();
      box(20,h-58,80,40,main);type('N° 0'+edition,60,h-30,21,ink,900);
      break;
    }
    case 3: { // Roman · jaquette gravée et forêt sous un ciel étoilé
      box(0,0,w,h,ink);stars(124);
      const moon=gradient(130,400,paper,main);
      disc(200,254,127,moon);
      for(let j=0;j<34;j++)box(46,189+5.5*j,305,1.3,ink+'65');
      for(let layer=0;layer<3;layer++){
        for(let i=0;i<38;i++){
          const x=random()*420-10,y=h*(.55+layer*.08)-Math.abs(200-x)*.56+random()*66;
          const extent=36+random()*135;
          const color=layer===1?sky:ink;
          box(x-1,y,2,extent+69,color);
          for(let k=1;k<11;k++) {
            const b=extent*k/68;
            line([[x,y+(k-1)*extent/12],[x-b,y+(k+2)*extent/12],[x+b,y+(k+2)*extent/12]],color,0,true);
          }
        }
        box(0,h*(.63+.055*layer),w,h,ink);
      }
      c.lineWidth=2;c.strokeStyle=paper;c.strokeRect(17,17,w-34,h-34);
      type('Horizon',200,h-91,74,paper,500,0,'serif');
      type('L I V R E     '+(edition+1),200,h-46,15,main,700,2);
      break;
    }
    case 4: { // BD · phare, ciel et voiliers
      box(0,0,w,h,gradient(0,h,sky,paper,paper));disc(248,216,91,main);
      for(let i=0;i<8;i++){const x=random()*370,y=140+random()*107;
        path('M'+x+' '+y+'q10 -4 17 7q6 -13 21 -10',ink,2.4)}
      box(0,310,w,h,gradient(310,h,sky,ink));
      for(let i=0;i<132;i++)box(random()*w,315+random()*232,random()*36,random()*3,paper+'9a');
      path('M0 279 L97 252 L188 296 L253 343 L314 375 L316 405 L0 467Z',ink);
      path('M63 253 L188 277 L228 324 L98 286 L0 298 L0 276Z',sky);
      path('M87 265 L98 123 H130 L146 270Z',paper);path('M118 128 L130 123 L146 270 L125 267Z',sky);
      box(96,160,40,30,main);box(85,123,60,8,ink);box(94,103,40,20,main);
      path('M86 103 L114 83 L141 103Z',ink);box(100,109,24,9,paper);
      for(let i=0;i<5;i++)box(92+i*12,114,2,15,ink);
      path('M278 319 L300 261 V320 Z M304 280 L326 319 H304 Z',paper);box(276,324,52,5,ink);
      type('HORIZON',200,h-58,69,paper,900,-2);
      type('VOLUME 0'+(edition+1),201,h-27,14,paper,700,5);
      break;
    }
    case 5: { // Film · les dernières lueurs sur le lac
      box(0,0,w,h,gradient(0,horizon,ink,sky,main,paper));
      stars(81);
      disc(mid,horizon-75,80,paper);
      mountains(horizon-116,main+'c5',96,paper+'ae');
      mountains(horizon-86,sky,82,main);
      mountains(horizon-21,ink,28);
      box(0,horizon,w,h,gradient(horizon,h,paper,main,sky,ink));
      for(let i=0;i<330;i++){
        const d=random(),x=random()*w;
        box(x,horizon+d*230,6+random()*54,1+random()*2,
          Math.abs(x+20-mid)<36+d*51?paper+'cc':sky+'92');
      }
      path('M0 400 L40 431 L75 446 L97 479 L141 495 L188 514 L255 529 L482 633 L-10 650Z',ink);
      path('M400 372 L353 383 L297 407 L297 413 L363 423 L307 435 L490 482Z',ink);
      c.save();c.translate(88,459);c.scale(1.3,1.3);
      disc(0,-32,4,ink);path('M-3 -28 L4 -28 L8 -10 L4 -10 L6 3 L2 4 L0 -6 L-4 3 L-7 3 L-4 -9 L-9 -10Z',ink);
      line([[6,-21],[13,-13],[16,5]],ink,1.5);
      c.restore();
      type('HORIZON',200,95,62,paper,400,7,'serif');
      type('L E   L A C    /    0'+(edition+1),200,129,13,paper,700,2);
      break;
    }
    case 6: { // Série · train de nuit, rayons et pont
      box(0,0,w,h,gradient(0,h,ink,sky,main,paper));
      rays(mid,215,paper+'23',42);disc(mid,242,100,paper);
      for(let layer=0;layer<2;layer++){
        for(let i=0;i<18;i++){
          const x=i*27-15,y=142+layer*104+random()*93-Math.abs(x-200)*.42;
          const tone=layer?ink:sky;
          box(x,y,28,241,tone);box(x+7,y-14,13,16,tone);box(x+12,y-43,2,43,tone);
          for(let k=0;k<8;k++)if(random()>.29)box(x+9,y+7+k*14,9,3,paper+'80');
        }
      }
      box(0,361,w,h,gradient(361,478,main,ink,ink));
      path('M-35 262 L192 304 L402 258 L478 318 L209 367 L-61 321Z',main);
      path('M-31 272 L224 308 L207 378 L-4 338Z',ink);
      path('M200 301 L257 271 L431 231 L406 366 L143 398Z',ink);
      for(let i=0;i<8;i++){
        box(10+22*i,285+i*3,11,26-i*1.6,paper);
        box(254+21*i,280-i*4,12,24+i*1.8,paper);
      }
      disc(204,343,39,sky);disc(204,343,30,ink);disc(204,343,11,paper);
      path('M185 385 L94 600 H128 L190 386 Z M221 385 L293 600 H345 L227 385Z',ink);
      line([[0,447],[400,447]],main,2);
      type('HORIZON',200,524,74,paper,900,-2);
      type('S A I S O N    0'+(edition+1),200,561,16,paper,700,3);
      break;
    }
    case 7: { // Album · impression de courbes sur dégradé
      box(0,0,w,h,gradient(0,h,ink,sky,main));
      disc(203,201,147,gradient(58,350,main,paper,sky));
      for(let j=0;j<57;j++){
        const points=[];
        for(let x=-5;x<=406;x+=2){
          const y=114+j*4.2+32*Math.sin((x+j*2)/55+.8*edition)
            -51*Math.sin((x-j*1.2)/81+1.4)*Math.sin(j*.058);
          points.push([x,y]);
        }
        line(points,ink,j%5===0?2.3:1.5);
      }
      disc(201,200,30,ink);disc(201,200,19,main);disc(201,200,6,paper);
      type('HORIZON',200,44,28,paper,800,12);
      type('F R É Q U E N C E   /   0'+(edition+1),200,376,13,ink,800,2);
      break;
    }
  }
  // Grain d’impression dans le dessin original, puis réduction à la taille de service.
  const pixels=c.getImageData(0,0,canvas.width,canvas.height);
  for(let i=0;i<pixels.data.length;i+=4){
    const value=(random()-.5)*35;
    for(let k=0;k<3;k++)pixels.data[i+k]+=value;
  }
  c.putImageData(pixels,0,0);
  const out=document.createElement('canvas');
  out.width=width;out.height=height;
  const reduced=out.getContext('2d',{alpha:false});
  reduced.imageSmoothingQuality='high';
  reduced.drawImage(canvas,0,0,width,height);
  return out.toDataURL('image/jpeg',.91).split(',')[1];
}

async function generate(){
  const target=process.argv[2];
  assert(target && process.argv.length===3,'Fournir le chemin d’un nouveau dossier');
  fs.mkdirSync(target);
  const browser=await chromium.launch();
  try {
    const page=await browser.newPage({offline:true});
    const widths=[202,187,193,220,192,192,256];
    for(let series=1;series<=widths.length;series++){
      const width=widths[series-1],height=series===7?256:288;
      for(let edition=0;edition<4;edition++){
        const bytes=Buffer.from(await page.evaluate(paint,{series,edition,width,height}),'base64');
        assert.equal(bytes.subarray(0,3).toString('hex'),'ffd8ff');
        assert(bytes.length<=65536);
        fs.writeFileSync(path.join(target,(100*series+edition+1)+'.jpg'),bytes,{flag:'wx'});
      }
    }
  } finally {await browser.close()}
}
generate().catch(error=>{console.error(error);process.exitCode=1});
