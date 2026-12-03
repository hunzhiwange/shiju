# OpenCode 1.19.5 Windows ACP source recipe

This recipe prepares commit `810c0eba1a7348036f8bdf61e6632d0c36c6876c` from the MIT-licensed upstream repository. It does not replace the original ZIP install contract. Both production model-source gates remain closed until the prepared native artifacts and the host execution boundary are reviewed.

## Authentication and lifetime

`windows-auth.patch` connects the supplier's real `ServerAuth.Config` service and `ServerAuth.headers()` SDK path to one module-owned random 256-bit password. It activates only for Windows processes whose native argv contains the fixed `acp` command. The argument is already enforced by the installation contract and model driver. Module initialization precedes Effect config parsing; changing `process.env` late in the ACP handler would leave the eagerly captured SDK flags inconsistent with the listener.

The owned password is injected directly into Effect config and the SDK default header. It is never set in `process.env`, argv, a profile file, a diagnostic record or a receipt, so native tools and MCP children cannot inherit it. Inherited empty or attacker-selected password/username values cannot replace it. Explicit SDK credentials for other remote targets retain their existing behavior; the local ACP SDK uses the owned default. Other commands and non-Windows builds preserve upstream credentials. Per-process credentials disappear when the owned process terminates; they are not reusable session identifiers.

The ACP entry now acquires the actual listener through `Effect.acquireUseRelease`. EOF, failures during SDK/ACP initialization and interruption close the listener with `server.stop(true)`. Host Job cleanup remains mandatory for crashes and child tools; this change grants no filesystem, process or network permissions.

## Private model profile

The production `AcpLaunchProfile::new_for_agent("opencode", ...)` now creates a protected Windows request directory and pins the state-root ancestors. The driver creates private XDG config/cache/data/state and a dedicated scan home, publishes request-owned `opencode.json` containing an environment reference to the existing model-relay bearer, and binds all built-in auxiliary agents to the selected provider/model. Request teardown revokes the relay before removing the profile; historical state remains under the tenant/project/session-derived directory. The HTTP server password is absent from this host profile.

Machine policy is checked using the same `ProgramData` resolution and empty-value fallback as fixed upstream. Overrides in the agent environment are rejected. Existing `opencode.json` or `opencode.jsonc`, any filesystem object occupying those names, reparse paths and inspection errors fail closed. No machine configuration is redirected, deleted, merged away or overwritten. Installed-user login remains gated separately; private session-model configuration does not prove native login support.

## Source preparation

On an authorized machine, obtain an upstream checkout containing the fixed commit. Export to a **new directory outside that checkout**:

```powershell
py -3 patches/acp-model-source/opencode/prepare-windows.py C:\Private\opencode-upstream C:\Private\opencode-windows-source
```

The script exports only the fixed Git object, excludes local edits/untracked files, verifies the patch and test template hashes, validates both original source hashes, applies the exact diff, and validates prepared source hashes. Failure removes only the newly created export. The upstream checkout is never mutated. The source manifest records the pinned Bun `1.4.4`, source commit, patch hash and target package names. It deliberately contains no invented native artifact checksum.

## Deferred build and review

None of these commands were run during implementation. With Bun 1.4.4 and the upstream Windows native dependencies available, use the repository's build wrapper on the exported source. It verifies prepared source/test hashes, requires matching native process/OS architecture, uses the frozen lockfile and upstream build entry, selects x64 baseline or ARM64, and verifies the resulting PE architecture. It temporarily pins the upstream version/channel and removes release/bump variables, restoring the caller's environment afterward. This also avoids upstream trying to infer a version from the exported directory's absent `.git` or from npm `latest`.

```powershell
pwsh -File patches/acp-model-source/opencode/build-windows.ps1 -Source C:\Private\opencode-windows-source
# Separate upstream test, run from the exported packages/opencode directory:
bun test test/server/shiju-windows-auth.test.ts
```

The upstream build may run its own smoke test and generate metadata. It has not been authorized or executed in this implementation phase. The wrapper writes a private `windows-build-receipt.json` with status `built_not_reviewed`; it does not mark anything reviewed. Record complete package inventory and build inputs for each target as well. A source build is a new unsigned artifact: upstream Authenticode identity does not carry over. Preserve the original ZIP identity and native-login baseline separately.

Before updating `managed_runtime/windows/opencode.json`, review the produced artifact and connect it through the existing digest-checked installer. The model capability cannot be enabled merely by flipping `cli_local` or `session_model`: the requested permission mode, gateway binding, request credential isolation, current full-access authorization or the reviewed restricted Windows boundary, tool/MCP approvals and cleanup must all remain effective.

Task 53 does not need to add an OpenCode password to its shared `process.rs` or LPAC environment: this candidate authenticates inside the supplier process. It still needs to provide and verify the restricted process/IPC boundary compatible with OpenCode's loopback listener and permitted native tools. Original unpatched `opencode.exe` must not be treated as authenticated by this source recipe. The current stock-entry probe continues to report the closed production capability.
