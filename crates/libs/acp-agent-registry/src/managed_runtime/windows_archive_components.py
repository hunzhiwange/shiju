"""Compose pinned Windows archives without executing their package lifecycle code."""

import hashlib
from pathlib import PurePosixPath, PureWindowsPath
import re
import shutil
import stat
import tarfile
import zipfile


def digest(path):
    value = hashlib.sha256()
    with path.open('rb') as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b''):
            value.update(block)
    return value.hexdigest()


def safe_path(name):
    parts = name.split('/')
    parent = ''
    for index, part in enumerate(parts):
        component = part[1:] if parent == 'node_modules' and part.startswith('@') and index < len(parts) - 1 else part
        pattern = r'[A-Za-z0-9._@-]+' if parent == '.pnpm' and index < len(parts) - 1 else r'[A-Za-z0-9._-]+'
        if (not re.fullmatch(pattern, component) or component in ('.', '..')
                or component.endswith('.') or PureWindowsPath(component).is_reserved()
                or re.match(r'^(COM|LPT)[0-9](?:\.|$)', component, re.IGNORECASE)):
            return False
        parent = part
    return bool(parts)


def extract_component(archive_path, runtime, component, inputs):
    """Inputs are compiled into the host; never trust an archive's own manifest."""
    if (archive_path.stat().st_size != component['archive_size']
            or digest(archive_path) != component['archive_sha256']):
        raise RuntimeError('Windows ACP component checksum or size mismatch')
    members = component['members']
    if (not members or len(set(members.values())) != len(members)
            or any(not safe_path(source) or not safe_path(target) or target not in inputs
                   for source, target in members.items())):
        raise RuntimeError('Invalid Windows ACP component mapping')

    def copy(source, name):
        target = runtime.joinpath(*PurePosixPath(members[name]).parts)
        # Caller owns a newly created private staging tree. Exclusive files also
        # reject overlap with the primary archive or any earlier component.
        target.parent.mkdir(parents=True, exist_ok=True)
        with target.open('xb') as output:
            shutil.copyfileobj(source, output)
        if digest(target) != inputs[members[name]]:
            raise RuntimeError('Windows ACP component member checksum mismatch')

    seen = set()
    if component['archive_format'] == 'tar_gz':
        with tarfile.open(archive_path, 'r:gz') as archive:
            for entry in archive:
                if entry.name not in members:
                    continue
                if entry.name in seen or not entry.isfile():
                    raise RuntimeError('Invalid Windows ACP component TAR member')
                seen.add(entry.name)
                with archive.extractfile(entry) as source:
                    copy(source, entry.name)
    elif component['archive_format'] == 'zip':
        with zipfile.ZipFile(archive_path) as archive:
            for entry in archive.infolist():
                if entry.filename not in members:
                    continue
                if (entry.filename in seen or entry.is_dir()
                        or stat.S_IFMT(entry.external_attr >> 16) not in (0, stat.S_IFREG)):
                    raise RuntimeError('Invalid Windows ACP component ZIP member')
                seen.add(entry.filename)
                with archive.open(entry) as source:
                    copy(source, entry.filename)
    else:
        raise RuntimeError('Unknown Windows ACP component archive format')
    if seen != members.keys():
        raise RuntimeError('Windows ACP component is missing a reviewed member')
