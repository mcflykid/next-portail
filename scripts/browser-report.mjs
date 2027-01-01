// Diagnostic local ou CI, sans reprendre les messages, chemins ou données de la démo.
import fs from 'node:fs';
import path from 'node:path';
import {execFileSync} from 'node:child_process';

const groups=new Set(('generation browser interactions early moving updates dismiss personalization galleries '+
  'managed-generation managed mutations public-browser public-galleries comparisons activate check-config '+
  'alerts-generation managed-alerts mutations-alerts alerts honeycomb windows moving-alerts t8').split(' '));
const reports={
  early:['fermeture','early-close/2','airvpn plex bookorbit weather'],
  moving:['croix-rapide','motion/2','deemix sonarr bookorbit'],
  'moving-alerts':['croix-alertes','motion/2','deemix sonarr bookorbit'],
  updates:['variations','updates/1','weather plex bookorbit'],
  dismiss:['animation','dismiss/7','cpu plex bookorbit weather'],
  t8:['mesures-alertes','alerts/2','cpu plex airvpn bookorbit radarr deemix sonarr c411 dockhand dsm freebox-delta myelectricaldata raid ram releases seerr storage tautulli weather alerts']
};
const root=process.argv[2] && path.resolve(process.argv[2]);
const suite=process.argv[3];
const actions=new Set(['moving','moving-alerts','dismiss','t8']);
const host={os:process.platform,arch:process.arch,sha:null};
function git(...args) {
  return execFileSync('git',args,{stdio:['ignore','pipe','ignore'],encoding:'utf8',timeout:2000,maxBuffer:65536});
}
try {
  const sha=git('rev-parse','--verify','HEAD').trim();
  if(/^[a-f0-9]{40}$/.test(sha)) {
    host.sha=sha;
    const parents=git('cat-file','commit',sha).split('\n\n',1)[0].split('\n')
      .filter(s=>/^parent [a-f0-9]{40}$/.test(s)).map(s=>s.slice(7));
    if(parents.length===2) host.parents=parents;
  }
} catch { /* Hors Git, ne jamais copier une révision fournie par le rapport. */ }
const emit=data=>console.log('NP_TRACE '+JSON.stringify({...host,...data}));
function requireValid(value) { if(!value) throw Error(); }
function read(dir,name,max) {
  requireValid(fs.lstatSync(dir).isDirectory());
  const file=path.join(dir,name);
  requireValid(fs.lstatSync(file).isFile());
  const fd=fs.openSync(file,fs.constants.O_RDONLY|fs.constants.O_NOFOLLOW|fs.constants.O_NONBLOCK);
  try {
    const stat=fs.fstatSync(fd);
    requireValid(stat.isFile() && stat.nlink===1 && stat.size>0 && stat.size<=max);
    const bytes=Buffer.alloc(stat.size);
    requireValid(fs.readSync(fd,bytes)===bytes.length);
    return bytes.toString('utf8');
  } finally { fs.closeSync(fd); }
}

const numeric=n=>Number.isFinite(n) && Math.abs(n)<=60000 ? Math.round(n*1000)/1000 : null;
const series=a=>Array.isArray(a)?a.slice(0,40).map(numeric):null;
function fields(row,names) {
  return Object.fromEntries(names.split(' ').map(k=>[k,numeric(row?.[k])]).filter(([,v])=>v!==null));
}
function detail(row,ids,attempt) {
  if(!['chromium','webkit'].includes(row?.engine) || !ids.includes(row.id) ||
     !['desktop','portrait','landscape','compact'].includes(row.viewport)) return;
  const {engine,viewport,id,version,timing:t}=row;
  const format=engine==='chromium'?/^\d{3}\.0\.[1-9]\d{3,4}\.\d{1,5}$/:/^\d{2}\.\d{1,2}$/;
  const data={attempt,engine,viewport,id,version:typeof version==='string' && format.test(version)?version:null};
  if(['touch','mouse','keyboard'].includes(row.input)) data.input=row.input;
  if(['escape','backdrop'].includes(row.mode)) data.mode=row.mode;
  for(const key of ['early','delayed','closed','clicked','focusReturned','moving','received','renderedDuringPress'])
    if(typeof row[key]==='boolean') data[key]=row[key];
  if(typeof row.returned==='string') data.focusReturned=row.returned===id;
  Object.assign(data,fields(row,'aimMs aimEffectMs dispatchMs eventMs signalMs heldMs delayMs peakDistancePx responseAfterPressMs openMs closeDownMs closeMs'));
  if(row.frames===1 || row.frames===2) data.frames=row.frames;
  if(row.down) {
    data.down=fields(row.down,'ms width arrival distance');
    for(const k of ['moving','hit']) if(typeof row.down[k]==='boolean') data.down[k]=row.down[k];
  }
  if(Array.isArray(row.framesSeen)) data.framesSeen=row.framesSeen.length;
  if(Array.isArray(row.contacts) && row.contacts[3]?.type==='pointerdown')
    data.contact=fields(row.contacts[3],'eventMs elapsedMs');
  if(row.action) data.action=fields(row.action,'elapsedMs width');
  for(const k of ['opening','closing','openingTimes','closingTimes']) if(row[k]) data[k]=series(row[k]);
  if(t) {
    data.timing={...fields(t,'signalMs bridgeMs commandMs precisionMs eventMs receivedMs endMs finishMs cancelMs driverBusy load1m'),
      send:fields(t.send,'time rate'),receipt:fields(t.receipt,'time rate'),frames:series(t.frames),
      longTasks:Array.isArray(t.longTasks)?t.longTasks.slice(0,8).map(x=>[numeric(x?.at),numeric(x?.ms)]):null};
  }
  return data;
}

