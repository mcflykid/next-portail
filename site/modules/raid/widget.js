import {indicators,node,bar,toneAt} from '../../portal/components.js';
import {privateSnapshot} from '../../portal/synthese.js';
import {beforeExpiry,current} from '../../portal/complications.js';
export const slot=3;
export const allowEmpty=true;
export const showReading = true;

export function detailView(options) {
  const {data,list,now,source}=options;
  const native=source?.monitoring===true;
  const live=!native || current(data,'raid',now);
  const array=live && beforeExpiry(data.raidUntil,now);
  const x=array?options.x:null;
  const privateData=native?privateSnapshot(options):null;
  const disks=native?(Array.isArray(privateData?.disks)?privateData.disks:[]):data.disks||[];
  const smart=live && beforeExpiry(data.raidSmartUntil,now)?data.raidSmart:null;
  const members=disks.filter(d=>d.slot);
  const synced=members.filter(d=>d.state==='sync').length;
  const title={healthy:'Fonctionnel',warning:'À vérifier',busy:'Opération en cours',degraded:'Dégradé',offline:'Hors ligne'};
  const tone={healthy:'good',warning:'warning',busy:'neutral',degraded:'critical',offline:'critical'};
  const stale=!!data.stale?.raid;
  indicators(list,[
    {label:'État du RAID',value:title[x]??'Inconnu',tone:tone[x]??'unknown'},
    native || Object.hasOwn(data,'raidSmart') ?
    {label:'SMART des disques',value:smart===false?'Échec':smart===true?'Réussi':'Inconnu',
      tone:smart===false?'critical':smart===true?'good':'unknown'} :
    {label:members.length?'Disques synchronisés':'Emplacements indisponibles',
      value:members.length?synced:null,total:members.length||null,tone:members.length?'neutral':'unknown'}
  ],{variant:'compact',stale});
  const op=array?data.operation:null;
  if(op) {
    const name={check:'Vérification',recover:'Reconstruction',repair:'Réparation',resync:'Resynchronisation',reshape:'Réorganisation'};
    const label=name[op.action]||'Opération en cours';
    const row=node(list,'article','task');
    const head=node(row,'div','keys');
    node(head,'b','',label);
    node(head,'span','',Number.isFinite(op.percent)?op.percent.toLocaleString('fr-FR')+' % terminés':'Progression inconnue');
    bar(row,{label,value:op.percent,stale});
  }
  if(native && !disks.length)node(list,'p','note',privateData?'Aucun relevé disque disponible.':
    'Détails privés indisponibles. Vérifiez votre connexion dans Réglages.');
  const md=!native || (array && beforeExpiry(privateData?.raidUntil,now));
  drives(list,disks.filter(d=>d.state!=='other'),stale,md);
}

export const related=['disks','operation','raidSmart','raidUntil','raidSmartUntil'];
function drives(list,disks,stale,md) {
  let external=0;
  for(const reading of disks) {
    const disk=md?reading:{...reading,state:'unknown',display:null,size:reading.smartAt?reading.size:null};
    const role={missing:'Absent',fault:'En défaut',pending:'Synchronisation en attente',
      sync:'Synchronisé',spare:'Réserve'}[disk.state]||'Appartenance inconnue';
    const smart=disk.ok===true?'SMART OK':disk.ok===false?'Erreur SMART':
      ({standby:'En veille',stale:'SMART périmé',denied:'Accès SMART refusé',timeout:'Délai SMART dépassé',
        unsupported:'SMART non pris en charge'})[disk.smart]??'SMART indisponible';
    const name=disk.slot?'Emplacement '+disk.slot:'Disque '+(++external);
    const label=disk.display || [name,disk.model,disk.device].filter(Boolean).join(' · ');
    const row=node(list,'article','drive');
    const info=node(row,'div');
    const heading=node(info,'strong','',label);
    if(!stale && (disk.ok===false || ['missing','fault'].includes(disk.state))) heading.dataset.tone='critical';
    const size=disk.size?disk.size.toLocaleString('fr-FR')+' Gio':'';
    node(info,'span','note',[disk.label,size,role,disk.state==='missing'?'':smart].filter(Boolean).join(' · '));
    if(Number.isFinite(disk.temp)) {
      const meter=node(row,'div','thermometer',disk.temp.toLocaleString('fr-FR')+' °C');
      const nvme=disk.power?.kind ? disk.power.kind==='nvme' : disk.model==='NVMe';
      const warm=nvme?65:45;
      const thresholds=[warm,warm+10];
      meter.dataset.tone=toneAt(disk.temp,thresholds,stale);
      bar(meter,{value:disk.temp,label:'Température · '+label,max:warm+20,unit:'°C',thresholds,stale});
    }
  }
}
