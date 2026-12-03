// Runs before the supplier's lazy modules or any request/config input.
// Fail closed unless the inherited sandbox and synchronized exec lock are active.
const { dlopen, ptr } = await import("bun:ffi");
const library = dlopen("/runtime/libc.so.6", {
  prctl: { args: ["i32", "u64", "u64", "u64", "u64"], returns: "i32" },
  syscall: { args: ["i64", "u64", "u64", "ptr"], returns: "i64" },
});
try {
  if (library.symbols.prctl(39, 0, 0, 0, 0) !== 1
      || library.symbols.prctl(21, 0, 0, 0, 0) !== 2) throw Error("Missing inherited sandbox");
  const x64 = process.arch === "x64";
  if (!x64 && process.arch !== "arm64") throw Error("Unsupported sandbox ABI");
  const instructions = [];
  const emit = (code, jt, jf, k) => instructions.push([code, jt, jf, k]);
  emit(0x20, 0, 0, 4); // seccomp_data.arch
  emit(0x15, 1, 0, x64 ? 0xc000003e : 0xc00000b7);
  emit(0x06, 0, 0, 0x80000000); // KILL_PROCESS on an unexpected ABI
  emit(0x20, 0, 0, 0); // seccomp_data.nr
  if (x64) {
    emit(0x45, 0, 1, 0x40000000); // reject the x32 syscall ABI
    emit(0x06, 0, 0, 0x80000000);
  }
  for (const syscall of x64 ? [59, 322] : [221, 281]) {
    emit(0x15, 0, 1, syscall);
    emit(0x06, 0, 0, 0x00050001); // ERRNO(EPERM) for execve/execveat
  }
  emit(0x06, 0, 0, 0x7fff0000);
  const bytes = new Uint8Array(instructions.length * 8);
  const view = new DataView(bytes.buffer);
  instructions.forEach(([code, jt, jf, k], index) => {
    view.setUint16(index * 8, code, true);
    view.setUint8(index * 8 + 2, jt);
    view.setUint8(index * 8 + 3, jf);
    view.setUint32(index * 8 + 4, k, true);
  });
  // sock_fprog on the two supported little-endian 64-bit ABIs.
  const program = new BigUint64Array([BigInt(instructions.length), BigInt(ptr(bytes))]);
  if (Number(library.symbols.syscall(x64 ? 317 : 277, 1, 1, ptr(program))) !== 0) {
    throw Error("Unable to synchronize session exec lock");
  }
} finally {
  library.close();
}

process.argv = process.argv.filter(arg => arg !== "--shiju-linux-bound");
process.env.SHIJU_KILO_LINUX_BOUND = "1";
process.env.KILO_CONFIG_CONTENT = await Bun.file("/run/shiju/config/bound.json").text();
for (const key of "PROJECT_CONFIG MODELS_FETCH AUTOUPDATE LSP_DOWNLOAD SKILL_SHELL EXTERNAL_SKILLS CLAUDE_CODE".split(" ")) {
  process.env["KILO_DISABLE_" + key] = "1";
}
for (const key of ["CONFIG", "CACHE", "DATA", "STATE"]) {
  process.env["XDG_" + key + "_HOME"] = (key === "CONFIG" || key === "CACHE" ? "/tmp/scratch/" : "/tmp/home/") + key;
}
const upstream = globalThis.fetch.bind(globalThis);
globalThis.fetch = (input, init) => {
  const request = new Request(input, init);
  const url = new URL(request.url);
  if (url.origin !== "http://127.0.0.1:1" || url.pathname !== "/v1/chat/completions"
      || url.search || url.hash || url.username || url.password || request.method !== "POST") {
    throw Error("Unreviewed model route");
  }
  return upstream(request, { unix: "/run/shiju/relay.sock", redirect: "error" });
};
