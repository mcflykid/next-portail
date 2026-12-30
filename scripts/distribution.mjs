// Une seule publication pour les deux architectures. Changer les bases ou
// l’archive requiert de recouper les relevés de tools/sources et licenses/rust.
export const repository = 'mcflykid/next-portail';
export const source = Object.freeze({
  name:'alpine-3.24.4-sources.tar',
  bytes:82585600,
  sha256:'36b766d8b177c258fb621fe93cf2f6eddfdccdd82ff4adb751f2d0b57b40fdd3',
});
// Les quatre volumes hors ligne sont les seuls WebP du contexte et de l’image.
export const artworkDigests = Object.freeze({
  'site/portal/boitier-bluray.webp':'bb05d1e35e85df8acdbfc42557a5781f72b69ec51d304278a7000caac9036e0f',
  'site/portal/boitier-cd.webp':'a48685785038bcf746985e8f773c37c3c316e5c1d2d0ce81bf39a6e6fc697963',
  'site/portal/boitier-dvd.webp':'abc1077a85ce7c95d22b452d42dd512de8db72cd63ab7133a01c9592bd0a5469',
  'site/portal/boitier-livre.webp':'c58ffc24a327efc4ec0f161320fd97429e952de9465e54d0222185107134517e'
});
export const noticeDigests = Object.freeze({
  'licenses/alpine-3.24.4-NOTICE.txt':'d23ed663c769c640c2a30ecea7e3d9f9313b6b1b666a943efa5687f9beb27a88',
  'licenses/caddy-go.txt':'b61ef67bff95d57a38b1e14abf873407944bebace21c0a7a3a6e96158f82d8e1',
  'licenses/rust/rust-runtime.txt':'a87e654e7ba4c2ac8a66cccde0bf786314fc9dc69b399cbc4b5ebfbc09b6750d',
});

export function releaseURL(version) {
  if (typeof version !== 'string' || !/^(?:0|[1-9]\d*)(?:\.(?:0|[1-9]\d*)){2}$/.test(version)) {
    throw new Error('Version de distribution invalide');
  }
  return 'https://github.com/' + repository + '/releases/download/v' + version + '/' + source.name;
}
