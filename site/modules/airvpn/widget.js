import {decimalBytes,facts,indicators} from '../../portal/components.js';

export const openLabel='Ouvrir AirVPN';
export const readingSource='vpn';
export const secondarySources=['airvpn','location'];
export const showReading=true;
export const allowEmpty=true;

function state(data) {
  if(data.stale?.vpn!=null) return ['Inconnu','unknown','Relevé ancien'];
  if(data.vpn==null) return ['Indisponible','unknown','État indisponible'];
  if(data.vpn==='absent') return ['Absent','unknown','Gluetun absent de l’inventaire'];
  if(data.vpn==='healthy') return ['Actif','good','Connexion protégée'];
  if(data.vpn==='starting') return ['Démarrage','warning','Connexion en cours'];
  if(data.vpn==='stopped') return ['Arrêté','critical','Tunnel arrêté'];
  if(data.vpn==='unhealthy') return ['Erreur','critical','Protection non confirmée'];
  return ['Inconnu','unknown','Santé du tunnel inconnue'];
}
export function iconView({link,data}) {
  const [label]=state(data);
  link.setAttribute('aria-label','AirVPN · Gluetun · '+label);
}

export function detailView({list,x,data,line,rate}) {
  const account=data.stale?.airvpn!=null ? null : data.airvpn;
  const [label,tone,text]=state(data);
  const ok=x==='healthy' && data.stale?.vpn==null;
  const at=data.observed?.airvpn??data.timestamp;
  const matched=ok && account?.matched===true && Number.isSafeInteger(account.since) &&
    account.since>=0 && account.since<=at && account.since<=data.timestamp;
  const days=account?.days;
  const subscription=account?{
    label:'Abonnement',value:!Number.isSafeInteger(days)?'Indisponible':
      days>0?days+' j restants':days===0?'Échéance aujourd’hui':'Expiré',
    tone:Number.isSafeInteger(days)?'neutral':'unknown'
  }:{label:'Compte AirVPN',value:data.stale?.airvpn!=null?'Relevé ancien':'Indisponible',tone:'unknown'};
  const summary=[{label:'Gluetun',value:label,tone},subscription];
  if(list) indicators(list,summary,{variant:'compact'});
  else for(const item of summary) line(item.label,item.value);
  const show=rows=>{
    if(list) facts(list,rows);
    else for(const {label,value,detail} of rows) {
      line(label,value);
      if(detail) line(detail);
    }
  };
  let session;
  if(matched) {
    const mins=Math.floor((data.timestamp-account.since)/60);
    session='Session depuis '+Math.floor(mins/60)+' h '+mins%60+' min';
  }
  show([{label:'Tunnel',value:text,detail:session,tone}]);
  if(ok) {
    const place=data.stale?.location!=null?null:data.location;
    if(list) mapLocation(list,place);
    show([{label:'Sortie',value:place?.country?formatLocation(place):'Indisponible'}]);
  }
  if(!account) return;
  const measured=n=>Number.isSafeInteger(n) && n>=0;
  const current=matched && measured(account.download) && measured(account.upload);
  const rows=[{label:'Débit actuel',value:current?'↓ '+rate(account.download)+' · ↑ '+rate(account.upload):'Indisponible'}];
  if(matched && measured(account.received) && measured(account.sent)) {
    rows.push({label:'Trafic de la session',value:'↓ '+decimalBytes(account.received)+' · ↑ '+decimalBytes(account.sent)});
  }
  show(rows);
}

let lastCountry, region;
function formatLocation({city,country}) {
  if (!country) return city;
  if (country!==lastCountry) {
    region={flag:'',name:country};
    if (typeof Intl.DisplayNames==='function') {
      const english=new Intl.DisplayNames('en',{type:'region'});
      for(let i=0;i<676;i++) {
        const code=String.fromCharCode(65+Math.floor(i/26),65+i%26);
        if(english.of(code)!==country) continue;
        region.flag=String.fromCodePoint(...[...code].map(c=>127397+c.charCodeAt(0)))+' ';
        region.name=new Intl.DisplayNames('fr',{type:'region'}).of(code);
        break;
      }
    }
    lastCountry=country;
  }
  return region.flag+[city,region.name].filter(Boolean).join(' · ');
}

function mapLocation(list,place) {
  if(!Number.isFinite(place?.lat)||!Number.isFinite(place.lon))return;
  const map=document.createElement('div');
  map.className='exit-map';
  map.setAttribute('role','img');
  map.setAttribute('aria-label','Sortie VPN approximative · '+(place.city||place.country));
  const latitude=Math.cos(place.lat*Math.PI/180);
  const height=Math.min(9,90-Math.abs(place.lat));
  const width=height*2/latitude;
  const x=180+place.lon-width/2,y=90-place.lat-height/2;
  map.innerHTML='<svg viewBox="'+[x,y,width,height].join(' ')+'" preserveAspectRatio="none" aria-hidden="true">'+
    '<image href="icons/vpn-map.svg" width="360" height="180" /></svg>';
  const marker=document.createElement('span');
  marker.textContent=place.city||place.country;
  map.append(marker);
  list.append(map);
}

export const related=['location'];
