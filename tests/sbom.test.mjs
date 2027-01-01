import assert from 'node:assert/strict';
import {spawnSync} from 'node:child_process';
import {createHash} from 'node:crypto';
import {copyFileSync,mkdirSync,mkdtempSync,readFileSync,rmSync,symlinkSync,writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join,resolve} from 'node:path';
import test from 'node:test';
import {pathToFileURL} from 'node:url';
import {checkSBOM} from '../scripts/sbom.mjs';

const program = resolve('scripts/sbom.mjs');
const arch = 'arm64', config = 'sha256:'+'1'.repeat(64), revision = '2'.repeat(40), version = '0.2.0';
const layer = 'sha256:'+'3'.repeat(64);
const proof = {arch,config,revision,version,layer};
const args = [arch,config,revision,version];
const marker = 'private-sentinel-test';
const sha = data=>createHash('sha256').update(data).digest('hex');
const bytes = data=>Buffer.from(JSON.stringify(data)+'\n');
const digest = '4'.repeat(64);
const purl = referenceLocator=>({referenceType:'purl',referenceCategory:'PACKAGE-MANAGER',referenceLocator});

// Les métadonnées et les liens sont fictifs. Seuls les inventaires publics des
// paquets proviennent des notices. Aucune archive du banc n’entre dans les tests.
function fixture(architecture=arch,probe=false) {
  const name = (probe?'next-sonde-':'next-portail-')+architecture;
  const root = {name,SPDXID:'SPDXRef-DocumentRoot-Image-'+name,primaryPackagePurpose:'CONTAINER',
    versionInfo:[version,revision,config.slice(7)].join('-'),
    checksums:[{algorithm:'SHA256',checksumValue:digest}],
    externalRefs:[purl('pkg:oci/'+name+'@sha256%3A'+digest+'?arch='+architecture)]};
  const binary = {fileName:'usr/local/bin/next-portal',SPDXID:'SPDXRef-File-usr-local-bin-next-portal-0123456789abcdef',
    comment:'layerID: '+layer,checksums:[{algorithm:'SHA1',checksumValue:'0'.repeat(40)}]};
  if(probe){
    binary.fileName='usr/local/bin/next-sonde';
    binary.SPDXID=binary.SPDXID.replace('next-portal','next-sonde');
  }
  const apk = {fileName:'lib/apk/db/installed',SPDXID:'SPDXRef-File-apk'};
  const caddy = {fileName:'usr/bin/caddy',SPDXID:'SPDXRef-File-caddy'};
  const doc = {spdxVersion:'SPDX-2.3',dataLicense:'CC0-1.0',name,SPDXID:'SPDXRef-DOCUMENT',
    documentNamespace:'https://anchore.com/syft/image/'+name+'-63a91df4-55c7-4c5f-9cbc-4c8832a9eb2a',
    creationInfo:{licenseListVersion:'3.29',creators:['Organization: Anchore, Inc','Tool: syft-1.58.0'],
      created:'2026-01-21T12:34:56Z'},
    packages:[root],files:probe?[binary,apk]:[binary,apk,caddy],hasExtractedLicensingInfos:[],relationships:[]};
  const link = (a,b,kind)=>doc.relationships.push({
    spdxElementId:a.SPDXID,relatedSpdxElement:b.SPDXID,relationshipType:kind});
  link(doc,root,'DESCRIBES');
  for (const file of doc.files) link(root,file,'CONTAINS');
  function add(name,versionInfo,source,checksum) {
    const item = {name,versionInfo,SPDXID:'SPDXRef-Package-'+doc.packages.length,
      sourceInfo:source === apk ? 'acquired package info from APK DB: /lib/apk/db/installed' :
        'acquired package info from go module information: /usr/bin/caddy'};
    if (checksum) item.checksums = [{algorithm:'SHA256',checksumValue:checksum}];
    doc.packages.push(item);
    link(root,item,'CONTAINS');
    link(item,source,'OTHER');
  }
  if(probe){
    for(const row of readFileSync('tools/sources/sonde/packages.tsv','utf8').trimEnd().split('\n')){
      const [key,number]=row.split('\t');
      add(key,number,apk);
    }
    assert.equal(doc.packages.length,20);
    return doc;
  }
  const alpine = readFileSync('licenses/alpine-3.24.4-NOTICE.txt','utf8').split('\n\n')
    .find(block=>block.startsWith('alpine-baselayout\t'));
  for (const row of alpine.split('\n')) {
    const [key,number] = row.split('\t');
    add(key,number,apk);
  }
  const modules = readFileSync('licenses/caddy-go.txt','utf8').split('\n').filter(line=>line.startsWith('@ '));
  for (const row of modules) {
    const [,key,number,,sum] = row.split(' ');
    if (key === 'go') add('stdlib',number,caddy);
    else add(key,number,caddy,Buffer.from(sum.slice(3),'base64').toString('hex'));
  }
  add('caddy','v0.0.0-20261104230511-0d98caea58f7',caddy);
  assert.equal(doc.packages.length,182);
  return doc;
}

