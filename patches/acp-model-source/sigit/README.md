# siGit 1.7.10 host boundary

The fixed upstream source is built separately from the user's native installation.
`host-boundary.patch` removes failed filesystem/terminal callback fallbacks, asks
for host authorization on every tool invocation, and removes pre-approval file
previews, ambient tool/session hooks and automatic project instruction loading.
The built-in read/create/edit/multi-edit and foreground command tools use
host-backed execution. Explicitly selected stdio MCP tools can coexist with
them under the macOS read-only sandbox. Native fallback tools, automatic
subagents and ambient MCP discovery stay disabled. Use the pinned
managed executable.

Build with the repository Cargo slot runner and `MISTRALRS_METAL_PRECOMPILE=0`.
This is the upstream-supported runtime Metal compilation path, not a disabled
permission check. Source and patch checksums are pinned in managed contracts.

Upstream v1.7.10 declares Apache-2.0 in its `LICENSE` and includes a `NOTICE`
with copyright and trademark attribution. Sources:
https://github.com/getsigit/sigit/blob/v1.7.10/LICENSE and
https://github.com/getsigit/sigit/blob/v1.7.10/NOTICE.
This is a modified, locally built managed artifact, not an unmodified official
release. The upstream protocol version remains 1.7.10; the separate source,
patch and binary digests in the build receipt identify the reviewed derivative.
Retain the upstream LICENSE and NOTICE when redistributing derived artifacts.

## Explicit stdio MCP on macOS

The managed installer keeps this revision beside the previous host-only
runtime. Built-in tools retain their existing approval and execution paths.
The explicitly selected service starts in the workspace with a cleared
environment, read-only access, and no network or subprocess creation.
Each MCP invocation uses the existing ACP host approval. An MCP error
becomes a failed tool event, and discovery with an empty tool catalog fails
session setup.

For an indexed workspace, siGit automatically prepares missing SQLite
sidecars before launching an explicit RustCodeGraph stdio service. The
macOS system SQLite helper can write only the sidecars and exits before the
read-only service starts. Existing workspace MCP configuration is enough.

## Native skill discovery in managed session-model launches

On Darwin arm64, the managed session scanner reads bounded frontmatter from
the project's native `.sigit/skills` and `.claude/skills` directories. It
also checks the host's private session view and appends its validated sources.
Project roots keep siGit's existing name precedence. Files opened for
discovery must be regular files reached without symlinks. The session view's
host-created links are checked against their registered targets.

The native `skill` tool activates a name advertised for the current turn.
Activation and attachment reads use ACP filesystem callbacks and host
permission policy. Selected sources outside the project are eligible for
read callbacks with an active skill lease. User-global discovery stays
disabled in managed ACP. The stdio MCP sandbox and approval path are unchanged.

## Windows host-boundary candidate

`windows-candidate.json` pins the same 1.7.10 source archive and host-boundary
patch, plus Cargo.lock, LICENSE and NOTICE. The candidate builder selects Rust
1.99.1; upstream's source only selects `stable`. On each native Windows x64 or
ARM64 standard-user build host, run this separately during authorized regression:

```powershell
py -3 patches/acp-model-source/sigit/build_windows.py "$env:TEMP"
```

The builder verifies the native MSVC Rust host, creates an owner-only DACL root,
checks all source archive paths before extraction, skips upstream development
symlinks, and applies the pinned patch with isolated Git configuration and repository
discovery. Cargo runs serially with `--locked` in the
repository slot and Windows Job lifecycle. Static CRT flags match upstream's
Windows configuration. The candidate retains LICENSE, NOTICE and a build receipt
with its actual PE architecture and executable digest. Cleanup failures retain
source files while slot-owned processes may still be using them.

This entry builds only the host-boundary candidate. It does not install, publish,
or change `managed_runtime/windows/sigit.json`. Its receipt leaves managed launch,
model sources, MCP and skills disabled. No Windows build or runtime validation
has been performed. Native dependency inspection and protocol execution remain
required. The Linux projection and skills patches are not included: the Windows
host projection, file boundary and lifecycle integration must be reviewed first.

## GNU/Linux read-only chat derivative

`linux-readonly.json` is a separate v7 recipe; the v6 Skill/MCP probe remains
unchanged. Prepare on any development host without Cargo:

```sh
python3 patches/acp-model-source/sigit/prepare_linux.py prepare target/acp-sigit-inputs/readonly-v7 --archive target/acp-sigit-inputs/source.tar.gz
```

Omit `--archive` to download the pinned HTTPS archive. Preparation verifies every
patch before extraction, validates the entire archive namespace, skips development
symlinks, applies four patches in order with isolated Git configuration, preserves
Cargo.lock/LICENSE/NOTICE and compares the resulting tree (including executable
modes) with the compiled recipe. It never compiles or enables installation.

During authorized regression on each non-root native GNU target with Rust 1.99.1,
prepare outside the checkout so the repository's ancestor Cargo configuration
cannot affect the vendor build. Use the scheduler's actual shared slot root.

```sh
python3 patches/acp-model-source/sigit/prepare_linux.py check-source "$SIGIT_INPUT/prepared"
python3 patches/acp-model-source/sigit/prepare_linux.py build "$SIGIT_INPUT/prepared" \
  "$SIGIT_INPUT/sigit-1.7.10-linux-readonly-v7" --cargo-slot-root "$SHARED_SLOT_ROOT"
```

The explicit build uses the repository Cargo slot, native pinned toolchain and
cleared build environment. It inspects ELF dependencies with `readelf`, bundles
the root-owned loader/library closure, and preserves LICENSE/NOTICE. The candidate
contains `package/sigit`, `libraries/*` and `build-receipt.json`. Failed builds
retain their private staging directories for slot/process cleanup. No candidate
binary is executed by this preparation tool. Each target's binary, library and
receipt hashes still require independent review and native isolation evidence.

The production registry uses `Profile::Derived`. Its compiled `reviewed_runtimes`
map is empty. A reviewed entry must contain an `isolation_receipt_sha256` and a
complete `LinuxRuntimeContract` under `runtime`: exact revision/version/target,
entry `package/sigit`, args `["--acp"]`, no native entry, and every output file's
SHA-256 and executable bit (including loader, libraries, LICENSE, NOTICE and build
receipt). A candidate's own receipt cannot populate this map or authorize launch.
After independent review, put the candidate under
`<gateway-config>/acp-runtime/candidates/<revision>`; the existing install endpoint
checks the compiled contract and atomically publishes it beside that cache.
Installation/discovery and model binding remain unavailable with the empty map.

The conditional Linux model driver stages the verified runtime per request and
writes only the selected model and ephemeral relay token to a private config.
The ACP process path rejects full access, non-read-only permissions, extra args,
ambient environment, Skill and MCP mounts. It invokes the reviewed loader through
the shared restricted supervisor, mounts an empty read-only workspace, private
session-bound state and one request-owned Unix socket. The child cannot use TCP
or spawn processes. Before Tokio starts, the native patch installs a synchronized
re-exec lock; model requests and compaction use only that socket and reject model,
origin or token changes. Tool requests are denied. The process lease holds both
stage/state locks and the relay until the child is reaped. CLI-local and v6
Skill/MCP capabilities stay independently gated.

Source preparation and the Python preflight tests have run. Cargo, native
sessions and release validation still require the scheduled regression.
