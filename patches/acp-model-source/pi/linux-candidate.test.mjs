import test from 'node:test';
import assert from 'node:assert/strict';
import { rpcArguments } from './linux-rpc.mjs';
import { validateRequest } from './linux-http.mjs';
import { validateConfig } from './linux-launch.mjs';

const token = 'a'.repeat(64);
const config = { schema: 1, model: 'bound-model', token, context: 16000, output: 4096 };
test('private model binding rejects malformed credentials, limits and control characters', () => {
  assert.equal(validateConfig(config), config);
  for (const bad of [{ token: '' }, { model: '\nmodel' }, { output: 0 },
    { output: 16001 }, { context: 1.5 }, { token: 'A'.repeat(64) }])
    assert.throws(() => validateConfig({ ...config, ...bad }));
});
test('model-only route pins protocol, bearer, model and zero tools', () => {
  const request = new Request('http://127.0.0.1:1/v1/chat/completions', {
    method: 'POST', headers: { authorization: `Bearer ${token}` },
  });
  const body = { model: config.model, stream: true };
  assert.doesNotThrow(() => validateRequest(request, body, config));
  for (const bad of [{ model: 'other' }, { stream: false }, { tools: [{}] }, { tools: {} }])
    assert.throws(() => validateRequest(request, { ...body, ...bad }, config));
  for (const url of ['http://127.0.0.1:2/v1/chat/completions',
    'http://127.0.0.1:1/v1/responses', 'http://example.invalid/v1/chat/completions',
    'http://127.0.0.1:1/v1/chat/completions?q=1'])
    assert.throws(() => validateRequest(new Request(url, { method: 'POST' }), body, config));
  assert.throws(() => validateRequest(new Request(request.url, { method: 'POST',
    headers: { authorization: 'Bearer other' } }), body, config));
});
test('RPC worker forces no tools/extensions and rejects paths outside private history',
  { skip: process.platform !== 'linux' }, () => {
    const command = '/app/package/node_modules/@mariozechner/pi-coding-agent/dist/cli.js';
    const args = ['--mode', 'rpc', '--no-themes'];
    const options = { cwd: '/tmp/work' };
    assert.deepEqual(rpcArguments(command, args, options).slice(3),
      ['--no-tools', '--no-skills', '--no-extensions', '--no-prompt-templates']);
    assert.doesNotThrow(() => rpcArguments(command, [...args, '--session', '/tmp/home/.pi/sessions/a.jsonl'], options));
    for (const path of ['/etc/passwd', '/tmp/home/.pi/../secret', '/tmp/home/.pi/file\n'])
      assert.throws(() => rpcArguments(command, [...args, '--session', path], options));
    assert.throws(() => rpcArguments(command, args, { cwd: '/host/work' }));
    assert.throws(() => rpcArguments('/usr/bin/pi', args, options));
    assert.throws(() => rpcArguments(command, [...args, '--extension', '/host/evil'], options));
  });
