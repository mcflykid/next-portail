// Séries hôte à l’unité et lots de conteneurs bornés. Aucun stockage navigateur.
const byId=id=>document.getElementById(id);
const date=new Intl.DateTimeFormat('fr-FR',{year:'numeric',month:'2-digit',day:'2-digit',hour:'2-digit',minute:'2-digit',second:'2-digit'});
const number=new Intl.NumberFormat('fr-FR',{maximumFractionDigits:2});
const compact=new Intl.NumberFormat('fr-FR',{notation:'compact',maximumFractionDigits:2});
const exact=new Intl.NumberFormat('fr-FR',{maximumSignificantDigits:15});
const stamp=t=>date.format(t*1000);

export function format(value,unit,precise=false) {
  if(!Number.isFinite(value))return 'Indisponible';
  if(!precise&&unit==='Gio'&&value>=1024){value/=1024;unit='Tio';}
  if(!precise && (unit==='o'||unit==='o/s')){
    let i=0;
    while(value>=1024 && i<4){i++;value/=1024;}
    unit=['o','Kio','Mio','Gio','Tio'][i]+(unit==='o/s'?'/s':'');
  }
  if(!precise&&unit==='inodes')return compact.format(value);
  const n=precise ? exact.format(value) : value>0 && value<.01 ? '< 0,01' : number.format(value);
  return n+(unit?' '+unit:'');
}

// Deux mots de 30 bits couvrent les 60 minutes sans arrondi JS.
// Une ancienne réponse ne prouve que les heures pleines et les points bruts.
const minutes=new WeakMap();
function bits(n){
  let count=0;
  for(;n;n&=n-1)count++;
  return count;
}
function containsMinutes(word,begin,end){
  // La première et la dernière heure peuvent être tronquées par la période.
  const range=2**Math.max(0,Math.min(30,end))-2**Math.max(0,Math.min(30,begin));
  return (word&range)===word;
}
function aligned(a,b){
  if(!a||!b||a[0]!==b[0]||a[1]!==b[1]||a[5]!==b[5])return false;
  if(!a[1]||a[5]===60)return true;
  const u=minutes.get(a),v=minutes.get(b);
  return !!u&&!!v&&u[1]===v[1]&&u[2]===v[2];
}
// [début UTC, largeur de l’agrégat, moyenne, minimum, maximum, nombre].
export function seriesData({from,to,points,coverage=[]},thermal=false) {
  if(!Number.isSafeInteger(from)||!Number.isSafeInteger(to)||from<0||to<=from||to-from>60*86400||
    !Array.isArray(points)||points.length>4096)throw Error();
  let end=from;
  for(const row of points) {
    if(!Array.isArray(row)||row.length!==6)throw Error();
    const [at,width,value,min,max,n]=row;
    if(!Number.isInteger(at)||at<end||at>=to||!Number.isInteger(width)||width<0||width>3600||at+width>to||
      ![value,min,max].every(x=>Number.isFinite(x)&&(thermal?x>=-40&&x<=150:x>=0))||min>max||
      value<min-1e-12*Math.max(1,Math.abs(min))||value>max+1e-12*Math.max(1,Math.abs(max))||!Number.isInteger(n)||n<1||n>60||
      (width===0?n!==1||value!==min||value!==max:n>Math.ceil(width/60)))throw Error();
    end=at+Math.max(width,1);
  }
  if(!Array.isArray(coverage)||coverage.length>points.length)throw Error();
  let last=-1;
  for(const entry of coverage){
    if(!Array.isArray(entry)||entry.length!==3)throw Error();
    const [i,low,high]=entry;
    if(!Number.isInteger(i)||i<=last||i>=points.length||
      !Number.isInteger(low)||low<0||low>=2**30||!Number.isInteger(high)||high<0||high>=2**30)throw Error();
    const [at,width,,,,n]=points[i],start=at%3600;
    const begin=Math.floor(start/60),end=Math.ceil((start+width)/60);
    if(!width||start+width>3600||n===60||bits(low)+bits(high)!==n||
       !containsMinutes(low,begin,end)||!containsMinutes(high,begin-30,end-30))throw Error();
    minutes.set(points[i],entry);
    last=i;
  }
  return {from,to,points};
}

// Ne relier ni deux mesures trop éloignées, ni une heure de couverture partielle.
// La position horizontale est temporelle, y compris au changement de résolution.
export function segments(points,restarts=false){
  const groups=[];
  let previous;
  for(const row of points){
    const [at,width,,,,count]=row;
    const adjacent=previous && (width===0 ?
      previous[1]===0 && at-previous[0]<=90 :
      width===3600 && previous[1]===3600 && count===60 && previous[5]===60 && at-previous[0]===3600);
    if(!adjacent || (restarts && row[3]<previous[4]))groups.push([]);
    groups.at(-1).push(row);
    previous=row;
  }
  return groups;
}

function el(tag,parent,text){
  const node=document.createElement(tag);
  if(text!==undefined)node.textContent=text;
  parent.append(node);
  return node;
}

const reasons={standby:'En veille',missing:'Absent',unavailable:'Inaccessible',timeout:'Délai dépassé',denied:'Accès refusé',unsupported:'Non pris en charge',stale:'Périmé',unknown:'Inconnu'};
const issue=key=>Object.hasOwn(reasons,key)?reasons[key]:'Indisponible';
// Disposition et palette adaptées de Beszel v0.22.0, voir THIRD_PARTY.md.
const blue='hsl(220 70% 50%)',green='hsl(160 60% 45%)',orange='hsl(30 80% 55%)',
  purple='hsl(280 65% 60%)',pink='hsl(340 75% 55%)';
const state={healthy:'Fonctionnel',degraded:'Dégradé',offline:'Hors ligne',warning:'À vérifier',busy:'Opération en cours'};
const curve=(key,label,color=blue,opacity=.4)=>({key,label,color,opacity});
const graph=(section,title,caption,unit,lines,extra={})=>({section,id:lines[0]?.key,title,caption,unit,lines,...extra});
const hue=(i,count,offset=0)=>'hsl('+(offset+360*i/count)+' 60% 55%)';

function activity(name,section,prefix='',id){
  const c=(k,label,color,opacity)=>curve(prefix+k,label,color,opacity);
  const card=(title,desc,unit,lines,extra)=>graph(section,title,desc,unit,lines,extra);
  const pair=(part,opacity)=>[c('read'+part,'Lecture',blue,opacity),c('write'+part,'Écriture',orange,opacity)];
  const io=card('E/S '+name,'Débit de '+name,'o/s',pair('',.3),{total:true});
  return {...io,id:id||io.id,detail:[
    {...io,stack:true},
    card('Utilisation E/S','Pourcentage du temps pendant lequel le disque est occupé par des E/S','%',[c('busy','Utilisation')]),
    card('Temps E/S','Temps total passé en lecture/écriture (peut dépasser 100 %)','%',pair('_time'),{stack:true,total:true}),
    card('Profondeur de file d’attente','Nombre moyen d’opérations d’E/S en attente d’être traitées','',[c('queue','File')]),
    card('Attente E/S','Temps moyen de file d’attente jusqu’à l’achèvement par opération','ms',pair('_wait',.3)),
    card('Total lu','Données lues depuis le démarrage','o',[c('read_bytes','Lecture')]),
    card('Total écrit','Données écrites depuis le démarrage','o',[c('write_bytes','Écriture',orange)])
  ]};
}

