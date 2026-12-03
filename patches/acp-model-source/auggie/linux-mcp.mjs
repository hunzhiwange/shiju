// Read only the host-authored strict projection, never user/project MCP files.
import { readFileSync } from 'node:fs';

export function managedMcp(config) {
  const tools = config.mcpTools === undefined ? [] : config.mcpTools;
  const selected = config.mcpServers === undefined ? [] : config.mcpServers;
  const name = value => typeof value === 'string' && /^[A-Za-z0-9_.-]{1,64}$/.test(value);
  if (!Array.isArray(tools) || tools.length > 256 || !tools.every(name)
      || new Set(tools).size !== tools.length || !Array.isArray(selected) || selected.length > 16)
    throw new Error('Invalid Auggie Linux strict MCP projection');
  const names = new Set(), servers = selected.map(server => {
    if (server?.type !== 'http' || !name(server.name) || names.has(server.name)
        || server.url !== `http://127.0.0.1:1/shiju-vtcode-mcp/${server.name}`
        || !Array.isArray(server.headers) || server.headers.length !== 1
        || server.headers[0]?.name?.toLowerCase() !== 'authorization'
        || typeof server.headers[0]?.value !== 'string'
        || !/^Bearer [^\s\x00-\x1f\x7f]+$/.test(server.headers[0].value))
      throw new Error('Auggie Linux MCP requires the host private HTTP projection');
    names.add(server.name);
    return { type: 'http', name: server.name, url: server.url,
      headers: { Authorization: server.headers[0].value } };
  });
  if (tools.length && !servers.length)
    throw new Error('Auggie Linux MCP tools have no reviewed service');
  return { tools, servers };
}

export function readManagedMcp() {
  return managedMcp(JSON.parse(readFileSync('/run/shiju/config/model.json', 'utf8')));
}

export function mcpTarget(projection, url, options = {}) {
  const target = new URL(url);
  const server = projection.servers.find(server => server.url === target.href);
  const headers = new Headers(options.headers);
  if (!server || !['POST', 'GET', 'DELETE'].includes(options.method ?? 'GET')
      || headers.get('authorization') !== server.headers.Authorization)
    throw new Error('Auggie Unix MCP request is outside the approved projection');
  return target;
}
