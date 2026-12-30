import {activityMap} from '/portal/components.js';
import {readingDay} from '/portal/media.js';

export const showReading = true;
export const allowEmpty = true;

export const openLabel = 'Ouvrir Tautulli';

export function detailView({x,list,element,content,data}) {
  const history=x??{};
  const end=Object.keys(history).sort().at(-1);
  const date=new Date(end ?? readingDay(data?.timestamp) ?? readingDay(Math.floor(Date.now()/1000)));
  activityMap({list,element,content,history,date,
    formatCount:n=>n.toLocaleString('fr-FR')+(n>1?' lectures':' lecture')});
}
