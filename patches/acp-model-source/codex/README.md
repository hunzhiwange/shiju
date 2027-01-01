# Codex ACP patches

## macOS managed runtime

Fixed published adapter: `@agentclientprotocol/codex-acp@2.13.0`.
Fixed actual adapter-resolved engine: `@openai/codex@0.175.0`.
Original `dist/index.js` SHA-256:
`a1c465ed2667750c1edf30dd459889bb975f7e011a48ea5f64463687ffe4a23b`.
Patched bundle SHA-256:
`c01173750226c4714ed81db7c7c714cd8188053a90295dac4769201e17c3e6ad`.

The v3 installation exposes `fast-mode` as a select. It offers Standard and the
speed tiers advertised by the current model, including Ultrafast when available.
Standard clears the turn service tier. The gateway still recognizes the pinned
v2 installation and its boolean speed control until the adapter is upgraded.

The patch removes the adapter's fixed title model so title turns use the native
app-server model. Upstream prompt suggestions sample the current thread. Managed
mode additionally binds new/resumed/forked threads and all turns, including
collaboration settings, to the selected model/provider/config. Permissions and
sandbox fields remain under their existing controls.

Managed routing config stays in a disposable private CODEX_HOME. The actual
app-server uses SHIJU_CODEX_HISTORY_HOME for resumable state; only non-secret
routing fields and the selected model_context_window go through its verified
native global `-c` entry. The driver creates history directories with owner/0700
checks and rejects symlinks. No account files are copied. Only the dedicated
short-lived relay token and OS runtime enter the engine's environment. Raw adapter
logging is disabled; a missing relay credential fails startup. Neither config
files nor process argv contain the token; generated native overrides are checked.

Managed launches use exactly `cli --shiju-model-source`. An unpatched adapter
forwards this to the fixed engine, which rejects it with exit 2. The patched
entry starts ACP. This prevents silent partial support on unpatched adapters.
Native cli_local receives no managed flag, model override, or history override;
its auxiliary turns inherit its own native model configuration.

Install only into an isolated repository-local directory and check the original
hash before applying the patch. Do not patch an ambient/global installation:

```sh
npm install --prefix target/acp-codex-inspection/runtime --no-audit --no-fund --ignore-scripts --save-exact @agentclientprotocol/codex-acp@2.13.0 @openai/codex@0.175.0
shasum -a 256 target/acp-codex-inspection/runtime/node_modules/@agentclientprotocol/codex-acp/dist/index.js
patch -p1 -d target/acp-codex-inspection/runtime/node_modules/@agentclientprotocol/codex-acp < patches/acp-model-source/codex/codex-acp-2.13.0-model-source.patch
node --check target/acp-codex-inspection/runtime/node_modules/@agentclientprotocol/codex-acp/dist/index.js
target/acp-codex-inspection/runtime/node_modules/.bin/codex-acp --shiju-model-source-check
```

The marker is `codex-acp 2.13.0 shiju-model-source-v1`. The private production
registry verifier checks the exact patched hash and the fixed engine package
metadata. The marker is available for inspection. The Linux install contract
additionally pins the wrapper and the platform engine by digest.

The following fixture probes document the previously reviewed 2.5.0 release.
Their historical results apply to that release.

```sh
python3 docs/shiju/acp-model-source/evidence/codex/probe_adapter.py managed
python3 docs/shiju/acp-model-source/evidence/codex/probe_adapter.py cli-local
python3 docs/shiju/acp-model-source/evidence/codex/probe_adapter.py managed-missing-credential
```

Managed probes delete the old runtime directory, rotate the token/provider lease,
restore the original thread, and change models with a separate history root.
They also verify that history contains neither token's bytes. The probes observe title requests independently. See the [evidence](../../../docs/shiju/acp-model-source/evidence/codex.md)
for actual production-path requests and coordinated regression instructions.


Native skill mounts use the versioned `shiju.skillMounts` ACP metadata. The
reviewed bridge validates a single session view root, adds it alongside native
skill roots from additional directories via `skillsExtraRootsSet`, and retains
it across prompt refreshes. Skill mounts use discovery only and leave workspace
write permissions intact. The client requires the bridge capability before
creating a mounted session. Production client cache identity includes the tenant,
project, logical session and skill revision, so process-scoped roots cannot be
shared between logical sessions. Replacements use a fresh process and restore
history. The exact bundle hash is pinned in `managed_runtime/contracts.json`;
the model-source marker remains unchanged because its routing contract persists.

## Linux managed engine

The Linux installation uses ACP 2.5.0 and Codex 0.165.0. It applies
`codex-acp-2.5.0-model-source.patch` followed by `codex-acp-2.5.0-linux-engine.patch`. The second patch affects managed startup on Linux.
The bridge starts the fixed sibling npm wrapper in Node. It rejects a redirected
wrapper, a nested platform package, and a missing platform package before the
wrapper can use its vendor fallback. It doesn't change the ordinary ACP entry or
the Apple Silicon bundle.

`linux-engine.json` records the exact Linux adapter digest, the wrapper and
platform archive integrity values, and the engine entry and helper digests.
The GNU host targets use the corresponding upstream musl payloads shipped by
the npm wrapper. Installation needs Node.js, npm with optional dependencies
enabled, and patch tooling. Install the bridge and wrapper at the fixed versions
into the managed layout and compare the lockfile archive integrity values.
The Codex-specific registry verifier in
`crates/libs/acp-agent-registry/src/managed_runtime/codex.rs` checks the exact
bridge, wrapper, platform package metadata, native executable and pinned
helpers. It streams the hashes and rejects redirected files. Task 48 wires the Linux installer and runtime dispatch to the verifier.

Source archives are published by [npm](https://registry.npmjs.org/@openai%2fcodex/0.165.0).
The fixed engine also has an [upstream release](https://github.com/openai/codex/releases/tag/rust-v0.165.0).

## Linux host-mounted MCP candidate

The candidate accepts one HTTP projection of a host-reviewed mounted stdio
service on native Responses. It rejects an additional server, a direct stdio
or SSE declaration, and an existing native MCP configuration. Its read-only
mode declines native command, file-change, permission, and MCP form approval
requests. Native tools and static MCP are outside the candidate's capability.

The bridge binds the native approval question to an in-progress
`item/started` record using thread, turn and item ID. ACP receives the original
arguments, the exact tool ID and the catalog name `mcp__<server>__<tool>`.
Only an explicit allow-once answer can complete the native question. The
Codex-owned projection reads the engine's `params._meta.callId` through the
driver's `host_mcp_call_id` helper. The host consumes that ID with the exact
catalog name and arguments before calling stdio. JSON-RPC request IDs and
`shijuCallId` are invalid on this projection.

The candidate requires task 48's private process isolation and relay dispatch.
The public Linux capability stays gated.
