import assert from 'node:assert/strict';
import test from 'node:test';
import {readFileSync} from 'node:fs';

const example=readFileSync('.env.example','utf8');
const compose=readFileSync('compose.yaml','utf8');

function options(prefix, defaults) {
  const declaration=example.split('\n').filter(line=>line.startsWith(prefix));
  const supplied=compose.split('\n').filter(line=>line.trimStart().startsWith(prefix));
  assert.equal(declaration.length,Object.keys(defaults).length);
  assert.equal(supplied.length,declaration.length);
  for(const [suffix,initial] of Object.entries(defaults)) {
    const key=prefix+suffix;
    assert(declaration.includes(key+'='+initial),key);
    assert(supplied.includes('      '+key+': "${'+key+':-'+initial+'}"'),key);
  }
}

test('aucun budget ou fournisseur public, gratuit ou payant, activé par le modèle',()=>{
  const defaults={ALERTS:0,ORDER:'',MONTHLY_MICRO_USD:0,DAILY_REQUESTS:10,
    MIN_INTERVAL_SECONDS:900,TIMEOUT_SECONDS:12,LOCAL_FREE:0,LOCAL_URL:'',DEEPSEEK_BALANCE:0};
  for(const provider of ['DEEPSEEK','OPENROUTER','OPENAI','ANTHROPIC','LOCAL']) {
    Object.assign(defaults,{[provider+'_MODEL']:'',[provider+'_KEY']:'',
      [provider+'_MONTHLY_MICRO_USD']:0,[provider+'_MAX_MICRO_USD']:0});
  }
  options('PORTAL_AI_',defaults);
});

test('les cinq canaux restent fermés et ne contiennent aucun destinataire',()=>{
  options('NEXT_NOTIFY_',{
    TELEGRAM:0,TELEGRAM_TOKEN:'',TELEGRAM_CHAT_ID:'',DISCORD:0,DISCORD_URL:'',
    WEBHOOK:0,WEBHOOK_URL:'',WEBHOOK_TOKEN:'',NTFY:0,NTFY_URL:'',NTFY_TOKEN:'',
    SMTP:0,SMTP_HOST:'',SMTP_PORT:465,SMTP_FROM:'',SMTP_TO:'',SMTP_USER:'',SMTP_PASSWORD:'',
  });
  assert.match(example,/^PORTAL_MODULES=clock$/m);
  assert.doesNotMatch(compose,/^\s*env_file:/m);
});

test('les trois entrées privées des réglages sont vides et facultatives',()=>{
  options('PORTAL_SETTINGS_',{ORIGIN:'',USER:'',PASSWORD:''});
  assert.doesNotMatch(compose,/^\s*env_file:/m);
  assert.doesNotMatch(readFileSync('.dockerignore','utf8'),/^!.*\.env/m);
});
