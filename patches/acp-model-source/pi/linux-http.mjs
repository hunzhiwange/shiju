// The sandbox exposes only this AF_UNIX stream. There is no TCP/DNS fallback.
import { lstatSync } from 'node:fs';
import { request as httpRequest } from 'node:http';
import { Readable } from 'node:stream';

export function validateRequest(request, body, config) {
  const url = new URL(request.url);
  if (url.href !== 'http://127.0.0.1:1/v1/chat/completions' || request.method !== 'POST'
      || request.headers.get('authorization') !== `Bearer ${config.token}`
      || body.model !== config.model || body.stream !== true
      || (body.tools !== undefined && (!Array.isArray(body.tools) || body.tools.length !== 0)))
    throw new Error('Pi request is outside the bound model-only route');
}

export async function relayFetch(input, init, config) {
  const request = new Request(input, init);
  // Bound memory before decoding a supplier request.
  const chunks = []; let size = 0;
  if (request.body) for await (const chunk of request.body) {
    size += chunk.byteLength;
    if (size > 8 * 1024 * 1024) throw new Error('Pi model request exceeds limit');
    chunks.push(Buffer.from(chunk));
  }
  const bytes = Buffer.concat(chunks);
  validateRequest(request, JSON.parse(bytes.toString('utf8')), config);
  const socket = lstatSync('/run/shiju/relay.sock');
  if (!socket.isSocket() || socket.uid !== process.getuid() || (socket.mode & 0o077))
    throw new Error('Pi model relay is not private');
  return new Promise((resolve, reject) => {
    const outgoing = httpRequest({ socketPath: '/run/shiju/relay.sock',
      path: '/v1/chat/completions', method: 'POST', agent: false, signal: request.signal,
      headers: { authorization: `Bearer ${config.token}`, 'content-type': 'application/json',
        accept: 'text/event-stream', 'content-length': bytes.length } }, incoming => {
      try {
        const status = incoming.statusCode;
        if (status >= 300 && status < 400) throw new Error('Pi model relay rejected redirect');
        const headers = new Headers();
        for (const [name, value] of Object.entries(incoming.headers))
          for (const item of Array.isArray(value) ? value : value === undefined ? [] : [value])
            headers.append(name, item);
        const empty = status === 204 || status === 205;
        if (empty) incoming.resume();
        resolve(new Response(empty ? null : Readable.toWeb(incoming), { status, headers }));
      } catch (error) { incoming.destroy(); reject(error); }
    });
    outgoing.on('error', reject);
    outgoing.end(bytes);
  });
}
