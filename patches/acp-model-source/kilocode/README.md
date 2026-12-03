# Kilocode 7.8.18 session skill scanner (Darwin arm64)

`apply.py` verifies the pinned npm platform executable and UTF-16 Bun entry
source, applies the four exact edits in `patch.json`, and adjusts the module
graph inside the existing Mach-O section padding. The private copy is ad-hoc
signed with a fixed identifier and no timestamp. The script checks its final
SHA-256 and compares every other embedded module byte for byte. The managed
installer uses revision `kilocode-7.8.18-model-source-v2`.

The scanner keeps the upstream native search order and configuration gates.
A nonempty `SHIJU_KILO_SKILL_ROOT` appends the validated session view using
the upstream discovery and Markdown parser. The empty value adds no paths.
Each selected skill retains its canonical directory as its file substitution
and source-read boundary and stays untrusted. Native skills take precedence
when a selected skill declares the same name. The managed launch continues
to omit built-ins while the variable is set. Without the variable, upstream
discovery and built-in registration are unchanged. ACP slash commands and the
model's native `skill` tool use the same catalog.

Restricted Darwin `session_model` launches use the request-owned Seatbelt
profile. The native `skill` tool samples files with Bun's glob iterator in
this profile, so it needs no ripgrep executable or download. The launcher
permits the reviewed entry and system Git, enables only its authenticated
native loopback endpoint and the existing OMP bridge, and exposes selected
MCP services through that bridge. The bridge checks the host catalog, binds
calls to the active prompt, and waits for one-time authorization before
running the isolated stdio call.

The patch retains the native provider and permission implementations. The
installer works on its private runtime, and the host still checks the selected
view and reviewed executable before passing the root.

The release sources for the scanner and ACP catalog are
[`skill/index.ts`](https://raw.githubusercontent.com/Kilo-Org/kilocode/v7.8.18/packages/opencode/src/skill/index.ts)
and [`acp/service.ts`](https://raw.githubusercontent.com/Kilo-Org/kilocode/v7.8.18/packages/opencode/src/acp/service.ts).

## Linux GNU release artifacts

`linux.json` pins the npm archive integrity, original ELF, embedded entry
source, and patched ELF for x86-64 baseline and AArch64. `apply_linux.py`
takes the manifest target (`x64` or `arm64`), the extracted `bin/kilo`,
and a separate reviewed destination inside the private installation. It
uses the release's existing ELF segment padding for exact entry edits,
checks the complete output digest, and publishes the executable
atomically. Both targets use the native `acp --pure` entry.

Revision 4 supplies a GNU model-only entry. The native `acp --pure` path
remains upstream. The host alone appends `--shiju-linux-bound` inside its
Bubblewrap supervisor. This loads the read-only host-reviewed `bootstrap.mjs`
from the private config mount before supplier lazy modules. The bootstrap's
SHA-256 is pinned in `linux.json`; the host stages its compiled-in bytes and
the client compares those bytes again before preparing the sandbox.

The bootstrap verifies inherited no_new_privs/seccomp and synchronizes an
additional execve/execveat denial filter across all threads through system
libc using Bun's built-in FFI. It fails closed before reading private config
if this is unavailable. The release's existing `Server.Default().app.fetch`
serves ACP's internal SDK in process, without an internal TCP listener.
Model POSTs use Bun fetch over the mounted private Unix socket; redirects and
other fetch routes are rejected. Native tool permissions are denied. The
child sees an empty read-only workspace and private state, configuration and
PID-namespace procfs. It receives no host workspace or supplier credentials.
Skill/MCP projection remains unavailable in this slice. Revision 3's
candidate scanner extensions are not part of revision 4.

Both GNU artifacts were assembled and checksum-verified without executing
them. Cargo, unit tests and native behavior are deferred to unified regression.
See [implementation and regression record](../../../docs/dev/acp/model-connection-acceptance/linux/kilocode.md)
for prepared paths, hashes and exact commands. The Darwin launcher and its
contract are unchanged.
