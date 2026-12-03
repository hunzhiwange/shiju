// Run only inside the hash-verified, privately prepared source tree.
import { resolve } from "node:path";
import { compileCodingAgent } from "./packages/coding-agent/scripts/compile-binary";

if (process.platform !== "win32" || !["x64", "arm64"].includes(process.arch)
    || Bun.version !== "1.4.4" || process.argv.length !== 3) {
  throw new Error("OMP candidate requires native Windows Bun 1.4.4 and one output path");
}
await compileCodingAgent({
  repoRoot: import.meta.dir,
  entrypoint: resolve(import.meta.dir, "packages/coding-agent/src/shiju-windows-entry.ts"),
  outfile: resolve(process.argv[2]),
  native: { platform: "win32", arch: process.arch },
  executablePath: process.execPath,
  minifyIdentifiers: true,
});
