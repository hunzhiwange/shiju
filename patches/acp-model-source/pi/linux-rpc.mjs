// A thread-backed ChildProcess-shaped transport for the pinned Pi ACP RPC client.
// No second agent implementation: the Worker runs the published Pi RPC CLI.
import { Worker } from 'node:worker_threads';
import { isAbsolute } from 'node:path';

export function rpcArguments(command, args, options) {
  if (process.platform !== 'linux' || command !== '/app/package/node_modules/@mariozechner/pi-coding-agent/dist/cli.js'
      || options.cwd !== '/tmp/work' || JSON.stringify(args.slice(0, 3)) !== '["--mode","rpc","--no-themes"]'
      || ![3, 5].includes(args.length)) throw new Error('Invalid restricted Pi RPC launch');
  if (args.length === 5 && (args[3] !== '--session' || !isAbsolute(args[4])
      || !args[4].startsWith('/tmp/home/.pi/') || args[4].split('/').some(p => p === '..')
      || /[\x00-\x1f\x7f]/.test(args[4]))) throw new Error('Invalid private Pi history path');
  return [...args, '--no-tools', '--no-skills', '--no-extensions', '--no-prompt-templates'];
}

export function spawnPiWorker(command, args, options) {
  const argv = rpcArguments(command, args, options);
  const worker = new Worker(new URL('./linux-worker.mjs', import.meta.url), {
    stdin: true, stdout: true, stderr: true, execArgv: [], workerData: { argv },
    // A copy, never SHARE_ENV. The launcher has already cleared ambient accounts.
    env: { ...process.env },
  });
  worker.killed = false;
  worker.kill = () => {
    if (!worker.killed) { worker.killed = true; void worker.terminate(); }
    return true;
  };
  worker.once('online', () => worker.emit('spawn'));
  return worker;
}
