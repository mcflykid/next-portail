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

let ramTimer, free = false;
export function dialView({button, d, panel, usageColor}) {
  const system=d.system;
  clearInterval(ramTimer);
  const used = system?.ram;
  const valid = Number.isFinite(used) && used >= 0 && used <= 100;
  function show() {
    const value = valid ? Math.round(free ? 100 - used : used) : 0;
    const label = valid && free ? 'RAM libre' : 'RAM';
    button.querySelector('b').textContent = valid ? value + '%' : '—';
    button.querySelector('.caption').textContent = label;
    button.style.setProperty('--part', value + '%');
    button.style.setProperty('--hi', valid ? usageColor(used) : '#92a0b0');
    button.setAttribute('aria-label', [free && valid ? 'RAM libre' : 'RAM utilisée', valid ? value + '%' : 'indisponible', button.title].filter(Boolean).join(' · '));
  }
  show();
  if (valid && !document.hidden) ramTimer = setInterval(() => {
    if (document.hidden || panel.open || button.matches(':hover, :focus-visible')) return;
    free = !free;
    show();
  }, 5000);
}
export function suspend() { clearInterval(ramTimer) }
