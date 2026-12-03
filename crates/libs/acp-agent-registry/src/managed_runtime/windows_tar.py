"""Extract a fixed Windows ACP TAR.GZ into the installer's private staging tree."""

import gzip
import hashlib
import os
from pathlib import PurePosixPath
import stat
import tarfile

PLAYWRIGHT_FORWARD = b"#!/usr/bin/env node\nrequire('../playwright-core/cli.js');\n"


def ordinary_path(runtime, name, directory=False):
    """Reject redirects in the private staging tree before opening a target."""
    path = runtime
    parts = PurePosixPath(name).parts
    for index, part in enumerate((None, *parts)):
        if part is not None:
            path = path / part
        info = path.lstat()
        is_directory = directory or index < len(parts)
        if (getattr(info, 'st_file_attributes', 0) & 0x400
                or not (stat.S_ISDIR(info.st_mode) if is_directory else stat.S_ISREG(info.st_mode))):
            raise RuntimeError("Redirected Windows ACP TAR staging path")
    return path


def validate_links(inputs, links):
    for name, link in links.items():
        suffix = '/.bin/playwright-core'
        base = name[:-len(suffix)] if name.endswith(suffix) else ''
        if (not base.endswith('node_modules') or link.get('type') != 'symlink'
                or link.get('target') != '../playwright-core/cli.js'
                or link.get('source') != base + '/playwright-core/cli.js'
                or link['source'] not in inputs or link['source'] in links
                or inputs.get(name) != hashlib.sha256(PLAYWRIGHT_FORWARD).hexdigest()):
            raise RuntimeError("Invalid reviewed Windows ACP TAR CLI link")


def create_directory(runtime, name):
    ordinary_path(runtime, '.', directory=True)
    path = runtime
    for part in PurePosixPath(name).parts:
        path /= part
        path.mkdir(exist_ok=True)
        info = path.lstat()
        if not stat.S_ISDIR(info.st_mode) or getattr(info, 'st_file_attributes', 0) & 0x400:
            raise RuntimeError("Redirected Windows ACP TAR staging path")


def materialize_links(runtime, inputs, links):
    for name, link in links.items():
        source = ordinary_path(runtime, link['source'])
        before = source.lstat()
        with source.open('rb') as stream:
            opened = os.fstat(stream.fileno())
            if (opened.st_dev, opened.st_ino) != (before.st_dev, before.st_ino):
                raise RuntimeError("Replaced Windows ACP TAR CLI target")
            digest = hashlib.sha256()
            for data in iter(lambda: stream.read(1024 * 1024), b''):
                digest.update(data)
        after = ordinary_path(runtime, link['source']).lstat()
        if ((after.st_dev, after.st_ino, after.st_size, after.st_mtime_ns)
                != (opened.st_dev, opened.st_ino, opened.st_size, opened.st_mtime_ns)
                or digest.hexdigest() != inputs[link['source']]):
            raise RuntimeError("Changed Windows ACP TAR CLI target")
        parent = PurePosixPath(name).parent.as_posix()
        create_directory(runtime, parent)
        # Exclusive creation never overwrites an existing file or follows a leaf
        # symlink. The generated file loads the original pinned module in place.
        with (runtime / name).open('xb') as output:
            output.write(PLAYWRIGHT_FORWARD)


