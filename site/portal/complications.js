// La grille ne consulte que l’index public. Une réponse de collecte réussie
// ne suffit pas à déduire la santé d’une application liée.
const normal = text => ({text, tone:'normal'});
const healthy = Object.freeze({text:'Sain', tone:'good'});
const check = Object.freeze({text:'À vérifier', tone:'warning'});
const problem = Object.freeze({text:'Problème', tone:'warning'});
const error = Object.freeze({text:'Erreur', tone:'error'});
const unknown = Object.freeze({text:'Inconnu', tone:'unknown'});
const count = n => Number.isSafeInteger(n) && n >= 0;
const percent = n => Number.isFinite(n) && n >= 0 && n <= 100;
function quantity(n, name, empty) {
  if (!count(n)) return unknown;
  if (!n && empty) return normal(empty);
  return normal(n+' '+name+(n>1?'s':''));
}
const stamp = t => Number.isSafeInteger(t) && t > 0 && t <= 8640000000000;

// Le statut appartient au cadran. L’âge et les échecs concernent le relevé
// utilisé, qui peut servir à plusieurs cadrans ou à une partie d’un seul.
function freshness(data, id, key, now, at = data.observed?.[key]) {
  const state = data.status?.[id]?.state;
  if (!stamp(data.timestamp) || !Number.isFinite(now) || data.timestamp > now ||
      state === 'unconfigured' || state === 'waiting') return unknown;
  if (data.offline || now-data.timestamp >= 90 || data.stale?.[key] != null ||
      (data.expiredSamples instanceof Set && data.expiredSamples.has(key)) || data.failures?.[key] ||
      state === 'stale' || state === 'unavailable') return check;
  if (state === 'partial' && key !== 'docker_updates') return check;
  if (state && state !== 'fresh' && state !== 'partial') return unknown;
  if (!stamp(at) || at > data.timestamp) return unknown;
  // La cadence maximale configurable est de 1 800 s, avec 60 s de marge.
  return now-at >= 1861 ? check : null;
}

const paris = new Intl.DateTimeFormat('sv-SE', {timeZone:'Europe/Paris'});
function day(seconds, zone) {
  if (!stamp(seconds) || typeof zone !== 'string') return null;
  try {
    const format = zone === 'Europe/Paris' ? paris : new Intl.DateTimeFormat('sv-SE', {timeZone:zone});
    return format.format(seconds*1000);
  } catch {
    return null;
  }
}

function energy(data, now, zone) {
  const {end, days} = data.myelectricaldata ?? {};
  const today = day(now, zone);
  const collected = day(data.observed?.myelectricaldata, zone);
  if (!today || !collected || typeof end !== 'string' || !/^\d{4}-\d{2}-\d{2}$/.test(end) ||
      end >= collected || end >= today || !Array.isArray(days) || days.length !== 7 ||
      !days.every(count)) return unknown;
  const date = Date.parse(end);
  if (!Number.isFinite(date) || new Date(date).toISOString().slice(0,10) !== end) return unknown;
  // Soustraire les dates civiles, sans retirer 24 h à l’horloge du portail.
  const [year, month, number] = end.split('-');
  const detail = Date.parse(today)-date === 86400000 ? 'Hier' :
    number+'/'+month+(today.startsWith(year) ? '' : '/'+year);
  const wh = days[6];
  const value = (wh/1000).toLocaleString('fr-FR', {maximumFractionDigits:wh<100 ? 3 : 1});
  return {text:value+' kWh', detail, tone:'normal'};
}

function processor(system) {
  if (!percent(system?.cpu)) return unknown;
  const temperature = Number.isFinite(system.temp) && system.temp>0 && system.temp<130;
  return normal(Math.round(system.cpu)+' %'+(temperature ? ' · '+Math.round(system.temp)+' °C' : ''));
}

function memory(system) {
  const {total, free, ram} = system ?? {};
  if (Number.isFinite(total) && total>0 && Number.isFinite(free) && free>=0 && free<=total) {
    const amount = n => n>0 && n<0.1 ? '< 0,1' : n.toLocaleString('fr-FR', {maximumFractionDigits:1});
    return normal(amount(free)+' / '+amount(total)+' Go libres');
  }
  return percent(ram) ? normal(Math.round(100-ram)+' % libres') : unknown;
}

function storage(volumes) {
  // Retenir le montage le plus rempli et le nommer, sans additionner les capacités.
  const sources = volumes?.shared === true ? [['root','Local']] : [['root','Racine'],['home','Portail']];
  let highest = -1, label;
  for (const [key, name] of [...sources, ['data','Hôte']]) {
    const v = volumes?.[key];
    if (!v || ![v.total,v.used,v.free].every(Number.isFinite) || v.total<=0 || v.used<0 ||
        v.free<0 || v.free>v.total || v.used>v.total || v.used+v.free>v.total+0.02 ||
        !percent(v.percent) || v.percent<=highest) continue;
    highest = v.percent;
    label = name;
  }
  return label ? normal(label+' '+Math.round(highest)+' %') : unknown;
}

function raid({raid, disks}) {
  if (raid === 'degraded' || raid === 'offline') return error;
  if (Array.isArray(disks) && disks.some(d => d?.ok === false || ['fault','missing'].includes(d?.state))) return error;
  if (raid === 'busy' || raid === 'warning') return check;
  if (raid !== 'healthy') return unknown;
  return Array.isArray(disks) && disks.length && disks.every(d => d?.ok === true && d.state !== 'pending')
    ? healthy : check;
}

