// Ne confier à Syft que les octets déjà confrontés aux preuves de construction.
import {spawn} from 'node:child_process';
import {createHash} from 'node:crypto';
import {accessSync, closeSync, constants, fstatSync, linkSync, lstatSync, mkdtempSync, openSync,
  readSync, realpathSync, rmSync, unlinkSync, writeFileSync} from 'node:fs';
import {dirname,join,resolve} from 'node:path';
import {setImmediate as nextTurn} from 'node:timers/promises';
import {fileURLToPath} from 'node:url';
import {imageProof} from './evidence.mjs';
import {imageReason,readArchive,scanImage} from './image-scan.mjs';
import {checkSBOM} from './sbom.mjs';

const syft = fileURLToPath(new URL('../target/verify-bin/syft',import.meta.url));
const interrupted = new AbortController();
const stat = file=>lstatSync(file,{bigint:true});

// Un signal reçu pendant du travail synchrone peut être livré après le
// premier setImmediate. Traverser aussi le tour suivant avant de conclure.
async function receiveSignals() {
  await nextTurn();
  await nextTurn();
}

async function checkpoint() {
  await receiveSignals();
  interrupted.signal.throwIfAborted();
}

function check(ok) {
  if (!ok) throw Error();
}

// Examiner le chemin avant et après lecture, y compris si un autre fichier
// de même taille remplace le premier pendant le traitement.
function watch(file) {
  const before = stat(file);
  check(before.isFile() && before.size > 0n);
  return () => {
    const after = stat(file);
    check(after.dev === before.dev && after.ino === before.ino && after.size === before.size &&
      after.nlink === before.nlink && after.mode === before.mode && after.uid === before.uid && after.gid === before.gid &&
      after.ctimeNs === before.ctimeNs && after.mtimeNs === before.mtimeNs);
  };
}

function smallFile(file) {
  const fd = openSync(file,constants.O_RDONLY | constants.O_NONBLOCK | constants.O_NOFOLLOW);
  try {
    const info = fstatSync(fd);
    check(info.isFile() && info.size > 0 && info.size <= 2*1024*1024);
    const bytes = Buffer.alloc(info.size);
    for (let offset=0;offset<bytes.length;) {
      const count = readSync(fd,bytes,offset,bytes.length-offset);
      check(count > 0);
      offset += count;
    }
    return bytes;
  } finally {
    closeSync(fd);
  }
}

function snapshot(file,read=smallFile) {
  const unchanged = watch(file);
  const bytes = read(file);
  unchanged();
  return {bytes,unchanged,verify() {
    unchanged();
    check(read(file).equals(bytes));
    unchanged();
  }};
}

function metadata(bytes) {
  const text = new TextDecoder('utf-8',{fatal:true,ignoreBOM:true}).decode(bytes);
  const data = JSON.parse(text);
  // Deux occurrences de la même clé, même échappée, rendent la preuve ambiguë.
  const stack = [];
  for (const [token,key] of text.matchAll(/"(?:\\.|[^"\\])*"(?:\s*(:))?|[{}]/g)) {
    if (token === '{') stack.push(new Set());
    else if (token === '}') stack.pop();
    else if (key) {
      const name = JSON.parse(token.slice(0,-1));
      check(!stack.at(-1).has(name));
      stack.at(-1).add(name);
    }
  }
  return data;
}

function runSyft(work,args) {
  const env = {HOME:work,TMPDIR:work,SYFT_CHECK_FOR_APP_UPDATE:'false',SYFT_PARALLELISM:'2'};
  return new Promise((accept,reject)=>{
    const child = spawn(syft,args,{cwd:work,env,stdio:'ignore',signal:interrupted.signal,
      timeout:120000,killSignal:'SIGKILL'});
    let failed = false;
    child.on('error',()=>{ failed = true; });
    child.on('close',(code,signal)=>{
      if (failed || signal || code !== 0) reject(Error());
      else accept();
    });
  });
}

function owns(current,own) {
  return current?.dev === own.dev && current.ino === own.ino;
}

function verifyReport(file,{own,bytes},links) {
  const unchanged = watch(file);
  const current = stat(file);
  check(owns(current,own) && current.nlink === links && (current.mode & 0o7777n) === 0o600n &&
    current.uid === own.uid && current.gid === own.gid && current.mtimeNs === own.mtimeNs &&
    current.size === own.size && smallFile(file).equals(bytes));
  unchanged();
  return unchanged;
}

