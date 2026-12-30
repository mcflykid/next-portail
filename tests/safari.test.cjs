const assert = require('node:assert/strict');
const {test} = require('node:test');

test('le serveur Safari limite les requêtes à son propre port et à la boucle locale', () => {
  const {requestPath} = require('./safari.cjs');
  const host = '127.0.0.1:12345';
  const request = {method:'GET', url:'/cadrans.json?v=2', headers:{host}, socket:{remoteAddress:'127.0.0.1'}};
  assert.equal(requestPath(request, host), '/cadrans.json');
  for (const change of [{method:'POST'}, {headers:{host:'localhost:12345'}},
    {headers:{host, origin:'https://example.invalid'}}, {socket:{remoteAddress:'192.0.2.1'}},
    {url:'//example.invalid/'}, {url:'https://example.invalid/'}, {url:'/.next-portal-rust'},
    {url:'/%2e%2e/config'}, {url:'/private.txt'}]) assert.equal(requestPath({...request,...change}, host), null);
});

test('Safari refuse un contexte non vierge ou plusieurs fenêtres au démarrage', () => {
  const {dedicated} = require('./safari.cjs');
  assert(dedicated(['a'], 'about:blank'));
  assert(!dedicated(['a','b'], 'about:blank'));
  assert(!dedicated(['a'], 'https://example.invalid/'));
  assert(!dedicated([], 'about:blank'));
});
