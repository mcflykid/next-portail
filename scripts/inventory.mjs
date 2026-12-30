// Ne confier à Syft que les octets déjà confrontés aux preuves de construction.
import {spawn} from 'node:child_process';
import {createHash} from 'node:crypto';
import {accessSync, closeSync, constants, fstatSync, linkSync, lstatSync, mkdtempSync, openSync,
  readSync, realpathSync, rmSync, unlinkSync, writeFileSync} from 'node:fs';
import {dirname,join,resolve} from 'node:path';
import {setImmediate as nextTurn} from 'node:timers/promises';
import {fileURLToPath} from 'node:url';
import {imageProof} from './evidence.mjs';
import {readArchive,scanImage} from './image-scan.mjs';
import {checkSBOM} from './sbom.mjs';

const syft = fileURLToPath(new URL('../target/verify-bin/syft',import.meta.url));
const interrupted = new AbortController();
const stat = file=>lstatSync(file,{bigint:true});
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

async function inventory(args) {
  check(args.length === 7);
  const [tar,meta,inspect,arch,revision,version,output] = args;
  const destination = resolve(output);
  check(!lstatSync(destination,{throwIfNoEntry:false}));
  const archive = snapshot(tar,readArchive);
  const build = snapshot(meta);
  const inspection = snapshot(inspect);
  const proof = imageProof({scan:scanImage(archive.bytes),build:metadata(build.bytes),
    inspection:metadata(inspection.bytes),arch,revision,version});
  const toolUnchanged = watch(syft);
  check(realpathSync(syft) === syft && !(stat(syft).mode & 0o022n));
  accessSync(syft,constants.X_OK);
  const work = mkdtempSync(join(dirname(destination),'.next-inventory-'));
  let published, complete = false;
  try {
    const source = join(work,'image.tar');
    const result = join(work,'image.spdx.json');
    writeFileSync(source,archive.bytes,{flag:'wx',mode:0o600});
    const unchanged = watch(source);
    await nextTurn();
    interrupted.signal.throwIfAborted();
    await runSyft(work,['scan','docker-archive:'+source,'--platform','linux/'+arch,
      '--source-name','next-portail-'+arch,'--source-version',[version,revision,proof.config.slice(7)].join('-'),
      '-o','spdx-json='+result]);
    toolUnchanged();
    unchanged();
    check(readArchive(source).equals(archive.bytes));
    unchanged();
    const report = snapshot(result);
    check(stat(result).nlink === 1n);
    const line = checkSBOM(report.bytes,{arch,revision,version,config:proof.config,layer:proof.binary_layer});
    check(line === 'sbom=sha256:'+createHash('sha256').update(report.bytes).digest('hex'));
    report.verify();
    archive.verify();
    build.verify();
    inspection.verify();
    await nextTurn();
    interrupted.signal.throwIfAborted();
    // Lien atomique sur le même système de fichiers, sans écrasement possible.
    const approved = join(work,'verified.spdx.json');
    writeFileSync(approved,report.bytes,{flag:'wx',mode:0o600});
    const own = stat(approved);
    linkSync(approved,destination);
    published = own;
    const current = stat(destination);
    check(current.ino === own.ino && current.dev === own.dev && smallFile(destination).equals(report.bytes));
    for (const input of [archive,build,inspection,report]) input.unchanged();
    unchanged();
    toolUnchanged();
    complete = true;
    return Object.entries(proof).map(([key,value])=>key+'='+value).concat(line).join('\n');
  } finally {
    try { rmSync(work,{recursive:true}); }
    catch (error) { complete = false; throw error; }
    finally {
      if (published && !complete) {
        const current = lstatSync(destination,{bigint:true,throwIfNoEntry:false});
        if (current?.ino === published.ino && current.dev === published.dev) unlinkSync(destination);
      }
    }
  }
}

process.umask(0o077);
for (const name of ['SIGHUP','SIGINT','SIGTERM']) process.on(name,()=>interrupted.abort());
inventory(process.argv.slice(2)).then(lines=>console.log(lines)).catch(()=>{
  console.error('Inventaire de l’image refusé.');
  process.exitCode = 1;
});
