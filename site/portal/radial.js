'use strict';
// Après l'alignement d'origine. Une seule translation par cellule, calculée en pixels.
// Aucun changement d'échelle du contenu ni du SVG et aucun travail par image.
export default function radial(enabled) {
  const mesh=document.querySelector('#plate-mesh');
  const matrix=mesh.getCTM();
  const axis=[innerWidth/2,innerHeight/2];
  const buttons=[...document.querySelectorAll('nav.ready > div:not([hidden]) > [data-position]:not([hidden])')];
  const step=buttons[0].getBoundingClientRect().width;
  const centre=node=>{
    const b=node.getBoundingClientRect();
    return {x:b.left+b.width/2,y:b.top+b.height/2,w:b.width,h:b.height};
  };
  function place(point) {
    // Retirer les arrondis de mise en page avant la translation radiale.
    const u=point.x-axis[0],v=point.y-axis[1];
    const x=Math.round(2*u/step)*step/2,y=Math.round(v/(95*matrix.d))*step*Math.sqrt(3)/2;
    // Une couronne entière se déplace du même facteur depuis le centre.
    // Les six côtés restent droits et les trois espacements décroissent.
    const t=Math.abs(y)/Math.sqrt(3),r=Math.max(2*t,Math.abs(x)+t)/step;
    const k=enabled && r>0 ? .02432*1.1*Math.tanh(r/1.1)/r-.01934 : 0;
    const dx=enabled?x*(1+k)-u:0,dy=enabled?y*(1+k)-v:0;
    return {x:point.x+dx,y:point.y+dy,dx,dy,r};
  }
  const sources=buttons.map(centre);
  const desired=sources.map(place);
  const fragment=document.createDocumentFragment();
  for(const band of mesh.children) {
    const template=document.querySelector(band.getAttribute('href'));
    for(const shape of template.children) {
      const px=shape.x.baseVal.value+band.x.baseVal.value,py=band.y.baseVal.value;
      const target=place({x:px*matrix.a+matrix.e,y:py*matrix.d+matrix.f});
      if(enabled) {
        const node=shape.cloneNode(false);
        node.setAttribute('x',String(px+target.dx/matrix.a));
        node.setAttribute('y',String(py+target.dy/matrix.d));
        fragment.append(node);
      }
    }
  }
  if(enabled) {
    mesh.replaceChildren(fragment);
    buttons.forEach((b,i)=>{
      b.style.translate=desired[i].dx+'px '+desired[i].dy+'px';
      // Chaque zone active conserve son hexagone, avec une petite marge.
      b.style.clipPath='polygon(50% 2.5%,97.5% 26.25%,97.5% 73.75%,50% 97.5%,2.5% 73.75%,2.5% 26.25%)';
    });
  }
}