function cpuGraphs(data){
  const {values:v,host}=data;
  const coreIds=Array.from({length:32},(_,i)=>i).filter(i=>Object.hasOwn(v,'core'+i));
  const cores=coreIds.map((n,i)=>curve('core'+n,'CPU '+n,hue(i,coreIds.length,226),.1));
  const states=[curve('system','System',orange,.35),curve('user','User',blue,.35),curve('iowait','IOWait',purple,.35),
    curve('steal','Steal',pink,.35),curve('idle','Idle',green,.35),curve('irq','IRQ','hsl(195 70% 50%)',.35),
    curve('softirq','SoftIRQ','hsl(50 80% 52%)',.35),curve('nice','Nice','hsl(300 60% 55%)',.35)];
  const detail=[graph('cpu','Répartition du temps CPU','Pourcentage du temps passé dans chaque état','%',states,
    {stack:true,limit:100})];
  if(cores.length){
    detail.push(graph('cpu','Cœurs CPU','Utilisation moyenne par cœur','%',cores));
    for(const c of cores)detail.push(graph('cpu',c.label,'Utilisation moyenne par cœur','%',[{...c,label:'Utilisation',opacity:.35}]));
  }
  const age=host?.uptime?.Ok;
  const boot=Number.isSafeInteger(age)?'Dernier démarrage estimé le '+stamp(host.at-age):'Depuis le démarrage · '+issue(host?.uptime?.Err||host?.state);
  const channels=host?.sensors?.Ok||[];
  const name=ch=>ch.kind==='package'?'Processeur':(ch.kind==='fan'?'Ventilateur ':'Capteur ')+ch.chip+' · '+ch.channel;
  const descriptions=channels.map(ch=>name(ch)+' · '+(Number.isInteger(ch.value?.Ok)?
    format(ch.value.Ok/(ch.kind==='fan'?1:1000),ch.kind==='fan'?'tr/min':'°C',true):issue(ch.value?.Err)));
  const temps=[curve('temperature','Processeur')];
  for(const s of channels)if(s.kind==='temperature')temps.push(curve('sensor'+s.chip+'_'+s.channel,name(s)));
  for(const [i,t] of temps.entries())t.color=hue(i,temps.length);
  return [
    graph('cpu','Utilisation du CPU','Utilisation moyenne du CPU à l’échelle du système','%',[curve('busy','Utilisation du CPU')],{detail,info:boot,anchor:'cpu'}),
    graph('cpu','Charge moyenne','Charges moyennes du système dans le temps','',[
      curve('load1','1 min','hsl(271 81% 60%)'),curve('load5','5 min','hsl(217 91% 60%)'),curve('load15','15 min','hsl(25 95% 53%)')],{line:true}),
    graph('cpu','Température','Températures des capteurs du système','°C',temps,
      {line:true,filter:'sensor',info:host?.at?'Relevé du '+stamp(host.at)+'\n'+descriptions.join('\n'):issue(host?.state)})
  ];
}

function networkGraphs({host}){
  const link={up:'Active',down:'Inactive',dormant:'En attente',lowerlayerdown:'Liaison sous-jacente inactive'};
  const info=host?'Interface physique · '+(link[host.link?.Ok]||issue(host.link?.Err||host.state)):'';
  const channel=(key,title,caption,unit)=>graph('network',title,caption,unit,[curve(key,'Interface physique')]);
  const bandwidth=graph('network','Bande passante','Trafic réseau de l’interface physique','o/s',
    [curve('rx','Reçu',green,.2),curve('tx','Envoyé',pink,.2)],{
      anchor:'network',info,total:true,detail:[
        channel('rx','Télécharger','Trafic réseau de l’interface physique','o/s'),
        channel('tx','Téléverser','Trafic réseau de l’interface physique','o/s'),
        channel('rx_bytes','Téléchargement cumulatif','Données totales reçues pour chaque interface','o'),
        channel('tx_bytes','Téléversement cumulatif','Données totales envoyées pour chaque interface','o')
      ]});
  const errors=[curve('rx_errors','Erreurs de réception',green),curve('tx_errors','Erreurs d’émission',pink),
    curve('rx_dropped','Rejets de réception',blue),curve('tx_dropped','Rejets d’émission',orange)].map(c=>({...c,opacity:.2}));
  return [bandwidth,
    graph('network','Erreurs et rejets réseau','Paquets en erreur ou rejetés depuis le point précédent','',errors,
      {detail:errors.map(c=>channel(c.key,c.label,'Nombre par interface depuis le point précédent',''))}),
    graph('network','Connexions TCP','Sockets TCP de l’hôte par état. Les connexions à l’intérieur des conteneurs ne sont pas incluses.','',[
      curve('tcp_established','Établies','hsl(217 91% 60%)'),curve('tcp_time_wait','Time wait','hsl(25 95% 53%)')],
      {id:'tcp',line:true,note:'Mesures TCP de l’hôte indisponibles.'})
  ];
}

function storageGraphs(data,raid){
  const first=[],extra=[],roles=data.volumes||{root:'Racine',home:'Volume du portail'};
  for(const role of ['root','home','data']){
    const name=roles[role];
    if(!name||(!data.volumes&&role==='home'&&!Object.hasOwn(data.values,'home')))continue;
    const at=role===data.volume_raid&&raid;
    const target=role==='root'?first:extra;
    const problem=data.issues?.[role]?issue(data.issues[role]):'';
    const used=curve(role+'_used','Utilisé',purple),inodes=curve(role+'_inodes','Utilisation des inodes',pink);
    target.push(graph('storage',name+' Utilisation','Utilisation du disque de '+name,'Gio',[used],{
      problem,limit:data.values[role+'_total'],anchor:at?'raid':'storage'}),
      graph('storage',name+' Inodes','Utilisation des inodes de '+name,'inodes',[inodes],{
        problem,limit:data.values[role+'_inodes_total']}));
    if(at)target.push(activity(name,'raid','',role+'_read'));
    else if(data.volumes)target.push(activity(name,'storage',role+'_'));
  }
  if(!data.volumes)first.push(activity('du portail','storage'));
  if(raid&&!data.volume_raid)extra.push({...activity('RAID','raid'),anchor:'raid'});
  return [first,extra];
}

// Un inventaire Docker ne mesure ni les octets ni le CPU. Aucune requête
// individuelle vers le moteur et aucune répartition d'un total par conteneur.
// Une seule ligne par groupe réseau attesté. Les autres membres ne
// reçoivent jamais la valeur du groupe, même si on les filtre par nom.
function dockerSnapshot({at,now,expires,cohort,values,containers}){
  if(typeof cohort!=='string'||!/^[a-f0-9]{32}$/.test(cohort)||
    ![at,now,expires].every(Number.isSafeInteger)||at<=0||at>now||now>=expires||expires-at>31||
    !Array.isArray(containers)||containers.length>128||containers.length!==values?.total)return;
  const names=new Set(),counts=new Uint8Array(containers.length);
  for(const item of containers){
    if(item.name){
      if(names.has(item.name))return;
      names.add(item.name);
    }
    const {group,members,sharedNetwork,network}=item;
    if(group===undefined&&members===undefined&&sharedNetwork===undefined)continue;
    const owner=containers[group];
    if(!Number.isInteger(group)||owner?.group!==group||!Number.isInteger(members)||members<2||
      owner.members!==members||network!=null||!item.name||
      (item===owner?!Number.isFinite(sharedNetwork)||sharedNetwork<0:sharedNetwork!==undefined))return;
    counts[group]++;
  }
  if(counts.some((n,i)=>n&&n!==containers[i].members))return;
  return {at,cohort,count:containers.length};
}

function dockerLines(items,metric,sets){
  // Beszel classe chaque métrique par cumul sur la période, avant le filtre.
  const usage=[];
  for(const [index,item] of items.entries()){
    if(!item.name)continue;
    let series=sets?.[index];
    if(!sets&&item.series?.[metric])try{series=seriesData(item.series[metric]);}catch{continue;}
    if(!series?.points.length)continue;
    const members=metric==='network'?item.members||1:1;
    if(members>1&&(item.group!==index||!Number.isFinite(item.sharedNetwork)))continue;
    const sum=series.points.reduce((total,row)=>total+row[2],0);
    usage.push({item,series,sum,members});
  }
  usage.sort((a,b)=>b.sum-a.sum);
  return usage.map(({item:{name,stack},series,members},i)=>({
    ...curve(metric,members>1?name+' · réseau partagé ('+members+')':name,hue(i,usage.length)),
    stack,series,name,members
  }));
}

function dockerGraph(data,metric,title,caption,unit){
  if(!data)return;
  const items=data.containers||[],snapshot=data.snapshot;
  const lines=data.cohort===undefined?dockerLines(items,metric):[];
  return graph('docker',title,caption,unit,lines,{id:'docker_'+metric,items,metric,snapshot,
    filter:'docker',stack:true,total:true,note:'Statistiques par conteneur indisponibles.'});
}

