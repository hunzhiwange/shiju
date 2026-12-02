"""Install the fixed OpenClaw package in the registry's private stage."""
import json
import os
from pathlib import Path
import platform
import subprocess
import sys


def main(assets, runtime):
    manifest = json.loads((assets / "openclaw/linux.json").read_text())
    target = f"{platform.machine()}-unknown-linux-gnu"
    if (platform.system() != "Linux" or platform.libc_ver()[0] != "glibc"
            or target not in manifest["targets"]):
        raise RuntimeError("OpenClaw requires an audited Linux GNU architecture")

    env = {key: value for key, value in os.environ.items()
           if not key.lower().startswith("npm_config_") and key not in ("NODE_OPTIONS", "NODE_PATH")}
    env.update(npm_config_global="false", npm_config_package_lock="true",
               npm_config_include="optional", npm_config_userconfig=str(assets / "npm-user.conf"),
               npm_config_globalconfig=str(assets / "npm-global.conf"))
    version = subprocess.run(["node", "--version"], env=env, check=True,
                             capture_output=True, text=True, timeout=15)
    if version.stdout.strip() != "v" + manifest["node_version"]:
        raise RuntimeError("OpenClaw Linux requires Node.js " + manifest["node_version"])

    os.execve(sys.executable, [sys.executable, "-I", str(assets / "install.py"),
                              str(assets), str(runtime), "openclaw"], env)


if __name__ == "__main__":
    main(*(Path(value) for value in sys.argv[1:]))
