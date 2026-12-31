import assert from 'node:assert/strict';
import test from 'node:test';
import {readFileSync} from 'node:fs';
import {runInNewContext} from 'node:vm';

const moduleText = readFileSync(new URL('../site/portal/menu.js',import.meta.url),'utf8');
const code = moduleText.replace(/^import .*$/gm,'').replace('export function installMenu','function installMenu');
const preferences=readFileSync(new URL('../site/portal/preferences.js',import.meta.url),'utf8')
  .replace(/^import .*$/gm,'').replace(/^export /gm,'');
const link = (id,nom,ordre) => ({
  id,nom,ordre,portrait:4-ordre,compact:ordre,categorie:'home',url:'https://example.invalid/'+id
});
function fixture({empty=false,portrait=false,key='settings',homonyms=false}={}) {
  const events=()=>({
    handlers:{},
    addEventListener(type,fn){this.handlers[type]=fn},
    fire(type,extra={}) {
      const event={target:tile,preventDefault(){this.cancelled=true},stopPropagation(){},
        stopImmediatePropagation(){this.stopped=true},...extra};
      this.handlers[type](event);
      return event;
    }
  });
  const nav=events(),window=events(),panel={open:false};
  const document={...events(),documentElement:{dataset:{}},body:{children:[]}};
  const items=()=>menu.children.filter(v=>v.role==='menuitem');
  const element=(parent,tag,textContent='')=>{
    const child={tag,textContent,children:[],style:{},setAttribute(k,v){this[k]=v},
      focus(){document.activeElement=this},replaceChildren(){this.children=[]},
      querySelectorAll:items,querySelector:()=>items()[0],contains(n){return this.children.includes(n)}};
    parent.children.push(child);
    return child;
  };
  const tile={dataset:{key},isConnected:true,closest:()=>tile,focus(){document.activeElement=this},
    hasAttribute:()=>true,querySelector:()=>({textContent:key}),
    getBoundingClientRect:()=>({x:1,y:1,width:20,height:30})};
  const raccourcis=empty?[]:[link('guide','Guide',2),link('settings-2','Aide',1),
    link('settings','Collision',3),{...link('absent','Hors catalogue',4),categorie:'missing'},
    {...link('invalide','Invalide',5),url:'https://example.invalid/aide?private-marker'},
    {...link('interdit','Interdit',6),url:'mailto:example@example.invalid'}];
  const groups=[{id:'home',nom:'Accueil',ordre:1}];
  if(homonyms) {
    groups.push({id:'help',nom:'Documentation',ordre:2});
    raccourcis.unshift({...link('doc','Aide',1),categorie:'help'});
    if(homonyms==='same') raccourcis.push({...link('other','Aide',2),categorie:'help'});
  }
  const catalog=[{id:'settings'},{id:'clock',interface:{
    categories:groups,raccourcis
  }}];
  const {shortcuts,categories}=runInNewContext(preferences+'\nconfigure(catalog); ({shortcuts,categories})',{
    document,window,catalog,URL,appliquerDecor(){},installBackdrop(){},matchMedia:()=>events()
  });
  const services=[{id:'plex',access:'lan',url:'https://example.invalid/lan'},...shortcuts];
  const links=services.map(s=>({href:s.url}));
  let scheduled;
  runInNewContext(code+'\ninstallMenu(()=>{},()=>({}));',{
    document, nav, element, window, panel, links, services, shortcuts,
    categories, widgets:new Map([['settings',{}]]),
    innerWidth:420, innerHeight:720, matchMedia:q=>({matches:portrait && q.includes('portrait')}),
    setTimeout(fn,delay){scheduled={fn,delay}}, clearTimeout(){scheduled=undefined},
  });
  const menu=document.body.children[0];
  const keydown=(key,extra)=>document.fire('keydown',{key,...extra});
  const press=()=>document.fire('pointerdown',{clientX:21,clientY:9,pointerType:'touch',isPrimary:true});
  return {nav,document,menu,items,keydown,press,scheduled:()=>scheduled,tile,panel};
}

test('le clavier atteint le lien migré dans Réglages et rend le focus à la tuile',()=>{
  const f=fixture();
  assert.ok(f.keydown('F10',{shiftKey:true}).cancelled);
  const links=f.items().filter(item=>item.tag==='a');
  assert.deepEqual(links.map(a=>a.href),['https://example.invalid/settings-2','https://example.invalid/guide']);
  const first=links[0];
  assert.match(first.textContent,/Aide/);
  assert.equal(first.target,'_blank');
  assert.equal(first.rel,'noopener noreferrer');
  for(let i=0;i<f.items().length && f.document.activeElement!==first;i++) f.keydown('ArrowDown');
  assert.equal(f.document.activeElement,first);
  f.keydown('Escape');
  assert.equal(f.document.activeElement,f.tile);
  assert.ok(f.menu.hidden);
});

test('appui long en portrait, ordre personnalisé, annulation et absence de clic fantôme',()=>{
  const f=fixture({portrait:true});
  f.press();
  f.document.fire('pointermove',{clientX:48,clientY:9});
  assert.equal(f.scheduled(),undefined);
  assert.ok(f.menu.hidden);
  f.press();
  assert.equal(f.scheduled().delay,550);
  f.scheduled().fn();
  const links=f.items().filter(item=>item.tag==='a');
  assert.deepEqual(links.map(a=>a.href),['https://example.invalid/guide','https://example.invalid/settings-2']);
  const click=f.nav.fire('click',{detail:1});
  assert.ok(click.cancelled && click.stopped);
  links[1].onclick();
  assert.ok(f.menu.hidden);
});

test('aucune rubrique vide, aucun autre module ni décor ne publie ces raccourcis',()=>{
  for(const opts of [{empty:true},{key:'clock'}]) {
    const f=fixture(opts);
    f.keydown('ContextMenu');
    assert.equal(f.items().filter(item=>item.tag==='a').length,0);
    assert.ok(!f.menu.children.some(item=>item.textContent==='Raccourcis'));
  }
  const f=fixture();
  f.nav.fire('contextmenu',{target:{closest:()=>null}});
  assert.ok(f.menu.hidden);
  f.panel.open=true;
  f.press();
  assert.equal(f.scheduled(),undefined);
  assert.ok(f.menu.hidden);
});

test('les homonymes se distinguent au clavier dans l’ordre des catégories',()=>{
  const f=fixture({homonyms:true});
  f.keydown('ContextMenu');
  const links=f.items().filter(item=>item.tag==='a');
  assert.equal(links.length,3);
  assert.match(links[0].textContent,/Aide.*Accueil/);
  assert.match(links[2].textContent,/Aide.*Documentation/);
  assert.equal(links[2].href,'https://example.invalid/doc');
  assert.doesNotMatch(links[1].textContent,/Accueil/);
});

test('une même catégorie distingue deux titres identiques par leur rang sans exposer l’adresse',()=>{
  const f=fixture({homonyms:'same'});
  f.keydown('ContextMenu');
  const links=f.items().filter(item=>item.tag==='a');
  assert.equal(links.length,4);
  assert.notEqual(links[2].textContent,links[3].textContent);
  assert.doesNotMatch(links[3].textContent,/example|other/);
  assert.equal(links[3].href,'https://example.invalid/other');
});
