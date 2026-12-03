# Gemini CLI 0.66.0 managed history patch

The patch targets the published Apache-2.0 `@google/gemini-cli@0.66.0`
bundle. Exact original and resulting SHA-256 values are in `hashes.json`.
It adds a hidden managed startup flag and a separate project state root.
Managed model configuration starts from the selected client model instead of
native Gemini thinking/topK presets, and the resolved model remains locked for
primary, helper and compression requests. The transport removes the CLI-inserted
`skip_thought_signature_validator` sentinel. It preserves opaque provider
signatures and fails explicitly for unsupported cross-protocol signatures.

Native 0.66.0 stores resumable ACP conversations below `GEMINI_CLI_HOME` together
with credentials/settings. A request-owned launch directory is removed when its
relay lease ends. Managed launches therefore require a separate private history
root keyed by tenant/project/session/provider/model/generation. The new
`--shiju-model-source` flag is rejected by an unpatched CLI; the patched CLI
requires `SHIJU_GEMINI_HISTORY_ROOT`. The driver owns and validates that directory.
The patch redirects only project temporary state, not OAuth credentials or global
settings. `cli_local` receives neither the flag nor the history environment.

Apply only to a disposable installation, never to the user's global CLI:

```sh
npm install --prefix target/acp-gemini-runtime --ignore-scripts --no-audit --no-fund --save-exact @google/gemini-cli@0.66.0
patch -p1 -d target/acp-gemini-runtime/node_modules/@google/gemini-cli < patches/acp-model-source/gemini/gemini-cli-0.66.0-history.patch
```

Verify each file against `hashes.json` before/after applying. Use that
installation's `node_modules/.bin` for offline acceptance. The managed registry
installs this artifact in its versioned revision directory.

The managed v3 scanner appends `SHIJU_GEMINI_SKILL_ROOT` after the native
project discovery roots, inside Gemini's existing trusted-workspace branch.
An empty selection keeps native discovery. A selected name that collides with
a native skill fails discovery explicitly. Gemini retains its native skill
settings, activation and file reader.

In `session_model`, an `activate_skill` call that requires native confirmation
offers one-time approval and rejection. The host accepts this structured
confirmation only from the verified bundle during the active session. Gemini's
policy engine still decides whether to allow, deny or request confirmation.

The managed v2 runtime adds structured ACP permission metadata for native MCP
tool invocations in `session_model` and offers only single-call allow and reject
options. ShiJu accepts the metadata only from a verified managed executable, for
a server mounted in the active session. MCP tools retain their generic ACP tool
kind, so a tool name or a server-provided read-only hint cannot activate
read-only auto-approval. Native workflow confirmations keep their existing
policy.

Gemini must already trust the workspace before its native MCP discovery runs.
An operator can point the managed process at an explicit native trust file using
`GEMINI_CLI_TRUSTED_FOLDERS_PATH`. The installer does not create trust entries or
change a user's existing Gemini settings.

Windows production installation now consumes the fixed official component
recipe in `managed_runtime/windows/gemini.json`, directly through the gateway's
normal installer. It downloads pinned Node, its license and the complete Gemini
and ConPTY npm archives into private staging, verifies every member and native
architecture, then publishes atomically. No ZIP hosting, npm execution or
lifecycle scripts are involved. The versioned `0.66.0-windows-model-source-v1` recipe verifies the complete
official input tree, applies the pinned history patch with exact input and output
hashes, then verifies the complete managed tree before publication. The prior
stock version is retained. Both model-source flags remain false pending native
security and functional evidence. The Windows x64 driver now binds private
history, snapshots both administrator policy layers and appends only the fixed
managed suffix; ARM64 binding remains explicitly gated.

Optional Windows ZIP preparation is implemented separately in `prepare_windows.py`.
It consumes the fixed per-architecture Node and npm inputs in the Windows
candidate contract, without network access, npm installation or vendor process
execution. The stock variant preserves the original bundle; the managed variant
pre-applies the exact history patch and verifies its reference outputs. Both
variants include the full extracted package trees and pin every ZIP member.
All EXE, DLL and Node native modules must match the selected PE architecture.
Sorted STORED entries use fixed timestamps and metadata. The CLI requires the
matching native Windows host and creates a private directory with owner-only DACL.

Outputs are review candidates only: `candidate.json` remains pending and omits
the release URL, with both model-source flags false. It must not replace the
production contract before artifact and native security review. Managed ZIPs
already contain patched bytes, so a future installation contract must retain an
empty Windows patch and must not apply the history patch a second time.
See `docs/dev/acp/windows/gemini.md` for deferred commands and remaining gates.