export function charts({cpu,ram,storage,network,docker,raid}){
  const [busy,load,temperature]=cpuGraphs(cpu);
  const [bandwidth,errors,tcp]=networkGraphs(network);
  const [system,extra]=storageGraphs(storage,raid);
  const memory=graph('ram','Utilisation de la mémoire','Utilisation précise au moment enregistré','o',[
    curve('used','Utilisé',green),curve('cache','Cache / Tampons','hsl(160 60% 45% / .5)')],
    {limit:ram.values.total,anchor:'ram',memory:true});
  const swap=graph('ram','Utilisation du swap','Espace de swap utilisé par le système','o',[curve('swap','Utilisé',green)],
    {limit:ram.values.swap_total,detail:[graph('ram','E/S du swap','Débit des entrées et sorties de pages en mémoire physique','o/s',
      [curve('swap_in','Entrées',green),curve('swap_out','Sorties',orange)],{total:true,stack:true})]});
  return [
    busy,dockerGraph(docker,'cpu','Utilisation du CPU Docker','Utilisation moyenne du CPU des conteneurs','%'),
    memory,dockerGraph(docker,'memory','Utilisation de la mémoire Docker','Utilisation de la mémoire des conteneurs','o'),
    load,temperature,...system,bandwidth,
    dockerGraph(docker,'network','Entrée/Sortie réseau Docker','Trafic réseau des conteneurs','o/s'),
    dockerGraph(docker,'disk','E/S disque Docker','Activité disque des conteneurs','o/s'),
    errors,tcp,swap,...extra
  ].filter(Boolean);
}

function svg(parent,tag,attrs,text){
  const node=document.createElementNS('http://www.w3.org/2000/svg',tag);
  for(const [k,v] of Object.entries(attrs))node.setAttribute(k,v);
  if(text!==undefined)node.textContent=text;
  parent.append(node);
  return node;
}

const second=new Intl.DateTimeFormat('fr-FR',{hour:'2-digit',minute:'2-digit',second:'2-digit'});
const clock=new Intl.DateTimeFormat('fr-FR',{hour:'2-digit',minute:'2-digit'});
const day=new Intl.DateTimeFormat('fr-FR',{day:'numeric',month:'short'});
const zone=Intl.DateTimeFormat().resolvedOptions().timeZone;
const offsetLabel=new Intl.DateTimeFormat('fr-FR',{timeZoneName:'shortOffset'});

// Marquer les heures et jours civils. Une fin exclusive ne répète pas
// l’heure de départ sur 24 h. Un jour local peut durer 23 ou 25 h.
function timeMarks(from,to,width){
  const span=to-from,dates=span>86400,seconds=span<=90;
  const budget=Math.max(2,Math.floor(width/(dates?82:seconds?96:55)));
  const marks=[];
  if(dates){
    const stride=Math.ceil(span/(86400*budget));
    const at=new Date(from*1000);
    at.setHours(0,0,0,0);
    if(at.getTime()<from*1000)at.setDate(at.getDate()+1);
    for(;at.getTime()<to*1000;at.setDate(at.getDate()+stride))
      marks.push([at.getTime()/1000,day.format(at)]);
  }else{
    const step=[15,30,300,600,900,1200,1800,3600,7200,10800,14400,21600,43200]
      .find(s=>s*budget>=span&&s>=(seconds?15:300));
    const formatter=seconds?second:clock;
    const offset=new Date(from*1000).getTimezoneOffset()*60;
    const first=Math.ceil((from-offset)/step)*step+offset;
    for(let t=first;t<to;t+=step){
      const label=formatter.format(t*1000);
      if(label!==marks.at(-1)?.[1])marks.push([t,label]);
    }
  }
  return marks;
}

function describe([at,width,mean,min,max,count,composite],unit){
  if(composite&&width)return 'moy. '+format(mean,unit,true)+' · '+count+' relevés';
  return (width?'moy. ':'')+format(mean,unit,true)+(width?' · min. '+format(min,unit,true)+
    ' · max. '+format(max,unit,true)+' · '+count+' relevé'+(count>1?'s':''):'');
}

// Une pile exige des relevés simultanés de même résolution. Un capteur
// manquant ne peut pas être remplacé par zéro pour compléter une aire.
export function stacked(collection,reverse=false){
  if(!collection.length)return [];
  if(reverse)return stacked([...collection].reverse()).reverse();
  const result=collection.map(()=>[]);
  for(const [at] of collection[0]){
    const rows=collection.map(c=>c.get(at));
    if(!rows[0]||!rows.every((row,i)=>!i||aligned(rows[0],row)))continue;
    let base=0;
    rows.forEach(([t,w,value,,,n],i)=>{
      const top=base+value;
      result[i].push([t,w,top,base,top,n]);
      base=top;
    });
  }
  return result;
}

// Les minutes partielles sont des lacunes, y compris dans les cumuls.
// Les tampons ne sont pas inclus dans le compteur Cached de Linux.
function memoryAreas(used,cache,buffers,total){
  const indexed=new Map(buffers.points.map(p=>[p[0],p]));
  const combined=[];
  for(const p of cache.points){
    const b=indexed.get(p[0]);
    if(!aligned(p,b))continue;
    const value=p[2]+b[2];
    // Les extrêmes des deux séries ne sont pas nécessairement simultanés.
    const combinedPoint=[p[0],p[1],value,value,value,p[5],true];
    if(minutes.has(p))minutes.set(combinedPoint,minutes.get(p));
    combined.push(combinedPoint);
  }
  const series=[used,{...cache,points:combined}];
  if(!used||!Number.isFinite(total))return {series,stacked:false};
  const u=new Map(used.points.map(p=>[p[0],p]));
  const stacked=combined.every(p=>{
    const v=u.get(p[0]);
    return aligned(p,v)&&p[2]+v[2]<=total;
  });
  return {series,stacked};
}

// Cubiques monotones entre échantillons adjacents. La tangente s’annule à
// un changement de pente. Chaque segment démarre après un trou ou un reset.
function trace(points,X,Y,abscissa,base=false){
  const n=points.length,column=base?3:2;
  const xy=abscissa?(x,y)=>abscissa(x)+','+y.toFixed(2):(x,y)=>x.toFixed(2)+','+y.toFixed(2);
  // Les fragments isolés sont déjà tracés comme des points. Parcourir le
  // bord inférieur en sens inverse, sans copier ni retourner les mesures.
  const first=points[base?n-1:0],second=points[base?n-2:1];
  let x=X(first),y=Y(first[column]),u=X(second),v=Y(second[column]);
  let d=xy(x,y);
  if(n===2)return d+'L'+xy(u,v);
  let slope=(v-y)/(u-x),previous=slope;
  for(let i=1;i<n;i++){
    const w=(u-x)/3;
    let tangent=slope,nextX,nextY;
    if(i+1<n){
      const next=points[base?n-i-2:i+1];
      nextX=X(next);
      nextY=Y(next[column]);
      const b=(nextY-v)/(nextX-u);
      tangent=slope*b<=0?0:Math.sign(slope)*Math.min(Math.abs(slope+b)/2,2*Math.abs(slope),2*Math.abs(b));
      slope=b;
    }
    if(abscissa&&y===v){
      const flat=','+y.toFixed(2);
      d+='C'+abscissa(x+w)+flat+' '+abscissa(u-w)+flat+' '+abscissa(u)+flat;
    }else d+='C'+xy(x+w,y+w*previous)+' '+xy(u-w,v-w*tangent)+' '+xy(u,v);
    previous=tangent;
    x=u;y=v;u=nextX;v=nextY;
  }
  return d;
}

function scale(min,max,limit,unit){
  if(Number.isFinite(limit)&&limit>0&&limit>=max)return [0,limit];
  const low=unit==='°C'?min:Math.min(0,min);
  const step=Math.max((max-low)/4,unit==='°C'||unit==='inodes'?1:0)||.25;
  const base=10**Math.floor(Math.log10(step));
  const size=base*([1,1.25,1.5,2,2.5,3,4,5,6,7.5,8,10].find(n=>base*n>=step)||10);
  const start=Math.floor(low/size)*size;
  return [start,Math.max(start+4*size,Math.ceil(max/size)*size)];
}

function badge(target,label,color){
  const item=el('span',target,label);
  item.className='key';
  item.style.setProperty('--color',color);
  return item;
}

function drawLegend(legend,lines,width){
  legend.replaceChildren();
  const limit=width<900?5:10;
  for(const {color,label} of lines.slice(0,limit))badge(legend,label,color);
  if(lines.length<=limit)return;
  const more=el('button',legend,'+'+(lines.length-limit));
  more.type='button';
  more.setAttribute('aria-label',lines.slice(limit).map(c=>c.label).join(', '));
  const list=el('span',legend);
  list.className='overflow';
  for(const {color,label} of lines.slice(limit))badge(list,label,color);
  more.onclick=()=>more.focus();
}

