// La roue et les cadrans locaux restent présents sans liaison de gestion.
const cadrans=[
  [
    "clock",
    "Horloge",
    "#ffffff",
    "<circle cx=\"32\" cy=\"32\" r=\"30\"/>"
  ],
  [
    "weather",
    "Météo",
    "#93dbff",
    "<path d=\"M18 42a11 11 0 0 1-1-22 16 16 0 0 1 31 2 10 10 0 0 1-1 20Z\"/>"
  ],
  [
    "alerts",
    "Alertes",
    "#a9b6c8",
    "<path d=\"M32 7v4M17 27a15 15 0 0 1 30 0c0 11 6 13 6 16a3 3 0 0 1-3 3H14a3 3 0 0 1-3-3c0-3 6-5 6-16ZM26 53a7 7 0 0 0 12 0M13 11a25 25 0 0 0-6 12M51 11a25 25 0 0 1 6 12\"/>"
  ],
  [
    "settings",
    "Réglages",
    "#ffd54a",
    "<path d=\"M28.2 8 35.8 8 36.5 14.7A17.9 17.9 0 0 1 41.1 16.6L46.3 12.3 51.7 17.7 47.4 22.9A17.9 17.9 0 0 1 49.3 27.5L56 28.2 56 35.8 49.3 36.5A17.9 17.9 0 0 1 47.4 41.1L51.7 46.3 46.3 51.7 41.1 47.4A17.9 17.9 0 0 1 36.5 49.3L35.8 56 28.2 56 27.5 49.3A17.9 17.9 0 0 1 22.9 47.4L17.7 51.7 12.3 46.3 16.6 41.1A17.9 17.9 0 0 1 14.7 36.5L8 35.8 8 28.2 14.7 27.5A17.9 17.9 0 0 1 16.6 22.9L12.3 17.7 17.7 12.3 22.9 16.6A17.9 17.9 0 0 1 27.5 14.7Z\"/><circle cx=\"32\" cy=\"32\" r=\"8\"/>"
  ]
];
export function completer(modules,widgets) {
  // Le calendrier partage le module Horloge et son minuteur.
  function passif(id,name){
    modules.push({id,name,dial:[id,name,'#ffd54a',''],informative:true});
    widgets.set(id,{passive:true,refresh(){}});
  }
  passif('date','Date');
  const native=modules.some(m=>m.id==='cpu' && m.monitoring===true);
  if(native) {
    passif('sun','Soleil');
    passif('moon','Lune');
    passif('tonight','Ce soir');
    const energy=modules.find(m=>m.id==='myelectricaldata');
    if(energy) energy.direct=true;
  }
  for(const dial of cadrans) {
    const [id,name]=dial;
    const source=modules.find(m=>m.id===id);
    if(!source) modules.push({id,name,dial});
    else if(!source.dial)source.dial=dial;
    if(id==='weather' && native) (source??modules.at(-1)).informative=true;
    if(id==='clock' && !source)widgets.set(id,{passive:true});
    if(id==='settings')widgets.set(id,{
      allowEmpty:true,refresh(){},
      detailView({line}) {line('Accès non configuré')}
    });
  }
}
