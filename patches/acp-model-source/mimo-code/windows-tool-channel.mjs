// Pure protocol state, shared by the fixed candidate and its independent tests.
const identifier = (value) => typeof value === "string" && /^[A-Za-z0-9_-]{1,128}$/.test(value) && !value.includes("__") && !value.startsWith("_") && !value.endsWith("_")
const callId = (value) => typeof value === "string" && /^[\x21-\x7e]{1,256}$/.test(value)
const object = (value) => value !== null && typeof value === "object" && !Array.isArray(value)

export function createWindowsToolChannel(rpc) {
  let identity
  let active
  let pending = ""
  const catalog = new Map()
  const used = new Set()
  return {
    configure(bootstrap) {
      if (identity || !object(bootstrap) || !callId(bootstrap.requestIdentity)
          || !object(bootstrap.config) || !Array.isArray(bootstrap.tools) || bootstrap.tools.length > 256) {
        throw new Error("Invalid private tool bootstrap")
      }
      const selected = new Map()
      for (const tool of bootstrap.tools) {
        if (!object(tool) || !identifier(tool.service) || !identifier(tool.tool)
            || typeof tool.description !== "string" || !object(tool.inputSchema)) {
          throw new Error("Invalid private tool descriptor")
        }
        const name = `mcp__${tool.service}__${tool.tool}`
        if (selected.has(name)) throw new Error("Duplicate private tool descriptor")
        selected.set(name, JSON.parse(JSON.stringify(tool)))
      }
      identity = bootstrap.requestIdentity
      for (const [name, tool] of selected) catalog.set(name, tool)
      return bootstrap.config
    },
    observe(message) {
      if (!identity) throw new Error("Private tool bootstrap required")
      if (!object(message) || message.jsonrpc !== "2.0") throw new Error("Invalid ACP envelope")
      if (message.method === "session/prompt") {
        const session = message.params?.sessionId
        if (active || typeof session !== "string" || !session.length
            || !(typeof message.id === "string" || Number.isSafeInteger(message.id))) {
          throw new Error("Invalid private prompt identity")
        }
        active = { sessionId: session, promptId: message.id }
      } else if (message.method === "session/cancel") {
        if (!active || message.params?.sessionId !== active.sessionId) throw new Error("Foreign private cancellation")
        active = undefined
      }
    },
    observeBytes(chunk) {
      pending += chunk
      if (Buffer.byteLength(pending, "utf8") > 4 * 1024 * 1024) throw new Error("ACP input exceeds limit")
      for (;;) {
        const newline = pending.indexOf("\n")
        if (newline < 0) return
        const frame = pending.slice(0, newline)
        pending = pending.slice(newline + 1)
        this.observe(JSON.parse(frame))
      }
    },
    tools(jsonSchema) {
      if (!identity) throw new Error("Private tool bootstrap required")
      return Object.fromEntries([...catalog].map(([name, tool]) => [name, {
        description: tool.description,
        inputSchema: jsonSchema(tool.inputSchema),
        execute: async (args, options) => {
          if (!active || !callId(options?.toolCallId) || !object(args) || options?.abortSignal?.aborted) {
            throw new Error("Private tool invocation rejected")
          }
          // Never retry, reuse an approval, change service, or fall back to MCP.
          if (used.has(options.toolCallId)) throw new Error("Private tool call already consumed")
          const invocation = active
          const params = JSON.parse(JSON.stringify({ ...invocation, requestIdentity: identity,
            service: tool.service, tool: tool.tool, callId: options.toolCallId, arguments: args }))
          used.add(options.toolCallId)
          const result = rpc("_shiju/mimo/tool", params)
          if (active !== invocation || options?.abortSignal?.aborted) throw new Error("Private tool invocation revoked")
          return result
        },
      }]))
    },
  }
}