function renderPlot(plot,spec,series,position,legend){
  const {unit,lines}=spec;
  const from=Math.min(...series.map(s=>s.from)),to=Math.max(...series.map(s=>s.to));
  const shift=new Date(from*1000).getTimezoneOffset()!==new Date(to*1000).getTimezoneOffset();
  // Le tracé, son guide et la sélection partagent le centre de l’intervalle.
  // Le libellé conserve le début réel de l’agrégat fourni par le serveur.
  const center=p=>p[0]+p[1]/2;
  const map=series.map(({points})=>{
    const values=new Map();
    for(const p of points)values.set(center(p),p);
    return values;
  });
  const docker=spec.filter==='docker';
  const groups=spec.stack?stacked(map,docker):series.map(s=>s.points);
  if(spec.memory&&spec.layer){
    // L'aire principale reste visible là où le cache n'a pas été mesuré.
    const summed=stacked(map);
    groups[1]=summed[1];
  }
  // Les points validés sont ordonnés. Toutes les aires d’une pile
  // partagent les mêmes instants. Ailleurs, conserver l’union des courbes.
  const union=groups.length>1&&!spec.stack?new Set():null;
  let minimum=Infinity,maximum=-Infinity;
  for(const rows of groups)for(const p of rows){
    union?.add(center(p));
    minimum=Math.min(minimum,p[2]);
    maximum=Math.max(maximum,p[2]);
  }
  const times=union?[...union].sort((a,b)=>a-b):groups[0].map(center);
  if(!times.length)return;
  const geometry=el('div',plot);
  const tip=el('output',plot);tip.hidden=true;tip.setAttribute('aria-hidden','true');
  // La molette arrive sur le graphique. Seule une longue liste sous pointeur
  // précis peut la retenir, et seulement tant que la liste défile réellement.
  const active=lines.filter(line=>!line.dim);
  const dense=active.length>15;
  if(dense)plot.onwheel=event=>{
    if(tip.hidden||event.ctrlKey||Math.abs(event.deltaX)>=Math.abs(event.deltaY))return;
    const rows=tip.children[1],before=rows.scrollTop;
    rows.scrollTop+=event.deltaY*(event.deltaMode===1?16:1);
    if(rows.scrollTop!==before)event.preventDefault();
  };
  let index=Math.min(position.index??times.length-1,times.length-1),guide,locate,box;
  function show(next,visible=true){
    next=Math.max(0,Math.min(next,times.length-1));
    if(next!==position.index||!tip.children.length){
      position.index=index=next;
      const at=times[index],start=map.find(m=>m.has(at)).get(at)[0];
      // L’heure locale peut se répéter. Conserver les deux instants au curseur.
      const offset=shift&&offsetLabel.formatToParts(start*1000).find(p=>p.type==='timeZoneName');
      const values=[stamp(start)+' · '+(offset?.value||zone)];
      const scroll=dense&&tip.children[1]?.scrollTop;
      tip.replaceChildren();
      el('strong',tip,values[0]);
      const rows=dense?el('div',tip):tip;
      if(dense)rows.className='series-rows';
      let sum=0,all=true,first;
      const order=Array.from(lines.keys());
      if(docker)order.sort((a,b)=>map[b].get(at)[2]-map[a].get(at)[2]);
      for(const i of order){
        const {label,color,dim}=lines[i];
        if(dim)continue;
        const p=map[i].get(at);
        const description=p?describe(p,unit):'Indisponible';
        if(!p || (first&&!aligned(first,p)))all=false;
        else {first??=p;sum+=p[2]}
        values.push(label+'  '+description);
        const row=el('div',rows);
        badge(row,label,color);
        el('span',row,description);
      }
      if(scroll)rows.scrollTop=scroll;
      if(spec.total&&all&&values.length>(docker?1:2)){
        const row=el('div',tip);
        row.className='total';
        el('strong',row,'Total');
        const total=format(sum,unit,true);
        el('strong',row,total);
        values.push('Total  '+total);
      }
      plot.setAttribute('aria-valuenow',String(index));
      plot.setAttribute('aria-valuetext',values.join('\n'));
    }
    const [x,width]=locate(times[index]);
    guide.setAttribute('d',visible?'M'+x+',5V'+guide.dataset.bottom:'');
    if(visible){
      tip.style.left=x>width*.51?'auto':Math.max(0,Math.min(x+10,width-252))+'px';
      tip.style.right=x>width*.51?Math.max(0,Math.min(width-x+10,width-252))+'px':'auto';
    }
    tip.hidden=!visible;
  }
  const hideTip=()=>show(index,false);
  function point(event){
    const time=box(event.clientX-plot.getBoundingClientRect().left);
    let lo=0,hi=times.length-1;
    while(lo<hi){const m=(lo+hi)>>1;if(times[m]<time)lo=m+1;else hi=m;}
    show(lo>0&&time-times[lo-1]<times[lo]-time?lo-1:lo);
  }
  if(active.length){
    plot.tabIndex=0;
    plot.setAttribute('role','slider');
    plot.setAttribute('aria-label',spec.title);
    plot.setAttribute('aria-valuemin','0');
    plot.setAttribute('aria-valuemax',String(times.length-1));
    plot.onfocus=()=>show(index);
    plot.onblur=hideTip;
    plot.onkeydown=event=>{
      const jump={ArrowLeft:index-1,ArrowRight:index+1,ArrowUp:index+1,ArrowDown:index-1,
        PageUp:index+10,PageDown:index-10,Home:0,End:times.length-1};
      if(Object.hasOwn(jump,event.key)){event.preventDefault();show(jump[event.key]);}
      else if(event.key==='Escape'&&!tip.hidden){event.preventDefault();hideTip();}
    };
    plot.onpointerdown=point;
    plot.onpointermove=event=>{if(event.pointerType!=='touch'||event.buttons)point(event);};
    plot.onpointerleave=event=>{if(event.pointerType!=='touch')hideTip();};
    plot.onpointercancel=hideTip;
  }else{
    plot.setAttribute('role','img');
    plot.setAttribute('aria-label',spec.title+' · Aucun résultat.');
  }
  const [min,upper]=scale(minimum,maximum,spec.limit,unit);
  const max=spec.id==='tcp'?Math.ceil(upper/4)*4:upper;
  let previous;
  function paint(){
    const width=Math.max(160,Math.floor(plot.getBoundingClientRect().width));
    if(width===previous)return;
    previous=width;
    drawLegend(legend,active,width);
    geometry.replaceChildren();
    const available=plot.getBoundingClientRect().height||224;
    const height=Math.max(108,Math.floor(available-29-(legend?.getBoundingClientRect().height||0)));
    const ticks=Array.from({length:5},(_,i)=>min+(max-min)*i/4);
    // Une faible profondeur de file peut tenir tout entière sous 0,01.
    const fine=ticks[1]-ticks[0]<.01;
    const labels=ticks.map(n=>format(n,unit,fine));
    const left=Math.max(33,Math.min(width*.32,Math.max(...labels.map(t=>t.length))*6.4+12));
    const right=width-5;
    const chart=svg(geometry,'svg',{viewBox:'0 0 '+width+' '+(height+29),'aria-hidden':'true'});
    const X=t=>left+(right-left)*(t-from)/(to-from),Y=v=>height-(height-9)*(v-min)/(max-min);
    const x=p=>X(center(p));
    for(let i=0;i<ticks.length;i++){
      const n=ticks[i];
      svg(chart,'path',{class:'axis',d:'M'+left+','+Y(n)+'H'+right});
      svg(chart,'text',{x:left-7,y:Y(n)+3,'text-anchor':'end'},labels[i]);
    }
    // Une seconde d’écart entre deux requêtes ne transforme pas 24 h
    // en jours. Le tracé, lui, couvre toujours l’union des mesures.
    for(const [t,label] of timeMarks(series[0].from,series[0].to,right-left)){
      const at=X(t),margin=label.length*3.5;
      const align=at<left+margin?'start':at>right-margin?'end':'middle';
      svg(chart,'text',{x:at,y:height+20,'text-anchor':align},label);
    }
    // Les courbes d'une pile ont les mêmes dates. Mutualiser uniquement
    // les abscisses arrondies, pour la durée de ce tracé.
    const ticksX=spec.stack&&groups.length>2?new Map():null;
    const abscissa=ticksX&&((n)=>{
      let value=ticksX.get(n);
      if(value===undefined){value=n.toFixed(2);ticksX.set(n,value);}
      return value;
    });
    groups.forEach((points,i)=>{
      const {key,color,opacity,dim}=lines[i];
      const spans=segments(points,key.endsWith('_bytes'));
      const line=[],areas=[],isolated=[];
      for(const rows of spans){
        if(rows.length===1){
          const p=rows[0];isolated.push('M'+x(p).toFixed(2)+','+Y(p[2]).toFixed(2)+'h.01');
          continue;
        }
        const path='M'+trace(rows,x,Y,abscissa);
        line.push(path);
        if(!spec.line){
          const base=spec.stack||spec.memory&&spec.layer&&i===1?
            trace(rows,x,Y,abscissa,true):
            x(rows.at(-1))+','+height+'L'+x(rows[0])+','+height;
          areas.push(path+'L'+base+'Z');
        }
      }
      if(areas.length)svg(chart,'path',{class:'area',fill:color,'fill-opacity':dim ? .05 : opacity,d:areas.join(' ')});
      if(line.length)svg(chart,'path',{class:'line',stroke:color,opacity:dim ? .1 : 1,
        'stroke-width':spec.line?1.5:1,d:line.join(' ')});
      if(isolated.length)svg(chart,'path',{class:'point',stroke:color,opacity:dim ? .1 : 1,d:isolated.join(' ')});
    });
    if(!active.length)return;
    guide=svg(chart,'path',{class:'guide',d:''});
    guide.dataset.bottom=String(height);
    locate=t=>[X(t),width];
    box=x=>from+(x-left)*(to-from)/(right-left);
    show(index,!tip.hidden);
  }
  paint();
  return paint;
}
const invalidatesView=status=>status===401||status===403||status===409;
// Deux lectures simultanées maximum. Le panneau peut être fermé pendant
// une réponse sans annuler les lectures encore utilisées par la grille.
function client(mainPeriod){
  const active=new Set(),waiting=[],known=new Map();
  let stopped=false,revision;
  async function drain(){
    if(stopped||!waiting.length||active.size>=2)return;
    const job=waiting.shift();
    const {path,resolve,reject,task}=job;
    active.add(job);
    const deadline=setTimeout(()=>task.abort(),10000);
    try{
      const headers=revision?{'X-Portal-Revision':revision}:undefined;
      if(job.cohort)headers['X-Portal-Cohort']=job.cohort;
      const response=await fetch('/api/monitoring/'+path,{method:'GET',headers,signal:task.signal,cache:'no-store',
        credentials:'same-origin',redirect:'error',referrerPolicy:'no-referrer'});
      if(response.status!==200)throw Object.assign(Error('unavailable'),{status:response.status});
      const data=await response.json();
      if(task.signal.aborted)throw Error();
      if(path==='cpu'){
        if(typeof data.revision!=='string'||!/^[A-Za-z0-9_-]{43}$/.test(data.revision))
          throw Object.assign(Error('configuration'),{status:409});
        revision=data.revision;
      }
      resolve(data);
    }catch(error){
      // Bloquer la file avant que le traitement du refus ne ferme la vue.
      if(invalidatesView(error.status))stopped=true;
      reject(error);
    }finally{clearTimeout(deadline);active.delete(job);drain();}
  }
  function read(path,detail=false,cohort){
    return new Promise((resolve,reject)=>{
      if(stopped)return reject(Error('cancelled'));
      const job={path,resolve,reject,detail,cohort,task:new AbortController()};
      waiting.push(job);
      drain();
    });
  }
  function forget(matches){
    for(const job of active)if(matches(job))job.task.abort();
    for(let i=waiting.length-1;i>=0;i--)if(matches(waiting[i]))
      waiting.splice(i,1)[0].reject(Error('cancelled'));
    for(const [path,job] of known)if(matches(job))known.delete(path);
  }
  // Le serveur sélectionne les clés. Le navigateur n’envoie qu’un rang
  // et lie toutes les pages à la révision et au même lot de la Sonde.
  async function containers({metric,snapshot:{at,cohort,count}},valid){
    const sets=[];
    const width={'1m':60,'1h':3600,'12h':43200,'24h':86400,'7d':604800,'30d':2592000,'60d':5184000}[mainPeriod];
    const from=Math.max(0,at+1-width);
    while(sets.length<count){
      if(!valid())throw Error();
      const page=await read('docker/'+metric+'/'+mainPeriod+'/'+sets.length,false,cohort);
      if(!valid()||page.start!==sets.length||!Array.isArray(page.items)||
        !page.items.length||sets.length+page.items.length>count)throw Error();
      let rows=0;
      for(const item of page.items){
        const data=seriesData(item);
        rows+=data.points.length;
        if(rows>4096||data.to!==at+1||data.from!==from||
          (metric==='cpu'&&data.points.some(p=>p[4]>100)))throw Error();
        sets.push(data);
      }
      if(page.next!==(sets.length<count?sets.length:null))throw Error();
    }
    return sets;
  }
  return {
    view:key=>read(key),
    containers,
    stopDocker:()=>forget(job=>job.cohort),
    series(section,line,period=mainPeriod,detail=false){
      const key=line.key;
      if(line.series)return Promise.resolve(line.series);
      const path=section+'/'+key+'/'+period;
      if(!known.has(path)){
        const promise=read(path,detail)
          .then(raw=>seriesData(raw,section==='cpu'&&(key==='temperature'||key.startsWith('sensor'))))
          .catch(error=>{
            // Une ouverture ultérieure peut retenter cette seule série. La
            // fermeture d’un ancien volet ne doit pas oublier son remplaçant.
            if(known.get(path)?.promise===promise)known.delete(path);
            throw error;
          });
        known.set(path,{promise,detail});
      }
      return known.get(path).promise;
    },
    close:()=>forget(job=>job.detail),
    stop(){stopped=true;forget(()=>true);}
  };
}

