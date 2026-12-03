"""Extract a fixed Windows ACP TAR.GZ into the installer's private staging tree."""

import gzip
from pathlib import PurePosixPath
import tarfile


def extract(archive_path, runtime, inputs, root, unpacked_size):
    # Rust has validated the manifest. Keep only exact names and allow
    # directory headers solely for ancestors of declared files.
    members = {f"{root}/{name}" if root else name: name for name in inputs}
    directories = {
        parent.as_posix()
        for name in members
        for parent in PurePosixPath(name).parents
        if parent != PurePosixPath(".")
    }
    seen = set()
    block = tarfile.BLOCKSIZE
    zero_block = bytes(block)
    remaining = unpacked_size
    with gzip.open(archive_path, "rb") as archive:
        def read(size):
            nonlocal remaining
            if not 0 <= size <= remaining:
                raise RuntimeError("Windows ACP TAR exceeds the reviewed unpacked size")
            data = archive.read(size)
            if len(data) != size:
                raise RuntimeError("Truncated Windows ACP TAR")
            remaining -= size
            return data

        while (header := read(block)) != zero_block:
            # Reject indirect names, links, sparse files and metadata overrides
            # before interpreting the header or reading any declared payload.
            kind = header[156:157]
            if kind not in (tarfile.REGTYPE, tarfile.AREGTYPE, tarfile.DIRTYPE):
                raise RuntimeError("Unsupported Windows ACP TAR member type")
            raw_name = header[:100].rstrip(b"\0")
            raw_prefix = header[345:500].rstrip(b"\0")
            member = tarfile.TarInfo.frombuf(header, "ascii", "strict")
            if (member.type != kind or b"\0" in raw_name or raw_name.endswith(b"//")
                    or (header[257:265] == tarfile.POSIX_MAGIC and b"\0" in raw_prefix)
                    or member.linkname
                    or member.size < 0 or member.name in seen):
                raise RuntimeError("Invalid or duplicate Windows ACP TAR member")
            seen.add(member.name)
            if kind == tarfile.DIRTYPE:
                if member.size != 0 or member.name not in directories:
                    raise RuntimeError("Undeclared Windows ACP TAR directory")
                continue
            name = members.get(member.name)
            if name is None:
                raise RuntimeError("Undeclared Windows ACP TAR file")
            padding = -member.size % block
            if member.size + padding > remaining:
                raise RuntimeError("Windows ACP TAR exceeds the reviewed unpacked size")
            destination = runtime / name
            destination.parent.mkdir(parents=True, exist_ok=True)
            with destination.open("xb") as output:
                left = member.size
                while left:
                    chunk = read(min(left, 1024 * 1024))
                    output.write(chunk)
                    left -= len(chunk)
            if read(padding).strip(b"\0"):
                raise RuntimeError("Invalid Windows ACP TAR member padding")

        if read(block) != zero_block:
            raise RuntimeError("Invalid Windows ACP TAR end marker")
        while remaining:
            if read(min(remaining, 1024 * 1024)).strip(b"\0"):
                raise RuntimeError("Unexpected data after Windows ACP TAR end")
        if archive.read(1):
            raise RuntimeError("Windows ACP TAR exceeds the reviewed unpacked size")
    if members.keys() - seen:
        raise RuntimeError("Windows ACP TAR is missing a reviewed file")
