// La zone de départ conserve le geste, même si le doigt traverse une autre
// zone. Le navigateur garde le défilement vertical et tout geste multipoint.
function nativeScroll(target) {
  const text=target.closest('strong,p,time');
  return text && text.scrollWidth>text.clientWidth && getComputedStyle(text).overflowX==='auto';
}

export function swipe(zone,{signal,enabled,move,drag,engage}) {
  let start,blockClick=false;
  function end(commit=false) {
    if(!start) return;
    const {id,offset,controller,width,height}=start;
    start=null;
    controller.abort();
    if(zone.hasPointerCapture(id)) zone.releasePointerCapture(id);
    drag(0);
    engage(false);
    // Sur WebKit un relâchement peut précéder la notification de rotation.
    if(commit && width===innerWidth && height===innerHeight && Math.abs(offset)>=36 && enabled())
      move(-Math.sign(offset));
  }
  const cancel=()=>end();
  function track(event) {
    if(event.pointerId!==start.id) return;
    const dx=event.clientX-start.x,dy=event.clientY-start.y;
    if(!start.locked) {
      if(Math.max(Math.abs(dx),Math.abs(dy))<8) return;
      if(Math.abs(dx)<=Math.abs(dy)) return cancel();
      blockClick=start.locked=true;
      // Un appui sans déplacement doit toujours atteindre le bouton d’onglet.
      if(event.isTrusted) zone.setPointerCapture(start.id);
    }
    start.offset=dx;
    const limit=zone.clientWidth*.65;
    drag(Math.max(-limit,Math.min(limit,dx)));
  }
  zone.addEventListener('pointerdown',event=>{
    if(!event.isPrimary || event.button!==0 || !enabled() || nativeScroll(event.target)) return;
    blockClick=false;
    const controller=new AbortController();
    const options={signal:controller.signal,capture:true};
    start={controller,id:event.pointerId,x:event.clientX,y:event.clientY,offset:0,width:innerWidth,height:innerHeight};
    engage(true);
    window.addEventListener('pointerdown',cancel,options);
    window.addEventListener('pointermove',track,options);
    window.addEventListener('pointerup',e=>end(e.pointerId===start.id),options);
    for(const type of ['pointercancel','resize','blur','pagehide']) window.addEventListener(type,cancel,options);
    zone.addEventListener('lostpointercapture',e=>{if(e.target===zone) cancel()},options);
    document.addEventListener('visibilitychange',()=>{if(document.hidden) cancel()},options);
  },{signal});
  zone.addEventListener('click',event=>{
    if(!blockClick || !event.detail) return;
    event.preventDefault();
    event.stopPropagation();
  },{capture:true,signal});
  signal.addEventListener('abort',cancel,{once:true});

  // Une seule avance par impulsion, y compris les événements d’inertie.
  let distance=0,last=-Infinity,turned=false;
  zone.addEventListener('wheel',event=>{
    if(!enabled() || start || event.ctrlKey || event.metaKey || nativeScroll(event.target)) return;
    const dx=event.deltaX || (event.shiftKey && event.deltaY);
    if(!dx || (!event.shiftKey && Math.abs(dx)<=Math.abs(event.deltaY))) return;
    event.preventDefault();
    if(event.timeStamp-last>180) {distance=0;turned=false}
    last=event.timeStamp;
    distance+=dx*(event.deltaMode===1?16:event.deltaMode===2?zone.clientWidth:1);
    if(!turned && Math.abs(distance)>32) {
      turned=true;
      move(Math.sign(distance));
    }
  },{signal,passive:false});
  return cancel;
}
