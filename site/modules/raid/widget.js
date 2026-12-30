import {indicators,node,bar,toneAt} from '../../portal/components.js';
export const slot=3;
export const showReading = true;

export function reading({ d, green, orange, red }) {
  const r=d.raid;
  return [raidState[r],100,r==='healthy'?green:r==='offline'?red:orange];
}

export function detailView({ x, data, list }) {
  const disks=data.disks||[];
  const members=disks.filter(d=>d.slot);
  const synced=members.filter(d=>d.state==='sync').length;
  const title={healthy:'Fonctionnel',warning:'À vérifier',busy:'Opération en cours',degraded:'Dégradé',offline:'Hors ligne'};
  const tone={healthy:'good',warning:'warning',busy:'neutral',degraded:'critical',offline:'critical'};
  const stale=!!data.stale?.raid;
  indicators(list,[
    {label:'État du RAID',value:title[x]??'Inconnu',tone:tone[x]??'unknown'},
    {label:members.length?'Disques synchronisés':'Emplacements indisponibles',
      value:members.length?synced:null,total:members.length||null,tone:members.length?'neutral':'unknown'}
  ],{variant:'compact',stale});
  const op=data.operation;
  if(op) {
    const name={check:'Vérification',recover:'Reconstruction',repair:'Réparation',resync:'Resynchronisation',reshape:'Réorganisation'};
    const label=name[op.action]||'Opération en cours';
    const row=node(list,'article','task');
    const head=node(row,'div','keys');
    node(head,'b','',label);
    node(head,'span','',Number.isFinite(op.percent)?op.percent.toLocaleString('fr-FR')+' % terminés':'Progression inconnue');
    bar(row,{label,value:op.percent,stale});
  }
  drives(list,disks.filter(d=>d.state!=='other'),stale);
}

export const related=['disks','operation'];
const raidState = {healthy:'OK',busy:'Vérif.',degraded:'Dégradé',offline:'Erreur',warning:'Alerte'};
function drives(list,disks,stale) {
  let external=0;
  for(const disk of disks) {
    const role={missing:'Absent',fault:'En défaut',pending:'Synchronisation en attente',
      sync:'Synchronisé',spare:'Réserve',other:'Hors RAID'}[disk.state]||'Appartenance inconnue';
    const smart=disk.ok===true?'SMART OK':disk.ok===false?'Erreur SMART':'SMART indisponible';
    const name=disk.slot?'Emplacement '+disk.slot:'Disque '+(++external);
    const label=[name,disk.model,disk.device].filter(Boolean).join(' · ');
    const row=node(list,'article','drive');
    const info=node(row,'div','drive-info');
    const heading=node(info,'strong','',label);
    if(!stale && (disk.ok===false || ['missing','fault'].includes(disk.state))) heading.dataset.tone='critical';
    const size=disk.size?disk.size.toLocaleString('fr-FR')+' Gio':'';
    node(info,'span','note',[disk.label,size,role,disk.state==='missing'?'':smart].filter(Boolean).join(' · '));
    if(Number.isFinite(disk.temp)) {
      const meter=node(row,'div','thermometer',disk.temp.toLocaleString('fr-FR')+' °C');
      const warm=disk.model==='NVMe'?65:45;
      const thresholds=[warm,warm+10];
      meter.dataset.tone=toneAt(disk.temp,thresholds,stale);
      bar(meter,{value:disk.temp,label:'Température · '+label,max:warm+20,unit:'°C',thresholds,stale});
    }
  }
}