const collator=new Intl.Collator('fr',{numeric:true,sensitivity:'base'});
const known=n=>Number.isFinite(n);
const neutral='—';
const updated=t=>Number.isSafeInteger(t)&&t>0?stamp(t):neutral;
const quantity=(n,unit)=>known(n)?format(n,unit):neutral;
const numeric=(n,unit='')=>({text:quantity(n,unit),sort:known(n)?n:null});
const word=(text,tone)=>({text:text||neutral,sort:text||null,tone});
const instant=at=>({text:updated(at),sort:at||null});

function driveRows(data,md){
  const list=[];
  if(md){
    const summary=data.array||{};
    const title='Grappe RAID';
    const model='Linux MD RAID'+(summary.level?' ('+summary.level.toUpperCase()+')':'');
    const health=state[data.raid]||'Inconnu';
    // Sans mesure md, l'heure de section peut provenir du seul disque SMART.
    const measured=Object.hasOwn(state,data.raid)||Object.keys(data.values||{}).length>0;
    const capacity=known(summary.bytes)?summary.bytes/1073741824:null;
    const synced=data.values?.synced;
    const attrs=[
      ['État de la grappe',health],['État du noyau',summary.condition||neutral],
      ['Disques synchronisés',known(synced)&&known(summary.members)?synced+' / '+summary.members:neutral],
      ['Disques dégradés',quantity(summary.degraded,'')],['Synchronisation',summary.action||neutral]
    ];
    list.push({name:title,attrs,kind:'array',cells:[word(title),word(model),numeric(capacity,'Gio'),
      word(health,data.raid==='healthy'?'ok':data.raid==='degraded'||data.raid==='offline'?'failed':''),
      word('MDRAID'),word(),word(),word(),instant(measured?data.at:null)]});
  }
  const labels={sync:'Synchronisé',missing:'Absent',pending:'En attente',spare:'Réserve',fault:'Défaillant'};
  for(const d of data.disks||[]){
    const title=d.slot?'Emplacement '+d.slot:labels[d.state]||'Disque';
    const verdict=d.ok===false?'Échec':d.ok===true?'Réussi':issue(d.smart);
    const model=d.display?.replace(/ · n° [0-9]+$/,'');
    const attrs=md?[['État du membre',labels[d.state]||'Inconnu']]:[];
    const kind={ata:'ATA',nvme:'NVMe'}[d.power?.kind];
    list.push({name:title,kind:'disk',attrs,cells:[word(title),word(model),numeric(d.size,'Gio'),
      word(verdict,d.ok===false?'failed':d.ok===true?'ok':''),word(kind),
      numeric(d.power?.hours,'h'),numeric(d.power?.cycles),numeric(d.temp,'°C'),instant(d.smartAt)]});
  }
  return list;
}

function containerRows(data){
  const states={running:'En cours',exited:'Arrêté',restarting:'Redémarrage',removing:'Retrait',dead:'En échec',paused:'En pause',created:'Créé'};
  return (data.containers||[]).map(item=>({
    kind:'container',name:item.name||'Conteneur',cells:[
      word(item.name),word(item.stack),numeric(item.cpu,'%'),numeric(item.memory,'o'),numeric(item.group===undefined&&item.members===undefined&&item.sharedNetwork===undefined?item.network:null,'o/s'),
      numeric(item.read,'o/s'),numeric(item.write,'o/s'),
      word(item.health===false?'Échec':item.health===true?'Sain':'Inconnue',item.health===false?'failed':item.health===true?'ok':''),
      word(item.ports?.join(', ')),word(item.image),word(states[item.state]),instant(data.at)
    ],attrs:[['Journaux','Indisponibles']]
  }));
}

