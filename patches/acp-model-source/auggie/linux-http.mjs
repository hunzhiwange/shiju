// Candidate transport for the pinned Linux bridge; production remains gated.
import { lstatSync } from 'node:fs';
import { request } from 'node:http';
import { isAbsolute } from 'node:path';
import { Readable } from 'node:stream';
import { readManagedMcp, mcpTarget } from './linux-mcp.mjs';

export function relayFetch(url, options) {
  const target = new URL(url);
  if (target.protocol !== 'http:' || target.hostname !== '127.0.0.1'
      || !target.port || target.pathname !== '/v1/chat/completions'
      || target.username || target.password || target.search || target.hash
      || options.method !== 'POST' || options.redirect !== 'error')
    throw new Error('Auggie Unix relay request is outside the model route');
  return privateUnixFetch(target, options);
}

export function mcpFetch(url, options = {}) {
  const target = mcpTarget(readManagedMcp(), url, options);
  // Both routes are attached to the same request-owned, bearer-scoped relay.
  return privateUnixFetch(target, { ...options, method: options.method ?? 'GET' });
}

// Node's IncomingMessage reports an aborted response as ECONNRESET. Preserve
// fetch cancellation on the body even after the headers promise has resolved.
function responseBody(incoming, signal) {
  const reader = Readable.toWeb(incoming).getReader();
  let cleanup = () => {};
  return new ReadableStream({
    start(controller) {
      const abort = () => {
        controller.error(new DOMException('The operation was aborted', 'AbortError'));
        incoming.destroy();
      };
      cleanup = () => signal?.removeEventListener('abort', abort);
      signal?.addEventListener('abort', abort, { once: true });
      if (signal?.aborted) abort();
    },
    async pull(controller) {
      try {
        const { value, done } = await reader.read();
        if (done) { cleanup(); controller.close(); }
        else controller.enqueue(value);
      } catch (error) { cleanup(); controller.error(error); }
    },
    cancel(reason) { cleanup(); return reader.cancel(reason); },
  });
}

function privateUnixFetch(target, options) {
  if (process.platform !== 'linux' || process.env.SHIJU_AUGGIE_RESTRICTED !== '1')
    throw new Error('Auggie Unix relay requires the restricted Linux launch');
  const socketPath = process.env.SHIJU_AUGGIE_RELAY_SOCKET;
  if (!socketPath || !isAbsolute(socketPath) || /[\x00-\x1f\x7f]/.test(socketPath))
    throw new Error('Auggie requires a private relay socket');
  const socket = lstatSync(socketPath);
  if (!socket.isSocket() || socket.uid !== process.getuid() || (socket.mode & 0o077))
    throw new Error('Auggie relay socket is not private');
  return new Promise((resolve, reject) => {
    // socketPath selects AF_UNIX directly. No DNS, TCP or redirect fallback.
    const outgoing = request({ socketPath, path: target.pathname, method: options.method,
      headers: Object.fromEntries(new Headers(options.headers)), signal: options.signal, agent: false }, incoming => {
      try {
        const headers = new Headers();
        for (const [name, value] of Object.entries(incoming.headers)) {
          for (const item of Array.isArray(value) ? value : value === undefined ? [] : [value])
            headers.append(name, item);
        }
        const status = incoming.statusCode;
        if (status >= 300 && status < 400) throw new Error('Auggie Unix relay rejected a redirect');
        const empty = status === 204 || status === 205;
        if (empty) incoming.resume();
        resolve(new Response(empty ? null : responseBody(incoming, options.signal), { status, headers }));
      } catch (error) {
        incoming.destroy();
        reject(error);
      }
    });
    outgoing.on('error', reject);
    outgoing.end(options.body);
  });
}
