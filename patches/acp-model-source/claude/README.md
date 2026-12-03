# Claude fixed runtime sources

## Windows official components

`windows-upstream-package-lock.json` is the unmodified upstream ACP 0.31.0
lock from commit `84e05eecc51f354a35205f7b3f9ab6caf0699927`; its fixed SHA-256
is checked by `freeze_windows.py`. The published adapter's package metadata
matches this source tag. The freezer follows runtime and peer dependency edges
through the original npm nested layout, excluding development-only packages and
the seven non-target optional engine platforms per architecture. It never
selects a version from a range or executes npm, lifecycle scripts, or vendor code.

The production recipe in `managed_runtime/windows/claude.json` uses the existing
official-component installer. Each gateway downloads official Node 22.22.3,
the Node license, ACP 0.31.0, SDK 0.2.119, native Code 2.1.119 and their locked
runtime dependencies into its own private stage, then verifies the exact tree
before atomic publication. The fixed entry is `node.exe` with one absolute
argument pointing to `node_modules/@agentclientprotocol/claude-agent-acp/dist/index.js`.
The SDK's platform-specific engine and its nested Anthropic SDK 0.81.0 retain
their original resolution paths. No global npm prefix, `.cmd`, `npx` or PATH
Node is used. All original package files, including their license notices,
are retained. Source components are assembled locally for the user; this
repository does not redistribute Anthropic's proprietary executable or SDK.
Use remains subject to the legal agreements linked by their retained notices.

To regenerate source inventories only, without installing or executing code:

```sh
python3 patches/acp-model-source/claude/freeze_windows.py --cache /absolute/private/source-cache --contract crates/libs/acp-agent-registry/src/managed_runtime/windows/claude.json
```

Both model-source flags remain false. Installation identity does not establish
enterprise-policy handling, login, managed models, tools, skills or native
Windows acceptance. These gates require their own implementation and receipts.
ACP 0.26.0 remains a historical conversion-control candidate only; the Windows
installation recipe selects exactly 0.31.0 and applies no GNU model-only patch.

## Claude 0.26.0 GNU model-only candidate

Use an isolated npm prefix with the pinned Claude ACP 0.26.0 adapter and
Claude Agent SDK 0.2.96. Apply `apply-model-only.py <package-directory>` to
that prefix. The script checks the upstream adapter digest and patches only
`dist/acp-agent.js`, alongside the new `dist/model-only.mjs` module. The
separate Rust verifier also checks the original adapter entry, SDK and engine.

The candidate consumes the existing private native Messages profile and the
host-verified `CLAUDE_CODE_EXECUTABLE` path. It starts Code in the private
settings directory, with a fixed model and an explicit environment. Its
SDK options disable built-in tools, project settings, hooks, skills, and MCP
discovery. It checks the SDK MCP status before accepting a session. The ACP
surface provides new, prompt, cancel and close. It rejects account
authentication, non-text input, slash commands, model or permission changes,
and history restoration. Ordinary account use keeps its own unmodified prefix.

Release wiring must verify this candidate with
`access_policy::claude::verified_linux_model_only_engine` and keep it separate
from general Claude capabilities. Exercise the offline native Messages route
in both GNU architectures before changing any published capability.

The next tier is one host-catalogued read-only MCP tool. The pinned SDK hook
exposes `tool_use_id`, but its SDK MCP control message carries a server name
and a JSON-RPC request without that tool-use ID. The native HTTP path likewise
has no Shiju call-ID contract. The GNU projection consumes grants by exact
name, arguments, and ID, so a final dispatch path must propagate the ID
before this tier can enter acceptance.

After Linux runtime verification is authorized, run the patch option
assertions with `node model-only.test.mjs` in this directory. Set
`SHIJU_TEST_CLAUDE_MODEL_ONLY_ENTRY` to the patched prefix's absolute npm bin
and run the exact identity filter `acp_platform_claude_contract_model_only_identity`
with `-- --ignored`. These checks supplement the offline request
acceptance through the actual host.
