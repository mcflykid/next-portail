export const slot=2;
export const readingSource = 'system';

export function footerView({data, stamp, footer, readingTime}) {
  const charge=data.system.history?.at(-1)?.[0] ?? stamp;
  readingTime(footer,charge);
}

export function detailView({ x, chart, format }) {
  chart({value:x.ram,points:x.history,field:2,critical:90,
    title:x.total?format(x.used)+' Go utilisés sur '+format(x.total)+' Go':'Mémoire utilisée',
    hint:x.free!=null?format(x.free)+' Go disponibles':''});
}
