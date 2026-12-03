import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { runInNewContext } from "node:vm";
import { createHash } from "node:crypto";

const source = readFileSync(new URL("./linux-bound.js", import.meta.url), "utf8");
const manifest = JSON.parse(readFileSync(new URL("./linux.json", import.meta.url), "utf8"));
const javascript = source.replace('await import("bun:ffi")', 'ffi');

for (const [arch, target] of Object.entries(manifest.targets)) {
  test(`${arch} pins the bootstrap and retains the native listener branch`, () => {
    assert.equal(manifest.bootstrap_sha256, createHash("sha256").update(source).digest("hex"));
    const [, loader] = target.edits.find(([before]) => before === "// @bun\n");
    assert.ok(loader.includes('if(process.argv.includes("--shiju-linux-bound"))await import("/run/shiju/config/bootstrap.mjs")'));
    const [before, after] = target.edits.find(([before]) => before.includes("cli.acp.server.listen"));
    assert.ok(after.includes("t.Default().app.fetch(...args)"));
    assert.ok(after.includes(before.slice(2, before.indexOf(",o="))));
  });
}

function context(arch = "x64", {seccomp = 0, inherited = true} = {}) {
  const calls = [], pointers = [];
  let locked = false, closed = false, configReads = 0;
  const settings = JSON.stringify({model: "session/model"});
  const c = {
    process: {arch, argv: ["kilo", "acp", "--pure", "--shiju-linux-bound"], env: {}},
    Request, URL,
    ffi: {
      ptr: value => {pointers.push(value); return pointers.length;},
      dlopen: path => {
        assert.equal(path, "/runtime/libc.so.6");
        return {symbols: {
          prctl: option => inherited ? option === 39 ? 1 : 2 : 0,
          syscall: (...args) => {calls.push(args); locked = seccomp === 0; return seccomp;},
        }, close: () => {closed = true;}};
      },
    },
    Bun: {file: path => {
      assert.equal(locked, true);
      assert.equal(closed, true);
      assert.equal(path, "/run/shiju/config/bound.json");
      configReads++;
      return {text: async () => settings};
    }},
    fetch: async (...args) => {calls.push(args); return "response";},
  };
  return {c, calls, pointers, settings, configReads: () => configReads};
}

for (const arch of ["x64", "arm64"]) {
  test(`${arch} locks exec across all threads before reading config`, async () => {
    const {c, calls, pointers, configReads} = context(arch);
    await runInNewContext(`(async()=>{${javascript}})()`, c);
    assert.deepEqual(calls[0].slice(0, 3), [arch === "x64" ? 317 : 277, 1, 1]);
    const filter = new DataView(pointers[0].buffer);
    assert.equal(filter.getUint32(12, true), arch === "x64" ? 0xc000003e : 0xc00000b7);
    assert.equal(configReads(), 1);
    for (const failure of [{inherited: false}, {seccomp: -1}, {seccomp: 42}]) {
      const failed = context(arch, failure);
      await assert.rejects(runInNewContext(`(async()=>{${javascript}})()`, failed.c));
      assert.equal(failed.configReads(), 0);
    }
  });
}

test("Unix transport preserves body, authorization, streaming and cancellation", async () => {
  const {c, calls, settings} = context();
  await runInNewContext(`(async()=>{${javascript}})()`, c);
  const stop = new AbortController();
  assert.equal(await c.fetch("http://127.0.0.1:1/v1/chat/completions", {
    method: "POST", body: "selected model", signal: stop.signal, headers: {authorization: "Bearer private"},
  }), "response");
  const [request, init] = calls[1];
  assert.equal(await request.text(), "selected model");
  assert.equal(request.headers.get("authorization"), "Bearer private");
  assert.equal(init.unix, "/run/shiju/relay.sock");
  assert.equal(init.redirect, "error");
  stop.abort();
  assert.equal(request.signal.aborted, true);
  assert.deepEqual(Array.from(c.process.argv), ["kilo", "acp", "--pure"]);
  assert.equal(c.process.env.KILO_CONFIG_CONTENT, settings);
  assert.equal(c.process.env.XDG_CONFIG_HOME, "/tmp/scratch/CONFIG");
  for (const url of ["https://example.invalid/v1/chat/completions", "http://127.0.0.1:1/v1/responses",
    "http://127.0.0.1:1/v1/chat/completions?secret=1"]) {
    assert.throws(() => c.fetch(url, {method: "POST"}), /Unreviewed model route/);
  }
  assert.throws(() => c.fetch("http://127.0.0.1:1/v1/chat/completions"), /Unreviewed model route/);
  assert.equal(calls.length, 2);
});
