"""Adapt the shared locked npm installer to the Linux AutoHand patch."""

from pathlib import Path
from runpy import run_path
import sys


if __name__ == "__main__":
    package, boundary = map(Path, sys.argv[1:])
    patch_dir = boundary.parent
    apply = run_path(str(patch_dir / "patch.py"))["apply"]
    apply(package, boundary, patch_dir / "linux-mcp-boundary.mjs")