const archiveCheck = 'contrôle de l’archive Docker';
let phase = 'arguments et destination';

async function inventory(args) {
  const probe=args[0]==='--sonde';
  if(probe)args.shift();
  check(args.length === 7);
  const [tar,meta,inspect,arch,revision,version,output] = args;
  const destination = resolve(output);
  check(!lstatSync(destination,{throwIfNoEntry:false}));
  phase = 'lecture de l’archive et des métadonnées';
  const archive = snapshot(tar,readArchive);
  const build = snapshot(meta);
  const inspection = snapshot(inspect);
  phase = archiveCheck;
  const scan = scanImage(archive.bytes,undefined,probe);
  phase = 'concordance des preuves de construction';
  const proof = imageProof({probe,scan,build:metadata(build.bytes),
    inspection:metadata(inspection.bytes),arch,revision,version});
  phase = 'préparation de Syft';
  const toolUnchanged = watch(syft);
  check(realpathSync(syft) === syft && !(stat(syft).mode & 0o022n));
  accessSync(syft,constants.X_OK);
  const work = mkdtempSync(join(dirname(destination),'.next-inventory-'));
  let published, fd;
  try {
    let lines;
    try {
      const source = join(work,'image.tar');
      const result = join(work,'image.spdx.json');
      writeFileSync(source,archive.bytes,{flag:'wx',mode:0o600});
      const unchanged = watch(source);
      await checkpoint();
      phase = 'exécution de Syft';
      await runSyft(work,['scan','docker-archive:'+source,'--platform','linux/'+arch,
        '--source-name',(probe?'next-sonde-':'next-portail-')+arch,'--source-version',[version,revision,proof.config.slice(7)].join('-'),
        '-o','spdx-json='+result]);
      toolUnchanged();
      unchanged();
      check(readArchive(source).equals(archive.bytes));
      unchanged();
      phase = 'validation du rapport SPDX';
      const report = snapshot(result);
      check(stat(result).nlink === 1n);
      const line = checkSBOM(report.bytes,{probe,arch,revision,version,config:proof.config,layer:proof.binary_layer});
      check(line === 'sbom=sha256:'+createHash('sha256').update(report.bytes).digest('hex'));
      report.verify();
      archive.verify();
      build.verify();
      inspection.verify();
      await checkpoint();
      phase = 'écriture et contrôle du rapport';
      // Lien atomique sur le même système de fichiers, sans écrasement possible.
      const approved = join(work,'verified.spdx.json');
      writeFileSync(approved,report.bytes,{flag:'wx',mode:0o600});
      // Garder le fichier ouvert jusqu’à la dernière relecture empêche le
      // système de réattribuer son numéro d’inode à un éventuel remplaçant.
      fd = openSync(approved,constants.O_RDONLY | constants.O_NONBLOCK | constants.O_NOFOLLOW);
      const own = fstatSync(fd,{bigint:true});
      check(own.isFile() && own.nlink === 1n);
      linkSync(approved,destination);
      published = {own,bytes:report.bytes};
      verifyReport(destination,published,2n);
      for (const input of [archive,build,inspection,report]) input.unchanged();
      unchanged();
      toolUnchanged();
      lines = Object.entries(proof).map(([key,value])=>key+'='+value).concat(line).join('\n');
    } finally {
      rmSync(work,{recursive:true});
    }
    await checkpoint();
    const reportUnchanged = verifyReport(destination,published,1n);
    await checkpoint();
    for (const input of [archive,build,inspection]) input.unchanged();
    toolUnchanged();
    reportUnchanged();
    return lines;
  } catch (error) {
    if (published) {
      const current = lstatSync(destination,{bigint:true,throwIfNoEntry:false});
      if (owns(current,published.own)) unlinkSync(destination);
    }
    throw error;
  } finally {
    if (fd !== undefined) closeSync(fd);
  }
}

process.umask(0o077);
// AbortController garde la raison du premier arrêt, même pendant le nettoyage.
for (const [name,code] of Object.entries({SIGHUP:129,SIGINT:130,SIGTERM:143})) {
  process.on(name,()=>interrupted.abort(code));
}
inventory(process.argv.slice(2)).then(lines=>console.log(lines)).catch(async error=>{
  await receiveSignals();
  const reason = phase === archiveCheck ? ' · '+imageReason(error) : '';
  console.error('Inventaire de l’image refusé · '+phase+reason+'.');
  process.exitCode = interrupted.signal.reason ?? 1;
});
