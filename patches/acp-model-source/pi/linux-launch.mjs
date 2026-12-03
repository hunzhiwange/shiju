// Must run as the first script inside RestrictedStdioPaths, before supplier code.
import { createRequire } from 'node:module';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';

export function validateConfig(config) {
  if (config?.schema !== 1 || typeof config.model !== 'string' || !config.model.trim()
      || config.model.length > 256 || /[\x00-\x1f\x7f]/.test(config.model)
      || typeof config.token !== 'string' || !/^[a-f0-9]{64}$/.test(config.token)
      || !Number.isSafeInteger(config.context) || config.context < 1
      || !Number.isSafeInteger(config.output) || config.output < 1 || config.output > config.context)
    throw new Error('Invalid private Pi model binding');
  return config;
}

export function lockExec() {
  if (process.platform !== 'linux' || !['x64', 'arm64'].includes(process.arch))
    throw new Error('Pi restricted launch requires GNU Linux');
  const guard = createRequire(import.meta.url)('/app/package/native/exec-lock.node');
  if (guard.lock() !== 0) throw new Error('Pi exec lock failed');
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  lockExec();
  const config = validateConfig(JSON.parse(readFileSync('/run/shiju/config/model.json', 'utf8')));
  for (const key of Object.keys(process.env)) delete process.env[key];
  Object.assign(process.env, { HOME: '/tmp/home', PATH: '/nonexistent',
    PI_CODING_AGENT_DIR: '/tmp/home/.pi/agent', PI_OFFLINE: '1', PI_SKIP_VERSION_CHECK: '1',
    PI_ACP_PI_COMMAND: '/app/package/node_modules/@mariozechner/pi-coding-agent/dist/cli.js',
    VW_PI_RELAY_TOKEN: config.token });
  mkdirSync('/tmp/home/.pi/agent', { recursive: true, mode: 0o700 });
  const provider = { baseUrl: 'http://127.0.0.1:1/v1', api: 'openai-completions',
    apiKey: 'VW_PI_RELAY_TOKEN', models: [{ id: config.model, reasoning: false, input: ['text'],
      contextWindow: config.context, maxTokens: config.output,
      compat: { supportsDeveloperRole: false, supportsReasoningEffort: false } }] };
  for (const [name, data] of Object.entries({
    'models.json': { providers: { 'session-provider': provider } },
    'settings.json': { defaultProvider: 'session-provider', defaultModel: config.model,
      quietStartup: true, enableSkillCommands: false, packages: [], extensions: [], skills: [] },
  })) writeFileSync(`/tmp/home/.pi/agent/${name}`, JSON.stringify(data), { mode: 0o600, flag: 'wx' });
  process.chdir('/tmp/work');
  process.argv = [process.execPath, '/app/package/node_modules/pi-acp/dist/index.js'];
  await import('/app/package/node_modules/pi-acp/dist/index.js');
}
