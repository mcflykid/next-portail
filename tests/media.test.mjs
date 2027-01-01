import {test} from 'node:test';
import assert from 'node:assert/strict';
import {detailView as cpu} from '../site/modules/cpu/widget.js';
import {detailView as ram} from '../site/modules/ram/widget.js';

// Conserver les tracés de données, sans le quadrillage ni le curseur.
function context() {
  let path;
  return {
    curves: [],
    beginPath() { path=[] },
    moveTo(x,y) { path.push([x,y]) },
    quadraticCurveTo(x,y,u,v) { path.push([x,y],[u,v]) },
    lineTo(x,y) { path.push([x,y]) },
    stroke() { if(typeof this.strokeStyle==='object') this.curves.push([...path]) },
    createLinearGradient() { return {addColorStop(){}} },
    save(){}, restore(){}, setLineDash(){}, fillText(){}, fill(){}, arc(){},
    getImageData(){}, putImageData(){}
  };
}
function node(tag) {
  return {
    tag, children:[], dataset:{}, style:{}, attrs:{},
    append(child) { this.children.push(child) },
    querySelector() { return null },
    setAttribute(name,value) { this.attrs[name]=value },
    hasAttribute(name) { return name==='data-selected' ? this.dataset.selected!=null : name in this.attrs },
    getContext() { return this.ctx??=context() },
    getBoundingClientRect() { return {left:0,width:this.width} }
  };
}
globalThis.document={body:node('body'),documentElement:node('html'),createElement:node,querySelector(){}};
globalThis.matchMedia=()=>({matches:false});
globalThis.ResizeObserver=class {};
const {makeChart}=await import('../site/portal/media.js');

function render(metric, history, temperatures=[]) {
  const list=node('section');
  const id=metric==='ram'?'ram':'cpu';
  const x={history,temperatures,cpu:history.at(-1)?.[1],ram:history.at(-1)?.[2],temp:temperatures.at(-1)?.[1]};
  (id==='cpu'?cpu:ram)({x,chart:makeChart(id,{list,data:{system:x}})});
  const row=list.children.find(child=>child.dataset.metric===metric);
  const canvas=row.children.find(child=>child.tag==='canvas');
  const stats=row.children.find(child=>child.className==='stats');
  return {
    canvas, curves:canvas?.ctx.curves,
    stats:stats?.children.map(cell=>cell.children[0].textContent),
    message:row.children.find(child=>child.tag==='p')?.textContent,
    output:row.children.find(child=>child.tag==='output')
  };
}

for(const id of ['cpu','ram']) {
  const history=values=>values.map((v,i)=>[1000+i*30,...(id==='cpu'?[v,60]:[60,v])]);

  test(id+' attend le second relevé réel après réactivation',()=>{
    for (const values of [[null,null],[null,null,0]]) {
      const card=render(id,history(values));
      assert.equal(card.message,'La courbe apparaîtra au prochain relevé.');
      assert.equal(card.canvas,undefined);
      assert.equal(card.stats,undefined);
    }
  });

  test(id+' inclut zéro mais pas les blancs dans la moyenne et le maximum',()=>{
    const points=history([null,0,20,null,40,60]);
    assert.deepEqual(render(id,points).stats,['30 %','60 %']);
    const other=render(id==='cpu'?'ram':'cpu',points);
    assert.deepEqual(other.stats,['60 %','60 %']);
    assert.equal(other.curves.length,1);
  });

  test(id+' interrompt la courbe même pour un trou inférieur à la tolérance de cadence',()=>{
    const {curves}=render(id,history([0,20,null,40,60]));
    assert.deepEqual(curves.map(path=>[path[0][0],path.at(-1)[0]]),[[6,243],[717,954]]);
    assert.equal(curves[0][0][1],333);
    assert.ok(curves[1].every(([,y])=>y<333));
  });

  test(id+' ne sélectionne que les points disponibles au clavier et au pointeur',()=>{
    const {canvas,output}=render(id,history([null,0,null,40,60,null]));
    const key=key=>canvas.onkeydown({key,preventDefault(){}});
    assert.equal(canvas.attrs['aria-valuemax'],'2');
    assert.match(output.textContent,/ · 60 %$/);
    key('Home');
    assert.match(canvas.attrs['aria-valuetext'],/ · 0 %$/);
    key('ArrowRight');
    assert.equal(canvas.dataset.selected,1090);
    assert.match(output.textContent,/ · 40 %$/);
    canvas.onpointermove({clientX:7});
    assert.equal(canvas.dataset.selected,1030);
    canvas.onpointerleave({pointerType:'mouse'});
    assert.match(output.textContent,/ · 60 %$/);
  });
}

test('la restauration après remplacement de la source ne reprend aucune ancienne valeur',()=>{
  const old=render('cpu',[[900,97,51],[930,99,53]]);
  old.canvas.restorePoint(930);
  const next=render('cpu',[[930,null,50],[960,10,51],[990,20,52]]);
  next.canvas.restorePoint(old.canvas.dataset.selected);
  assert.deepEqual(next.stats,['15 %','20 %']);
  assert.equal(next.canvas.dataset.selected,960);
  assert.match(next.output.textContent,/ · 10 %$/);
});

test('les intervalles trop longs interrompent toujours les séries complètes',()=>{
  const points=[[900,0,50],[930,10,50],[1020,20,60],[1050,30,60]];
  assert.equal(render('cpu',points).curves.length,2);
  assert.equal(render('ram',points).curves.length,2);
});

test('la température conserve sa cadence et son échelle indépendantes de la charge',()=>{
  for (const charge of [20,null]) {
    const card=render('temperature',[[900,charge,50],[930,charge,51]],[[900,30],[960,40],[1080,110],[1140,60]]);
    assert.deepEqual(card.stats,['60 °C','110 °C']);
    assert.equal(card.curves.length,2);
    assert.equal(card.curves[1][0][1],7);
  }
});
