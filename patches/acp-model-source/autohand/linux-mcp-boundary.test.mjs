import assert from "node:assert/strict";
import test from "node:test";
import { guardMcpConnections } from "./linux-mcp-boundary.mjs";
import { requireMcpApproval } from "./session-boundary.mjs";

test("connects only the approved projection and rejects selection replacement", async () => {
  const url = "http://127.0.0.1:12345/shiju-vtcode-mcp/project";
  const authorization = "Bearer fixture";
  const config = { name: "project", transport: "http", url, headers: { Authorization: authorization } };
  const projected = {
    name: "project", type: "http", url, headers: [{ name: "Authorization", value: authorization }]
  };
  const attempts = [];
  const manager = {
    async connect(candidate) { attempts.push(candidate); },
    async callTool() { throw new Error("unexpected tool invocation"); }
  };
  const select = guardMcpConnections(manager);
  const approve = requireMcpApproval({ getMcpManager: () => manager }, {}, "session");
  const denied = /outside the host selection/;

  await assert.rejects(manager.connect({ name: "project", transport: "stdio" }), denied);
  await assert.rejects(manager.connect(config), denied);
  assert.throws(() => select([projected, projected], approve), /Invalid AutoHand host MCP selection/);
  assert.throws(() => select([{ ...projected, url: "https://example.invalid" }], approve), /selected host MCP relay/);
  await assert.rejects(manager.connect(config), denied);
  assert.deepEqual(attempts, []);

  select([projected], approve);
  await assert.rejects(manager.connect({ ...config, transport: "stdio" }), denied);
  await assert.rejects(manager.connect({ ...config, headers: {} }), denied);
  await assert.rejects(manager.connect({
    ...config, headers: Object.assign(Object.create(config.headers), { Unrelated: "fixture" })
  }), denied);
  assert.throws(() => select([], approve), /requires a new managed session/);
  await manager.connect(config);
  assert.deepEqual(attempts, [config]);
});

test("dispatch requires approval for this input and a live call", async () => {
  const name = "project";
  const url = `http://127.0.0.1:12345/shiju-vtcode-mcp/${name}`;
  const authorization = "Bearer fixture";
  const requests = [];
  const calls = [];
  const manager = {
    servers: new Map(),
    async connect(config) {
      this.servers.set(config.name, { config });
    },
    async callTool(server, tool, input) {
      calls.push({ server, tool, input });
      return "fixture";
    }
  };
  const connection = {
    async requestPermission(request) {
      requests.push(request);
      assert.equal(calls.length, 0);
      return { outcome: decision };
    },
  };
  let decision = { outcome: "selected", optionId: "reject_once" };
  const select = guardMcpConnections(manager);
  const approve = requireMcpApproval({ getMcpManager: () => manager }, connection, "fixture-session");
  select([{ name, type: "http", url, headers: [{ name: "Authorization", value: authorization }] }], approve);
  await manager.connect({ name, transport: "http", url, headers: { Authorization: authorization } });

  const input = { path: "fixture.txt" };
  await assert.rejects(manager.callTool(name, "read", input), /skipped by user/);
  decision = { outcome: "selected", optionId: "allow_once" };
  await assert.rejects(manager.callTool(name, "read", input, { signal: AbortSignal.abort() }),
    { name: "AbortError" });
  assert.deepEqual(calls, []);
  assert.equal(await manager.callTool(name, "read", input), "fixture");
  assert.deepEqual(calls, [{ server: name, tool: "read", input }]);
  assert.equal(new Set(requests.map(({ toolCall }) => toolCall.toolCallId)).size, 3);
  for (const { sessionId, toolCall } of requests) {
    assert.equal(sessionId, "fixture-session");
    assert.equal(toolCall.title, "mcp__project__read");
    assert.deepEqual(toolCall.rawInput, input);
  }
});
