import {posterList} from '../../portal/components.js';
export const showReading = true;
export const detailKey = 'requests';

export const openLabel = 'Ouvrir Seerr';

export function iconView({link,data}) {
  const stale=data.stale?.requests!=null;
  const count=stale ? 0 : data.requests?.count ?? 0;
  const face=link.querySelector('.face');
  let number=face.querySelector('b');
  if(count>0) {
    if(!number) {
      number=document.createElement('b');
      face.append(number);
    }
    number.textContent=count;
    link.setAttribute('aria-label','Seerr · '+count+(count===1?' demande':' demandes')+' en attente');
  } else {
    number?.remove();
    link.setAttribute('aria-label',stale?'Seerr · Relevé ancien':'Seerr · Dernières demandes');
  }
}

export function detailView({ x, list, line, picture }) {
  if(!x.length) return line('Aucune demande');
  const states={pending:'En attente',processing:'En traitement',partial:'Partiellement disponible',available:'Disponible'};
  posterList(list,x.map(f=>({
    title:f.title,subtitle:f.series?'Série':'Film',image:f,status:f.status,
    label:states[f.status]??'État inconnu',percent:f.percent,
    warning:f.stalled?'Aucune progression observée depuis 1 h':null
  })),picture);
}

export const itemList=true;
export const reuseSheet=()=>true;