def extract(archive_path, runtime, inputs, root, unpacked_size, links=None, empty_directories=()):
    links = links or {}
    validate_links(inputs, links)
    # Rust has validated the manifest. Keep only exact names and allow
    # directory headers solely for ancestors of declared files.
    members = {f"{root}/{name}" if root else name: name for name in inputs}
    directories = {
        parent.as_posix()
        for name in members
        for parent in PurePosixPath(name).parents
        if parent != PurePosixPath(".")
    }
    empty_names = {f"{root}/{name}" if root else name for name in empty_directories}
    directories.update(empty_names)
    directories.update(parent.as_posix() for name in empty_names
                       for parent in PurePosixPath(name).parents if parent != PurePosixPath('.'))
    names = members.keys() | directories
    max_name_size = max((len(name.encode('ascii')) + 2 for name in names), default=1)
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

        long_name = None
        while (header := read(block)) != zero_block:
            # Only an exact, bounded GNU long-name record naming a declared
            # member may precede its matching truncated header. Never accept PAX,
            # long-link targets, sparse entries or general metadata overrides.
            kind = header[156:157]
            if kind not in (tarfile.REGTYPE, tarfile.AREGTYPE, tarfile.DIRTYPE,
                            tarfile.SYMTYPE, tarfile.GNUTYPE_LONGNAME) or (kind == tarfile.SYMTYPE and not links):
                raise RuntimeError("Unsupported Windows ACP TAR member type")
            raw_name = header[:100].rstrip(b"\0")
            raw_prefix = header[345:500].rstrip(b"\0")
            member = tarfile.TarInfo.frombuf(header, "ascii", "strict")
            if (member.type != kind or b"\0" in raw_name or raw_name.endswith(b"//")
                    or (header[257:265] == tarfile.POSIX_MAGIC and b"\0" in raw_prefix)
                    or member.size < 0):
                raise RuntimeError("Invalid or duplicate Windows ACP TAR member")
            if kind == tarfile.GNUTYPE_LONGNAME:
                if (long_name is not None or member.name != '././@LongLink' or member.linkname
                        or raw_prefix or not 1 < member.size <= max_name_size):
                    raise RuntimeError("Invalid Windows ACP TAR long name")
                data = read(member.size)
                if not data.endswith(b'\0') or b'\0' in data[:-1]:
                    raise RuntimeError("Invalid Windows ACP TAR long name")
                long_name = data[:-1].decode('ascii', 'strict')
                if long_name.rstrip('/') not in names or long_name.endswith('//'):
                    raise RuntimeError("Undeclared Windows ACP TAR long name")
                if read(-member.size % block).strip(b'\0'):
                    raise RuntimeError("Invalid Windows ACP TAR member padding")
                continue
            if long_name is not None:
                if raw_name != long_name.encode('ascii')[:100] or raw_prefix:
                    raise RuntimeError("Mismatched Windows ACP TAR long name")
                member.name = long_name[:-1] if kind == tarfile.DIRTYPE and long_name.endswith('/') else long_name
                long_name = None
            if member.name in seen:
                raise RuntimeError("Invalid or duplicate Windows ACP TAR member")
            seen.add(member.name)
            if kind == tarfile.DIRTYPE:
                if member.size != 0 or member.linkname or member.name not in directories:
                    raise RuntimeError("Undeclared Windows ACP TAR directory")
                if member.name in empty_names:
                    name = member.name[len(root) + 1:] if root else member.name
                    create_directory(runtime, name)
                continue
            name = members.get(member.name)
            if name is None:
                raise RuntimeError("Undeclared Windows ACP TAR file")
            if kind == tarfile.SYMTYPE:
                link = links.get(name)
                if link is None or member.size != 0 or member.linkname != link['target']:
                    raise RuntimeError("Unreviewed Windows ACP TAR link")
                continue
            if name in links or member.linkname:
                raise RuntimeError("Replaced Windows ACP TAR link")
            padding = -member.size % block
            if member.size + padding > remaining:
                raise RuntimeError("Windows ACP TAR exceeds the reviewed unpacked size")
            destination = runtime / name
            create_directory(runtime, PurePosixPath(name).parent.as_posix())
            with destination.open("xb") as output:
                left = member.size
                while left:
                    chunk = read(min(left, 1024 * 1024))
                    output.write(chunk)
                    left -= len(chunk)
            if read(padding).strip(b"\0"):
                raise RuntimeError("Invalid Windows ACP TAR member padding")

        if long_name is not None:
            raise RuntimeError("Dangling Windows ACP TAR long name")
        if read(block) != zero_block:
            raise RuntimeError("Invalid Windows ACP TAR end marker")
        while remaining:
            if read(min(remaining, 1024 * 1024)).strip(b"\0"):
                raise RuntimeError("Unexpected data after Windows ACP TAR end")
        if archive.read(1):
            raise RuntimeError("Windows ACP TAR exceeds the reviewed unpacked size")
    if (members.keys() | empty_names) - seen:
        raise RuntimeError("Windows ACP TAR is missing a reviewed file")
    materialize_links(runtime, inputs, links)
