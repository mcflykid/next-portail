'use strict';
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const http = require('node:http');
const {once} = require('node:events');
const {spawn} = require('node:child_process');
const {setTimeout:pause} = require('node:timers/promises');
const {parseArgs} = require('node:util');
const {prepare, origin, quantile, differences, phases} = require('./measure.cjs');

// node tests/safari.cjs DEMO SORTIE [--compare AVANT/report.json]
// Une session W3C macOS dédiée. Aucun rattachement à une fenêtre existante.
const loopback = '127.0.0.1';
const types = {html:'text/html', js:'text/javascript', css:'text/css', txt:'text/plain',
  json:'application/json', svg:'image/svg+xml', png:'image/png', jpg:'image/jpeg', webp:'image/webp'};

function requestPath(request, host, grid) {
  const {headers, method, url, socket} = request;
  if (method !== 'GET' || headers.host !== host || socket.remoteAddress !== loopback ||
    (headers.origin && headers.origin !== 'http://' + host) || headers['transfer-encoding'] ||
    (headers['content-length'] && headers['content-length']!=='0')) return null;
  // Seules les réponses publiques figées par prepare sont disponibles.
  // Le GET de Réglages est reconnu pour opposer un 404 vide, sans lecture.
  if (grid && (grid.files.has(url) || url==='/api/reglages')) return url;
  const name = url.split('?')[0];
  if (name === '/' || name === '/index.html' || name === '/portal/modules.txt' ||
    /^\/(?:cadrans|meteo|nouveautes|details-[a-z0-9-]+)\.json$/.test(name) ||
    /^\/(?:portal|icons|modules\/[a-z0-9-]+)\/[a-zA-Z0-9_-]+\.(?:js|css|svg|png|jpg|webp)$/.test(name)) return name;
  return null;
}

function dedicated(handles, url) {
  return handles.length === 1 && ['about:blank','data:,',''].includes(url);
}
function initialReport(demo) {
  return {protocol:'safari/1', application:demo.application, fixtures:demo.fixtures,
    session:{created:false, deleted:false}, requests:[], samples:[], errors:[], screenshots:0,
    note:'Safari macOS dans sa fenêtre dédiée. La grille est observée après la navigation WebDriver.'};
}
module.exports = {requestPath, dedicated, initialReport, checkGrid, checkNative};

async function listen(handler) {
  const server = http.createServer(handler);
  server.listen(0, loopback);
  await once(server, 'listening');
  return server;
}

async function serve(demo, report) {
  const server = await listen((request, response) => {
    const name = requestPath(request, loopback + ':' + server.address().port, demo.grid);
    if (name==='/api/reglages') {
      report.requests.push({path:name,bytes:0,status:404});
      response.writeHead(404,{'Cache-Control':'no-store','Content-Type':types.json}).end();
      return;
    }
    const file = name && demo.resolve(origin + name);
    if (!file) {
      if (request.url !== '/favicon.ico') report.errors.push('Ressource refusée ou absente');
      response.writeHead(404).end();
      return;
    }
    const bytes = fs.readFileSync(file);
    report.requests.push({path:name, bytes:bytes.length});
    response.writeHead(200, {
      'Content-Type':name==='/api/positions'?types.json:types[path.extname(file).slice(1)],
      'Cache-Control':'no-store', 'Date':new Date(1000*demo.fixtures.timestamp).toUTCString(),
      'X-Content-Type-Options':'nosniff', 'X-DNS-Prefetch-Control':'off',
      'Content-Security-Policy':"default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; " +
        "object-src 'none'; frame-src 'none'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'; " +
        "sandbox allow-scripts allow-same-origin allow-modals"
    });
    response.end(bytes);
  });
  return server;
}

// Toujours joindre le pilote lancé ici sur 127.0.0.1, sans proxy ni redirection.
function command(port, method, endpoint, data) {
  return new Promise((resolve, reject) => {
    const body = data && JSON.stringify(data);
    const request = http.request({host:loopback, port, path:endpoint, method, agent:false,
      headers:{'Content-Type':'application/json', 'Content-Length':body ? Buffer.byteLength(body) : 0},
      signal:AbortSignal.timeout(endpoint === '/session' ? 45000 : 15000)}, response => {
      let raw = '';
      response.setEncoding('utf8');
      response.on('data', chunk => { raw += chunk; });
      response.on('end', () => {
        try {
          const value = JSON.parse(raw).value;
          if (response.statusCode !== 200) {
            const error = new Error(value.error + ' — ' + value.message);
            error.code = value.error;
            reject(error);
          } else resolve(value);
        } catch (e) { reject(e); }
      });
    });
    request.on('error', reject);
    request.end(body);
  });
}

