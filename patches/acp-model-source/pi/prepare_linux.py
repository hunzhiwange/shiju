#!/usr/bin/env python3
"""Assemble pinned, model-only Pi Linux candidates without executing supplier code."""
import argparse
import base64
from concurrent.futures import ThreadPoolExecutor
import hashlib
import importlib.util
from io import BytesIO
import json
import os
from pathlib import Path, PurePosixPath
import shutil
import tarfile
import tempfile
from urllib.parse import urlparse
from urllib.request import urlopen

ASSETS = Path(__file__).resolve().parent
SHARED = ASSETS.parent / 'auggie'


def sha(data):
    return hashlib.sha256(data).hexdigest()


def canonical(value):
    return (json.dumps(value, sort_keys=True, separators=(',', ':')) + '\n').encode()


def checked(path, digest):
    if path.is_symlink() or not path.is_file() or sha(path.read_bytes()) != digest:
        raise ValueError('Pi pinned asset checksum mismatch: ' + path.name)
    return path.read_bytes()


def download(url, integrity, cache):
    parsed = urlparse(url)
    if parsed.scheme != 'https' or parsed.hostname not in ('registry.npmjs.org', 'nodejs.org'):
        raise ValueError('Unreviewed Pi artifact origin')
    algorithm, expected = integrity.split('-', 1)
    if algorithm not in ('sha256', 'sha512'):
        raise ValueError('Unreviewed Pi integrity algorithm')
    cache.mkdir(parents=True, exist_ok=True)
    path = cache / sha(url.encode())
    if not path.exists():
        with urlopen(url, timeout=60) as response:
            if urlparse(response.url).hostname != parsed.hostname:
                raise ValueError('Pi artifact redirected outside origin')
            data = response.read(128 * 1024 * 1024 + 1)
        if len(data) > 128 * 1024 * 1024:
            raise ValueError('Pi artifact exceeds size limit')
    else:
        data = path.read_bytes()
    actual = hashlib.new(algorithm, data).digest()
    if base64.b64encode(actual).decode() != expected:
        raise ValueError('Pi artifact integrity mismatch')
    # Only publish bytes after integrity verification. Concurrent readers use replace.
    with tempfile.NamedTemporaryFile(dir=cache, delete=False) as staged:
        staged.write(data)
        temporary = Path(staged.name)
    temporary.replace(path)
    return data


def unpack(data, destination, prefix=None):
    seen = set()
    with tarfile.open(fileobj=BytesIO(data), mode='r:*') as archive:
        for item in archive:
            path = PurePosixPath(item.name)
            if prefix is None and path.parts:
                prefix = path.parts[0]
            if (path.is_absolute() or '..' in path.parts or not path.parts
                    or path.parts[0] != prefix or not (item.isdir() or item.isfile())):
                raise ValueError('Unsafe Pi archive member')
            relative = Path(*path.parts[1:])
            if item.isdir():
                (destination / relative).mkdir(parents=True, exist_ok=True, mode=0o700)
                continue
            if not relative.parts:
                raise ValueError('Invalid Pi archive root file')
            if relative in seen:
                # npm's pinned agent-base tar repeats ./dist/index.js byte-for-byte.
                if (destination / relative).read_bytes() != archive.extractfile(item).read():
                    raise ValueError('Conflicting Pi archive member')
                continue
            seen.add(relative)
            output = destination / relative
            output.parent.mkdir(parents=True, exist_ok=True, mode=0o700)
            with archive.extractfile(item) as source, output.open('xb') as target:
                shutil.copyfileobj(source, target)
            output.chmod(0o600)


def patch_adapter(path, expected):
    source = checked(path, expected).decode()
    edits = [
        ('import { spawn } from "child_process";',
         'import { spawnPiWorker as spawn } from "../../../linux-rpc.mjs";'),
        ('image: true,', 'image: false,'),
    ]
    for old, new in edits:
        if source.count(old) != 1:
            raise ValueError('Pi adapter patch anchor differs from pin')
        source = source.replace(old, new)
    # Retain native ACP/SessionManager behavior; reject unsupported projections
    # before starting a Worker, including a restored session.
    for name in ('newSession', 'loadSession'):
        old = f'  async {name}(params) {{\n'
        new = old + ('    if (params.cwd !== "/tmp/work" || !Array.isArray(params.mcpServers)'
                     ' || params.mcpServers.length !== 0)\n'
                     '      throw RequestError3.invalidParams("Pi Linux candidate is model-only");\n')
        if source.count(old) != 1:
            raise ValueError('Pi adapter session patch anchor differs from pin')
        source = source.replace(old, new)
    # This session has a gateway binding, never an interactive supplier login.
    start = source.index('      authMethods: getAuthMethods({\n', source.index('var PiAcpAgent = class'))
    end = source.index('      agentCapabilities:', start)
    source = source[:start] + '      authMethods: [],\n' + source[end:]
    path.write_text(source)