function traces(report,protocol,ids) {
  const {results,proofs=[],delayed=[]}=report;
  requireValid(report.protocol===protocol && Array.isArray(results) && results.length<=48 &&
    Array.isArray(delayed) && delayed.length<=8 && Array.isArray(proofs) && proofs.length<=16);
  if(protocol==='alerts/2') requireValid(results.length<=8);
  const rows=[];
  const add=(row,attempt)=>{
    const data=detail(row,ids,attempt);
    if(data) rows.push(data);
  };
  if(protocol==='motion/2') {
    for(const pair of [...results,...delayed]) if(pair.passed===false) {
      for(const key of ['real','functional','confirmation']) if(pair[key]?.passed===false) add(pair[key],key);
    }
  } else {
    for(const [index,row] of results.entries()) {
      const errors=Array.isArray(row.errors) && row.errors.length>0;
      if(protocol==='alerts/2') {
        if(!errors || !Array.isArray(row.samples)) continue;
        requireValid(row.samples.length<=44);
        // Une même réouverture est mesurée deux fois sans indice dans le message.
        // Ne pas attribuer une erreur à une tentative ambiguë.
        for(const s of row.samples) {
          if(!['early','first','reopen'].includes(s?.phase) || !ids.includes(s.id)) continue;
          if(row.samples.some(x=>x!==s && x?.phase===s.phase && x.id===s.id)) continue;
          if(row.errors.some(e=>typeof e==='string' && e.startsWith(s.phase+'/'+s.id+' ')))
            add({...s,engine:row.engine,viewport:row.viewport,version:row.version},s.phase);
        }
        continue;
      }
      const proof=protocol==='dismiss/7'?proofs.find(p=>p.index===index):null;
      const attempt=report.profile==='actions'?'direct':report.profile!=='compatibility'?'real':
        protocol==='dismiss/7' && !row.early?'rest':'functional';
      if((row.passed===false || errors) && proof?.confirmation?.passed!==true) add(row,attempt);
      if(proof?.check?.passed===false) add(proof.check,'functional');
      if(proof?.confirmation?.passed===false) add(proof.confirmation,'confirmation');
    }
  }
  return rows;
}

// Compter les scénarios, sans confondre une seconde lecture ou une confirmation
// locale avec un nouvel essai. Les détails et les messages restent hors du bilan.
function engineVerdicts(group,code,report) {
  const [,protocol,ids]=reports[group];
  const motion=protocol==='motion/2', t8=group==='t8', dismiss=group==='dismiss';
  const results=report?.results??[], rows=motion?[...results,...(report?.delayed??[])]:results;
  const local=report?.profile==='local', allowed=ids.split(' ');
  function tally(engine) {
    // Croix : 24 cibles + 4 retards. Fond/Échap : 16. T8 : 4 formats.
    // Appuis et mises à jour : 16 souris + 12 tactiles sur Chromium.
    const expected=motion?28:dismiss?16:t8?4:engine==='chromium'?28:16;
    const seen=new Set();
    let observed=0, failed=0, incomplete=Boolean(report?.errors?.length);
    for(const [index,entry] of rows.entries()) {
      const row=motion?entry?.functional??entry?.real:entry;
      if(row?.engine!==engine) continue;
      observed++;
      const {viewport,id}=row;
      if(!['desktop','portrait','landscape','compact'].includes(viewport) ||
         (!t8 && !allowed.includes(id))) incomplete=true;
      let key=[viewport,id], refused=entry.passed===false || !!entry.errors?.length;
      if(motion) {
        const delayed=index>=results.length;
        key.push(row.frames,delayed);
        if(![1,2].includes(row.frames) || delayed!==row.delayed ||
           (delayed && (id!=='deemix' || !['desktop','portrait'].includes(viewport))) ||
           typeof entry.passed!=='boolean' || typeof entry.functional?.passed!=='boolean' ||
           (local && (entry.real?.engine!==engine || typeof entry.real?.passed!=='boolean')) ||
           (entry.confirmation && entry.confirmation.engine!==engine)) incomplete=true;
        refused ||= entry.functional?.passed===false || entry.confirmation?.passed===false ||
          (entry.real?.passed===false && entry.confirmation?.passed!==true);
      } else if(t8) {
        key=[viewport];
        // Un format complet regroupe 20 ouvertures, 16 retours et 8 appuis précoces.
        if(!Array.isArray(row.samples) || row.samples.length!==44 ||
           row.samples.some(s=>typeof s?.passed!=='boolean') ||
           ['first','reopen','early'].some((phase,i)=>
             row.samples.filter(s=>s?.phase===phase).length!==[20,16,8][i])) incomplete=true;
        if(Array.isArray(row.samples) && row.samples.some(s=>s?.passed===false)) refused=true;
      } else if(dismiss) {
        const proof=report.proofs?.find(p=>p?.index===index);
        if(local && row.early && (proof?.check?.engine!==engine ||
           typeof proof.check.passed!=='boolean')) incomplete=true;
        if(local && proof?.check?.passed && proof.confirmation?.passed && proof.confirmation.engine===engine)
          refused=false;
        if(proof?.check?.passed===false || proof?.confirmation?.passed===false) refused=true;
      } else {
        const touch=engine==='chromium' && viewport!=='desktop';
        if(row.input!=='mouse' && !(touch && row.input==='touch')) incomplete=true;
        key.push(row.input);
        if(group==='updates' && id==='plex') {
          if(![1,2].includes(row.from)) incomplete=true;
          key.push(row.from);
        }
      }
      if(!motion && !Array.isArray(row.errors)) incomplete=true;
      if(refused) failed++;
      if(key.every(v=>['string','number','boolean'].includes(typeof v))) seen.add(key.join('/'));
      else incomplete=true;
    }
    const complete=!incomplete && observed===expected && seen.size===expected;
    return {expected,observed,failed,verdict:!complete?'incomplete':failed?'failed':'passed'};
  }
  const engines={chromium:tally('chromium'),webkit:tally('webkit')};
  // Ne pas attribuer aux deux moteurs un succès si un refus reste inexpliqué.
  if(code && Object.values(engines).every(s=>s.verdict==='passed'))
    for(const s of Object.values(engines)) s.verdict='incomplete';
  return engines;
}

