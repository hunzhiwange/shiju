"""Prepare the Windows Dirac candidate in a private, gateway-owned stage."""

import hashlib
import runpy
from pathlib import Path
import sys

PATCH_DIR = Path(__file__).resolve().parent
V2_ENTRY = "abbc5f72264b5bf4da8692a93bdcc27e4490d95a9a230632885d77da8fed2096"
V2_BRIDGE = "4e2362bfa6661564693b06ddd0eb85bc4d5edc1e6720ea758589c1234e6455ad"


def patch_sources(entry, bridge):
    if hashlib.sha256(entry).hexdigest() != V2_ENTRY or hashlib.sha256(bridge).hexdigest() != V2_BRIDGE:
        raise RuntimeError("Dirac Windows patch requires the fixed v2 inputs")

    # Reuse the fixes for per-turn approval, cancellation and restore rejection.
    linux = runpy.run_path(str(PATCH_DIR / "apply-linux.py"))
    entry, bridge = linux["patch_sources"](entry.decode("utf-8"), bridge.decode("utf-8"))
    replace = linux["replace"]
    entry = replace(entry.decode("utf-8"), '"./linux-session.mjs"', '"./windows-session.mjs"')
    entry = replace(entry, '"./shiju-rg",import.meta.url));qSp(path,m2s.X_OK)',
                    '"./shiju-rg.exe",import.meta.url));qSp(path,m2s.F_OK)')
    bridge = replace(bridge.decode("utf-8"), "plans.set(session, servers)",
                     "plans.set(session, structuredClone(servers))")
    return entry.encode("utf-8"), bridge.encode("utf-8")


def main():
    if sys.platform != "win32" or len(sys.argv) != 2:
        raise SystemExit("usage on Windows: apply-windows.py <private-staged-dirac-dist>")

    # The gateway must supply the verified, architecture-matched shiju-rg.exe
    # beside the entry. This patch never downloads or searches PATH.
    dist = Path(sys.argv[1]).resolve(strict=True)
    entry, bridge = (dist / name for name in ("shiju-dirac.mjs", "session-mcp.mjs"))
    for path in (entry, bridge):
        if not path.is_file() or path.resolve(strict=True) != path:
            raise RuntimeError("Dirac Windows patch requires regular v2 files")
    patched_entry, patched_bridge = patch_sources(entry.read_bytes(), bridge.read_bytes())
    with (dist / "windows-session.mjs").open("xb") as output:
        output.write((PATCH_DIR / "windows-session.mjs").read_bytes())
    entry.write_bytes(patched_entry)
    bridge.write_bytes(patched_bridge)


if __name__ == "__main__":
    main()
