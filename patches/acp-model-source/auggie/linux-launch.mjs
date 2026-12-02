// Run only inside the fixed RestrictedStdioPaths namespace, never on the host.
import { readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';
import { validateConfig } from './session-model.mjs';

export function candidateLaunch(config, args) {
  if (process.platform !== 'linux') throw new Error('Auggie candidate launch requires Linux');
  validateConfig(config);
  if (args.length !== 1 || args[0] !== '--acp')
    throw new Error('Auggie candidate requires fixed ACP arguments');
  if (config.mcpTools !== undefined && (!Array.isArray(config.mcpTools) || config.mcpTools.length))
    throw new Error('Auggie Linux MCP requires a verified strict approval consumer');
  return {
    args: ['/app/package/augment.mjs', '--acp', '--model', config.model,
      '--augment-cache-dir', '/tmp/home/history',
      '--augment-session-json', '/run/shiju/config/session.json'],
    env: {
      HOME: '/tmp/home',
      AUGMENT_DISABLE_AUTO_UPDATE: '1',
      SHIJU_AUGGIE_RESTRICTED: '1',
      SHIJU_AUGGIE_MODEL_CONFIG: '/run/shiju/config/model.json',
      SHIJU_AUGGIE_WORKSPACE: '/tmp/work',
      SHIJU_AUGGIE_SKILL_VIEW: '/run/shiju/skills',
      SHIJU_AUGGIE_RELAY_SOCKET: '/run/shiju/relay.sock',
      SHIJU_AUGGIE_MCP_TOOLS: '[]',
    },
  };
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const launch = candidateLaunch(JSON.parse(readFileSync('/run/shiju/config/model.json', 'utf8')),
    process.argv.slice(2));
  Object.assign(process.env, launch.env);
  process.chdir('/tmp/work');
  process.argv = [process.execPath, ...launch.args];
  await import('/app/package/augment.mjs');
}
