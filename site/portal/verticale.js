// La même suite logique de 37 objets suit l’ordre de lecture. L’indice 18
// devient la troisième case de la cinquième ligne, au centre de la ruche.
const tailles=Object.freeze([3,4,5,4,5,4,5,4,3]);
export function repartirTelephone(rangs) {
  const cases=rangs.flat();
  if(cases.length!==37)throw new RangeError('La grille attend 37 cases');
  return tailles.map(taille=>cases.splice(0,taille));
}