def files(root):
    result = {}
    for path in sorted(root.rglob('*')):
        if path.is_symlink():
            raise ValueError('Linked Pi runtime member')
        if path.is_file():
            result[path.relative_to(root).as_posix()] = {
                'sha256': sha(path.read_bytes()), 'executable': bool(path.stat().st_mode & 0o111),
            }
        elif not path.is_dir():
            raise ValueError('Special Pi runtime member')
    return result


def prepare(arch, output, cache, *, authoring=False):
    pin = json.loads((ASSETS / 'linux-runtime.json').read_text())
    target = pin['targets'][arch]
    lock = json.loads(checked(ASSETS / 'linux-package-lock.json', pin['package_lock_sha256']))
    for name, checksum in pin['shared_assets'].items():
        checked(SHARED / name, checksum)
    for name, checksum in pin['assets'].items():
        checked(ASSETS / name, checksum)
    if os.path.lexists(output):
        raise FileExistsError('Pi output already exists')
    packages = {name: entry for name, entry in lock['packages'].items() if name and not entry.get('optional')}
    for name, entry in packages.items():
        parts = PurePosixPath(name).parts
        if (not parts or parts[0] != 'node_modules' or '..' in parts
                or entry.get('link') or not entry.get('integrity') or not entry.get('resolved')):
            raise ValueError('Invalid locked Pi dependency')
    output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix='.pi-linux-', dir=output.parent) as temporary:
        stage = Path(temporary) / 'runtime'
        package = stage / 'package'
        package.mkdir(parents=True, mode=0o700)
        def fetch(item):
            name, entry = item
            return name, download(entry['resolved'], entry['integrity'], cache)
        with ThreadPoolExecutor(max_workers=8) as pool:
            for name, data in pool.map(fetch, sorted(packages.items())):
                try:
                    unpack(data, package / name)
                except ValueError as error:
                    raise ValueError('Pi dependency ' + name + ': ' + str(error)) from error
        native = package / 'node_modules/@mariozechner/pi-coding-agent'
        adapter = package / 'node_modules/pi-acp/dist/index.js'
        base = json.loads((ASSETS / 'linux.json').read_text())
        checked(native / 'dist/cli.js', base['engine']['entry_sha256'])
        patch_adapter(adapter, base['adapter']['upstream_entry_sha256'])
        for name in pin['assets']:
            if name.endswith('.mjs'):
                shutil.copyfile(ASSETS / name, package / name)
                (package / name).chmod(0o600)
        node_pin = target['node']
        node_data = download(node_pin['archive_url'], 'sha256-' + base64.b64encode(
            bytes.fromhex(node_pin['archive_sha256'])).decode(), cache)
        with tarfile.open(fileobj=BytesIO(node_data), mode='r:*') as archive:
            prefix = f"node-v{pin['node_version']}-linux-{arch}"
            for source, destination in [('bin/node', 'node'), ('LICENSE', 'NODE-LICENSE')]:
                item = archive.getmember(prefix + '/' + source)
                if not item.isfile():
                    raise ValueError('Invalid Pi Node member')
                (package / destination).write_bytes(archive.extractfile(item).read())
                (package / destination).chmod(0o600)
        checked(package / 'node', node_pin['entry_sha256'])
        (package / 'node').chmod(0o700)
        guard = target['guard']
        (package / 'native').mkdir(mode=0o700)
        (package / 'native/exec-lock.node').write_bytes(checked(SHARED / guard['path'], guard['sha256']))
        (package / 'native/exec-lock.node').chmod(0o600)
        spec = importlib.util.spec_from_file_location('pi_linux_closure', SHARED / 'ubuntu-closure.py')
        closure = importlib.util.module_from_spec(spec); spec.loader.exec_module(closure)
        closure.stage_libraries(arch, cache, stage / 'libraries',
            manifest=json.loads((SHARED / 'ubuntu-closure.json').read_text()),
            programs={'node': (package / 'node').read_bytes()})
        # Exclude runtime-controlled receipt from its own hash map.
        receipt = canonical({'schema': 1, 'target': target['target'], 'managed_files': files(stage)})
        if not authoring and sha(receipt) != target['managed_files_sha256']:
            raise ValueError('Pi assembled runtime differs from reviewed file contract')
        (stage / 'managed-files.json').write_bytes(receipt)
        (stage / 'managed-files.json').chmod(0o600)
        stage.rename(output)
    return {'managed_files_sha256': sha(receipt), 'file_count': len(json.loads(receipt)['managed_files'])}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--arch', choices=('x64', 'arm64'), required=True)
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--cache', type=Path, required=True)
    parser.add_argument('--authoring', action='store_true', help='Generate review inputs; never grants runtime support')
    args = parser.parse_args()
    print(json.dumps(prepare(args.arch, args.output.resolve(), args.cache.resolve(), authoring=args.authoring)))


if __name__ == '__main__':
    main()