const approved = {
  arm64:'b794465397c05e00435bf5b976c5e74304fd96ab5e2c312515f6d09e224b31ca',
  amd64:'9a6aef67164db5dfb97be294e0ca8e54aeec54bcf14ec3e8829f5378ae295888',
};

for (const architecture of ['amd64','arm64']) {
  test('Sonde • rapport, programme et inventaire distincts · '+architecture,()=>{
    const profiles={
      amd64:'4f52b8d1227f80b71e55020ec9e4c0d892dadd7737517e31e37913101a340f9e',
      arm64:'2baa42128bc72445b5e53a6ef363c967bd479489fc1e95ad8f0d15997821debb'
    };
    const doc=fixture(architecture,true),data=bytes(doc),proofHere={...proof,arch:architecture,probe:true};
    assert.equal(checkSBOM(data,proofHere,profiles),'sbom=sha256:'+sha(data));
    assert.throws(()=>checkSBOM(data,{...proofHere,probe:false},profiles));
    assert.throws(()=>checkSBOM(bytes(fixture(architecture)),proofHere,approved));
    doc.packages.find(pkg=>pkg.name==='smartmontools').versionInfo='7.4-r1';
    assert.throws(()=>checkSBOM(bytes(doc),proofHere,profiles));
  });
  test('le résultat est exclusivement le SHA-256 des octets reçus · '+architecture,()=>{
    const data = bytes(fixture(architecture));
    assert.equal(checkSBOM(data,{...proof,arch:architecture},approved),'sbom=sha256:'+sha(data));
  });
}

test('la date, le numéro du document, le binaire et la configuration peuvent évoluer ensemble',()=>{
  const doc = fixture();
  const next = {...proof,config:'sha256:'+'5'.repeat(64),revision:'a'.repeat(40),
    version:'0.3.0',layer:'sha256:'+'6'.repeat(64)};
  doc.creationInfo.created = '2026-02-01T00:00:00Z';
  doc.documentNamespace = doc.documentNamespace.replace('63a91df4','93acb27e');
  const root = doc.packages[0];
  root.versionInfo = next.version+'-'+next.revision+'-'+next.config.slice(7);
  root.checksums[0].checksumValue = '7'.repeat(64);
  root.externalRefs[0].referenceLocator = root.externalRefs[0].referenceLocator.replace(digest,'7'.repeat(64));
  doc.files[0].comment = 'layerID: '+next.layer;
  doc.files[0].SPDXID = doc.files[0].SPDXID.replace('0123456789abcdef','a'.repeat(16));
  doc.relationships[1].relatedSpdxElement = doc.files[0].SPDXID;
  const data = bytes(doc);
  assert.equal(checkSBOM(data,next,approved),'sbom=sha256:'+sha(data));
});

