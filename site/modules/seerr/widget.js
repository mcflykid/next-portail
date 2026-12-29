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

export function detailView({ x, list, line, element, picture }) {
  if(!x.length) line('Aucune demande');
  for(const f of x) {
    const row=element(list,'article');
    row.className='request';
    picture(row,f);
    const info=element(row,'div');
    element(info,'strong',f.title);
    const state={pending:'En attente',processing:'En traitement',partial:'Partiellement disponible',available:'Disponible'}[f.status];
    element(info,'p',f.series?'Série':'Film');
    const badge=element(info,'span',state+(f.percent!=null?' · '+f.percent+' %':''));
    badge.className='request-status '+f.status;
    if(f.stalled)element(info,'p','Aucune progression observée depuis 1 h').className='blocked';
  }
}

export const itemList=true;
export const reuseSheet=()=>true;
