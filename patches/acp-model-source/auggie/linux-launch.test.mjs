import assert from 'node:assert/strict';
import { test } from 'node:test';
import { candidateLaunch } from './linux-launch.mjs';

const config = { endpoint: 'http://127.0.0.1:1/', model: 'fixture', token: 'fixture-secret', outputLimit: 100 };

test('candidate launcher uses only fixed namespace paths and keeps credentials in files',
  { skip: process.platform !== 'linux' }, () => {
    const launch = candidateLaunch(config, ['--acp']);
    assert.equal(launch.env.SHIJU_AUGGIE_RELAY_SOCKET, '/run/shiju/relay.sock');
    assert.equal(launch.env.SHIJU_AUGGIE_MODEL_CONFIG, '/run/shiju/config/model.json');
    assert.equal(launch.env.SHIJU_AUGGIE_MCP_TOOLS, '[]');
    assert.equal(launch.args[0], '/app/package/augment.mjs');
    assert.ok(launch.args.includes('/tmp/home/history'));
    assert.ok(launch.args.includes('/run/shiju/config/session.json'));
    assert.ok(!JSON.stringify(launch).includes(config.token));
  });

test('candidate launcher rejects argument overrides and unreviewed MCP selections',
  { skip: process.platform !== 'linux' }, () => {
    for (const args of [[], ['--acp', '--permission', '*:allow'], ['--help']])
      assert.throws(() => candidateLaunch(config, args), /fixed ACP arguments/);
    for (const mcpTools of [['tool'], '*', null])
      assert.throws(() => candidateLaunch({ ...config, mcpTools }, ['--acp']), /strict approval consumer/);
    assert.throws(() => candidateLaunch({ ...config, endpoint: 'https://example.invalid' }, ['--acp']), /loopback/);
  });