async function automate(report, visit) {
  const reserve = await listen();
  const port = reserve.address().port;
  await new Promise(resolve => reserve.close(resolve));
  const child = spawn('/usr/bin/safaridriver', ['-p',String(port)], {stdio:['ignore','ignore','pipe']});
  child.stderr.on('data', data => {
    if (/permission|authoriz|automation|enable/i.test(String(data))) report.session.permissionWarning = true;
  });
  await once(child, 'spawn');
  const exited = once(child, 'exit');
  let endpoint;
  const send = (method, suffix, data) => command(port, method, endpoint+suffix, data);
  try {
    report.session.stage = 'status';
    let status;
    for (let i=0; i<50 && !status; i++) {
      await pause(100);
      assert(child.exitCode === null && !child.signalCode, 'safaridriver indisponible');
      try { status = await command(port, 'GET', '/status'); }
      catch (e) { if (e.code !== 'ECONNREFUSED') throw e; }
    }
    report.session.ready = status?.ready;
    assert(status?.ready, 'Safari n’accepte pas de session dédiée');
    if (!visit) return;
    report.session.stage = 'create';
    const session = await command(port, 'POST', '/session', {
      capabilities:{alwaysMatch:{browserName:'Safari', platformName:'macOS'}, firstMatch:[{}]}
    });
    assert(session.sessionId, 'Identifiant de session absent');
    endpoint = '/session/' + encodeURIComponent(session.sessionId);
    report.session.created = true;
    report.session.stage = 'check';
    const {browserName, browserVersion, platformName} = session.capabilities;
    report.browser = {browserName,browserVersion,platformName};
    assert(/^safari$/i.test(browserName) && /^mac(os)?$/i.test(platformName), 'Moteur inattendu');
    assert(dedicated(await send('GET','/window/handles'), await send('GET','/url')),
      'La session n’est pas vierge, arrêt sans navigation');
    report.session.stage = 'visit';
    await visit(send);
  } finally {
    try {
      if (endpoint) {
        report.session.stage = 'delete';
        await send('DELETE','');
        try { await send('GET','/timeouts'); }
        catch (e) {
          if (e.code !== 'invalid session id') throw e;
          report.session.deleted = true;
        }
        assert(report.session.deleted, 'Suppression de la session non confirmée');
        report.session.stage = 'done';
      }
    } finally {
      if (child.exitCode === null && !child.signalCode) child.kill('SIGTERM');
      await exited;
      report.session.driverExited = true;
    }
  }
}

