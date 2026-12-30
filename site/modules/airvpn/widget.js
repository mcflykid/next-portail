export const openLabel='Ouvrir AirVPN';
export const readingSource='vpn';
export const secondarySources=['airvpn','location'];
export const showReading=true;
export const allowEmpty=true;

function state(data) {
  if(data.stale?.vpn!=null) return ['Inconnu','#aab9cf','Relevé ancien'];
  if(data.vpn==null) return ['Indisponible','#aab9cf','État indisponible'];
  if(data.vpn==='absent') return ['Absent','#aab9cf','Gluetun absent de l’inventaire'];
  if(data.vpn==='healthy') return ['Actif','#73e8bf','Connexion protégée'];
  if(data.vpn==='starting') return ['Démarrage','#ffcf65','Connexion en cours'];
  if(data.vpn==='stopped') return ['Arrêté','#ff9292','Tunnel arrêté'];
  if(data.vpn==='unhealthy') return ['Erreur','#ff9292','Protection non confirmée'];
  return ['Inconnu','#aab9cf','Santé du tunnel inconnue'];
}
export function iconView({link,data}) {
  const [label]=state(data);
  link.setAttribute('aria-label','AirVPN · Gluetun · '+label);
}

export function detailView({list,x,data,element,line,format,rate}) {
  const account=data.stale?.airvpn!=null ? null : data.airvpn;
  const [label,color,text]=state(data);
  const card=element(list,'article');
  card.className='overview';
  card.style.setProperty('--accent',color);
  const head=element(card,'div');
  element(head,'b','Gluetun');
  element(head,'span',label);
  const main=element(card,'div');
  main.className='tunnel';
  const shield=element(main,'span');
  const ok=x==='healthy' && data.stale?.vpn==null;
  shield.innerHTML='<svg viewBox="0 0 100 100" fill="none" stroke="currentColor"><circle cx="50" cy="50" r="47" opacity=".28"/><circle cx="50" cy="50" r="39" opacity=".5" stroke-dasharray="2 5"/><path d="M50 20 75 30V48Q75 67 50 81Q25 67 25 48V30Z" stroke-width="3" fill="currentColor" fill-opacity=".08"/><path d="'+(ok?'M38 49 47 58 63 41':'M50 36V51M50 60V61')+'" stroke-width="4" stroke-linecap="round"/></svg>';
  const description=element(main,'span');
  element(description,'strong',text);
  if(ok && account?.matched===true && Number.isSafeInteger(account.since) && account.since>=0 && account.since<=data.timestamp) {
    const mins=Math.floor((data.timestamp-account.since)/60);
    element(description,'small','Session depuis '+Math.floor(mins/60)+' h '+mins%60+' min');
  }
  if(ok) {
    const place=data.stale?.location!=null?null:data.location;
    mapLocation(list,place);
    line('Sortie',place?.country?formatLocation(place):'Indisponible');
  }
  if(!account) return void line('Compte AirVPN',data.stale?.airvpn!=null?'Relevé ancien':'Indisponible');
  const matched=ok && account.matched===true;
  const measured=n=>Number.isSafeInteger(n) && n>=0;
  const current=matched && measured(account.download) && measured(account.upload);
  line('Débit actuel',current?'↓ '+rate(account.download)+' · ↑ '+rate(account.upload):'Indisponible');
  if(matched && measured(account.received) && measured(account.sent)) {
    const size=n=>n>=1e9?format(n/1e9)+' Go':format(n/1e6)+' Mo';
    line('Trafic de la session','↓ '+size(account.received)+' · ↑ '+size(account.sent));
  }
  line('Abonnement',!Number.isSafeInteger(account.days)?'Indisponible':
    account.days>0?account.days+' j restants':account.days===0?'Échéance aujourd’hui':'Expiré');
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
