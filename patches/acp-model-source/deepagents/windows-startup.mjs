// This Windows artifact has no CLI-local or inherited-account mode.
if (process.platform !== "win32" || process.argv.length !== 2) {
  throw new Error("DeepAgents Windows requires the fixed host launch");
}
const shijuConfig = process.env.SHIJU_DEEPAGENTS_CONFIG;
const shijuCanonical = value => path.toNamespacedPath(fs.realpathSync(value));
const shijuHome = shijuConfig && path.isAbsolute(shijuConfig)
  ? shijuCanonical(path.dirname(shijuConfig)) : null;
if (!shijuHome || path.toNamespacedPath(shijuConfig) !== path.join(shijuHome, "deepagents.json") ||
    shijuCanonical(shijuConfig) !== path.toNamespacedPath(shijuConfig) || !fs.lstatSync(shijuConfig).isFile()) {
  throw new Error("DeepAgents requires private host configuration");
}
const shijuLaunch = JSON.parse(fs.readFileSync(shijuConfig, "utf8"));
const shijuRelay = new URL(process.env.OPENAI_BASE_URL ?? "");
if (Object.keys(shijuLaunch).sort().join(",") !== "model,reference,workspace" ||
    typeof shijuLaunch.model !== "string" || !shijuLaunch.model ||
    /[\s=\x00-\x1f\x7f]/.test(shijuLaunch.model) ||
    !/^vw-session-model:[0-9a-f]{64}$/.test(shijuLaunch.reference) ||
    shijuLaunch.reference !== process.env.VW_ACP_LAUNCH_REFERENCE ||
    typeof shijuLaunch.workspace !== "string" ||
    shijuCanonical(shijuLaunch.workspace) !== shijuCanonical(process.cwd()) ||
    shijuRelay.protocol !== "http:" || shijuRelay.hostname !== "127.0.0.1" ||
    !shijuRelay.port || shijuRelay.pathname !== "/v1" || shijuRelay.username ||
    shijuRelay.password || shijuRelay.search || shijuRelay.hash ||
    !/^[0-9a-f]{64}$/.test(process.env.OPENAI_API_KEY ?? "")) {
  throw new Error("DeepAgents private model binding is invalid");
}
for (const key of ["HOME", "USERPROFILE", "APPDATA", "LOCALAPPDATA", "TEMP", "TMP"]) {
  process.env[key] = shijuHome;
}
process.argv.push("--model", `openai:${shijuLaunch.model}`, "--workspace", shijuLaunch.workspace);
delete process.env.SHIJU_DEEPAGENTS_CONFIG;
