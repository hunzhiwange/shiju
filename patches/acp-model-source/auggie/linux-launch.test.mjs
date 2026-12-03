import assert from 'node:assert/strict';
import { test } from 'node:test';
import { candidateLaunch, discoverMcpTools } from './linux-launch.mjs';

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

test('bootstrap derives aliases only from the bearer-scoped host catalog without calling tools', async () => {
  const mcpServers = [{ type: 'http', name: 'fixture',
    url: 'http://127.0.0.1:1/shiju-vtcode-mcp/fixture',
    headers: [{ name: 'Authorization', value: 'Bearer private-mcp' }] }];
  let calls = 0;
  const tools = await discoverMcpTools({ ...config, mcpServers }, async (url, options) => {
    calls++;
    assert.equal(url, mcpServers[0].url);
    assert.equal(options.headers.Authorization, 'Bearer private-mcp');
    assert.equal(JSON.parse(options.body).method, 'tools/list');
    return new Response(JSON.stringify({ jsonrpc: '2.0', id: 'shiju-bootstrap',
      result: { tools: [{ name: 'read' }] } }));
  });
  assert.deepEqual(tools, ['read_fixture']);
  assert.equal(calls, 1);
  await assert.rejects(discoverMcpTools({ ...config, mcpServers }, async () => new Response('', { status: 403 })), /unavailable/);
  await assert.rejects(discoverMcpTools({ ...config, mcpServers }, async () => new Response(JSON.stringify({
    jsonrpc: '2.0', id: 'shiju-bootstrap', result: { tools: [{ name: 'read' }, { name: 'read' }] },
  }))), /Colliding/);
});

test('candidate launcher rejects argument overrides and unreviewed MCP selections',
  { skip: process.platform !== 'linux' }, () => {
    for (const args of [[], ['--acp', '--permission', '*:allow'], ['--help']])
      assert.throws(() => candidateLaunch(config, args), /fixed ACP arguments/);
    for (const mcpTools of [['tool'], '*', null])
      assert.throws(() => candidateLaunch({ ...config, mcpTools }, ['--acp']), /MCP/);
    assert.throws(() => candidateLaunch({ ...config, endpoint: 'https://example.invalid' }, ['--acp']), /loopback/);
  });

test('candidate launcher applies ask-user permissions only to the host tool catalog',
  { skip: process.platform !== 'linux' }, () => {
    const mcpServers = [{ type: 'http', name: 'fixture',
      url: 'http://127.0.0.1:1/shiju-vtcode-mcp/fixture',
      headers: [{ name: 'Authorization', value: 'Bearer private-mcp' }] }];
    const launch = candidateLaunch({ ...config, mcpServers, mcpTools: ['read_fixture'] }, ['--acp']);
    assert.deepEqual(launch.args.slice(-2), ['--permission', 'read_fixture:ask-user']);
    assert.equal(launch.env.SHIJU_AUGGIE_MCP_TOOLS, '["read_fixture"]');
    assert.ok(!JSON.stringify(launch).includes('private-mcp'));
  });