// Exécuté seulement après navigation vers la démo. Horloge réelle de Safari,
// sans modifier les préférences d'animation ou de navigation au clavier.
function observe(expected) {
  const nav = document.querySelector('nav');
  const panel = document.querySelector('dialog');
  const section = panel.querySelector('section');
  const heading = panel.querySelector('header');
  const button = heading.querySelector('button[aria-label="Fermer"]');
  const active = node => node.getAnimations().some(a => a.playState === 'running' || a.pending);
  const probe = window.portalProbe = {readyObservedMs:performance.now()};
  requestAnimationFrame(function finish() {
    if (active(nav)) requestAnimationFrame(finish);
    else probe.gridStableMs = performance.now();
  });
  document.addEventListener('keydown', e => {
    if (e.key === 'Escape' && panel.open) {
      probe.sample.closeAt = performance.now();
      probe.sample.trustedClose=e.isTrusted;
      probe.sample.target=panel.contains(e.target)?'escape':'other';
    }
  }, true);
  document.addEventListener('click', e => {
    if (panel.open) {
      probe.sample.closeAt = performance.now();
      const r=panel.getBoundingClientRect();
      const outside=e.clientX<r.left || e.clientX>r.right || e.clientY<r.top || e.clientY>r.bottom;
      probe.sample.target = button.contains(e.target) ? 'close' : e.target === panel && outside ? 'backdrop' : 'other';
      probe.sample.trustedClose = e.isTrusted;
      return;
    }
    const trigger = e.target.closest('nav [aria-haspopup]');
    if (!trigger) return;
    const sample = probe.sample = {id:trigger.dataset.key, start:performance.now(),
      trustedOpen:e.isTrusted, keyboard:e.detail === 0, frames:[], animated:false};
    let last;
    requestAnimationFrame(function frame() {
      if (!panel.open || sample !== probe.sample || sample.closeAt != null) return;
      const now = performance.now();
      if (last == null) sample.firstFrameMs = now-sample.start;
      else sample.frames.push(now-last);
      last = now;
      if (active(panel)) sample.animated = true;
      else if (sample.contentMs != null && sample.frames.length) {
        if (sample.id==='settings' && !section.querySelector('.reg-intro h3')) return requestAnimationFrame(frame);
        if (sample.id==='alerts' && expected && !section.querySelector('.alerts-intro[data-level=ok]'))
          return requestAnimationFrame(frame);
        sample.stableMs = now-sample.start;
        sample.correctPanel=panel.dataset.module===sample.id;
        sample.focusInside = panel.contains(document.activeElement);
        sample.overflowPx = Math.max(section.scrollWidth-section.clientWidth, heading.scrollWidth-heading.clientWidth);
        sample.unavailable = /impossible|(?:détails|données) indisponibles|relevé expiré/i.test(section.textContent);
        const empty=!panel.querySelector('input,.readings time');
        if (sample.id==='settings') sample.unconfigured=empty &&
          section.querySelector('.reg-intro h3')?.textContent==='Accès non configuré';
        if (sample.id==='alerts') {
          const intro=section.querySelector('.alerts-intro[data-level=ok]');
          sample.fallback=empty && section.textContent.trim()==='Données indisponibles';
          sample.report=!!expected && intro?.querySelector('h3')?.textContent===expected.title &&
            intro?.querySelector('p')?.textContent===expected.summary;
        }
        return;
      }
      requestAnimationFrame(frame);
    });
  }, true);
  new MutationObserver(() => {
    const s = probe.sample;
    if (!s) return;
    if (panel.open) {
      s.openMs ??= performance.now()-s.start;
      if (section.childElementCount) s.contentMs ??= performance.now()-s.start;
    } else if (s.closeAt != null) {
      s.closeMs ??= performance.now()-s.closeAt;
    }
  }).observe(panel, {attributes:true, attributeFilter:['open'], childList:true, subtree:true});
  const timing = performance.getEntriesByType('navigation')[0];
  return {
    width:innerWidth, height:innerHeight, dpr:devicePixelRatio,
    motion:matchMedia('(prefers-reduced-motion:no-preference)').matches,
    domMs:timing?.domContentLoadedEventEnd, loadMs:timing?.loadEventEnd,
    readyObservedMs:probe.readyObservedMs, dials:nav.querySelectorAll('.bubble').length,
    ids:[...nav.querySelectorAll('[aria-haspopup]')].map(e => e.dataset.key).sort()
  };
}

function checkNative(id,s,active) {
  if (id==='alerts' && !active) return s.fallback===true && s.unavailable===true;
  return s.unavailable===false && (id!=='alerts' || s.report===true) &&
    (id!=='settings' || s.unconfigured===true);
}

function readGrid(images) {
  const rows=[...document.querySelectorAll('nav > div:not([hidden])')];
  const slots=rows.flatMap(row=>[...row.children]);
  const positions=slots.map(n=>n.dataset.key??null);
  const face=id=>{
    const r=slots[positions.indexOf(id)].querySelector('.bubble').getBoundingClientRect();
    return {x:r.x+r.width/2,y:r.y+r.height/2,size:r.width};
  };
  const art=[...document.querySelectorAll('nav .hex-decor img')];
  return {positions,keys:positions.filter(Boolean),width:innerWidth,height:innerHeight,
    clock:face('clock'),plex:face('plex'),
    center:[...rows[Math.floor(rows.length/2)].children].map(n=>n.dataset.key??null),
    images:art.length===images.length && art.every((img,i)=>img.getAttribute('src')===images[i] &&
      img.complete && img.naturalWidth>0 && !img.hidden && img.alt===''),
    inert:slots.every((n,i)=>n.dataset.position===String(i) && (n.dataset.key ||
      (n.matches('span.hex-decor[aria-hidden=true]') && n.tabIndex<0 && getComputedStyle(n).pointerEvents==='none' &&
        !n.querySelector('a,button,[tabindex],.caption,.orbit-edge,.grid-glint'))))};
}

