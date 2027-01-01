'use strict';
// node tests/comparisons.cjs DEMO DOSSIER_NEUF
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const playwright = require('playwright');
const {prepare,origin,localPage,viewports} = require('./measure.cjs');

const demo=prepare(process.argv[2],process.argv[3]);
const index=JSON.parse(fs.readFileSync(demo.resolve(origin+'/cadrans.json'),'utf8'));
const day=86400;
const periods=['week','month','year'];
const distances=[7,30,365];
const ids={
  cpu:['cpu','temperature'],ram:['ram'],storage:['local_free','portal_free','host_free'],
  dsm:['nas_free'],'freebox-delta':[],myelectricaldata:['energy']
};
const examples={
  cpu:[[2,-11,0],['+2 pts','−11 pts','0 pt']],
  temperature:[[.5,null,-2],['+0,5 °C','−2 °C']],
  ram:[[0,1,-1.5],['0 pt','+1 pt','−1,5 pts']],
  local_free:[[1.25,null,-5],['+1,25 Gio','−5 Gio']],
  portal_free:[[null,-4,null],['−4 Gio']],
  host_free:[[null,null,0],['0 Gio']],
  nas_free:[[-1250000000,null,null],['−1,25 Go']],
  down:[[62500,-1000000,0],['+0,5 Mbit/s','−8 Mbit/s','0 Mbit/s']],
  up:[[-1,0,null],['−0,000008 Mbit/s','0 Mbit/s']],
  energy:[[1,-2500,0],['+0,001 kWh','−2,5 kWh','0 kWh']]
};

function fixture() {
  const data=structuredClone(index);
  const times={
    cpu:data.observed.system,ram:data.observed.system,temperature:data.system.temperatures.at(-1)[0],
    local_free:data.observed.storage,portal_free:data.observed.storage,host_free:data.observed.storage,
    nas_free:data.observed.dsm,up:data.observed.freebox,down:data.observed.freebox,
    energy:Date.parse(data.myelectricaldata.end+'T11:00:00Z')/1000
  };
  // La démonstration peut ne contenir qu’un point. Garder les derniers
  // relevés et ajouter des points fictifs pour exercer les curseurs.
  data.system.history=[[times.cpu-60,12,34],[times.cpu-30,18,40],data.system.history.at(-1)];
  data.system.temperatures=[[times.temperature-60,38],data.system.temperatures.at(-1)];
  data.freebox.up=600;
  data.comparisons={};
  for(const [metric,[values]] of Object.entries(examples)) {
    const at=times[metric];
    const entry=data.comparisons[metric]={at};
    values.forEach((delta,i)=>{
      if(delta!=null) entry[periods[i]]={at:at-distances[i]*day,delta};
    });
  }
  // Les deux bornes sont inclusives. Les dates affichées doivent être les dates réelles.
  data.comparisons.cpu.week.at+=day/2;
  data.comparisons.cpu.month.at-=day/2;
  return data;
}