const pkg = (doc,name)=>doc.packages.find(item=>item.name === name);
for (const [label,change] of [
  ['créateur étranger',d=>d.creationInfo.creators.push(marker)],
  ['date impossible',d=>d.creationInfo.created='2026-02-30T12:00:00Z'],
  ['date contenant du texte',d=>d.creationInfo.created=[d.creationInfo.created]],
  ['espace de noms privé',d=>d.documentNamespace='https://example.invalid/'+marker],
  ['UUID arbitraire',d=>d.documentNamespace=d.documentNamespace.replace('63a91df4',marker)],
  ['champ supplémentaire',d=>d.notes=marker],
  ['version de la source',d=>d.packages[0].versionInfo+='-autre'],
  ['mauvais conteneur',d=>d.packages[0].name='autre'],
  ['empreinte OCI désaccordée',d=>d.packages[0].checksums[0].checksumValue='f'.repeat(64)],
  ['format OCI incorrect même répété',d=>{
    d.packages[0].checksums[0].checksumValue = marker;
    d.packages[0].externalRefs[0].referenceLocator = d.packages[0].externalRefs[0].referenceLocator.replace(digest,marker);
  }],
  ['paramètre de référence OCI',d=>d.packages[0].externalRefs[0].referenceLocator+='&url='+marker],
  ['plateforme OCI',d=>d.packages[0].externalRefs[0].referenceLocator=d.packages[0].externalRefs[0].referenceLocator.replace('arch=arm64','arch=amd64')],
  ['seconde référence OCI',d=>d.packages[0].externalRefs.push(purl(marker))],
  ['seconde empreinte racine',d=>d.packages[0].checksums.push({algorithm:'SHA256',checksumValue:marker})],
  ['deux racines',d=>d.packages.push(d.packages[0])],
  ['paquet Alpine manquant',d=>d.packages.splice(1,1)],
  ['deux paquets de même nom',d=>d.packages[1].name=d.packages[2].name],
  ['version de musl',d=>pkg(d,'musl').versionInfo='1.0.0'],
  ['version de Caddy',d=>pkg(d,'github.com/caddyserver/caddy/v2').versionInfo='v2.11.8'],
  ['version de Go',d=>pkg(d,'stdlib').versionInfo='go1.1.1'],
  ['empreinte de module incorrecte',d=>pkg(d,'cel.dev/expr').checksums[0].checksumValue='0'.repeat(64)],
  ['paquet hors inventaire',d=>d.packages.push({name:marker})],
  ['chemin de relevé détourné',d=>d.packages[1].sourceInfo='/home/'+marker],
  ['donnée privée dans un paquet',d=>d.packages[1].description=marker],
  ['licence étrangère',d=>d.hasExtractedLicensingInfos.push({extractedText:marker})],
  ['fichier étranger',d=>d.files.push({fileName:marker})],
  ['chemin du binaire',d=>d.files[0].fileName='usr/bin/next-portal'],
  ['source du binaire',d=>d.files[0].comment='layerID: '+config],
  ['identifiant du binaire même répété',d=>d.relationships[1].relatedSpdxElement=d.files[0].SPDXID=marker],
  ['binaire sans lien',d=>d.relationships.splice(1,1)],
  ['lien contradictoire du binaire',d=>d.relationships[1].spdxElementId=d.packages[1].SPDXID],
  ['relation étrangère',d=>d.relationships.push({comment:marker})],
  ['lien dupliqué',d=>d.relationships.push(d.relationships[1])],
  ['paquet détaché',d=>d.relationships.splice(4,1)],
  ['fichier de preuve détourné',d=>d.relationships[5].relatedSpdxElement=d.files[2].SPDXID],
]) test('refus · '+label,()=>{
  const doc = fixture();
  change(doc);
  assert.throws(()=>checkSBOM(bytes(doc),proof,approved));
});

test('la plateforme, la révision, la version, la configuration et la couche doivent concorder',()=>{
  const data = bytes(fixture());
  for (const bad of [{arch:'amd64'},{revision:'d'.repeat(40)},{version:'1.0.1'},{layer:config},{config:layer},
    {layer:undefined},{version:'00.2.0'},{arch:'x64'},{config:config.slice(7)}]) {
    assert.throws(()=>checkSBOM(data,{...proof,...bad},approved));
  }
});

test('octets tronqués et clés dupliquées, y compris dans les références, sont refusés',()=>{
  const raw = bytes(fixture()).toString();
  for (const text of [raw.slice(0,-2),raw+raw,'\ufeff'+raw,raw.replace('next-portail','next-\\u0070ortail'),
    raw.replace('{','{"name":"'+marker+'",'),
    raw.replace('"checksumValue":','"checksumValue":"'+marker+'","checksumValue":')]) {
    assert.throws(()=>checkSBOM(Buffer.from(text),proof,approved));
  }
});

function workspace(t) {
  const dir = mkdtempSync(join(tmpdir(),'next-spdx-'));
  t.after(()=>rmSync(dir,{recursive:true,force:true}));
  return {dir,file:join(dir,marker+'.json')};
}

