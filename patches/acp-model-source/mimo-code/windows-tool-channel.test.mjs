import test from "node:test"
import assert from "node:assert/strict"
import { createWindowsToolChannel } from "./windows-tool-channel.mjs"

const descriptor = { service: "reviewed", tool: "lookup", description: "Selected lookup",
  inputSchema: { type: "object", properties: { query: { type: "string" } }, required: ["query"] } }
const bootstrap = () => ({ requestIdentity: "launch-reference", config: { permission: { "*": "deny" } }, tools: [descriptor] })
const prompt = { jsonrpc: "2.0", id: 3, method: "session/prompt", params: { sessionId: "active" } }

test("selected schemas and original invocation identity reach the private host", async () => {
  const frames = []
  const result = { content: [{ type: "text", text: "独立结果" }], structuredContent: { ok: true } }
  const channel = createWindowsToolChannel((method, params) => { frames.push({ method, params }); return result })
  assert.deepEqual(channel.configure(bootstrap()), { permission: { "*": "deny" } })
  const tools = channel.tools((schema) => schema)
  assert.deepEqual(Object.keys(tools), ["mcp__reviewed__lookup"])
  assert.deepEqual(tools.mcp__reviewed__lookup.inputSchema, descriptor.inputSchema)
  const input = JSON.stringify(prompt) + "\n"
  channel.observeBytes(input.slice(0, 11))
  channel.observeBytes(input.slice(11))
  const args = { query: "中文", nested: { array: [1, false, null] } }
  assert.equal(await tools.mcp__reviewed__lookup.execute(args, { toolCallId: "call_7" }), result)
  assert.deepEqual(frames, [{ method: "_shiju/mimo/tool", params: {
    sessionId: "active", promptId: 3, requestIdentity: "launch-reference",
    service: "reviewed", tool: "lookup", callId: "call_7", arguments: args,
  } }])
})

test("denial consumes the call ID and cannot retry or fall back", async () => {
  let calls = 0
  const channel = createWindowsToolChannel(() => { calls++; throw new Error("host rejected") })
  channel.configure(bootstrap()); channel.observe(prompt)
  const tool = channel.tools((value) => value).mcp__reviewed__lookup
  await assert.rejects(tool.execute({ query: "selected" }, { toolCallId: "once" }), /host rejected/)
  await assert.rejects(tool.execute({ query: "changed" }, { toolCallId: "once" }), /already consumed/)
  assert.equal(calls, 1)
})

test("missing prompt, missing call ID and aborted invocation never dispatch", async () => {
  let calls = 0
  const channel = createWindowsToolChannel(() => { calls++; return {} })
  channel.configure(bootstrap())
  const tool = channel.tools((value) => value).mcp__reviewed__lookup
  await assert.rejects(tool.execute({}, { toolCallId: "x" }), /rejected/)
  channel.observe(prompt)
  await assert.rejects(tool.execute({}, {}), /rejected/)
  await assert.rejects(tool.execute({}, { toolCallId: "x", abortSignal: AbortSignal.abort() }), /rejected/)
  assert.equal(calls, 0)
})

test("cancellation during dispatch prevents publishing a late result", async () => {
  const channel = createWindowsToolChannel(() => {
    channel.observe({ jsonrpc: "2.0", method: "session/cancel", params: { sessionId: "active" } })
    channel.observe({ ...prompt, id: 4 })
    return { content: [{ type: "text", text: "late" }] }
  })
  channel.configure(bootstrap()); channel.observe(prompt)
  await assert.rejects(channel.tools((value) => value).mcp__reviewed__lookup.execute({}, { toolCallId: "x" }), /revoked/)
})

test("foreign cancellation, overlapping prompts and repeated configuration reject", () => {
  const channel = createWindowsToolChannel(() => assert.fail("unexpected dispatch"))
  channel.configure(bootstrap()); channel.observe(prompt)
  assert.throws(() => channel.observe({ ...prompt, id: 4 }), /identity/)
  assert.throws(() => channel.observe({ jsonrpc: "2.0", method: "session/cancel", params: { sessionId: "other" } }), /Foreign/)
  assert.throws(() => channel.configure(bootstrap()), /bootstrap/)
})

test("tool catalog accepts no inferred identity, duplicates or invalid schema", () => {
  for (const value of [
    { ...bootstrap(), requestIdentity: "" },
    { ...bootstrap(), tools: [descriptor, descriptor] },
    { ...bootstrap(), tools: [{ ...descriptor, service: "reviewed__other" }] },
    { ...bootstrap(), tools: [{ ...descriptor, inputSchema: null }] },
  ]) assert.throws(() => createWindowsToolChannel(() => assert.fail()).configure(value))
})
