import assert from 'node:assert/strict';
import test from 'node:test';
import {readFileSync} from 'node:fs';
import {apparence} from '../site/portal/lumiere.js';

test('matières et quatre lueurs existantes, intensités fixes sans entrée de réglage',()=>{
  const gains={plastique:1,metal_texture:.79,metal_brosse:.84,carbone:1.13};
  for(const [color,light] of Object.entries({jaune:[255,168,55],bleu:[62,165,255],vert:[55,236,163],rouge:[255,83,60]})){
    for(const [material,gain] of Object.entries(gains)){
      const s=apparence('nature',{material,glow:color,bevel:0,dust:0,hover:0,metal:1,clock:1,volume:true});
      assert.deepEqual(s,{light,shade:[9,39,35],gain:.81*gain,bevel:55/65,dust:100/65,hover:35/65});
    }
  }
  assert.deepEqual(apparence('inconnu',{glow:'constructor',material:'__proto__'}),
    apparence('espace',{glow:'jaune',material:'plastique'}));
  const code=readFileSync('site/portal/lumiere.js','utf8');
  assert.doesNotMatch(code,/shaft\(|\.volume\b|\.metal\b|\.clock\b|location\.|localStorage/);
  assert.match(code,/drawArraysInstanced/);
});

test('aucune source arbitraire et aucune animation implicite pour une image personnelle',async()=>{
  const {sourceLogo}=await import('../site/portal/identite.js');
  const id='logo-0123456789abcdef.png';
  assert.equal(sourceLogo(id),'/modules/clock/'+id);
  for(const name of ['next','logo.webp','../'+id,'https://example.invalid/'+id,id+'?secret',id+'\n',
    id+'.svg','logo-ABCDEF0123456789.png',[id],undefined,null])assert.equal(sourceLogo(name),null);
  const html=readFileSync('site/index.html','utf8');
  assert.match(html,/<svg id="signature"[^>]+data-style="neutre"/);
  assert.match(html,/Votre logo<\/text>[\s\S]*?>ici<\/text>/);
  assert.doesNotMatch(html,/np-perle|np-goutte|np-vol|np-miel-bord|np-coulee|maquette/i);
  assert.match(html,/id="butineuse"[\s\S]+id="pattes"[\s\S]+href="#abeille-source"[\s\S]+paint-order="stroke fill"/);
});

test('la trajectoire irrégulière reste dans la découpe et se referme à 90 secondes',async()=>{
  const {flight}=await import('../site/portal/identite.js');
  const points=[...flight().matchAll(/([\d.]+)%\{transform:translate\(([\d.]+)px,([\d.]+)px\) rotate\(([-\d.]+)deg/g)]
    .map(m=>m.slice(1).map(Number));
  assert.ok(points.length>500);
  assert.equal(points[0][0],0);
  assert.equal(points.at(-1)[0],100);
  assert.deepEqual(points.at(-1).slice(1,3),points[0].slice(1,3));
  assert.equal(Math.abs(points.at(-1)[3]-points[0][3])%360,0);
  for(const [i,[t,x,y]] of points.entries()){
    if(i>0)assert.ok(t>points[i-1][0]);
    assert.ok(Math.max(Math.abs(x-110),.5*Math.abs(x-110)+.8660254*Math.abs(y-123))<79);
  }
});