function dockhand(data, now) {
  const updates = data.docker_updates;
  if (!count(updates)) return unknown;
  if (updates>0) return {text:updates+' MAJ', tone:'warning'};
  const unavailable = freshness(data, 'dockhand', 'maintenance', now);
  if (unavailable) return unavailable;
  const {running, total, unhealthy} = data.maintenance ?? {};
  if (![running,total,unhealthy].every(count) || total===0 || running>total || unhealthy>running) return unknown;
  return running===total && unhealthy===0 ? healthy : problem;
}

function router({online, uptime} = {}) {
  if (online === false) return error;
  if (!count(uptime)) return unknown;
  const hours = Math.floor(uptime/3600);
  if (hours>=24) return normal(Math.floor(hours/24)+' j '+hours%24+' h');
  if (hours) return normal(hours+' h '+Math.floor(uptime%3600/60)+' min');
  return normal(uptime<60 ? '< 1 min' : Math.floor(uptime/60)+' min');
}

const plexGroups = {radarr:'Films', sonarr:'Séries', deemix:'Albums'};
function gallery(data, id, now, zone) {
  const books = id === 'bookorbit';
  const names = books ? ['BD','Comics','Livres','Manga'].filter(name => data.galleryStatus?.[name]) :
    [plexGroups[id]];
  if (!names.length || !data.galleryStatus?.[names[0]]) return null;
  const today = day(now, zone);
  if (!today || data.additions?.day !== today) return null;
  const limited = data.additions.limitedGroups ?? [];
  if (!Array.isArray(limited)) return unknown;
  let latest = 0;
  for (const name of names) {
    const group = data.galleryStatus[name];
    if (group.stale || group.expired || limited.includes(name)) return check;
    // Une rubrique datée est indépendante des erreurs d’une autre bibliothèque.
    const unavailable = freshness(data, id, name, now, group.at);
    if (unavailable) return unavailable;
    if (day(group.at, zone) !== today || !count(data.additions.counts?.[name])) return null;
    latest = Math.max(latest, group.at);
  }
  if (books) {
    const status = data.status?.bookorbit;
    return status?.state === 'fresh' && status.lastSuccess === latest ? healthy : null;
  }
  // Les nouveautés Plex ne mesurent pas la santé de Radarr, Sonarr ou Deemix.
  const n = data.additions.counts[names[0]];
  return n>0 ? quantity(n, 'ajout') : null;
}

function alerts(data, now) {
  const report = data.alerts;
  if (!report || report.updatedAt !== data.timestamp || !stamp(report.validUntil) ||
      report.validUntil > report.updatedAt+180 || !Array.isArray(report.incidents)) return unknown;
  if (report.validUntil <= now) return check;
  const verified = row => stamp(row?.at) && row.at <= report.updatedAt && report.validUntil-row.at <= 1861 &&
    ['fresh','partial'].includes(data.status?.[row.module]?.state);
  const priority = ['critical','warning','unknown'].find(level => report.incidents.some(r => r?.level === level));
  if (priority !== (report.level === 'ok' ? undefined : report.level)) return unknown;
  if (priority === 'critical' || priority === 'warning') {
    if (!report.incidents.some(row => row?.level === priority && verified(row))) return unknown;
    return priority === 'critical' ? error : problem;
  }
  if (report.level !== 'ok' || report.incidents.length ||
      !Array.isArray(report.verified) || !Array.isArray(report.resources)) return unknown;
  const facts = [...report.verified, ...report.resources];
  return facts.length && facts.every(row => row?.level === 'ok' && verified(row)) ? healthy : unknown;
}

const sources = {
  cpu:'system', ram:'system', storage:'storage', raid:'raid', dockhand:'docker_updates',
  'freebox-delta':'freebox', myelectricaldata:'myelectricaldata', plex:'plex',
  seerr:'requests', releases:'releases', alerts:'alerts'
};

// now est exprimé en millisecondes, les horodatages du collecteur en secondes.
// null laisse le logo seul. Seule la consommation porte un second libellé de date.
export function complication(id, data, now = Date.now(), zone = 'Europe/Paris', refreshSeconds = 5) {
  if (typeof id !== 'string') return null;
  if (!data?.timestamp) return id!=='plex' && Object.hasOwn(sources,id) ? unknown : null;
  const seconds = Math.floor(now/1000);
  if (id === 'bookorbit' || Object.hasOwn(plexGroups, id)) return gallery(data, id, seconds, zone);
  if (!Object.hasOwn(sources, id)) return null;
  const key = sources[id];
  const unavailable = freshness(data, id, key, seconds, id === 'alerts' ? data.alerts?.updatedAt : data.observed?.[key]);
  if (unavailable) return id === 'plex' ? null : unavailable;
  switch (id) {
    case 'cpu': return processor(data.system);
    case 'ram': return memory(data.system);
    case 'storage': return storage(data.storage);
    case 'raid': return raid(data);
    case 'dockhand': return dockhand(data, seconds);
    case 'freebox-delta': return router(data.freebox ?? {});
    case 'myelectricaldata': return energy(data, seconds, zone);
    case 'seerr': return quantity(data.requests?.count, 'demande');
    case 'releases': {
      const today = day(seconds, zone);
      if (!today) return unknown;
      return day(data.observed.releases, zone) === today ? quantity(data.releases?.count, 'sortie', 'Aucune sortie') : check;
    }
    case 'plex': {
      const budget=Number.isInteger(refreshSeconds) ? Math.min(1800,Math.max(5,refreshSeconds))+60 : 65;
      if (!Array.isArray(data.plex) || seconds-data.observed.plex>budget) return null;
      const n = data.plex.filter(p => p?.playing === true && p.paused === false && p.buffering === false).length;
      return n>0 ? quantity(n, 'lecture') : null;
    }
    case 'alerts': return alerts(data, seconds);
  }
}
