import { workerData } from 'node:worker_threads';
import { readFileSync } from 'node:fs';
import { lockExec, validateConfig } from './linux-launch.mjs';
import { relayFetch } from './linux-http.mjs';

// Node may have created new threads since the adapter locked. Synchronize again
// before reading request credentials or loading any engine/provider modules.
lockExec();
const config = validateConfig(JSON.parse(readFileSync('/run/shiju/config/model.json', 'utf8')));
globalThis.fetch = (input, init) => relayFetch(input, init, config);
process.argv = [process.execPath,
  '/app/package/node_modules/@mariozechner/pi-coding-agent/dist/cli.js', ...workerData.argv];
await import('/app/package/node_modules/@mariozechner/pi-coding-agent/dist/cli.js');
