// Relier les contrôles au programme et aux octets réellement construits.
// Aucune exécution de commande, aucun accès au réseau ni lecture de jeton.
import {accessSync, constants, existsSync, lstatSync, readFileSync, realpathSync} from 'node:fs';
import {basename, isAbsolute} from 'node:path';
import {pathToFileURL} from 'node:url';
import {releaseURL} from './distribution.mjs';
import {readArchive, scanImage} from './image-scan.mjs';
import {localImage} from './promotion.mjs';

function check(ok) {
  if (!ok) throw new Error('Preuves incomplètes ou contradictoires');
}

export function imageProof({scan,build,inspection,arch,revision,version,probe=false}) {
  check(typeof revision === 'string' && typeof version === 'string');
  const {id,config} = localImage(build,inspection,arch,revision,version);
  check(scan.arch === arch && scan.config === config && scan.layers === (probe ? 4 : 11) &&
    scan.labels['org.opencontainers.image.revision'] === revision &&
    scan.labels['org.opencontainers.image.version'] === version);
  const root = inspection[0].RootFS;
  check(root?.Type === 'layers' && Array.isArray(root.Layers) && root.Layers.length === scan.layers &&
    scan.ids.length === scan.layers && root.Layers.every((id,index)=>id === scan.ids[index]));
  // Docker classique exporte la configuration et les empreintes des couches
  // sans descripteur d’image. Le magasin OCI expose aussi le manifeste natif.
  const local = inspection[0].Descriptor;
  const manifest = scan.manifest;
  if (local) check(manifest && manifest.digest === id);
  if (scan.legacyExport) {
    // Docker 28 avec overlay2 annonce l’ID de configuration à la construction.
    // Le manifeste OCI est créé à l’export et vérifié avec ses fiches v1.
    check(manifest && manifest.digest !== config && !local && !build['containerimage.descriptor'] &&
      id === config && build['containerimage.digest'] === config);
  } else if (manifest) {
    check(manifest.digest === build['containerimage.digest']);
    for (const other of [local,build['containerimage.descriptor']]) {
      if (other) check(manifest.mediaType === other.mediaType && manifest.size === other.size);
    }
  }
  // Le binaire est seul dans la couche qui suit le socle vérifié.
  return {id,config,layers:scan.layers,binary_layer:scan.ids[probe ? 2 : 5]};
}

const read = file => JSON.parse(readFileSync(file,'utf8'));
function application(file) {
  const data = read(file);
  check(typeof data.resolve?.root === 'string' && data.resolve.root.trim().length);
  const found = data.packages.filter(pkg => pkg.id === data.resolve.root);
  check(found.length === 1 && Array.isArray(data.workspace_members) &&
    data.workspace_members.includes(found[0].id) && found[0].name === 'next-portal');
  releaseURL(found[0].version);
  return found[0];
}

function binary(metadata,output) {
  const pkg = application(metadata);
  const records = readFileSync(output,'utf8').trimEnd().split('\n').map(line=>JSON.parse(line));
  check(records.at(-1)?.reason === 'build-finished' && records.at(-1).success === true &&
    !records.slice(0,-1).some(row=>row.reason === 'build-finished'));
  const programs = records.filter(row => row.reason === 'compiler-artifact' && row.package_id === pkg.id &&
    row.target.name === pkg.name && Array.isArray(row.target.kind) &&
    row.target.kind.length === 1 && row.target.kind[0] === 'bin');
  check(programs.length === 1);
  const {executable:file,profile,filenames,manifest_path:manifest} = programs[0];
  check(profile?.test === false && Array.isArray(filenames) && filenames.includes(file) &&
    typeof manifest === 'string' && isAbsolute(manifest) && manifest === pkg.manifest_path);
  check(isAbsolute(file) && basename(file) === pkg.name && !/[\r\n]/.test(file) && lstatSync(file).isFile());
  accessSync(file,constants.X_OK);
  return file;
}

function main([mode,...args]) {
  if (mode === 'binary' && args.length === 2) return binary(...args);
  if (mode === 'version' && args.length === 1) return application(args[0]).version;
  const probe=args[0]==='--sonde';
  if(probe)args.shift();
  check(['image','id'].includes(mode) && args.length === 6);
  const [tar,build,inspect,arch,revision,version] = args;
  const proof = imageProof({probe,scan:scanImage(readArchive(tar),undefined,probe),build:read(build),inspection:read(inspect),
    arch,revision,version});
  return mode === 'id' ? proof.id : Object.entries(proof).map(([key,value])=>key+'='+value).join('\n');
}

const entry = process.argv[1];
if (import.meta.main ?? (entry && existsSync(entry) && import.meta.url === pathToFileURL(realpathSync(entry)).href)) {
  try {
    console.log(main(process.argv.slice(2)));
  } catch {
    console.error('Preuves de construction absentes, illisibles ou contradictoires.');
    process.exitCode = 1;
  }
}