function checkGrid(start,grid) {
  let close=start.ids;
  if (grid) {
    const errors=[];
    const {first}=phases(start,{positions:grid.positions,priority:[]},errors);
    assert.deepEqual(errors,[]);
    assert(start.grid.images,'Décors absents ou mal ordonnés');
    close=[...first,'alerts','settings'];
  } else assert(start.dials===30 && close.length===19,'Grille de démo incomplète');
  return {close,escape:['cpu','plex','bookorbit'],backdrop:['airvpn','weather','plex']};
}

async function exercise(send, address, demo, report) {
  const post = (url, body) => send('POST',url,body);
  const evaluate = (script,...args) => post('/execute/sync',{script,args});
  const wait = async condition => {
    const ok = await post('/execute/async', {args:[], script:
      'const done=arguments[0],start=performance.now();' +
      'function check(){if(' + condition + ') done(true);' +
      'else if(performance.now()-start>3500) done(false);else requestAnimationFrame(check)} check()'});
    assert(ok, 'Condition non satisfaite — ' + condition);
  };
  const click = async value => {
    const element = await post('/element', {using:'css selector',value});
    const id = element['element-6066-11e4-a52e-4f735466cecf'];
    await post('/element/' + encodeURIComponent(id) + '/click', {});
  };
  const key = value => post('/actions', {actions:[{type:'key',id:'keys',
    actions:[{type:'keyDown',value},{type:'keyUp',value}]}]});
  const backdrop = () => post('/actions', {actions:[{type:'pointer',id:'mouse',parameters:{pointerType:'mouse'},
    actions:[{type:'pointerMove',x:3,y:3,duration:0,origin:'viewport'},
      {type:'pointerDown',button:0},{type:'pointerUp',button:0}]}]});
  const photo = async id => {
    assert.equal(await send('GET','/url'), address);
    const image = Buffer.from(await send('GET','/screenshot'), 'base64');
    assert.equal(image.toString('ascii',1,4),'PNG');
    fs.writeFileSync(path.join(demo.destination,id+'.png'),image,{mode:0o600});
    report.screenshots++;
  };
  let expected=null;
  if (demo.grid) {
    const {alerts}=JSON.parse(fs.readFileSync(demo.resolve(origin+'/cadrans.json')));
    const supplied=!!demo.resolve(origin+'/modules/alerts/module.json');
    assert.equal(supplied,!!alerts,'Projection Alertes incohérente');
    if (supplied) {
      assert(alerts.level==='ok' && alerts.updatedAt===demo.fixtures.timestamp &&
        Number.isSafeInteger(alerts.validUntil) && alerts.validUntil>alerts.updatedAt &&
        alerts.validUntil<=alerts.updatedAt+180 && alerts.title==='Aucune anomalie détectée' &&
        typeof alerts.summary==='string' && alerts.summary.length,'Bilan de démo incorrect');
      expected={title:alerts.title,summary:alerts.summary};
    }
  }
  await post('/url',{url:address});
  await wait('document.querySelector("nav.ready")');
  const start = report.startup = await evaluate('return (' + observe.toString() + ')(arguments[0])',expected);
  await wait('window.portalProbe.gridStableMs != null');
  start.gridStableMs = await evaluate('return window.portalProbe.gridStableMs');
  assert(start.ids.every(id => /^[a-z0-9-]+$/.test(id)));
  if (demo.grid) {
    const images=[...demo.grid.files.keys()].filter(name=>name.startsWith('/decors/'));
    await wait('[...document.querySelectorAll("nav .hex-decor img")].every(i=>i.complete && !i.hidden)');
    start.grid=await evaluate('return (' + readGrid.toString() + ')(arguments[0])',images);
    start.grid.theme=images[0]?.split('/')[2] ?? null;
    for (const name of demo.grid.files.keys()) {
      assert(report.requests.some(r=>r.path===name && r.bytes>0),'Ressource de grille non lue');
    }
  }
  if (!start.motion) report.errors.push('Réduction des animations active sur ce Mac');
  await photo('initial');
  const close = 'dialog[open] header button[aria-label="Fermer"]';
  const sequence = checkGrid(start,demo.grid);
  for (const [mode, ids] of Object.entries(sequence)) for (const id of ids) {
    const selector = 'nav [aria-haspopup][data-key="'+id+'"]';
    const errors = [];
    const before=report.requests.length;
    try {
      await evaluate('window.portalProbe.sample = null');
      if (mode === 'escape') {
        await evaluate('document.querySelector(arguments[0]).focus()',selector);
        await key('\uE006');
      } else await click(selector);
      await wait('window.portalProbe.sample?.stableMs != null');
      if (mode === 'close') {
        await photo(id);
        await click(close);
      } else if (mode === 'escape') {
        await key('\uE004');
        if (!await evaluate('return document.querySelector("dialog").contains(document.activeElement)')) {
          errors.push('Tab sort du dialogue');
        }
        await key('\uE00C');
      } else await backdrop();
      await wait('!document.querySelector("dialog[open]")');
      const sample = await evaluate('return {...window.portalProbe.sample, focusReturned:' +
        'document.activeElement===document.querySelector(arguments[0])}',selector);
      report.samples.push({...sample, mode});
      if (!sample.trustedOpen || !sample.correctPanel || sample.id !== id || sample.closeMs == null) errors.push('interaction non mesurée');
      if ((mode==='escape' && !sample.keyboard) || !sample.trustedClose || sample.target !== mode) {
        errors.push('mauvaise cible');
      }
      if (!sample.focusInside || !sample.focusReturned) errors.push('focus perdu');
      if (sample.overflowPx > 1) errors.push('débordement horizontal');
      if (!checkNative(id,sample,!!expected)) errors.push('contenu indisponible ou repli incorrect');
      if (id==='settings' && !report.requests.slice(before).some(r=>r.path==='/api/reglages' && r.status===404))
        errors.push('refus de la démo non observé');
      if (start.motion && !sample.animated) errors.push('animation non observée');
    } catch (e) {
      errors.push(e.message);
    }
    report.errors.push(...errors.map(reason => mode + '/' + id + ' ' + reason));
    if (await evaluate('return !!document.querySelector("dialog[open]")')) {
      await click(close);
      await wait('!document.querySelector("dialog[open]")');
    }
  }
  assert.equal((await send('GET','/window/handles')).length, 1, 'Une autre fenêtre a été ouverte');
  assert.equal(report.samples.length,demo.grid?27:25,'Parcours Safari incomplet');
}

