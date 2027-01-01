// Installer après le placement radial. Aucun calcul de trajectoire pendant le mouvement.
export function circuit() {
  const host=document.querySelector('#portal-backdrop');
  const mesh=host.querySelector('#plate-mesh'), matrix=mesh.getCTM();
  const step=document.querySelector('nav [data-key=clock]').getBoundingClientRect().width;
  const points=[...mesh.children].map(c=>({
    x:matrix.e+matrix.a*c.x.baseVal.value, y:matrix.f+matrix.d*c.y.baseVal.value
  }));
  function near(x,y){
    return points.reduce((a,b)=>Math.hypot(x-a.x,y-a.y)<Math.hypot(x-b.x,y-b.y)?a:b);
  }
  // Coordonnées axiales d'une grille pointue. Chaque jonction est le barycentre
  // des trois centres réels après le réglage de l'espacement.
  const origin=near(innerWidth/2-step/2,innerHeight/2);
  const six=[[1,0],[0,1],[-1,1],[-1,0],[0,-1],[1,-1]];
  const key=([q,r])=>q+','+r;
  const add=([q,r],[u,v])=>[q+u,r+v];
  const center=([q,r])=>near(origin.x+step*(q+r/2),origin.y+step*r*Math.sqrt(3)/2);
  const coordinates=new Map();
  function junction(a,b,c){
    const id=[a,b,c].map(key).sort().join('|');
    if(!coordinates.has(id)) {
      const p=[a,b,c].map(center);
      coordinates.set(id,['x','y'].map(k=>p.reduce((sum,v)=>sum+v[k],0)/3));
    }
    return id;
  }
  // Conserver seulement le contour des cellules contiguës du circuit.
  function path(group,reverse){
    const occupied=new Set(group.map(key)),edge=new Map();
    for(const a of group)for(let i=0;i<6;i++) {
      const b=add(a,six[i]);
      if(occupied.has(key(b))) continue;
      const from=junction(a,b,add(a,six[(i+5)%6]));
      const to=junction(a,b,add(a,six[(i+1)%6]));
      edge.set(from,to);
    }
    const start=edge.keys().next().value,route=[];
    let current=start;
    do{
      if(!edge.has(current)) throw new Error('Trajet incomplet');
      route.push(coordinates.get(current));
      const next=edge.get(current);
      edge.delete(current);
      current=next;
    }while(current!==start);
    if(edge.size) throw new Error('Contour disjoint');
    if(reverse) route.reverse();
    return 'M'+route.map(p=>p.map(v=>v.toFixed(2)).join(' ')).join('L')+'Z';
  }
  const lines=[
    [[-1,-2],[0,-2],[1,-2],[2,-2],[3,-2],[3,-3],[0,-1]],
    [[-2,0],[-1,0],[0,0],[1,0],[2,0],[3,0],[-2,1],[3,-1]],
    [[-3,2],[-2,2],[-1,2],[0,2],[1,2],[1,1],[-2,3]]
  ];
  const svg=(parent,name,attrs={})=>{
    const child=document.createElementNS('http://www.w3.org/2000/svg',name);
    for(const [k,v] of Object.entries(attrs)) child.setAttribute(k,v);
    parent.append(child);
    return child;
  };
  host.querySelector('#pistes')?.remove();
  const group=svg(host,'svg',{id:'pistes','aria-hidden':'true',focusable:'false',fill:'none',
    'stroke-linecap':'round','stroke-linejoin':'round'});
  host.insertBefore(group,mesh.ownerSVGElement);
  const defs=svg(group,'defs');
  const result=[];
  // Un décalage animé par groupe. Les traits fixes superposés partagent sa
  // phase et donnent au sillage davantage de lumière à l'approche de sa tête.
  const bands=[
    [2.4,11,.10],[1.95,9,.16],[1.6,8,.21],[1.25,8,.32],[.96,6,.47],
    [.7,5,.59],[.5,4,.72],[.34,3,.8],[.22,2,.56,true],[.11,2,.86,true],
    [.02,6,.88,true],[.001,3,1,true]
  ];
  lines.forEach((cells,i)=>{
    const id='circuit-'+i;
    const wire=svg(defs,'path',{id,d:path(cells,i===1)});
    const distance=wire.getTotalLength(),track=svg(group,'g');
    track.style.setProperty('--longueur',distance+'px');
    track.style.setProperty('--phase',[-1.2,-6.8,-3.6][i]+'s');
    // Deux passages opposés sur la piste centrale, avec la même phase,
    // la même vitesse de défilement et les douze traits déjà présents.
    const spacing=i===1 ? distance/2 : distance;
    for(const [factor,width,opacity,tip] of bands) {
      const length=factor*step;
      svg(track,'use',{href:'#'+id,stroke:tip?'var(--pointe)':'var(--trace)',
        'stroke-width':width*step/124,'stroke-opacity':opacity,
        'stroke-dasharray':length+' '+(spacing-length)});
    }
    let clearance=Infinity;
    for(let d=0;d<distance;d+=2){
      const p=wire.getPointAtLength(d);
      const c=near(p.x,p.y);
      const x=Math.abs(c.x-p.x),y=Math.abs(c.y-p.y);
      clearance=Math.min(clearance,Math.max(x,x/2+Math.sqrt(3)*y/2)-50.75*Math.max(matrix.a,matrix.d));
    }
    result.push({distance,clearance});
  });
  return result;
}
