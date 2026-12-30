// Une seule publication pour les deux architectures. Changer les bases ou
// l’archive requiert de recouper les relevés de tools/sources et licenses/rust.
export const repository = 'mcflykid/next-portail';
export const source = Object.freeze({
  name:'alpine-3.24.4-sources.tar',
  bytes:82585600,
  sha256:'36b766d8b177c258fb621fe93cf2f6eddfdccdd82ff4adb751f2d0b57b40fdd3',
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
