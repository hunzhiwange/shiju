// The LPAC launcher supplies this handle. No named-pipe path or network target
// is accepted from config, ACP messages, model output or the environment.
import { dlopen, FFIType, ptr } from "bun:ffi"
import { Flag } from "@/flag/flag"
import { createWindowsToolChannel } from "./shiju-windows-tools.mjs"

let toolChannel: ReturnType<typeof createWindowsToolChannel> | undefined
const inputDecoder = new TextDecoder()
export function observeWindowsInput(chunk: Uint8Array) {
  if (Flag.SHIJU_MANAGED_WINDOWS_ACP) {
    if (!toolChannel) throw new Error("Private tool bootstrap required")
    toolChannel.observeBytes(inputDecoder.decode(chunk, { stream: true }))
  }
}
export function windowsTools(jsonSchema: (schema: any) => any) {
  if (!toolChannel) throw new Error("Private tool bootstrap required")
  return toolChannel.tools(jsonSchema)
}

const LIMIT = 4 * 1024 * 1024
const ORIGIN = "http://shiju.mimo.invalid"

export async function configureWindowsHost() {
  if (process.platform !== "win32" || !process.env.SHIJU_ACP_SESSION_PIPE) return
  const handle = Number(process.env.SHIJU_ACP_SESSION_PIPE)
  if (!Number.isSafeInteger(handle) || handle <= 0) throw new Error("Invalid private session handle")
  const api = dlopen("kernel32.dll", {
    ReadFile: { args: [FFIType.ptr, FFIType.ptr, FFIType.u32, FFIType.ptr, FFIType.ptr], returns: FFIType.i32 },
    WriteFile: { args: [FFIType.ptr, FFIType.ptr, FFIType.u32, FFIType.ptr, FFIType.ptr], returns: FFIType.i32 },
  }).symbols
  let sequence = 0
  let pending = Buffer.alloc(0)
  function rpc(params: Record<string, unknown>, method = "_shiju/mimo/model"): any {
    if (!Number.isSafeInteger(++sequence)) throw new Error("Private session sequence exhausted")
    const bytes = Buffer.from(JSON.stringify({ jsonrpc: "2.0", id: sequence, method, params }) + "\n")
    if (bytes.length > LIMIT) throw new Error("Private session request too large")
    let sent = 0
    while (sent < bytes.length) {
      const written = new Uint32Array(1)
      const part = bytes.subarray(sent)
      if (!api.WriteFile(handle, ptr(part), part.length, ptr(written), null) || !written[0]) {
        throw new Error("Private session write failed")
      }
      sent += written[0]
    }
    for (;;) {
      const newline = pending.indexOf(10)
      if (newline >= 0) {
        const response = JSON.parse(pending.subarray(0, newline).toString("utf8"))
        pending = pending.subarray(newline + 1)
        if (response.jsonrpc !== "2.0" || response.id !== sequence || response.error || !("result" in response)) {
          throw new Error("Private session request rejected")
        }
        return response.result
      }
      const block = Buffer.alloc(16384)
      const received = new Uint32Array(1)
      if (!api.ReadFile(handle, ptr(block), block.length, ptr(received), null) || !received[0]) {
        throw new Error("Private session read failed")
      }
      pending = Buffer.concat([pending, block.subarray(0, received[0])])
      if (pending.length > LIMIT) throw new Error("Private session response too large")
    }
  }
  toolChannel = createWindowsToolChannel((method: string, params: Record<string, unknown>) => rpc(params, method))
  const config = toolChannel.configure(rpc({ op: "configure" }))
  process.env.MIMOCODE_CONFIG_CONTENT = JSON.stringify(config)
  // Flag is imported before the command handler, so update its eager fields too.
  Flag.MIMOCODE_CONFIG_CONTENT = process.env.MIMOCODE_CONFIG_CONTENT
  Flag.MIMOCODE_DISABLE_AUTOUPDATE = true
  Flag.MIMOCODE_DISABLE_MODELS_FETCH = true
  Flag.MIMOCODE_DISABLE_GIT = true
  Flag.MIMOCODE_DISABLE_CLAUDE_CODE = true
  Flag.MIMOCODE_DISABLE_CLAUDE_CODE_PROMPT = true
  Flag.MIMOCODE_DISABLE_CLAUDE_CODE_COMMANDS = true
  for (const name of ["AUTOUPDATE", "MODELS_FETCH", "PROJECT_CONFIG", "CLAUDE_CODE", "CLAUDE_CODE_MCP", "GIT"]) {
    process.env[`MIMOCODE_DISABLE_${name}`] = "1"
  }
  const bridge: typeof fetch = async (input, init) => {
    const request = new Request(input, init)
    const url = new URL(request.url)
    if (url.origin !== ORIGIN) throw new Error("Private session network target rejected")
    if (url.href !== `${ORIGIN}/v1/chat/completions` || request.method !== "POST") {
      throw new Error("Private session route rejected")
    }
    if (request.signal.aborted) throw new Error("Private session cancelled")
    const body = await request.json()
    const opened = rpc({ op: "open", request: body })
    if (!Number.isSafeInteger(opened.stream) || opened.stream <= 0) throw new Error("Invalid private stream")
    const stream = opened.stream
    let closed = false
    const close = () => {
      if (!closed) {
        closed = true
        rpc({ op: "close", stream })
      }
    }
    return new Response(new ReadableStream<Uint8Array>({
      pull(controller) {
        try {
          if (request.signal.aborted) { close(); throw new Error("Private session cancelled") }
          const chunk = rpc({ op: "read", stream })
          if (chunk.eof === true) { closed = true; controller.close(); return }
          if (!Array.isArray(chunk.data) || chunk.data.length > 16384
              || !chunk.data.every((byte: unknown) => Number.isInteger(byte) && Number(byte) >= 0 && Number(byte) <= 255)) {
            throw new Error("Invalid private stream chunk")
          }
          controller.enqueue(Uint8Array.from(chunk.data))
        } catch { controller.error(new Error("Private session stream failed")) }
      },
      cancel() { close() },
    }), { headers: { "content-type": "text/event-stream" } })
  }
  // Preconnect must not create a second transport.
  bridge.preconnect = () => {}
  globalThis.fetch = bridge
}
