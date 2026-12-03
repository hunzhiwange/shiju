import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { runInNewContext } from "node:vm";

const contract = JSON.parse(readFileSync(new URL("./linux.json", import.meta.url), "utf8"));
for (const [arch, target] of Object.entries(contract.targets)) {
  const [original, patched] = target.edits.find(([, after]) => after.includes("Managed MCP unavailable"));
  const body = original.indexOf("{") + 1;
  const guard = patched.slice(body, patched.indexOf(original.slice(body)));
  const check = (servers, env) => runInNewContext(guard, { s: servers, process: { env } });
  test(`${arch} Linux model-only entry rejects all MCP mounts`, () => {
    const env = { SHIJU_KILO_LINUX_BOUND: "1" };
    check([], env);
    for (const server of [
      { type: "stdio", command: "unused" },
      { type: "sse", url: "http://127.0.0.1:1/mcp" },
      { type: "http", url: "http://127.0.0.1:1/mcp", headers: [] },
    ]) assert.throws(() => check([server], env), /Managed MCP unavailable/);
    check([{ type: "stdio", command: "unused" }], {});
  });
}
