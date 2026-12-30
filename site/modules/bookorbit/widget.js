import {importShared} from '/portal/cache.js';
const {cards,detailKey,showReading,allowEmpty,sheetName,reuseSheet,onClose,onError} =
  await importShared('/modules/additions/widget.js');
export {detailKey,showReading,allowEmpty,sheetName,reuseSheet,onClose,onError};

export const openLabel='Ouvrir BookOrbit';
export const detailView=cards('BD','Comics','Livres','Manga');
