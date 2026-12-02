"""Apply the host projection overlay to a staged DeepAgents 0.1.42 v5 package."""

import hashlib
from pathlib import Path
import runpy
import sys

V5_SKILLS = "ede7dd841c8817bf931a245aa94d992289249fea242a0cb21ead7d12e72365bf"


def windows_skills(source, replace):
    source = replace(source, "if (!(await fs.lstat(root)).isSymbolicLink()) {",
                     "if (!(await fs.lstat(root)).isDirectory()) {")
    source = replace(source, "DeepAgents requires a mounted session skill directory",
                     "DeepAgents requires a host-projected session skill directory")
    source = replace(source, 'const root = path.normalize(source).replace(/\\/$/, "");',
                     "const root = path.resolve(source);")
    return replace(source, "if (entry.isDirectory() && target === root) {",
                   "if (entry.isDirectory() && !mountedRoots.includes(root)) {")


def main():
    if len(sys.argv) != 2:
        raise SystemExit("usage: apply-windows.py <staged-deepagents-package>")
    overlay = runpy.run_path(str(Path(__file__).with_name("apply-linux.py")))
    package = Path(sys.argv[1])
    skills = package / "dist/shiju-skills.mjs"
    source = skills.read_bytes()
    if skills.is_symlink() or hashlib.sha256(source).hexdigest() != V5_SKILLS:
        raise RuntimeError("DeepAgents Windows patch requires the reviewed v5 skills helper")
    source = windows_skills(source.decode("utf-8"), overlay["replace"])
    overlay["apply_projection"](package, "win32")
    skills.write_bytes(source.encode("utf-8"))


if __name__ == "__main__":
    main()