async function exercise(browser,engine,viewport) {
  const errors=[];
  const {page,context,touch}=await localPage(browser,demo,viewport,errors,()=>{});
  const state=fixture();
  const q=selector=>page.locator(selector);
  const close=q('dialog header button');
  const tables=q('dialog [data-comparison]');
  async function refresh() {
    await page.evaluate(()=>{
      window.prior=document.querySelector('dialog section').firstElementChild;
      document.dispatchEvent(new Event('visibilitychange'));
    });
    await page.waitForFunction(()=>!window.prior.isConnected);
  }
  async function capture(name) {
    const png=await page.screenshot({path:path.join(demo.destination,[engine,viewport,name].join('-')+'.png')});
    assert.deepEqual([png.readUInt32BE(16),png.readUInt32BE(20)],viewports[viewport]);
  }
  async function electricity() {
    const energy=state.myelectricaldata;
    const sum=energy.days.reduce((a,b)=>a+b,0);
    async function layout() {
      assert(await q('dialog section').evaluate(s=>{
        const bars=[...s.querySelectorAll('.energy-bar b')].map(n=>n.getBoundingClientRect());
        return bars.length===7 && bars.every((r,i)=>!i || r.left-bars[i-1].right>=2) && s.scrollWidth<=s.clientWidth+1;
      }),'Débordement ou libellés des relevés superposés');
    }
    for(const [delta,change,subtitle] of [
      [1,'↗ < 1 %','1 Wh de plus'],[-1,'↘ < 1 %','1 Wh de moins'],[0,'0 %','Même consommation']
    ]) {
      energy.previous=sum-delta;
      await refresh();
      assert.equal(await q('.energy-change').textContent(),change);
      assert((await q('.energy-sub').textContent()).startsWith(subtitle));
      await layout();
      if(viewport==='compact' && delta===1) await capture('hausse-1-wh');
    }
    energy.previous=1;
    await refresh();
    assert.equal(await q('.energy-change').textContent(),'↗ > 999 %');
    await layout();
    energy.days=[8700,12700,45800,91300,100000,112200,123400];
    energy.previous=energy.days.reduce((a,b)=>a+b,0)+1;
    await refresh();
    await layout();
    if(viewport==='compact') await capture('releves-larges');
    energy.days=[1,1,1,1,1,1,1];
    energy.previous=0;
    await refresh();
    assert.equal(await q('.energy-change').count(),0);
    assert.equal(await q('.energy-total').textContent(),'0,007');
    assert.equal(await q('.energy-bar b').first().textContent(),'0,001');
    await layout();
    if(viewport==='compact') await capture('faibles-releves');
    energy.days[0]=.1;
    await refresh();
    assert.equal(await tables.count(),0,'Les relevés sont des Wh entiers');
    energy.days[0]=1;
    // À Paris, les journées du changement d’heure se terminent à 22 h
    // ou 23 h UTC. Un index plus récent ne valide pas le relevé précédent.
    for(const [date,hour] of [['2026-03-29',22],['2026-10-25',23]]) {
      const midnight=Date.parse(date+'T'+hour+':00:00Z')/1000;
      const at=midnight-12*3600;
      energy.end=date;
      state.timestamp=midnight+10;
      state.comparisons.energy={at,week:{at:at-7*day,delta:0}};
      for(const offset of [-1,0]) {
        state.observed.myelectricaldata=midnight+offset;
        await refresh();
        assert.equal(await tables.count(),offset<0?0:1,date+' collecte à minuit '+offset);
        assert.equal(await q('.energy-card').count(),offset<0?0:1);
        assert.equal(await page.evaluate(async data=>{
          const {comparisons}=await import('/portal/media.js');
          const list=document.createDocumentFragment();
          comparisons(list,data,'myelectricaldata',{metric:'energy',day:data.myelectricaldata.end,
            label:'Consommation du',unit:'kWh',value:data.myelectricaldata.days[6],factor:1/1000});
          return list.childElementCount;
        },state),offset<0?0:1);
      }
      const current=state.status.myelectricaldata;
      delete state.observed.myelectricaldata;
      const source=state.status.myelectricaldata={state:'stale',attempt:midnight+10};
      for(const offset of [-1,0]) {
        source.lastSuccess=state.stale.myelectricaldata=midnight+offset;
        await refresh();
        assert.equal(await tables.count(),0,'Les écarts requièrent une observation datée');
        assert.equal(await q('.energy-card').count(),offset<0?0:1,date+' date de repli '+offset);
        if(offset<0) assert.match(await q('dialog section').textContent(),/Semaine incomplète/);
        else await layout();
      }
      delete state.stale.myelectricaldata;
      source.lastSuccess=midnight-1;
      await refresh();
      assert.equal(await q('.energy-card').count(),0,'La dernière réussite connue précède encore minuit');
      assert.equal(await tables.count(),0);
      state.status.myelectricaldata=current;
    }
  }
  try {
    await page.emulateMedia({reducedMotion:'reduce'});
    await page.route(origin+'/cadrans.json',r=>r.fulfill({json:state,headers:{Date:new Date(state.timestamp*1000).toUTCString()}}));
    await page.goto(origin+'/');
    await q('nav.ready').waitFor();
    for(const [id,metrics] of Object.entries(ids)) {
      const target=q('nav [data-key="'+id+'"]');
      if(touch) await target.tap();
      else {await target.focus();await page.keyboard.press('Enter')}
      await q('dialog[open][data-module="'+id+'"]').waitFor();
      assert.deepEqual(await tables.evaluateAll(nodes=>nodes.map(n=>n.dataset.comparison)),metrics,id);
      for(const metric of metrics) {
        const table=q('[data-comparison="'+metric+'"]');
        const record=state.comparisons[metric];
        const dates=[record,...periods.map(k=>record[k]).filter(Boolean)].map(r=>new Date(r.at*1000).toISOString());
        assert.deepEqual(await table.locator('time').evaluateAll(nodes=>nodes.map(t=>t.dateTime)),dates,metric);
        assert.deepEqual(await table.locator('tr td:last-child').allTextContents(),examples[metric][1],metric);
        assert.deepEqual(await table.locator('th').allTextContents(),distances.filter((_,i)=>record[periods[i]]).map(d=>d+' jours'));
      }
      const compare=q('dialog [data-command=compare]');
      if(id==='freebox-delta') {
        // Le contrat D8 exclut l'historique de cette fenêtre, même si
        // l'index contient encore des comparaisons de la version antérieure.
        assert.equal(await compare.count(),0);
        const converted=await page.evaluate(async data=>{
          const {comparisons}=await import('/portal/media.js');
          const parent=document.createElement('div');
          for(const metric of ['down','up'])
            comparisons(parent,data,'freebox',{metric,label:metric,unit:'Mbit/s',value:data.freebox[metric],factor:8/1e6});
          return [...parent.children].map(t=>[...t.querySelectorAll('tr td:last-child')].map(e=>e.textContent));
        },state);
        assert.deepEqual(converted,[examples.down[1],examples.up[1]]);
      } else {
        await compare.click();
        const actions=q('.periods button');
        const available=periods.filter(p=>metrics.some(m=>state.comparisons[m][p]));
        assert.deepEqual(await actions.allTextContents(),available.map(p=>distances[periods.indexOf(p)]+' jours'));
        for(const [i,p] of available.entries()) {
          await actions.nth(i).click();
          const visible=await q('.comparisons:visible tr:visible').evaluateAll(rows=>rows.map(r=>r.closest('table').dataset.comparison));
          assert.deepEqual(visible,metrics.filter(m=>state.comparisons[m][p]),id+' période '+p);
          const fits=await q('dialog section').evaluate(s=>{
            const b=s.getBoundingClientRect();
            return s.scrollWidth<=s.clientWidth+1 && s.scrollHeight<=s.clientHeight+1 &&
              [...s.querySelectorAll('th,td,caption')].filter(n=>n.getClientRects().length).every(n=>{
                const r=n.getBoundingClientRect();
                return r.left>=b.left-1 && r.right<=b.right+1 && n.scrollWidth<=n.clientWidth+1;
              });
          });
          assert.ok(fits,id+' déborde · '+p);
        }
        await capture(id+'-ecarts');
        await q('[data-command=back]').click();
      }
      const scroll=await q('dialog section').evaluate(s=>{
        const b=s.getBoundingClientRect();
        return {height:s.scrollHeight-s.clientHeight,width:s.scrollWidth-s.clientWidth,
          fits:[...s.querySelectorAll('th,td,caption')].filter(n=>n.getClientRects().length).every(n=>{
            const r=n.getBoundingClientRect();
            return r.left>=b.left-1 && r.right<=b.right+1 && n.scrollWidth<=n.clientWidth+1;
          })};
      });
      assert(scroll.width<=1 && scroll.fits,id+' déborde');
      if(viewport==='desktop') assert.deepEqual(await q('dialog').evaluate(panel=>{
        const size=panel.getAttribute('data-size');
        const section=panel.querySelector('section');
        const clipped=['S','M','L','XL'].filter(next=>{
          panel.dataset.size=next;
          return section.scrollWidth>section.clientWidth+1;
        });
        if(size) panel.dataset.size=size;
        else panel.removeAttribute('data-size');
        return clipped;
      }),[],id+' largeur personnalisée');
      if(id==='freebox-delta') assert.equal(await q('[data-field=up]').textContent(),'0,0048 Mbit/s');
      // L’écho visuel du toucher est encore présent dans la première image de Chromium.
      if(touch && engine==='chromium') await page.waitForTimeout(300);
      await capture(id);
      assert.ok(scroll.height<=1,id+' réclame un défilement');
      const before=await close.boundingBox();
      if(id==='cpu' || id==='ram') {
        await q('.chart canvas').first().focus();
        await page.keyboard.press('Home');
      } else if(id==='myelectricaldata') {
        await q('.energy-bar[aria-pressed=true]').focus();
        await page.keyboard.press('Home');
        assert.match(await tables.locator('caption').textContent(),/Consommation du /);
      }
      delete state.comparisons;
      await refresh();
      assert.equal(await tables.count(),0);
      assert.deepEqual(await close.boundingBox(),before,'Croix déplacée au retrait des écarts');
      if(id==='cpu' || id==='ram') assert.equal(await q('.chart canvas:focus').getAttribute('aria-valuenow'),'0');
      if(id==='myelectricaldata') assert.equal(await q('.energy-bar:focus:first-child').getAttribute('aria-pressed'),'true');
      Object.assign(state,fixture());
      const c=state.comparisons;
      if(id==='cpu') {
        c.cpu.week.at++;
        c.cpu.month.at--;
        c.cpu.year.delta=null;
        c.temperature.at=state.observed.system;
      } else if(id==='ram') {
        c.ram.week.delta='0';
        c.ram.month.at=state.timestamp+1;
        c.ram.year.delta=101;
      } else if(id==='storage') {
        state.storage.shared=true;
        state.storage.root=null;
        c.host_free.at--;
      } else if(id==='dsm') state.dsm.volume.free=null;
      else if(id==='freebox-delta') {
        state.freebox.down=null;
        delete state.observed.freebox;
      } else {
        c.energy.at-=day;
        state.myelectricaldata.previous=null;
      }
      await refresh();
      assert.equal(await tables.count(),0,id+' accepte un écart incohérent');
      if(id==='freebox-delta') assert.equal(await q('[data-field=down]').textContent(),'—');
      if(id==='myelectricaldata') {
        assert.equal(await q('.energy-sub').count(),0);
        state.myelectricaldata.end=null;
        await refresh();
        assert.equal(await tables.count(),0);
        assert.match(await q('dialog section').textContent(),/incomplète/);
        assert(await q('dialog').evaluate(n=>n.contains(document.activeElement)),'Focus perdu avec la semaine');
        Object.assign(state,fixture());
        await electricity();
      }
      if(id==='cpu') {
        Object.assign(state,fixture());
        state.system.history=[];
        state.system.cpu=0;
        state.system.temperatures.at(-1)[1]+=2;
        await refresh();
        assert.deepEqual(await tables.evaluateAll(nodes=>nodes.map(n=>n.dataset.comparison)),['cpu']);
        assert.deepEqual(await tables.locator('tr td:last-child').allTextContents(),['−11 pts','0 pt']);
      }
      Object.assign(state,fixture());
      await refresh();
      assert.equal(await tables.count(),metrics.length);
      if(touch) await close.tap();
      else await page.keyboard.press('Escape');
      await q('dialog[open]').waitFor({state:'hidden'});
      assert(await target.evaluate(n=>n===document.activeElement),id+' focus perdu');
    }
    assert.deepEqual(errors,[]);
  } finally {await context.close()}
}

async function main() {
  for(const engine of ['webkit','chromium']) {
    const browser=await playwright[engine].launch();
    try {
      for(const viewport of Object.keys(viewports)) {
        await exercise(browser,engine,viewport);
        console.log(engine,viewport,'6 fiches OK');
      }
    } finally {await browser.close()}
  }
}
main().catch(e=>{console.error(e);process.exitCode=1});