async function main() {
  if (process.argv.length === 3 && process.argv[2] === '--status') {
    const report = {session:{created:false}};
    try { await automate(report); }
    finally { console.log(report.session); }
    return;
  }
  const {values, positionals} = parseArgs({allowPositionals:true, options:{compare:{type:'string'}}});
  assert.equal(positionals.length, 2, 'node tests/safari.cjs DEMO SORTIE [--compare AVANT/report.json]');
  const demo = prepare(...positionals, values.compare);
  const report = initialReport(demo);
  if (demo.previous) assert.equal(demo.previous.protocol,report.protocol);
  const server = await serve(demo, report);
  try {
    const address = 'http://' + loopback + ':' + server.address().port + '/';
    await automate(report, send => exercise(send, address, demo, report));
    const {samples, startup} = report;
    report.summary = {
      readyObservedMs:startup.readyObservedMs, gridStableMs:startup.gridStableMs, interactions:samples.length,
      contentP50Ms:quantile(samples.map(s => s.contentMs),.5),
      openStableP50Ms:quantile(samples.map(s => s.stableMs),.5),
      frameP95Ms:quantile(samples.flatMap(s => s.frames),.95),
      closeP95Ms:quantile(samples.map(s => s.closeMs),.95),
      errors:report.errors.length
    };
    if (demo.previous) {
      assert.deepEqual(demo.previous.browser,report.browser,'Version Safari différente');
      for (const key of ['width','height','dpr','motion','ids']) assert.deepEqual(demo.previous.startup[key],startup[key]);
      assert.deepEqual(demo.previous.startup.grid?.positions,startup.grid?.positions,'Dispositions différentes');
      assert.equal(demo.previous.startup.grid?.theme,startup.grid?.theme,'Collections différentes');
      report.delta = differences(demo.previous.summary, report.summary);
    }
  } catch (e) {
    report.errors.push(e.message);
  } finally {
    server.close();
    server.closeAllConnections();
    fs.writeFileSync(path.join(demo.destination,'report.json'),JSON.stringify(report,null,2),{mode:0o600});
    console.log(report.browser, report.session, report.summary, report.errors);
    if (report.errors.length) process.exitCode = 1;
  }
}

if (require.main === module) main().catch(e => {
  console.error(e);
  process.exitCode = 1;
});