function summary(group,code) {
  const profile=suite==='actions' && !actions.has(group)?'compatibility':suite;
  const base={group,code};
  if(!reports[group]) return emit({...base,verdict:'failed'});
  const [folder,standard,ids]=reports[group];
  const protocol=group==='early' && profile==='compatibility'?'early-close/compatibility-1':standard;
  try {
    const report=JSON.parse(read(path.join(root,folder),'report.json',2*1024*1024));
    const failed=traces(report,protocol,ids.split(' '));
    if(profile) {
      requireValid(report.profile===profile && report.performanceMeasured===(profile==='local'));
      Object.assign(base,{profile,performanceMeasured:report.performanceMeasured});
      if(!code) {
        // Ne pas certifier une suite vide ou contredite par ses mesures.
        // Une confirmation de transport admise par dismiss complète la
        // ligne initiale uniquement sur le banc à vitesse réelle.
        const {results,proofs=[],delayed=[]}=report;
        requireValid(results.length>0 && !failed.length && !report.errors?.length);
        requireValid(results.every((r,i)=>(r.passed!==false && !r.errors?.length) ||
          (protocol==='dismiss/7' && profile==='local' && proofs.some(p=>p.index===i &&
            p.check?.passed===true && p.confirmation?.passed===true))));
        if(protocol==='motion/2') {
          requireValid([...results,...delayed].every(r=>r.passed===true) &&
            report.counts?.attempts===results.length+delayed.length);
        } else if(protocol==='alerts/2') {
          requireValid(results.every(r=>r.samples?.length>0) &&
            report.counts?.attempts===results.flatMap(r=>r.samples).filter(s=>s.phase==='early').length);
        } else requireValid(report.summary?.attempts===results.length);
      }
      const summary=fields(report.summary,'attempts repliesDuringPress renderedDuringPress peakDriftPx');
      const counts=fields(report.counts,'attempts passed real controlled early rest wallLate confirmations');
      if(profile==='local') Object.assign(counts,fields(report.counts,'performancePassed'));
      const engines=engineVerdicts(group,code,report);
      console.log('NP_TIMING '+JSON.stringify({...host,...base,verdict:'diagnostic',summary,counts,engines}));
    }
    if(!code) return;
    if(!failed.length) return emit({...base,verdict:'no-detail'});
    for(const row of failed) emit({...base,verdict:'failed',...row});
  } catch(e) {
    if(profile) {
      process.exitCode=1;
      base.engines=engineVerdicts(group,code);
    }
    emit({...base,verdict:e.code==='ENOENT'?'missing':'invalid'});
  }
}

try {
  requireValid([undefined,'local','actions','compatibility'].includes(suite));
  const codes=new Map();
  for(const line of read(root,'codes.tsv',2048).replace(/\n$/,'').split('\n')) {
    const [group,code,...extra]=line.split('\t');
    requireValid(groups.has(group) && !codes.has(group) && !extra.length &&
      /^(0|[1-9]\d{0,2})$/.test(code) && Number(code)<=255);
    codes.set(group,Number(code));
  }
  for(const [group,code] of codes) if(code || (suite && reports[group])) summary(group,code);
} catch {
  if(suite) process.exitCode=1;
  emit({verdict:'invalid-codes'});
}
