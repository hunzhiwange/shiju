"""Produce only the reviewed code overlay from the pinned Windows x64 wheel.

This does not install dependencies, execute Vibe, or promote a runtime capability.
A complete private Python/dependency assembly must consume these files before freezing.
"""
import hashlib
from contextlib import contextmanager
import importlib.util
import json
from pathlib import Path
import re
import stat
import sys
from zipfile import ZipFile

ROOT = Path(__file__).resolve().parents[3]
HERE = Path(__file__).resolve().parent


def digest(data):
    return hashlib.sha256(data).hexdigest()


def apply_patch(files, patch):
    result = dict(files)
    for section in re.split(r"(?m)(?=^--- a/)", patch.decode("utf-8")):
        if not section:
            continue
        old, new, *lines = section.splitlines(keepends=True)
        name = old.strip().removeprefix("--- a/")
        if name not in result or new.strip() != "+++ b/" + name:
            raise ValueError("unexpected Vibe overlay path")
        source = result[name].decode("utf-8").splitlines(keepends=True)
        output, cursor = [], 0
        for hunk in re.split(r"(?m)(?=^@@ )", "".join(lines)):
            if not hunk:
                continue
            header, *changes = hunk.splitlines(keepends=True)
            match = re.fullmatch(r"@@ -(\d+)(?:,(\d+))? \+\d+(?:,\d+)? @@(?: .*)?\n", header)
            if not match or not changes or any(line[0] not in " +-" for line in changes):
                raise ValueError("malformed Vibe overlay hunk")
            start = int(match[1]) - (0 if match[2] == "0" else 1)
            before = [line[1:] for line in changes if line[0] in " -"]
            if start < cursor or source[start:start + len(before)] != before:
                raise ValueError("Vibe overlay source differs")
            output.extend(source[cursor:start])
            output.extend(line[1:] for line in changes if line[0] in " +")
            cursor = start + len(before)
        output.extend(source[cursor:])
        result[name] = "".join(output).encode("utf-8")
    return result


def check_files(files, hashes):
    if any(name not in files or digest(files[name]) != expected for name, expected in hashes.items()):
        raise ValueError("Vibe overlay file digest differs")


@contextmanager
def private_output(destination, expected_io):
    if sys.platform == "win32":
        source = HERE.parent / "grok/windows_io.py"
        if digest(source.read_bytes()) != expected_io:
            raise ValueError("Vibe Windows IO identity differs")
        spec = importlib.util.spec_from_file_location("vibe_build_windows_io", source)
        win = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(win)
        # The output parent must already be an installer-owned protected directory.
        # Keep its path pinned throughout materialization and refuse an old leaf.
        with win.parents(destination):
            if destination.exists() or destination.is_symlink():
                raise ValueError("Vibe overlay destination already exists")
            win.mkdir(destination)
            with win.parents(destination / ".overlay-pin"):
                yield
    else:
        destination.mkdir(mode=0o700)
        yield


def prepare(wheel, destination):
    contract = json.loads((ROOT / "crates/libs/acp-agent-registry/src/managed_runtime/windows/vibe.json").read_text())
    candidate = contract["x86_64"]["candidate"]["wheel"]
    metadata = json.loads((HERE / "windows-overlay.json").read_text())
    approval = json.loads((HERE / "linux.json").read_text())["approval_files"]
    shared = json.loads((ROOT / "crates/libs/acp-agent-registry/src/managed_runtime/contracts.json").read_text())["vibe"]
    with wheel.open("rb") as source:
        raw = source.read(candidate["size"] + 1)
    if len(raw) != candidate["size"] or digest(raw) != candidate["sha256"]:
        raise ValueError("Vibe Windows wheel identity differs")
    inputs = dict(candidate["patch_inputs_lf"])
    for name, hashes in approval.items():
        inputs.setdefault(name, hashes["before"])
    files = {}
    # Open the checked snapshot, never reread a mutable source pathname.
    from io import BytesIO
    with ZipFile(BytesIO(raw)) as archive:
        for name, expected in inputs.items():
            entries = [entry for entry in archive.infolist() if entry.filename.casefold() == name.casefold()]
            if expected is None:
                if entries:
                    raise ValueError("Vibe binding module must be absent upstream")
                files[name] = b""
                continue
            if (len(entries) != 1 or entries[0].filename != name or entries[0].is_dir()
                    or stat.S_IFMT(entries[0].external_attr >> 16) not in (0, stat.S_IFREG)):
                raise ValueError("Vibe overlay input missing or ambiguous")
            data = archive.read(entries[0]).replace(b"\r\n", b"\n")
            if digest(data) != expected:
                raise ValueError("Vibe overlay input digest differs")
            files[name] = data
    evidence = ROOT / "docs/shiju/acp-model-source/evidence/vibe"
    for patch, key, expected_files in (
        (evidence / "mistral-vibe-3.0.4-session-binding.patch", "session_binding_patch_sha256", shared["files"]),
        (HERE / "linux-host-approval.patch", "approval_patch_sha256", {name: item["after"] for name, item in approval.items()}),
        (HERE / "windows-session-binding.patch", "windows_patch_sha256", {"vibe/core/config/session_model_binding.py": metadata["binding_after"]}),
    ):
        data = patch.read_bytes()
        if digest(data) != metadata[key]:
            raise ValueError("Vibe overlay patch digest differs")
        files = apply_patch(files, data)
        check_files(files, expected_files)
    for source, name, key in (
        (HERE / "windows_binding.py", "vibe/core/config/_shiju_windows_binding.py", "windows_binding_sha256"),
        (HERE.parent / "grok/windows_io.py", "vibe/core/config/_shiju_windows_io.py", "windows_io_sha256"),
    ):
        data = source.read_bytes()
        if digest(data) != metadata[key]:
            raise ValueError("Vibe Windows helper identity differs")
        files[name] = data
    # Always a fresh build-owned directory; never patch a user's installed Vibe.
    with private_output(destination, metadata["windows_io_sha256"]):
        for name, data in files.items():
            path = destination / name
            path.parent.mkdir(parents=True, exist_ok=True)
            with path.open("xb") as output:
                output.write(data)
    return {name: digest(data) for name, data in files.items()}


if __name__ == "__main__":
    prepare(Path(sys.argv[1]), Path(sys.argv[2]))
