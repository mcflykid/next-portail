export const slot=4;
export const showReading = true;

export function detailView({ x, data, line, highlight, compare }) {
  const size=n=>n.toLocaleString('fr-FR',{maximumFractionDigits:1})+' Gio';
  for(const [,v,source,metric] of storageVolumes(x)) {
    if(!v){line(source,'Mesure indisponible');continue}
    const row=highlight(source+' · '+v.percent.toLocaleString('fr-FR')+' %',
      size(v.used)+' utilisés sur '+size(v.total),v.percent);
    // Du turquoise au vert, puis orange à 85 % et rouge dès 95 %.
    const hue=v.percent<=50?165-.9*v.percent:Math.max(0,(95-v.percent)*120/45);
    row.style.setProperty('--usage',data.stale?.storage?'#bac5d2':'hsl('+hue+' 92% 68%)');
    row.style.setProperty('--hi',data.stale?.storage?'#bac5d2':v.percent>=80?'#ff8989':v.percent>=50?'#ffd084':'#74e3c2');
    row.append(Object.assign(document.createElement('div'),{textContent:size(v.free)+' disponibles'}));
    compare(row,{metric,label:'Écarts d’espace libre',value:v.free,unit:'Gio'});
  }
}

export function storageVolumes(s) {
  // Les trois capacités locales sont arrondies séparément au centième de Gio.
  const volume=v=>v && [v.total,v.used,v.free,v.percent].every(Number.isFinite) &&
    v.total>0 && v.used>=0 && v.free>=0 && v.used<=v.total && v.free<=v.total &&
    v.used+v.free<=v.total+.02 && v.percent>=0 && v.percent<=100 ? v : null;
  const local=s?.shared===true ?
    [['Local',volume(s.root),'Conteneur et portail · volume commun','local_free']] :
    [['Conteneur',volume(s?.root),'Racine du conteneur','local_free'],
     ['Portail',volume(s?.home),'Données du portail','portal_free']];
  return [...local,['Hôte',volume(s?.data),'Volume de l’hôte suivi par Beszel','host_free']];
}
let volumeIndex=0,volumeTimer;
export function dialView({button, d, panel, usageColor}) {
  const storage=d.storage;
  clearInterval(volumeTimer);
  const volumes=storageVolumes(storage);
  volumeIndex%=volumes.length;
  function show() {
    const [label,v,source]=volumes[volumeIndex];
    const value=v?Math.round(v.percent)+'%':'—';
    button.querySelector('.caption').textContent=label;
    button.querySelector('b').textContent=value;
    button.style.setProperty('--part',(v?.percent??0)+'%');
    button.style.setProperty('--hi',!v?'#97a5b4':usageColor(v.percent));
    button.setAttribute('aria-label','Stockage, '+source+', '+(v?value:'indisponible')+(button.title?', '+button.title:''));
  }
  show();
  if(storage&&!document.hidden)volumeTimer=setInterval(()=>{
    if(document.hidden||panel.open||button.matches(':focus-visible'))return;
    volumeIndex=(volumeIndex+1)%volumes.length;
    show();
  },5000);
}
export function suspend() { clearInterval(volumeTimer) }
export const allowEmpty=true;
