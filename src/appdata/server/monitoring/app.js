// Une seule série par requête. Aucun échantillon de démonstration ni stockage navigateur.
const sections={cpu:'CPU',ram:'RAM',raid:'RAID',storage:'Stockage',network:'Réseau',docker:'Docker'};
const io={
  read:['Lecture','o/s'],write:['Écriture','o/s'],busy:['Occupation','%'],queue:['Profondeur moyenne','requêtes'],
  latency:['Latence moyenne','ms'],iops:['Opérations','IOPS'],io_ms:['Temps d’E/S sur l’intervalle','ms'],
  read_bytes:['Lecture cumulée','o'],write_bytes:['Écriture cumulée','o']
};
const metrics={
  cpu:{busy:['CPU global','%'],uptime:['Depuis le démarrage','s'],temperature:['Température','°C'],load1:['Charge à 1 min',''],load5:['Charge à 5 min',''],
    load15:['Charge à 15 min',''],user:['Utilisateur','%'],nice:['Utilisateur à priorité modifiée','%'],system:['Système','%'],
    iowait:['Attente E/S','%'],irq:['Interruptions','%'],softirq:['Interruptions logicielles','%'],steal:['Temps dérobé','%'],idle:['Repos','%']},
  ram:{percent:['Utilisation','%'],used:['Utilisée','o'],free:['Disponible','o'],cache:['Cache','o'],
    total:['Capacité','o'],swap:['Swap utilisé','o'],swap_total:['Capacité du swap','o']},
  storage:{home:['Volume du portail','%'],home_free:['Disponible','Gio'],home_used:['Utilisé','Gio'],home_total:['Capacité','Gio'],
    root:['Racine locale','%'],root_free:['Racine disponible','Gio'],root_used:['Racine utilisée','Gio'],root_total:['Capacité de la racine','Gio'],...io},
  raid:{synced:['Disques synchronisés',''],progress:['Progression','%'],...io},
  docker:{running:['En cours',''],total:['Conteneurs','']},
  network:{rx:['Réception','o/s'],tx:['Émission','o/s'],rx_bytes:['Reçus au total','o'],tx_bytes:['Émis au total','o']}
};
const origins={
  cpu:'Compteurs du noyau Linux. La charge CPU exclut le repos et l’attente des E/S.',
  ram:'Mémoire du noyau Linux. La mémoire utilisée correspond au total moins la mémoire disponible.',
  storage:'Montages locaux identifiés. Les E/S concernent le périphérique du portail. Un montage absent reste indisponible.',
  raid:'Grappe Linux déclarée. SMART dépend de sa propre source et peut être indisponible.',
  docker:'Inventaire du relais filtré. CPU, RAM et trafic par conteneur indisponibles avec cet accès.',
  network:'Interface physique unique visible. Les interfaces virtuelles et les ponts sont exclus.'
};
const colors={docker:'#9ccced',cpu:'#99baff',ram:'#76d4b8',storage:'#f5b87d',raid:'#ccacf4',network:'#74cbe8'};
const byId=id=>document.getElementById(id);
const date=new Intl.DateTimeFormat('fr-FR',{year:'numeric',month:'2-digit',day:'2-digit',hour:'2-digit',minute:'2-digit',second:'2-digit'});
const number=new Intl.NumberFormat('fr-FR',{maximumFractionDigits:2});
const exact=new Intl.NumberFormat('fr-FR',{maximumSignificantDigits:15});
const stamp=t=>date.format(t*1000);

export function format(value,unit,precise=false) {
  if(!Number.isFinite(value))return 'Indisponible';
  if(!precise && (unit==='o'||unit==='o/s')){
    let i=0;
    while(value>=1024 && i<4){i++;value/=1024;}
    unit=['o','Kio','Mio','Gio','Tio'][i]+(unit==='o/s'?'/s':'');
  }
  const n=precise ? exact.format(value) : value>0 && value<.01 ? '< 0,01' : number.format(value);
  return n+(unit?' '+unit:'');
}