function refused(input,env={SBOM_BINARY_LAYER:layer}) {
  const result = spawnSync(process.execPath,[program,...input],{env,encoding:'utf8',timeout:5000});
  assert.ifError(result.error);
  assert.equal(result.signal,null);
  assert.equal(result.status,1);
  assert.equal(result.stdout,'');
  assert.match(result.stderr,/^SBOM [^\n]+\.\n$/);
  for (const hidden of [marker,program,...input.filter(s=>s.length>20)]) {
    assert.ok(!result.stderr.includes(hidden));
  }
}

test('la commande refuse un chemin absent ou non ordinaire sans afficher le chemin', t=>{
  const {dir,file} = workspace(t);
  refused([file,...args]);
  refused([dir,...args]);
  symlinkSync(program,file);
  refused([file,...args]);
});

test('la commande refuse un relevé illisible ou étranger sans en imprimer le contenu', t=>{
  const {file} = workspace(t);
  for (const data of ['',Buffer.of(0xff),'{'+marker,JSON.stringify({name:marker}), '[]',Buffer.alloc(2*1024*1024+1)]) {
    writeFileSync(file,data);
    refused([file,...args]);
  }
});

test('la commande exige les cinq arguments, la couche et les inventaires approuvés', t=>{
  const {file} = workspace(t);
  writeFileSync(file,bytes(fixture()));
  refused([file,...args.slice(0,3)]);
  refused([file,...args,marker]);
  refused([file,...args],{});
  refused([file,...args]);
});

test('un autre ordre des paquets et liens ne modifie pas le périmètre contrôlé',()=>{
  const doc = fixture();
  const original = bytes(doc);
  doc.packages.reverse();
  doc.relationships.reverse();
  doc.files.reverse();
  const reordered = bytes(doc);
  assert.notEqual(sha(original),sha(reordered));
  assert.equal(checkSBOM(reordered,proof,approved),'sbom=sha256:'+sha(reordered));
});

test('la duplication d’une empreinte OCI nulle dans le PURL ne la rend pas valable',()=>{
  const doc = fixture();
  doc.packages[0].checksums[0].checksumValue = '0'.repeat(64);
  doc.packages[0].externalRefs[0].referenceLocator =
    doc.packages[0].externalRefs[0].referenceLocator.replace(digest,'0'.repeat(64));
  assert.throws(()=>checkSBOM(bytes(doc),proof,approved));
});

for (const [label,invalid] of [
  ['version non canonique',{version:'00.2.0'}],
  ['révision abrégée',{revision:'123abcd'}],
  ['révision nulle',{revision:'0'.repeat(40)}],
  ['configuration sans algorithme',{config:config.slice(7)}],
  ['configuration nulle',{config:'sha256:'+'0'.repeat(64)}],
  ['couche tronquée',{layer:layer.slice(0,-1)}],
  ['couche nulle',{layer:'sha256:'+'0'.repeat(64)}],
]) test('les paramètres concordants restent invalides · '+label,()=>{
  const doc = fixture();
  const expected = {...proof,...invalid};
  doc.packages[0].versionInfo = [expected.version,expected.revision,expected.config.slice(7)].join('-');
  doc.files[0].comment = 'layerID: '+expected.layer;
  assert.throws(()=>checkSBOM(bytes(doc),expected,approved));
});

test('les deux notices restent scellées, même en dehors de leur tableau de versions',async t=>{
  const {dir} = workspace(t);
  const notices = ['licenses/alpine-3.24.4-NOTICE.txt','licenses/caddy-go.txt'];
  mkdirSync(join(dir,'scripts'));
  mkdirSync(join(dir,'licenses'));
  for (const file of ['scripts/sbom.mjs','scripts/distribution.mjs',...notices]) {
    copyFileSync(file,join(dir,file));
  }
  const isolated = await import(pathToFileURL(join(dir,'scripts/sbom.mjs')).href);
  const data = bytes(fixture());
  assert.equal(isolated.checkSBOM(data,proof,approved),'sbom=sha256:'+sha(data));
  for (const file of notices) {
    writeFileSync(join(dir,file),marker+'\n',{flag:'a'});
    assert.throws(()=>isolated.checkSBOM(data,proof,approved));
    copyFileSync(file,join(dir,file));
  }
});
