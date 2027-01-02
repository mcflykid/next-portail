// Ne lance que le validateur Compose hors ligne sur des entrées synthétiques.
import {test} from 'node:test';
import assert from 'node:assert/strict';
import {mkdtempSync,readFileSync,rmSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {spawnSync} from 'node:child_process';
const root=new URL('../',import.meta.url);
function config(t,files,vars={}){
  const dir=mkdtempSync(join(tmpdir(),'sonde-config-'));
  t.after(()=>rmSync(dir,{recursive:true,force:true}));
  const args=['--env-file','.env.example','-f','compose.yaml',
    ...files.flatMap(f=>['-f',f]),'--profile','sonde','config','--format','json'];
  const options={
    cwd:root,env:{PATH:process.env.PATH,HOME:dir,DOCKER_HOST:'unix://'+dir+'/absent.sock',...vars},
    timeout:10000,encoding:'utf8'};
  const result=spawnSync('docker-compose',args,options);
  return result.error?.code==='ENOENT' ? spawnSync('docker',['compose',...args],options) : result;
}
const fixture={PORTAL_PROBE_KEY:'012a'.repeat(16),
  PORTAL_SONDE_IMAGE:'example.invalid/local/sonde@sha256:'+'4'.repeat(64),
  PORTAL_SMART_DEVICES:'sat:wwn-5000001000000002,sat:wwn-5000001000000003'};
test('la pile ne transmet plus les anciens accès Beszel et garde le raccourci facultatif',t=>{
  const legacy={NEXT_BESZEL_URL:'https://example.invalid/',BESZEL_PASSWORD:'fictif',BESZEL_USERNAME:'fictif',
    BESZEL_SYSTEM_ID:'fixture',BESZEL_VOLUME:'fixture',NEXT_LINK_BESZEL:'https://example.invalid/shortcut'};
  const result=config(t,['compose.sonde.yaml'],{...fixture,...legacy});
  assert.equal(result.status,0);
  const stack=JSON.parse(result.stdout).services;
  assert.equal(stack['next-portail'].environment.NEXT_LINK_BESZEL,legacy.NEXT_LINK_BESZEL);
  for(const name of Object.keys(legacy).filter(k=>k!=='NEXT_LINK_BESZEL')){
    for(const service of Object.values(stack))assert(!Object.hasOwn(service.environment,name),name);
    assert(!readFileSync(new URL('.env.example',root),'utf8').includes(name+'='));
  }
  for(const name of ['cpu','ram','storage','raid']){
    const m=JSON.parse(readFileSync(new URL('site/modules/'+name+'/module.json',root)));
    assert.deepEqual(m.requires[m.sources[0]],[]);
  }
});

test('profil explicite, aucun droit matériel du portail ni voie d’administration',t=>{
  const base=config(t,[]);
  assert.equal(base.status,0);
  assert.deepEqual(Object.keys(JSON.parse(base.stdout).services),['next-portail']);
  const noDevices=config(t,['compose.sonde.yaml'],fixture);
  assert.equal(noDevices.status,0);
  const optional=JSON.parse(noDevices.stdout).services;
  assert(!optional['next-sonde'].devices && !optional['next-sonde'].volumes);
  assert.equal(optional['next-portail'].environment.PORTAL_SMART_COUNT,'0');
  assert.equal(optional['next-sonde'].environment.PORTAL_SMART_COUNT,'0');
  assert(!optional['next-sonde'].environment.PORTAL_SMART_DEVICES);
  assert.equal(optional['next-sonde'].environment.PORTAL_MD,'0');
  const c=config(t,['compose.sonde.yaml','compose.smart.example.yaml'],{...fixture,PORTAL_MD:'1'});
  assert.equal(c.status,0);
  const {services,networks}=JSON.parse(c.stdout);
  assert.deepEqual(Object.keys(services).sort(),['next-portail','next-sonde']);
  const web=services['next-portail'],probe=services['next-sonde'];
  assert.equal(networks.sonde.internal,true);
  assert.deepEqual(Object.keys(probe.networks),['sonde']);
  assert.deepEqual(Object.keys(web.networks).sort(),['default','sonde']);
  for(const s of [web,probe]){
    assert.equal(s.user,'1000:1000');
    assert.equal(s.read_only,true);
    assert.deepEqual(s.cap_drop,['ALL']);
    assert.deepEqual(s.security_opt,['no-new-privileges:true']);
    for(const k of ['privileged','pid','network_mode','cap_add','group_add','device_cgroup_rules'])
      assert(!s[k],k);
    assert(!JSON.stringify(s).includes('docker.sock'));
  }
  assert(!web.devices && !web.environment.PORTAL_SMART_DEVICES);
  assert(!('PORTAL_MD' in web.environment));
  assert.equal(probe.environment.PORTAL_MD,'1');
  assert(!probe.ports && !probe.volumes && !probe.expose);
  assert.deepEqual(Object.keys(probe.environment).sort(),['PORTAL_MD','PORTAL_PROBE_KEY','PORTAL_SMART_COUNT','PORTAL_SMART_DEVICES']);
  assert.equal(probe.devices.length,Number(web.environment.PORTAL_SMART_COUNT));
  for(const [i,d] of probe.devices.entries()){
    assert.match(d.source,/^\/dev\/disk\/by-id\/[^/]+$/);
    assert.equal(d.target,'/dev/npdisk'+(i+1));
    assert.equal(d.permissions,'r');
  }
});
test('les champs du profil ne peuvent être omis',t=>{
  for(const key of Object.keys(fixture)){
    const c=config(t,['compose.sonde.yaml','compose.smart.example.yaml'],{...fixture,[key]:''});
    assert.notEqual(c.status,null);
    assert.notEqual(c.status,0);
  }
});
test('construction de la sonde sans configuration, secret ni code du portail web',()=>{
  const text=f=>readFileSync(new URL(f,root),'utf8');
  const files=text('sonde/Dockerfile.dockerignore').trim().split('\n');
  assert.deepEqual(files,['**','!sonde/Cargo.toml','!sonde/Cargo.lock','!sonde/main.rs','!sonde/disks.rs','!sonde/host.rs','!sonde/system.rs','!sonde/storage.rs','!sonde/containers.rs','!sonde/pairing.rs','!sonde/diagnostic.rs','!src/context/probe_key.rs','!src/journal/limite.rs','!src/monitoring/physical.rs',
    '!src/smart_wire.rs','!src/smart_wire/storage.rs','!src/smart_wire/containers.rs','!LICENSE','!licenses/cargo.txt','!licenses/rust/rust-runtime.txt',
    '!licenses/alpine-3.24.4-NOTICE.txt','!licenses/alpine-3.24.4-sonde-NOTICE.txt']);
  const build=text('sonde/Dockerfile');
  assert(!/curl|wget|socket|privileged|sys_admin|rawio|\/dev\/|EXPOSE|--mount|--network=host/i.test(build));
  assert.match(build,/^FROM base AS tools$/m);
  assert.match(build,/^FROM base\nCOPY --link --from=tools \/suite\/ \/$/m);
  const selected=build.split('RUN mkdir -p /suite/')[1]?.split('FROM base\n')[0]||'';
  assert.doesNotMatch(selected,/next-probe/);
  assert.match(build,/mkdir -m 0700 \/image\/run\/next-probe/);
  assert.match(build,/chown 1000:1000 \/image\/run\/next-probe/);
  assert.match(build,/^COPY --from=builder \/image\/ \/$/m);
  assert.match(build,/^HEALTHCHECK .*CMD \["\/usr\/local\/bin\/next-sonde","--health"\]$/m);
  assert.match(selected,/cp \/usr\/sbin\/smartctl \/suite\/usr\/sbin\//);
  assert.match(selected,/\/usr\/share\/smartmontools\/drivedb\.h/);
  assert.doesNotMatch(selected,/smartd|update-smart|\/usr\/sbin\/\*/);
  assert.match(build,/^FROM alpine:\d+\.\d+\.\d+@sha256:[0-9a-f]{64} AS base$/m);
  assert.match(build,/^RUN apk add --no-cache smartmontools=\d+\.\d+(?:\.\d+)?-r\d+ && test -x \/usr\/sbin\/smartctl$/m);
  assert.match(build,/^COPY --chmod=u=rwX,go=rX LICENSE /m);
  assert.match(build,/licenses\/alpine-3\.24\.4-NOTICE\.txt licenses\/alpine-3\.24\.4-sonde-NOTICE\.txt/);
  assert.match(build,/USER 1000:1000\nENTRYPOINT \["\/usr\/local\/bin\/next-sonde"\]/);
  assert(!text('.dockerignore').includes('!sonde/'));
  assert(!text('Dockerfile').includes('smartctl'));
});
