// Run only inside the fixed RestrictedStdioPaths namespace, never on the host.
import { readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';
import { validateConfig } from './session-model.mjs';
import { managedMcp } from './linux-mcp.mjs';
import { mcpFetch } from './linux-http.mjs';
import { createRequire } from 'node:module';

export async function discoverMcpTools(config, fetch = mcpFetch) {
  const projection = managedMcp(config), tools = new Set();
  for (const server of projection.servers) {
    const response = await fetch(server.url, { method: 'POST', headers: {
      ...server.headers, 'Content-Type': 'application/json', Accept: 'application/json' },
      body: JSON.stringify({ jsonrpc: '2.0', id: 'shiju-bootstrap', method: 'tools/list', params: {} }),
      signal: AbortSignal.timeout(10000) });
    if (!response.ok) throw new Error('Auggie Linux host tool catalog is unavailable');
    if (!response.body) throw new Error('Missing Auggie Linux host tool catalog');
    const decoder = new TextDecoder();
    let text = '', bytes = 0;
    for await (const chunk of response.body) {
      bytes += chunk.byteLength;
      if (bytes > 1024 * 1024) throw new Error('Auggie Linux host tool catalog is too large');
      text += decoder.decode(chunk, { stream: true });
    }
    text += decoder.decode();
    const result = JSON.parse(text);
    if (result.jsonrpc !== '2.0' || result.id !== 'shiju-bootstrap' || result.error
        || !Array.isArray(result.result?.tools) || result.result.tools.length > 256)
      throw new Error('Invalid Auggie Linux host tool catalog');
    for (const tool of result.result.tools) {
      if (typeof tool.name !== 'string' || !/^[A-Za-z0-9_.-]{1,64}$/.test(tool.name))
        throw new Error('Invalid Auggie Linux host tool identity');
      const alias = `${tool.name}_${server.name}`.slice(0, 64);
      if (tools.has(alias) || tools.size >= 256)
        throw new Error('Colliding Auggie Linux host tool identity');
      tools.add(alias);
    }
  }
  return [...tools];
}

export function candidateLaunch(config, args) {
  if (process.platform !== 'linux') throw new Error('Auggie candidate launch requires Linux');
  validateConfig(config);
  if (args.length !== 1 || args[0] !== '--acp')
    throw new Error('Auggie candidate requires fixed ACP arguments');
  const mcp = managedMcp(config);
  return {
    args: ['/app/package/augment.mjs', '--acp', '--model', config.model,
      '--augment-cache-dir', '/tmp/home/history',
      '--augment-session-json', '/run/shiju/config/session.json',
      ...mcp.tools.flatMap(tool => ['--permission', `${tool}:ask-user`])],
    env: {
      HOME: '/tmp/home',
      AUGMENT_DISABLE_AUTO_UPDATE: '1',
      SHIJU_AUGGIE_RESTRICTED: '1',
      SHIJU_AUGGIE_MODEL_CONFIG: '/run/shiju/config/model.json',
      SHIJU_AUGGIE_WORKSPACE: '/tmp/work',
      SHIJU_AUGGIE_SKILL_VIEW: '/run/shiju/skills',
      SHIJU_AUGGIE_RELAY_SOCKET: '/run/shiju/relay.sock',
      SHIJU_AUGGIE_MCP_TOOLS: JSON.stringify(mcp.tools),
    },
  };
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  // The first stage permits one reviewed loader/Node startup. Lock re-exec
  // across the whole thread group before reading credentials or supplier code.
  const guard = createRequire(import.meta.url)('/app/package/native/exec-lock.node');
  if (guard.lock() !== 0) throw new Error('Auggie Linux exec lock failed');
  const config = JSON.parse(readFileSync('/run/shiju/config/model.json', 'utf8'));
  const args = process.argv.slice(2);
  // Bootstrap reads only the current host projection. It never calls a tool.
  Object.assign(process.env, candidateLaunch(config, args).env);
  const mcpTools = await discoverMcpTools(config);
  const launch = candidateLaunch({ ...config, mcpTools }, args);
  Object.assign(process.env, launch.env);
  process.chdir('/tmp/work');
  process.argv = [process.execPath, ...launch.args];
  await import('/app/package/augment.mjs');
}