// [début UTC, largeur de l’agrégat, moyenne, minimum, maximum, nombre].
export function seriesData({from,to,points}) {
  if(!Number.isSafeInteger(from)||!Number.isSafeInteger(to)||from<0||to<=from||to-from>60*86400||
    !Array.isArray(points)||points.length>4096)throw Error();
  let end=from;
  for(const row of points) {
    if(!Array.isArray(row)||row.length!==6)throw Error();
    const [at,width,value,min,max,n]=row;
    if(!Number.isInteger(at)||at<end||at>=to||!Number.isInteger(width)||width<0||width>3600||at+width>to||
      ![value,min,max].every(x=>Number.isFinite(x)&&x>=0)||min>max||!Number.isInteger(n)||n<1||n>60||
      (width===0 && n!==1))throw Error();
    end=at+Math.max(width,1);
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
function svg(tag,attrs,text){
  const item=document.createElementNS('http://www.w3.org/2000/svg',tag);
  for(const [k,v] of Object.entries(attrs))item.setAttribute(k,v);
  if(text!==undefined)item.textContent=text;
  byId('chart').append(item);
  return item;
}

function draw({from,to,points},unit,large,key) {
  const chart=byId('chart');
  chart.replaceChildren();
  const width=Math.max(254,Math.floor(chart.getBoundingClientRect().width)), height=large?400:215;
  chart.setAttribute('viewBox','0 0 '+width+' '+(height+40));
  const left=width<480?72:92,right=width-15;
  const max=unit==='%'?100:Math.max(...points.map(p=>p[4]))||1;
  const X=t=>left+(right-left)*(t-from)/(to-from);
  const x=p=>X(p[0]+p[1]/2),y=n=>height-(height-14)*n/max;
  const axis=n=>{
    svg('path',{class:'axis',d:'M'+left+','+y(n)+'H'+right});
    svg('text',{x:left-8,y:y(n)+4,'text-anchor':'end'},format(n,unit==='o'||unit==='o/s'?unit:''));
  };
  [0,max/2,max].forEach(axis);
  const tick=new Intl.DateTimeFormat('fr-FR',to-from<=86400?{hour:'2-digit',minute:'2-digit'}:{day:'2-digit',month:'short'});
  const ticks=width<500?2:5;
  for(let i=0;i<=ticks;i++){
    const t=from+(to-from)*i/ticks;
    svg('text',{x:X(t),y:height+25,'text-anchor':i===0?'start':i===ticks?'end':'middle'},tick.format(t*1000));
  }
  const pos=p=>x(p).toFixed(2)+','+y(p[2]).toFixed(2);
  const groups=segments(points,key==='uptime'||key.endsWith('_bytes'));
  const area=groups.filter(g=>g.length>1).map(g=>'M'+x(g[0])+','+height+'L'+g.map(pos).join('L')+'L'+x(g.at(-1))+','+height+'Z');
  const line=groups.map(g=>'M'+g.map(pos).join('L')+(g.length===1?'h.01':''));
  const range=points.filter(p=>p[1]&&p[3]!==p[4]).map(p=>'M'+x(p)+','+y(p[3])+'V'+y(p[4]));
  for(const [kind,path] of [['area',area],['range',range],['line',line]])if(path.length)svg('path',{class:kind,d:path.join(' ')});
  const marker=svg('circle',{r:5,class:'mark'});
  const cursor=byId('cursor'),tip=byId('tooltip');
  let shown=-1;
  function show(i) {
    if(i===shown)return;
    shown=i;
    const p=points[i], [at,step,value,low,high,n]=p;
    const text=stamp(at)+' · '+(step ? 'moy. ':'')+format(value,unit,true)+
      (step?' · min. '+format(low,unit,true)+' · max. '+format(high,unit,true)+' · '+n+' relevé'+(n>1?'s':''):'');
    marker.setAttribute('cx',x(p));
    marker.setAttribute('cy',y(value));
    cursor.value=i;
    cursor.setAttribute('aria-valuetext',text);
    byId('reading').textContent=tip.textContent=text;
  }
  cursor.oninput=()=>show(Number(cursor.value));
  chart.onpointermove=event=>{
    if(event.pointerType==='touch'&&!event.buttons)return;
    const box=chart.getBoundingClientRect(),at=(event.clientX-box.left)*width/box.width;
    let lo=0,hi=points.length-1;
    while(lo<hi){const m=(lo+hi)>>1;if(at>(x(points[m])+x(points[m+1]))/2)lo=m+1;else hi=m;}
    show(lo);
    tip.hidden=false;
  };
  chart.onpointerleave=()=>{tip.hidden=true;};
  show(Number(cursor.value));
}

export function filtered(containers,query){
  const search=query.trim().toLowerCase();
  return containers.filter(item=>!search || (item.name||'').toLowerCase().includes(search));
}

function install(){
  const monitor=byId('monitor'),status=byId('status'),series=byId('series'),period=byId('period');
  const graph=byId('graph'),tip=byId('tooltip'),chart=byId('chart');
  let section,selected,values,unit,timer,expiry,request,update,offset=0;
  let large=false;
  const zone=Intl.DateTimeFormat().resolvedOptions().timeZone;
  function cleanGraph(){
    values=null;
    graph.hidden=true;
    tip.hidden=true;
    byId('table').open=false;
    for(const id of ['values','reading','legend','tooltip','chart','empty'])byId(id).replaceChildren();
    byId('cursor').removeAttribute('aria-valuetext');
    byId('cursor').oninput=chart.onpointermove=null;
  }
  function hide(){
    request?.abort();
    request=null;
    clearTimeout(timer);
    clearTimeout(expiry);
    if(series.value)selected=series.value;
    for(const id of ['metric','source','series','sections'])byId(id).replaceChildren();
    monitor.hidden=true;
    status.textContent='';
    byId('overview').replaceChildren();
    byId('drives').replaceChildren();
    for(const id of ['channels','boot','link-state','smart-date'])byId(id).replaceChildren();
    byId('inventory-rows').replaceChildren();
    byId('coverage').replaceChildren();
    byId('filter').value='';
    byId('filter').oninput=null;
    cleanGraph();
  }
  function refused(code){
    if(![401,403,404,409].includes(code))return false;
    hide();
    if(code===409)status.textContent='La configuration a changé. Actualisez le monitoring.';
    else if(code===404){
      status.textContent='Section indisponible. ';
      if(section!=='cpu')el('a',status,'Revenir au CPU').href='#cpu';
    }else status.textContent='Session terminée. Reconnectez-vous dans Réglages, puis rouvrez le monitoring.';
    return true;
  }
  async function get(path,task){
    // Borner aussi la réception du corps après les en-têtes.
    const {signal}=task, deadline=setTimeout(()=>task.abort(),10000);
    try{
      const response=await fetch('/api/monitoring/'+path,{method:'GET',signal,cache:'no-store',credentials:'same-origin',redirect:'error',referrerPolicy:'no-referrer'});
      if(response.status!==200)throw Object.assign(Error('unavailable'),{status:response.status});
      const data=await response.json();
      if(signal.aborted)throw Error();
      return data;
    }finally{clearTimeout(deadline)}
  }
  function rows(){
    const body=byId('values');
    body.replaceChildren();
    if(!values)return;
    const end=values.points.length-offset;
    for(const [at,width,mean,min,max,n] of values.points.slice(Math.max(0,end-40),end).reverse()) {
      const row=el('tr',body);
      for(const field of [stamp(at),format(mean,unit,true),width?format(min,unit,true):'—',width?format(max,unit,true):'—',n])el('td',row,field);
    }
    byId('older').disabled=end<=40;
    byId('newer').disabled=offset===0;
  }
  byId('older').onclick=()=>{offset+=40;rows();};
  byId('newer').onclick=()=>{offset=Math.max(0,offset-40);rows();};
  byId('table').ontoggle=()=>{if(byId('table').open)rows();};
  function redraw(){
    if(values?.points.length)draw(values,unit,large,series.value);
  }
  byId('expand').onclick=()=>{
    large=!large;
    byId('expand').textContent=large?'Réduire':'Agrandir';
    byId('expand').setAttribute('aria-pressed',String(large));
    redraw();
  };
  window.addEventListener('resize',()=>{cancelAnimationFrame(update);update=requestAnimationFrame(redraw);});
  function controller(){
    request?.abort();
    request=new AbortController();
    return request;
  }
  async function plot(){
    cleanGraph();
    const key=series.value,task=controller();
    const option=series.selectedOptions[0];
    unit=option.dataset.unit;
    byId('metric').textContent=option.textContent+(unit?' · '+unit:'');
    byId('empty').textContent='Lecture de l’historique…';
    for(const button of byId('overview').querySelectorAll('button'))button.setAttribute('aria-pressed',String(button.dataset.key===key));
    try{
      values=seriesData(await get(section+'/'+key+'/'+period.value,task));
      if(!values.points.length){byId('empty').textContent='Aucun relevé sur cette période.';return;}
      byId('empty').textContent='';
      byId('legend').textContent=stamp(values.from)+' – '+stamp(values.to-1)+' · '+zone+
        (values.points.some(p=>p[1])?' · Moyennes horaires et étendue min.–max. Les heures incomplètes restent isolées.':' · Les interruptions de mesure restent visibles.');
      offset=0;
      // Seule une nouvelle série repart de la dernière mesure.
      const cursor=byId('cursor');
      cursor.max=String(values.points.length-1);
      cursor.value=cursor.max;
      graph.hidden=false;
      redraw();
    }catch(error){
      if(task!==request||refused(error.status))return;
      byId('empty').textContent='Historique indisponible.';
    }
  }
  const reasons={standby:'En veille',missing:'Absent',unavailable:'Inaccessible',timeout:'Délai dépassé',denied:'Accès refusé',unsupported:'Non pris en charge',stale:'Périmé',unknown:'Inconnu'};
  const issue=key=>Object.hasOwn(reasons,key)?reasons[key]:'Indisponible';
  function hardware(host){
    const board=byId('hardware'),boot=byId('boot'),link=byId('link-state'),channels=byId('channels');
    for(const node of [channels,boot,link])node.replaceChildren();
    board.hidden=section!=='cpu'||!host;
    link.hidden=section!=='network'||!host;
    if(!link.hidden){
      const label={up:'Active',down:'Inactive',dormant:'En attente',lowerlayerdown:'Liaison sous-jacente inactive'};
      link.textContent='Interface physique · '+(label[host.link?.Ok]||issue(host.link?.Err||host.state));
    }
    if(board.hidden)return;
    const age=host.uptime?.Ok;
    boot.textContent=Number.isSafeInteger(age)?'Dernier démarrage estimé le '+stamp(host.at-age)+' · Relevé du '+stamp(host.at):
      'Depuis le démarrage · '+issue(host.uptime?.Err||host.state);
    for(const ch of host.sensors?.Ok||[]){
      const row=el('tr',channels),fan=ch.kind==='fan';
      const name=ch.kind==='package'?'Processeur':(fan?'Ventilateur ':'Température ')+ch.chip+' · '+ch.channel;
      el('td',row,name);
      el('td',row,Number.isInteger(ch.value?.Ok)?format(ch.value.Ok/(fan?1:1000),fan?'tr/min':'°C'):issue(ch.value?.Err));
    }
    if(!channels.children.length)el('td',el('tr',channels),issue(host.sensors?.Err||host.state)).colSpan=2;
  }
  function cards(view,options){
    hardware(view.host);
    const overview=byId('overview');
    overview.replaceChildren();
    const drives=byId('drives');
    drives.replaceChildren();
    const md=section==='raid';
    const standalone=section==='storage' && !view.raid_declare && view.disks?.length>0;
    byId('inventory').hidden=!md && !standalone;
    byId('md-column').hidden=!md;
    const smartDate=byId('smart-date');
    smartDate.replaceChildren();
    if(section==='raid'){
      const state={healthy:'Fonctionnel',degraded:'Dégradé',offline:'Hors ligne',warning:'À vérifier',busy:'Opération en cours'};
      el('strong',el('article',overview,'État du RAID'),state[view.raid]||'Inconnu');
    }
    if(md || standalone){
      const samples=(view.disks||[]).map(d=>d.smartAt).filter(t=>Number.isSafeInteger(t)&&t>0&&t<=view.now);
      if(samples.length)smartDate.textContent='Dernière mesure SMART le '+stamp(Math.max(...samples))+' · '+zone;
      const labels={sync:'Synchronisé',missing:'Absent',pending:'En attente',spare:'Réserve',fault:'Défaillant'};
      for(const [i,disk] of (view.disks||[]).entries()){
        const row=el('tr',drives);
        el('th',row,disk.display || (disk.slot?'Emplacement '+disk.slot:'Disque '+(i+1))).scope='row';
        if(md)el('td',row,labels[disk.state]||'Inconnu');
        el('td',row,disk.ok===false?'Échec':disk.ok===true?'Réussi':issue(disk.smart));
        el('td',row,format(disk.temp,'°C'));
        el('td',row,format(disk.size,'Gio'));
      }
      if(!drives.children.length)el('td',el('tr',drives),'Aucune mesure disque disponible.').colSpan=5;
    }
    byId('containers').hidden=section!=='docker';
    if(section==='docker'){
      const input=byId('filter'),body=byId('inventory-rows');
      const list=view.containers;
      const states={running:'En cours',exited:'Arrêté',restarting:'Redémarrage',removing:'Retrait',dead:'En échec',paused:'En pause',created:'Créé'};
      input.disabled=!Array.isArray(list);
      input.value='';
      input.oninput=()=>{
        body.replaceChildren();
        const rows=filtered(list||[],input.value);
        byId('coverage').textContent=input.disabled?'Inventaire indisponible.':
          rows.length+' sur '+view.values.total+(list.length<view.values.total?' · Inventaire partiel':'');
        for(const item of rows){
          const row=el('tr',body);
          for(const cell of [item.name,states[item.state],item.health===false?'Échec':item.health===true?'Sain':'Inconnue',
             item.image,item.ports?.join(', ')])el('td',row,cell||'—');
        }
      };
      input.oninput();
    }
    const leading={docker:['running','total'],cpu:['busy','temperature','load1','load5'],ram:['percent','used','free','swap'],
      storage:['root','home','data','read','write'],raid:['synced','read','write'],network:['rx','tx','rx_bytes','tx_bytes']};
    for(const key of leading[section]){
      if(!options[key])continue;
      const [name,u]=options[key];
      const button=el('button',overview,name);
      button.type='button';
      button.dataset.key=key;
      el('strong',button,view.issues?.[key]?issue(view.issues[key]):format(view.values[key],u));
      button.onclick=()=>{series.value=key;plot();};
    }
  }
  async function load(){
    if(document.hidden)return hide();
    const id=location.hash.slice(1);
    const next=Object.hasOwn(sections,id)?id:'cpu';
    hide();
    const old=section===next ? selected : '';
    selected='';
    section=next;
    const task=controller();
    const started=performance.now();
    status.textContent='Lecture des mesures…';
    try{
      const data=await get(section,task);
      const left=Math.floor(data.reste_ms-(performance.now()-started));
      if(!(left>0&&left<=300000))return refused(401);
      timer=setTimeout(()=>{
        hide();
        status.textContent='Vue privée masquée. Actualisez pour vérifier votre session.';
      },left);
      monitor.style.setProperty('--series',colors[section]);
      const nav=byId('sections');
      nav.replaceChildren();
      for(const [name,label] of Object.entries(sections)){
        if((name==='raid'&&!data.raid_declare)||(name==='docker'&&!data.docker))continue;
        const link=el('a',nav,label);
        link.href='#'+name;
        if(name===section)link.setAttribute('aria-current','page');
      }
      const host=section==='storage' && data.volumes;
      const options=host?{}:{...metrics[section]};
      if(host)for(const key of ['root','home','data']){
        const name=host[key];
        if(typeof name!=='string') continue;
        options[key]=[name,'%'];
        for(const [suffix,unit] of [['free','libre'],['used','utilisé'],['total','capacité']])
          options[key+'_'+suffix]=[name+' · '+unit,'Gio'];
        if(key!==data.volume_raid)for(const [suffix,[label,unit]] of Object.entries(io))
          options[key+'_'+suffix]=[name+' · '+label,unit];
      }
      if(section==='cpu')for(let i=0;i<32;i++){
        const key='core'+i;
        if(Object.hasOwn(data.values,key)||key===old)options[key]=['Cœur '+i,'%'];
      }
      series.replaceChildren();
      for(const [key,[label,u]] of Object.entries(options)){
        const option=el('option',series,label);
        option.value=key;
        option.dataset.unit=u;
      }
      if(old&&Object.hasOwn(options,old))series.value=old;
      else if(!Number.isFinite(data.values[series.value]))series.value=Object.keys(options).find(key=>Number.isFinite(data.values[key]))||series.value;
      byId('source').textContent=host?'Capacités mesurées par Next Sonde. E/S du bloc vérifié uniquement.'+
        (Object.hasOwn(host,data.volume_raid)?' E/S de '+host[data.volume_raid]+' dans RAID.':''):origins[section];
      status.textContent=data.at?'Relevé du '+stamp(data.at)+' · '+zone:'Mesures actuelles indisponibles.';
      if(Number.isFinite(data.expires))expiry=setTimeout(()=>{
        cards({values:{}},options);
        status.textContent='Relevé périmé. Actualisez pour vérifier la disponibilité.';
      },Math.max(0,(data.expires-data.now)*1000-(performance.now()-started)));
      cards(data,options);
      monitor.hidden=false;
      await plot();
    }catch(error){
      if(task!==request||refused(error.status))return;
      hide();
      status.textContent='Monitoring indisponible. Réessayez dans quelques instants.';
    }
  }
  period.onchange=series.onchange=plot;
  byId('refresh').onclick=load;
  window.addEventListener('hashchange',load);
  window.addEventListener('pagehide',hide);
  window.addEventListener('pageshow',e=>{if(e.persisted&&!document.hidden)load();});
  document.addEventListener('visibilitychange',()=>document.hidden?hide():load());
  if(!document.hidden)load();
}
if(typeof document!=='undefined')install();
