"""Export the fixed upstream commit and apply the Windows ACP authentication recipe.

This only prepares source. It never installs dependencies, builds, runs a native
binary, updates the production install contract, signs or publishes artifacts.
"""

import argparse
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import shutil
import stat
import subprocess
import tempfile
import zipfile

HERE = Path(__file__).resolve().parent


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def prepare(source, output):
    source = source.resolve(strict=True)
    output = output.absolute()
    if output.exists() or output.is_symlink():
        raise ValueError("OpenCode preparation requires a fresh output directory")
    if output.resolve().is_relative_to(source):
        raise ValueError("OpenCode output must be outside the upstream checkout")
    review = json.loads((HERE / "windows-source.json").read_text(encoding="utf-8"))
    patch = HERE / "windows-auth.patch"
    if sha256(patch.read_bytes()) != review["patch_sha256"]:
        raise ValueError("OpenCode Windows source patch checksum mismatch")
    test_source = (HERE / "windows-auth.test.ts").read_bytes()
    if sha256(test_source) != review["test_sha256"]:
        raise ValueError("OpenCode Windows auth test checksum mismatch")
    commit = review["source_commit"]
    git_env = {key: value for key, value in os.environ.items()
               if not key.upper().startswith("GIT_")}
    git_env["GIT_NO_REPLACE_OBJECTS"] = "1"
    actual = subprocess.check_output(
        ["git", "-C", str(source), "rev-parse", f"{commit}^{{commit}}"], text=True, env=git_env,
    ).strip()
    if actual != commit:
        raise ValueError("OpenCode fixed source commit unavailable")
    # Export committed bytes; local edits and untracked files are never copied.
    with tempfile.TemporaryFile() as archive:
        subprocess.run(["git", "-C", str(source), "archive", "--format=zip", commit],
                       stdout=archive, check=True, env=git_env)
        archive.seek(0)
        output.mkdir(mode=0o700)
        try:
            with zipfile.ZipFile(archive) as snapshot:
                for entry in snapshot.infolist():
                    name = PurePosixPath(entry.filename)
                    if (name.is_absolute() or ".." in name.parts or "\\" in entry.filename
                            or any(":" in part for part in name.parts)):
                        raise ValueError("OpenCode invalid source archive path")
                    target = output.joinpath(*name.parts)
                    if not target.resolve().is_relative_to(output.resolve()):
                        raise ValueError("OpenCode source archive escapes the output")
                    if entry.is_dir():
                        target.mkdir(parents=True, exist_ok=True)
                        continue
                    target.parent.mkdir(parents=True, exist_ok=True)
                    mode = entry.external_attr >> 16
                    if stat.S_ISLNK(mode):
                        # Preserve tracked links; fail if the host cannot create
                        # them rather than silently substituting different files.
                        link = snapshot.read(entry).decode("utf-8")
                        if not (target.parent / link).resolve().is_relative_to(output.resolve()):
                            raise ValueError("OpenCode source link escapes the output")
                        target.symlink_to(link)
                    else:
                        with target.open("xb") as stream:
                            stream.write(snapshot.read(entry))
                        if mode:
                            target.chmod(stat.S_IMODE(mode))
            for item in review["files"]:
                if sha256((output / item["path"]).read_bytes()) != item["original_sha256"]:
                    raise ValueError("OpenCode fixed source checksum mismatch")
            subprocess.run(["git", "-c", "core.autocrlf=false", "apply", "--unidiff-zero",
                            "--whitespace=error", str(patch)],
                           cwd=output, check=True,
                           env={**git_env, "GIT_CEILING_DIRECTORIES": str(output.parent)})
            for item in review["files"]:
                if sha256((output / item["path"]).read_bytes()) != item["prepared_sha256"]:
                    raise ValueError("OpenCode prepared source checksum mismatch")
            test = output / "packages/opencode/test/server/shiju-windows-auth.test.ts"
            with test.open("xb") as stream:
                stream.write(test_source)
        except BaseException:
            shutil.rmtree(output)
            raise
    return review


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path, help="upstream Git checkout containing the fixed commit")
    parser.add_argument("output", type=Path, help="fresh source export outside that checkout")
    args = parser.parse_args()
    review = prepare(args.source, args.output)
    print(json.dumps({"revision": review["revision"], "source_commit": review["source_commit"],
                      "status": "source_prepared_not_built"}))


if __name__ == "__main__":
    main()
