import assert from 'node:assert/strict';
import { chmodSync, mkdtempSync, rmSync, symlinkSync } from 'node:fs';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { relayFetch } from './linux-http.mjs';

const url = 'http://127.0.0.1:1/v1/chat/completions';
const options = { method: 'POST', redirect: 'error', body: '{}',
  headers: { Authorization: 'Bearer fixture', 'Content-Type': 'application/json' } };

async function fixture(t, handler) {
  const root = mkdtempSync(join(tmpdir(), 'auggie-'));
  const path = join(root, 'relay.sock');
  const previous = [process.env.SHIJU_AUGGIE_RESTRICTED, process.env.SHIJU_AUGGIE_RELAY_SOCKET];
  const server = createServer(handler);
  t.after(async () => {
    server.closeAllConnections();
    await new Promise(resolve => server.close(resolve));
    for (const [index, key] of ['SHIJU_AUGGIE_RESTRICTED', 'SHIJU_AUGGIE_RELAY_SOCKET'].entries()) {
      if (previous[index] === undefined) delete process.env[key];
      else process.env[key] = previous[index];
    }
    rmSync(root, { recursive: true, force: true });
  });
  await new Promise((resolve, reject) => { server.once('error', reject); server.listen(path, resolve); });
  chmodSync(path, 0o600);
  process.env.SHIJU_AUGGIE_RESTRICTED = '1';
  process.env.SHIJU_AUGGIE_RELAY_SOCKET = path;
  return { root, path };
}

test('Linux candidate streams over only the configured Unix socket', { skip: process.platform !== 'linux' }, async t => {
  let calls = 0;
  await fixture(t, (request, response) => {
    calls++;
    assert.equal(request.url, '/v1/chat/completions');
    assert.equal(request.headers.authorization, 'Bearer fixture');
    assert.equal(request.method, 'POST');
    response.writeHead(200, { 'Content-Type': 'text/event-stream' });
    response.write('data: first\n\n');
    response.end('data: [DONE]\n\n');
  });
  const response = await relayFetch(url, options);
  assert.equal(response.status, 200);
  assert.equal(response.headers.get('content-type'), 'text/event-stream');
  assert.equal(await response.text(), 'data: first\n\ndata: [DONE]\n\n');
  assert.equal(calls, 1);
});

test('Linux candidate refuses redirected and non-private socket paths', { skip: process.platform !== 'linux' }, async t => {
  const { root, path } = await fixture(t, () => assert.fail('unapproved request'));
  chmodSync(path, 0o666);
  assert.throws(() => relayFetch(url, options), /not private/);
  chmodSync(path, 0o600);
  const link = join(root, 'link.sock');
  symlinkSync(path, link);
  process.env.SHIJU_AUGGIE_RELAY_SOCKET = link;
  assert.throws(() => relayFetch(url, options), /not private/);
  delete process.env.SHIJU_AUGGIE_RELAY_SOCKET;
  assert.throws(() => relayFetch(url, options), /private relay socket/);
});

test('Linux candidate rejects other routes and unrestricted launches', { skip: process.platform !== 'linux' }, async t => {
  await fixture(t, () => assert.fail('unapproved request'));
  for (const target of ['http://example.invalid:1/v1/chat/completions',
    'http://127.0.0.1:1/other', url + '?query=1'])
    assert.throws(() => relayFetch(target, options), /outside the model route/);
  process.env.SHIJU_AUGGIE_RESTRICTED = '0';
  assert.throws(() => relayFetch(url, options), /restricted Linux launch/);
});

test('Linux candidate never follows a redirect', { skip: process.platform !== 'linux' }, async t => {
  await fixture(t, (_request, response) => {
    response.writeHead(302, { Location: 'https://example.invalid/' });
    response.end();
  });
  await assert.rejects(relayFetch(url, options), /rejected a redirect/);
});

test('Linux candidate forwards cancellation', { skip: process.platform !== 'linux' }, async t => {
  await fixture(t, () => assert.fail('cancelled request reached relay'));
  const controller = new AbortController();
  controller.abort();
  await assert.rejects(relayFetch(url, { ...options, signal: controller.signal }), { name: 'AbortError' });
});

test('Linux candidate cancels an active response stream', { skip: process.platform !== 'linux' }, async t => {
  let closed;
  const disconnected = new Promise(resolve => { closed = resolve; });
  await fixture(t, (_request, response) => {
    response.once('close', closed);
    response.writeHead(200, { 'Content-Type': 'text/event-stream' });
    response.write('data: first\n\n');
  });
  const controller = new AbortController();
  const response = await relayFetch(url, { ...options, signal: controller.signal });
  const reader = response.body.getReader();
  assert.equal((await reader.read()).done, false);
  controller.abort();
  await assert.rejects(reader.read(), { name: 'AbortError' });
  await disconnected;
});

test('Linux candidate closes the relay when its body reader is cancelled',
  { skip: process.platform !== 'linux', timeout: 10000 }, async t => {
    let closed;
    const disconnected = new Promise(resolve => { closed = resolve; });
    await fixture(t, (_request, response) => {
      response.once('close', closed);
      response.writeHead(200);
      response.write('first');
    });
    const response = await relayFetch(url, options);
    const reader = response.body.getReader();
    assert.equal((await reader.read()).done, false);
    await reader.cancel();
    await disconnected;
  });

test('Linux candidate preserves a broken response as a transport error',
  { skip: process.platform !== 'linux', timeout: 10000 }, async t => {
    let disconnect;
    await fixture(t, (_request, response) => {
      disconnect = () => response.destroy();
      response.writeHead(200);
      response.write('first');
    });
    const response = await relayFetch(url, options);
    const reader = response.body.getReader();
    assert.equal((await reader.read()).done, false);
    disconnect();
    await assert.rejects(reader.read(), error => error.name !== 'AbortError');
  });
