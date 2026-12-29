export const slot=3;
export const showReading = true;

export function reading({ d, green, orange, red }) {
  const r=d.raid;
  return [raidState[r],100,r==='healthy'?green:r==='offline'?red:orange];
}

export function detailView({ x, data, highlight, line }) {
  const disks=data.disks||[];
  const members=disks.filter(d=>d.slot);
  const synced=members.filter(d=>d.state==='sync').length;
  const title={healthy:'RAID fonctionnel',warning:'Vérification nécessaire',busy:'Opération en cours',degraded:'RAID dégradé',offline:'RAID hors ligne'}[x];
  highlight(title,members.length?synced+' sur '+members.length+' synchronisés':'Emplacements indisponibles');
  const op=data.operation;
  if(op) {
    const name={check:'Vérification',recover:'Reconstruction',repair:'Réparation',resync:'Resynchronisation',reshape:'Réorganisation'};
    highlight(name[op.action]||'Opération en cours',op.percent.toLocaleString('fr-FR')+' % terminés',op.percent);
  }
  drives(line,disks.filter(d=>d.state!=='other'));
}

export const related=['disks','operation'];
const raidState = {healthy:'OK',busy:'Vérif.',degraded:'Dégradé',offline:'Erreur',warning:'Alerte'};
function drives(line,disks) {
  let external=0;
  for(const disk of disks) {
    const role={missing:'Absent',fault:'En défaut',pending:'Synchronisation en attente',
      sync:'Synchronisé',spare:'Réserve',other:'Hors RAID'}[disk.state]||'Appartenance inconnue';
    const smart=disk.ok===true?'SMART OK':disk.ok===false?'Erreur SMART':'SMART indisponible';
    const name=disk.slot?'Emplacement '+disk.slot:'Disque '+(++external)+' · '+(disk.model||'Autre');
    const row=line([name,disk.device].filter(Boolean).join(' · '));
    const model=[disk.label,disk.size?disk.size.toLocaleString('fr-FR')+' Gio':''].filter(Boolean).join(' · ');
    for(const text of [model,disk.state==='missing'?role:role+' · '+smart]) {
      if(text)row.append(Object.assign(document.createElement('div'),{textContent:text}));
    }
    row.className='drive '+(disk.ok===false||['missing','fault'].includes(disk.state)?'fault':
      disk.state==='sync'&&disk.ok?'good':disk.state==='other'&&disk.ok?'neutral':'');
    if(disk.temp!=null) {
      const temp=document.createElement('span');
      temp.textContent=disk.temp+' °C';
      const warm=disk.model==='NVMe'?65:45;
      // Nuancer les températures usuelles sans modifier les seuils SMART.
      const delta=disk.temp-warm;
      const hue=Math.max(0,Math.min(205,delta<-4?56-17*(delta+4):40-4*delta));
      temp.style.setProperty('--heat','hsl('+hue+' 92% 68%)');
      temp.style.setProperty('--temperature',Math.max(0,Math.min(100,disk.temp*100/(warm+20)))+'%');
      row.append(temp);
    }
  }
}