function rowDetail(row,columns,parent){
  const panel=el('section',parent);
  el('h3',panel,row.kind==='container'?'Détails du conteneur':row.kind==='array'?'État du RAID':'S.M.A.R.T.');
  const facts=el('dl',panel);
  const fields=columns.map((col,i)=>[col,row.cells[i].text]);
  for(const [label,value] of [...fields,...row.attrs]){
    el('dt',facts,label);
    el('dd',facts,value);
  }
}

function table(docker,data,open){
  const section=byId(docker?'containers':'inventory');
  const body=byId(docker?'inventory-rows':'drives'),filter=byId(docker?'filter':'disk-filter');
  const header=byId(docker?'container-columns':'drive-columns');
  const cols=docker?
    ['Nom','Pile','CPU','Mémoire','Réseau','Lecture disque','Écriture disque','Santé','Ports','Image','Statut','Mis à jour']:
    ['Appareil','Modèle','Capacité','Statut','Type','Allumage','Cycles','Temp.','Mis à jour'];
  const list=docker?containerRows(data):driveRows(data,data.raid_declare);
  const pageSize=byId('size'),first=byId('first'),prev=byId('previous'),next=byId('next'),last=byId('last');
  let page=0,sort=docker?0:-1,direction=1;
  section.hidden=false;
  filter.disabled=!list.length;
  const heads=cols.map((name,i)=>{
    const th=el('th',header);
    th.scope='col';
    const button=el('button',th,name);
    button.type='button';
    button.onclick=()=>{
      direction=sort===i?-direction:1;
      sort=i;page=0;show();
    };
    return th;
  });
  function show(selected){
    const term=filter.value.trim().toLocaleLowerCase('fr');
    const items=list.filter(row=>!term||row.cells.some(c=>c.text.toLocaleLowerCase('fr').includes(term)));
    heads.forEach((head,i)=>head.setAttribute('aria-sort',i!==sort?'none':direction===1?'ascending':'descending'));
    if(sort!==-1)items.sort((a,b)=>{
      const x=a.cells[sort].sort,y=b.cells[sort].sort;
      if(x==null||y==null)return Number(x==null)-Number(y==null);
      return direction*(typeof x==='number'?x-y:collator.compare(x,y));
    });
    const limit=docker?Number(pageSize.value)||20:Math.max(1,list.length);
    const pages=Math.max(1,Math.ceil(items.length/limit));
    body.replaceChildren();
    for(const item of items.slice(page*limit,(page+1)*limit)){
      const row=el('tr',body);
      const label=el('th',row);
      label.scope='row';
      const opener=el('button',label,item.cells[0].text);
      opener.type='button';
      opener.setAttribute('aria-haspopup','dialog');
      row.onclick=()=>open(opener,item,cols);
      if(selected?.item===item)selected.opener=opener;
      for(const field of item.cells.slice(1)){
        const cell=el('td',row,field.text);
        if(field.tone)cell.className=field.tone;
      }
    }
    if(!body.children.length){
      const empty=list.length?'Aucun résultat.':docker&&Array.isArray(data.containers)?'Aucun conteneur.':'Données indisponibles.';
      el('td',el('tr',body),empty).colSpan=cols.length;
    }
    if(!docker)return;
    const total=data.values?.total;
    byId('coverage').textContent=items.length+' ligne'+(items.length>1?'s':'')+
      (known(total)&&list.length<total?' sur '+total+' · Inventaire partiel':'');
    byId('pagination').hidden=!list.length;
    byId('page').textContent='Page '+(page+1)+' sur '+pages;
    first.disabled=prev.disabled=!page;
    next.disabled=last.disabled=page+1>=pages;
    first.onclick=()=>{page=0;show();};
    last.onclick=()=>{page=pages-1;show();};
    prev.onclick=()=>{if(page){page--;show();}};
    next.onclick=()=>{if(!next.disabled){page++;show();}};
  }
  filter.oninput=()=>{page=0;show();};
  if(docker)pageSize.onchange=filter.oninput;
  show();
  if(!docker)return selected=>{
    const rows=driveRows(data,data.raid_declare);
    list.forEach((item,i)=>Object.assign(item,rows[i]));
    show(selected);
  };
}

