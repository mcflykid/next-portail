const nav = document.querySelector('nav');
const systemMotion = matchMedia('(prefers-reduced-motion: no-preference)');
const motion = {
  get matches() {return systemMotion.matches && document.documentElement.dataset.motion!=='off'}
};
const panel = document.createElement('dialog');
panel.setAttribute('aria-labelledby','detail-title');
panel.innerHTML = '<header><h2 id="detail-title"></h2><small></small><button aria-label="Fermer" autofocus>×</button></header><section tabindex="0"></section>';
document.body.append(panel);
const content = panel.querySelector('section');
const fit = new ResizeObserver(changes=>{
  for(const {target} of changes) {
    const text=target.firstElementChild;
    if(!text) continue;
    text.getAnimations().forEach(animation=>animation.cancel());
    const distance=text.offsetWidth-target.clientWidth;
    if(distance<=0 || !motion.matches) continue;
    const travel=Math.max(1500,distance*24);
    text.animate([
      {transform:'translateX(0)',offset:0},
      {transform:'translateX(0)',offset:700/(travel+1400)},
      {transform:'translateX(-'+distance+'px)',offset:1-700/(travel+1400)},
      {transform:'translateX(-'+distance+'px)',offset:1}
    ],{duration:travel+1400,iterations:Infinity,direction:'alternate',easing:'linear'});
  }
});
function element(parent,tag,text) {
  const node = document.createElement(tag);
  if(text != null) node.textContent = text;
  parent.append(node);
  return node;
}
async function paint(canvas,encoded,decorate) {
  try {
    const bytes = Uint8Array.from(atob(encoded), c=>c.charCodeAt(0));
    const image = await createImageBitmap(new Blob([bytes],{type:'image/jpeg'}));
    canvas.width = image.width;
    canvas.height = image.height;
    if(image.width>=10 && decorate)decorate(canvas,image);
    else canvas.getContext('2d').drawImage(image,0,0);
    image.close();
    canvas.hidden = false;
    if(canvas.className==='cover') canvas.parentElement.querySelector('i')?.remove();
  } catch { canvas.remove() }
}
function picture(row,f,placeholder='◇',decorate=null) {
  element(row,'i',placeholder);
  const source=f.cover;
  if(!source) return;
  const canvas = element(row,'canvas');
  canvas.className='cover';
  canvas.hidden=true;
  canvas.setAttribute('aria-hidden','true');
  paint(canvas,source,decorate);
}
const format = n=>n.toLocaleString('fr-FR',{maximumFractionDigits:2});
function rate(n) {
  // Sous un centième de ko/s, afficher les octets pour éviter un arrondi à zéro.
  if(n>0 && n<10)return format(n)+' o/s';
  return n>0 && n<1000000 ? format(n/1000)+' ko/s' : format(n/1000000)+' Mo/s';
}
function clock(seconds) {
  const h = Math.floor(seconds/3600);
  return (h?h+':':'')+[Math.floor(seconds/60)%60,seconds%60].map(v=>String(v).padStart(2,'0')).join(':');
}

export {nav,motion,panel,content,fit,element,paint,picture,format,rate,clock};
