import assert from 'node:assert/strict';
import { test } from 'node:test';
import { managedMcp, mcpTarget } from './linux-mcp.mjs';

function binding() {
  return { mcpTools: ['read_fixture'], mcpServers: [{ type: 'http', name: 'fixture',
    url: 'http://127.0.0.1:1/shiju-vtcode-mcp/fixture',
    headers: [{ name: 'Authorization', value: 'Bearer private-mcp' }] }] };
}

test('host projection becomes native HTTP config without importing user settings', () => {
  const projection = managedMcp(binding());
  assert.deepEqual(projection.tools, ['read_fixture']);
  assert.deepEqual(projection.servers, [{ type: 'http', name: 'fixture',
    url: 'http://127.0.0.1:1/shiju-vtcode-mcp/fixture', headers: { Authorization: 'Bearer private-mcp' } }]);
  const options = { method: 'POST', headers: new Headers({ Authorization: 'Bearer private-mcp' }) };
  assert.equal(mcpTarget(projection, projection.servers[0].url, options).pathname, '/shiju-vtcode-mcp/fixture');
});

test('projection rejects subprocesses, foreign origins, credentials and alias collisions', () => {
  for (const change of [
    value => { value.mcpServers[0].type = 'stdio'; },
    value => { value.mcpServers[0].url = 'http://127.0.0.1:2/shiju-vtcode-mcp/fixture'; },
    value => { value.mcpServers[0].headers[0].value = 'Bearer token\n'; },
    value => { value.mcpServers.push(value.mcpServers[0]); },
    value => { value.mcpTools.push(value.mcpTools[0]); },
    value => { value.mcpTools = ['*:allow']; },
    value => { value.mcpServers = []; },
  ]) {
    const value = binding(); change(value);
    assert.throws(() => managedMcp(value), /MCP/);
  }
});

test('MCP transport rejects other services, query paths, methods and bearer tokens', () => {
  const projection = managedMcp(binding()), url = projection.servers[0].url;
  const options = { method: 'POST', headers: { Authorization: 'Bearer private-mcp' } };
  for (const target of [url + '?query=1', url + '/', url.replace('fixture', 'foreign')])
    assert.throws(() => mcpTarget(projection, target, options), /approved projection/);
  assert.throws(() => mcpTarget(projection, url, { ...options, method: 'PUT' }), /approved projection/);
  assert.throws(() => mcpTarget(projection, url, { ...options, headers: { Authorization: 'Bearer wrong' } }), /approved projection/);
});