// Les quatre graphiques Docker partagent la sélection et leur inventaire.
function filters(data){
  const stacks=[...new Set((data?.containers||[]).map(c=>c.stack).filter(Boolean))].sort(collator.compare);
  const selected=new Set(),bindings=[];
  let query='',opened;
  function search(box,label){
    const field=el('input',box);
    field.type='search';field.maxLength=96;field.autocomplete='off';
    field.setAttribute('aria-label',label);
    field.placeholder=label.startsWith('Filtrer')?'Filtrer…':label;
    return field;
  }
  function bind(head,spec,draw){
    const strip=el('div',head);
    strip.className='filters';
    if(spec.filter==='sensor'){
      const input=search(strip,'Filtrer par capteur');
      input.oninput=()=>draw(input.value);
      return;
    }
    const group=el('div',strip),button=el('button',group,'Toutes les piles');
    button.type='button';
    button.className='stacks';
    const panel=el('div',group);
    panel.className='choices';
    panel.id=spec.id+'-stacks';
    panel.setAttribute('role','group');
    panel.setAttribute('aria-label','Piles');
    button.setAttribute('aria-controls',panel.id);
    function toggle(open){
      opened=open?{button,group,toggle}:null;
      button.setAttribute('aria-expanded',String(open));
      panel.hidden=!open;
    }
    toggle(false);
    const find=search(panel,'Rechercher des piles');
    const commands=el('div',panel);
    const all=el('button',commands,'Tout sélectionner'),clear=el('button',commands,'Effacer');
    all.type=clear.type='button';
    const none=el('p',panel,'Aucune pile trouvée.');
    const checks=stacks.map(name=>{
      const row=el('label',panel);
      const box=el('input',row);
      box.type='checkbox';
      el('span',row,name);
      box.onchange=()=>{
        if(box.checked)selected.add(name);else selected.delete(name);
        update();
      };
      return {row,box,name};
    });
    function update(){for(const refresh of bindings)refresh();}
    find.oninput=()=>{
      const q=find.value.trim().toLowerCase();
      for(const {row,name} of checks)row.hidden=!name.includes(q);
      none.hidden=checks.some(c=>!c.row.hidden);
    };
    find.oninput();
    all.onclick=()=>{for(const {row,name} of checks)if(!row.hidden)selected.add(name);update();};
    clear.onclick=()=>{selected.clear();update();};
    button.onclick=()=>{
      const opening=panel.hidden;
      toggle(opening);
      if(opening){find.value='';find.oninput();find.focus({preventScroll:true});}
    };
    const field=search(strip,'Filtrer par conteneur');
    field.oninput=()=>{query=field.value;update();};
    bindings.push(expired=>{
      if(expired){
        button.disabled=field.disabled=true;
        button.onclick=field.oninput=null;
        panel.replaceChildren();
        checks.length=0;
        spec.snapshot=undefined;
        spec.items=[];
        // Les légendes et infobulles associent les séries aux noms du même inventaire.
        spec.lines=[];
      }
      if(field.value!==query)field.value=query;
      for(const {box,name} of checks)box.checked=selected.has(name);
      button.textContent=selected.size===1?[...selected][0]:selected.size?selected.size+' piles':'Toutes les piles';
      draw(query,selected,expired);
    });
  }
  // Safari retire parfois le focus avant le clic sur un bouton. Seule
  // une interaction réellement extérieure doit alors fermer le sélecteur.
  function dismiss(event){
    if(!opened)return;
    const {button,group,toggle}=opened;
    if(event.type==='keydown'){
      if(event.key!=='Escape')return;
      event.preventDefault();
      toggle(false);
      button.focus({preventScroll:true});
    }else if(!group.contains(event.target))toggle(false);
  }
  // Les noms des piles viennent du même inventaire privé que les lignes.
  function expire(){
    opened?.toggle(false);
    stacks.length=0;
    selected.clear();
    query='';
    for(const refresh of bindings.splice(0))refresh(true);
  }
  return {bind,dismiss,expire};
}
function install(){
  const monitor=byId('monitor'),status=byId('status'),period=byId('period'),refresh=byId('refresh');
  const dialog=byId('detail'),period2=byId('detail-period'),main=byId('charts'),side=byId('detail-charts');
  const title=byId('detail-title');
  for(const select of [period,period2]){
    for(const [value,text] of Object.entries({'1m':'1 minute','1h':'1 heure','12h':'12 heures','24h':'24 heures','7d':'1 semaine','30d':'30 jours','60d':'60 jours'}))
      el('option',select,text).value=value;
    select.value='1h';
  }
  let current,timer,update,drawer,selectors,notices,recheck,expireDocker;
  const expiries=new Map(),descriptions=new Map();
  const redraw=new Map(),pending=new Map(),anchors=new Map();
  const observer=typeof IntersectionObserver==='undefined'?null:new IntersectionObserver(entries=>{
    for(const {target,isIntersecting} of entries)if(isIntersecting){
      observer.unobserve(target);
      pending.get(target)?.();
      pending.delete(target);
    }
  },{rootMargin:'240px'});
  function clearSide(){
    for(const card of side.children){
      redraw.delete(card);pending.delete(card);observer?.unobserve(card);
    }
    current?.close();
    side.replaceChildren();
    title.textContent='';
  }
  function close(restore=true){
    const opener=drawer?.opener;
    drawer=null;
    clearSide();
    if(dialog.open)dialog.close();
    dialog.removeAttribute('aria-label');
    if(restore&&opener?.isConnected)opener.focus({preventScroll:true});
  }
  byId('close').onclick=()=>close();
  dialog.oncancel=event=>{event.preventDefault();close();};
  dialog.onclick=event=>{if(event.target===dialog&&event.clientX<dialog.getBoundingClientRect().left)close();};
  function clearTable(docker){
    if(drawer?.docker===docker)close(false);
    const filter=byId(docker?'filter':'disk-filter');
    filter.value='';
    filter.oninput=null;
    byId(docker?'containers':'inventory').hidden=true;
    const ids=docker?['container-columns','inventory-rows','coverage','page']:['drive-columns','drives'];
    for(const id of ids)byId(id).replaceChildren();
    if(docker){
      current?.stopDocker();
      selectors?.expire();
      expireDocker=null;
      byId('pagination').hidden=true;
      byId('size').onchange=byId('first').onclick=byId('previous').onclick=byId('next').onclick=byId('last').onclick=null;
    }
  }
  function hide(){
    notices?.close();
    notices=undefined;
    current?.stop();
    current=selectors=recheck=null;
    clearTimeout(timer);
    for(const {timer} of expiries.values())clearTimeout(timer);
    expiries.clear();
    descriptions.clear();
    redraw.clear();pending.clear();observer?.disconnect();anchors.clear();
    close(false);clearTable(false);clearTable(true);
    monitor.hidden=period.hidden=refresh.hidden=true;
    status.replaceChildren();
    main.replaceChildren();
  }
  function failed(code){
    if(code!==404&&!invalidatesView(code))return false;
    hide();
    if(code===409){status.textContent='La configuration a changé. Actualisez le monitoring.';refresh.hidden=false;}
    else if(code===404){
      status.textContent='Section indisponible. ';
      if(location.hash!=='#cpu')el('a',status,'Revenir au CPU').href='#cpu';
    }else status.textContent='Session terminée. Reconnectez-vous dans Réglages, puis rouvrez le monitoring.';
    return true;
  }
  function open(){
    if(!dialog.open){
      // Conserver la largeur de la grille sans décaler le panneau du bord.
      const root=document.documentElement;
      root.style.setProperty('--gutter',(window.innerWidth-root.clientWidth)+'px');
      dialog.showModal();
    }
    dialog.scrollTop=0;
  }
  function showRow(opener,item,columns){
    drawer={opener,item,columns,docker:item.kind==='container'};
    period2.hidden=true;
    title.hidden=false;
    title.textContent=(item.kind==='container'?'':'Détails S.M.A.R.T. · ')+item.name;
    dialog.dataset.type='row';
    dialog.setAttribute('aria-label',title.textContent);
    rowDetail(item,columns,side);
    open();
  }
  function showDetail(opener,spec,change=false){
    clearSide();
    drawer={spec,opener};
    title.hidden=true;
    period2.hidden=false;
    if(!change)period2.value=period.value;
    dialog.dataset.type='charts';
    dialog.setAttribute('aria-label',spec.title);
    open();
    for(const entry of spec.detail)card(entry,side);
  }
  period2.onchange=()=>{if(drawer?.spec)showDetail(drawer.opener,drawer.spec,true);};

  function card(spec,parent){
    const reader=current,panel=parent===side?drawer:null;
    const valid=()=>reader===current&&(!panel||panel===drawer);
    const figure=el('figure',parent),head=el('figcaption',figure),caption=el('div',head);
    head.className='heading';
    figure.dataset.key=spec.id;
    if(!panel&&spec.anchor&&!anchors.has(spec.anchor))anchors.set(spec.anchor,figure);
    el('h2',caption,spec.title);
    const subtitle=el('p',caption,spec.caption+(spec.problem?' · '+spec.problem:''));
    if(spec.info)caption.title=spec.info;
    if(spec.detail){
      const button=el('button',head,'⋯');
      button.type='button';
      button.className='more';
      button.setAttribute('aria-label','Voir plus · '+spec.title);
      button.setAttribute('aria-haspopup','dialog');
      button.onclick=()=>showDetail(button,spec);
    }
    const plot=el('div',figure);
    plot.className='plot';
    const note=el('p',figure,'Lecture de l’historique…');
    note.className='note';
    const legend=el('div',figure);
    legend.className='legend';
    let responses,selection,filter='',selected=new Set();
    const empty=()=>responses.some(v=>!v)?'Historique indisponible.':'Aucun relevé sur cette période.';
    if(spec.info||spec.problem)descriptions.set(()=>{
      caption.removeAttribute('title');
      if(spec.problem){
        subtitle.textContent=spec.caption;
        if(note.textContent===spec.problem)note.textContent=empty();
        spec.problem='';
      }
    },spec.section);
    function draw(text=filter,stacks=selected,expired=false){
      if(expired){
        if(pending.delete(figure))observer.unobserve(figure);
        responses=[];
      }
      filter=text;selected=stacks;
      if(!valid()||!responses)return;
      const terms=filter.trim().toLocaleLowerCase('fr').split(/\s+/).filter(Boolean);
      const match=(name,stack)=>(!stacks.size||stacks.has(stack))&&(!terms.length||terms.some(q=>name.toLocaleLowerCase('fr').includes(q)));
      if(spec.filter==='docker'&&!expired){
        // Inclure les membres sans courbe et distinguer un groupe filtré
        // d'une vue complète même si les mêmes noms restent sélectionnés.
        const key=terms.length||stacks.size?spec.items.map(c=>+match(c.name||'',c.stack)).join(''):'*';
        if(selection===key&&redraw.has(figure))return;
        selection=key;
      }
      const lines=[],history=[];
      const pos={};
      // Une recherche vide de résultats conserve les repères du graphique.
      const narrow=spec.filter==='docker'&&spec.lines.some(c=>match(c.name||c.label,c.stack));
      spec.lines.forEach((c,i)=>{
        const dim=!match(c.name||c.label,c.stack);
        if(dim&&narrow)return;
        if(!responses[i])return;
        lines.push({...c,dim});
        history.push(responses[i]);
      });
      redraw.delete(figure);
      plot.replaceChildren();legend.replaceChildren();
      plot.removeAttribute('role');plot.removeAttribute('tabindex');
      for(const field of ['label','valuenow','valuemax','valuemin','valuetext'])plot.removeAttribute('aria-'+field);
      plot.onfocus=plot.onblur=plot.onkeydown=plot.onpointermove=plot.onpointerdown=plot.onpointerleave=plot.onpointercancel=plot.onwheel=null;
      note.textContent='';
      if(!lines.length&&spec.items?.length&&!spec.items.some(c=>match(c.name||'',c.stack)))note.textContent='Aucun résultat.';
      else if(spec.stack&&lines.length<spec.lines.length&&spec.filter!=='docker')note.textContent='Historique incomplet.';
      else if(history.length){
        // Une série absente de l'inventaire mesuré ne vaut pas zéro.
        const total=spec.total&&(spec.filter!=='docker'||(!terms.length&&!stacks.size?
          lines.reduce((n,line)=>n+line.members,0)===spec.items.length:
          lines.every(line=>line.members===1)&&
          lines.length===spec.items.filter(c=>match(c.name||'',c.stack)).length));
        const paint=renderPlot(plot,{...spec,lines,total},history,pos,legend);
        if(paint)redraw.set(figure,paint);
      }
      if(!note.textContent&&!redraw.has(figure))note.textContent=spec.problem||spec.note||empty();
    }
    if(spec.filter)selectors.bind(head,spec,draw);
    async function fetchChart(){
      const get=line=>reader.series(spec.section,line,panel?period2.value:period.value,!!panel)
        .catch(error=>{
          if(reader===current&&invalidatesView(error.status))failed(error.status);
          return null;
        });
      try{
        if(spec.snapshot){
          const fresh=()=>valid()&&recheck?.()&&!!spec.snapshot;
          const sets=await reader.containers(spec,fresh);
          if(!fresh())return;
          spec.lines=dockerLines(spec.items,spec.metric,sets);
          responses=spec.lines.map(line=>line.series);
          draw();
          return;
        }
        const tasks=spec.lines.map(get);
        if(spec.memory)tasks.push(get({key:'buffers'}));
        const values=await Promise.all(tasks);
        if(!valid()||!recheck?.())return;
        if(spec.memory){
          if(values[1]&&values[2]){
            const result=memoryAreas(...values,spec.limit);
            spec.layer=result.stacked;
            responses=result.series;
          }else responses=[values[0],null];
        }else responses=values.slice(0,spec.lines.length);
        draw();
      }catch(error){
        if(!valid())return;
        if(invalidatesView(error.status))return failed(error.status);
        if(spec.snapshot&&error.status===412)return expireDocker?.();
        if(spec.filter!=='docker'||spec.items.length)note.textContent='Historique indisponible.';
      }
    }
    if(observer&&(spec.lines.length||spec.snapshot)){pending.set(figure,fetchChart);observer.observe(figure);}
    else void fetchChart();
  }

  function position(){
    const anchor=location.hash.slice(1);
    if(!anchor)return;
    if(anchor==='cpu')return window.scrollTo(0,0);
    if((anchor==='raid'||anchor==='docker')&&!anchors.has(anchor))return failed(404);
    anchors.get(anchor)?.scrollIntoView?.({block:'start'});
  }
  async function load(){
    hide();
    if(document.hidden)return;
    const reader=current=client(period.value);
    // Page autonome. Une notification ne peut qu’effacer cette lecture.
    if(window.BroadcastChannel)try{
      notices=new window.BroadcastChannel('next-portail:session');
      notices.onmessage=({data})=>{if(reader===current&&data==='logout')failed(401);};
    }catch{ /* Le contrôle côté serveur et l’expiration restent actifs. */ }
    // Une mise en veille peut suspendre les minuteurs et l’horloge monotone.
    const wall=Date.now(),started=performance.now();
    const age=()=>Math.max(0,Date.now()-wall,performance.now()-started);
    status.textContent='Lecture des mesures…';
    try{
      const cpu=await reader.view('cpu');
      if(reader!==current)return;
      const limit=cpu.reste_ms;
      if(!Number.isSafeInteger(limit)||limit<=0||limit>300000)return failed(401);
      const mask=()=>{
        if(reader!==current)return;
        hide();
        status.textContent='Vue privée masquée. Actualisez pour vérifier votre session.';
        refresh.hidden=false;
      };
      recheck=()=>{
        const elapsed=age();
        if(elapsed>=limit){mask();return false;}
        for(const [expire,entry] of expiries)if(elapsed>=entry.limit)expire();
        return true;
      };
      if(!recheck())return;
      timer=setTimeout(mask,limit-age());
      const views={cpu};
      const sections=['ram','storage','network'];
      if(cpu.raid_declare)sections.push('raid');
      if(cpu.docker)sections.push('docker');
      let rotated=false;
      await Promise.all(sections.map(async key=>{
        try{views[key]=await reader.view(key);}
        catch(error){
          if(key!=='docker'||error.status!==412)throw error;
          rotated=true;
          views.docker={raid_declare:cpu.raid_declare,docker:cpu.docker};
        }
      }));
      if(reader!==current||!recheck())return;
      const all=Object.values(views);
      if(all.some(v=>v.raid_declare!==cpu.raid_declare||v.docker!==cpu.docker))return failed(409);
      if(views.docker?.cohort!==undefined){
        const snapshot=dockerSnapshot(views.docker);
        // Aucun tableau sans date de fin ni avec un groupe contradictoire.
        if(!snapshot)views.docker={};
        else if(snapshot.count)views.docker.snapshot=snapshot;
      }
      const available=Object.values(views).some(v=>v.at);
      status.textContent=rotated?'Relevé périmé. Actualisez pour vérifier la disponibilité.':
        available?'':'Mesures actuelles indisponibles.';
      refresh.hidden=available&&!rotated;
      // Les capteurs, le RAID et Docker ne suivent pas la même cadence.
      // Seule l’expiration de la session efface toute la vue privée.
      const diskView=views.raid||views.storage;
      function deadline(view,until,action){
        if(!Number.isFinite(until)||!Number.isFinite(view.now))return;
        const limit=(until-view.now)*1000;
        const expire=()=>{
          if(reader!==current||!expiries.has(expire))return;
          clearTimeout(expiries.get(expire).timer);
          expiries.delete(expire);
          action();
          status.textContent='Relevé périmé. Actualisez pour vérifier la disponibilité.';
          refresh.hidden=false;
        };
        expiries.set(expire,{limit,timer:setTimeout(expire,Math.max(0,limit-age()))});
        return expire;
      }
      for(const [section,view] of Object.entries(views)){
        const expire=deadline(view,view.expires,()=>{
          if(view===diskView)clearTable(false);
          if(section==='docker')clearTable(true);
          for(const [clear,source] of descriptions)if(source===section)clear();
        });
        if(section==='docker')expireDocker=expire;
      }
      monitor.hidden=period.hidden=false;
      selectors=filters(views.docker);
      for(const spec of charts(views))card(spec,main);
      if(!anchors.has('storage'))anchors.set('storage',anchors.get('raid')||main);
      if(views.raid||diskView.disks?.length){
        const redrawDrives=table(false,diskView,showRow);
        const disks=diskView.disks||[];
        const dates=new Set([diskView.raidUntil,...disks.map(d=>d.smartUntil)]);
        for(const at of dates)if(at<diskView.expires)deadline(diskView,at,()=>{
          if(byId('inventory').hidden)return;
          const md=diskView.raidUntil===at;
          if(md){
            diskView.raid='unknown';
            diskView.values={};
            delete diskView.array;
          }
          for(const disk of disks){
            if(md){
              disk.state='unknown';
              delete disk.display;
              if(!disk.smartAt)delete disk.size;
            }
            if(disk.smartUntil===at){
              disk.smart='stale';
              for(const key of ['ok','power','temp','size','smartAt'])delete disk[key];
            }
          }
          redrawDrives(drawer);
          if(drawer?.docker===false){
            side.replaceChildren();
            rowDetail(drawer.item,drawer.columns,side);
          }
        });
      }
      if(views.docker){
        table(true,views.docker,showRow);
        anchors.set('docker',byId('containers'));
      }
      if(recheck())position();
    }catch(error){
      if(reader!==current||failed(error.status))return;
      hide();
      status.textContent='Monitoring indisponible. Réessayez dans quelques instants.';
      refresh.hidden=false;
    }
  }
  period.onchange=refresh.onclick=()=>load();
  for(const name of ['pointerdown','focusin','keydown'])document.addEventListener(name,e=>{
    if(recheck?.())selectors?.dismiss(e);
  });
  // Une reprise peut commencer sur le graphique, sans clic, focus ni
  // exécution des temporisateurs. Vérifier avant ses gestionnaires locaux.
  const wake=()=>recheck?.();
  for(const name of ['pointermove','pointerover','wheel','scroll'])
    document.addEventListener(name,wake,{capture:true,passive:true});
  window.addEventListener('focus',wake);
  window.addEventListener('resize',()=>{
    if(!wake())return;
    cancelAnimationFrame(update);
    update=requestAnimationFrame(()=>{if(wake())for(const paint of redraw.values())paint();});
  });
  window.addEventListener('hashchange',()=>{if(!current)load();else if(wake()&&!monitor.hidden){close();position();}});
  window.addEventListener('pagehide',hide);
  window.addEventListener('pageshow',e=>{if(e.persisted&&!document.hidden)load();else recheck?.();});
  document.addEventListener('visibilitychange',()=>document.hidden?hide():load());
  if(!document.hidden)load();
}
if(typeof document!=='undefined')install();
