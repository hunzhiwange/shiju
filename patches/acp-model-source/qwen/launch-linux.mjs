#!/usr/bin/env node
import { realpathSync } from "node:fs";
import { dirname } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

if (Number(process.versions.node.split(".")[0]) < 22) {
  throw new Error("Qwen Code 0.26.7 requires Node.js 22 or later");
}
const args = process.argv.slice(2);
if (args.length !== 1 || !["--acp", "--version"].includes(args[0])) {
  throw new Error("Unexpected fixed Qwen Linux launch arguments");
}
const entry = realpathSync(fileURLToPath(new URL(
  "./node_modules/@qwen-code/qwen-code/cli-entry.js", import.meta.url,
)));
// Keep native credentials and trust settings. Prevent Qwen's npm bootstrap
// from substituting another runtime or honoring a foreign relaunch.
delete process.env.QWEN_CODE_LAUNCHER_PATH;
delete process.env.QWEN_CODE_RELAUNCH_ARGS;
delete process.env.QWEN_CODE_STARTUP_VERSION;
delete process.env.SHIJU_QWEN_SKILL_ROOT;
delete process.env.CLI_VERSION;
process.env.QWEN_CODE_SKIP_UPDATE_CHECK_ONCE = "true";
process.env.QWEN_CODE_MANAGED_NPM_PIN = JSON.stringify({
  bootstrap: entry,
  updateRoot: dirname(entry),
  version: null,
});
process.argv[1] = entry;
await import(pathToFileURL(entry).href);
