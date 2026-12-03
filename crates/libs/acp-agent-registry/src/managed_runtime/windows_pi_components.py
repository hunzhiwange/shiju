"""Pi-only extraction of fixed npm archives with literal package/./ members."""
import gzip
import hashlib
import os
import re
import tarfile
from pathlib import Path, PurePosixPath

from windows_tar import create_directory, ordinary_path


def runtime_directory(runtime):
    # Generated SDK declaration paths can exceed MAX_PATH in a private staging
    # directory. Use Win32 verbatim local-drive paths without changing the tree.
    if os.name != "nt" or str(runtime).startswith("\\\\?\\"):
        return runtime
    if not runtime.is_absolute() or str(runtime).startswith("\\\\"):
        raise RuntimeError("Pi runtime requires a private absolute local-drive path")
    return Path("\\\\?\\" + str(runtime))


def validate_metadata(member):
    # Mistral's fixed npm archive uses PAX for long declarations. Interpret only
    # the already pinned regular member path/size; timestamps are never restored.
    for key, value in member.pax_headers.items():
        if key == "path" and value == member.name:
            continue
        if key == "size" and value == str(member.size):
            continue
        if key in ("mtime", "atime", "ctime") and re.fullmatch(r"-?[0-9]+(?:\.[0-9]+)?", value):
            continue
        # Legacy node-tar records npm metadata and inode/owner hints here. They
        # have no extraction behavior: never restore attributes or run scripts.
        if key.startswith("NODETAR."):
            continue
        if key in ("uid", "gid", "SCHILY.dev", "SCHILY.nlink", "SCHILY.ino") and value.isdigit():
            continue
        raise RuntimeError("Pi component contains unsupported archive metadata")
    if member.linkname or getattr(member, "sparse", None) is not None:
        raise RuntimeError("Pi component contains links or sparse members")


def member_path(name):
    # agent-base 7.1.4's original archive uses this one redundant segment.
    # Remove it only at the package root; reject every other dot segment.
    if name.startswith("package/./"):
        name = "package/" + name[len("package/./"):]
    if not name.startswith("package/"):
        raise RuntimeError("Pi component has an unexpected package root")
    relative = name[len("package/"):].rstrip("/")
    if not relative or any(part in ("", ".", "..") for part in relative.split("/")):
        raise RuntimeError("Pi component has an invalid member path")
    if "\\" in relative or ":" in relative or "\0" in relative:
        raise RuntimeError("Pi component has an invalid member path")
    return relative


def extract(archive_path, runtime, inputs, root, unpacked_size):
    if root != "package" or unpacked_size <= 0:
        raise RuntimeError("Pi component has an invalid archive boundary")
    # Check pinned uncompressed length before tarfile consumes archive metadata.
    with gzip.open(archive_path, "rb") as source:
        remaining = unpacked_size
        while remaining:
            block = source.read(min(remaining, 1024 * 1024))
            if not block:
                raise RuntimeError("Truncated Pi component archive")
            remaining -= len(block)
        if source.read(1):
            raise RuntimeError("Pi component exceeds its pinned unpacked size")
    directories = {parent.as_posix() for name in inputs for parent in PurePosixPath(name).parents}
    seen, files = set(), set()
    redundant_seen = False
    with tarfile.open(archive_path, "r:gz") as archive:
        for member in archive:
            if member.isdir() and member.name.rstrip("/") in ("package", "package/."):
                continue
            relative = member_path(member.name)
            validate_metadata(member)
            # node-fetch publishes TS declarations in a literal @types folder,
            # outside npm's scope layout. They are never loaded by Node; keep
            # the shared runtime path grammar strict and omit declarations only.
            if relative == "@types" and member.isdir() and not member.size:
                continue
            if relative.startswith("@types/") and member.isfile() and relative.endswith((".d.ts", ".d.ts.map")):
                continue
            # The locked agent-base archive contains both this redundant name
            # and package/dist/index.js with identical bytes. Verify the extra
            # member against the same pin and never materialize a second path.
            if member.name == "package/./dist/index.js":
                expected = inputs.get("dist/index.js")
                if (redundant_seen or not member.isfile() or expected is None
                        or member.size != expected["size"]):
                    raise RuntimeError("Pi component has an unexpected redundant member")
                with archive.extractfile(member) as source:
                    digest = hashlib.sha256()
                    for block in iter(lambda: source.read(1024 * 1024), b""):
                        digest.update(block)
                if digest.hexdigest() != expected["sha256"]:
                    raise RuntimeError("Pi redundant member differs from its canonical file")
                redundant_seen = True
                continue
            if relative.casefold() in seen:
                raise RuntimeError("Pi component contains metadata, links or member aliases")
            seen.add(relative.casefold())
            if member.isdir():
                if relative not in directories or member.size:
                    raise RuntimeError("Pi component contains an undeclared directory")
                continue
            if not member.isfile() or relative not in inputs or member.size != inputs[relative]["size"]:
                raise RuntimeError("Pi component contains an undeclared or changed file")
            create_directory(runtime, PurePosixPath(relative).parent.as_posix())
            with archive.extractfile(member) as source, (runtime / relative).open("xb") as output:
                remaining = member.size
                while remaining:
                    block = source.read(min(remaining, 1024 * 1024))
                    if not block:
                        raise RuntimeError("Truncated Pi component member")
                    output.write(block)
                    remaining -= len(block)
            ordinary_path(runtime, relative)
            files.add(relative)
        if archive.pax_headers:
            raise RuntimeError("Pi component contains global archive overrides")
    if files != inputs.keys():
        raise RuntimeError("Pi component is missing a reviewed member")
