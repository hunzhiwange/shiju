"""Prepare pinned AionRS sources, or build a private GNU/Linux managed runtime.

--prepare-only never invokes Cargo. Production installation uses the packaged
bridge and records both ELF identities after the fixed source build.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import shutil
import subprocess
import tarfile
from urllib.request import urlopen

HERE = Path(__file__).resolve().parent


def digest(path):
    result = hashlib.sha256()
    with path.open('rb') as source:
        for block in iter(lambda: source.read(65536), b''):
            result.update(block)
    return result.hexdigest()


def manifest():
    return json.loads((HERE / 'linux.json').read_text())


def tree_digest(root):
    result = hashlib.sha256()
    for path in sorted(root.rglob('*')):
        if path.is_file():
            result.update(path.relative_to(root).as_posix().encode() + b'\0')
            result.update(bytes.fromhex(digest(path)))
    return result.hexdigest()


def prepare(output, contract):
    output.mkdir(mode=0o700, parents=True, exist_ok=False)
    archive = output / 'source.tar.gz'
    with urlopen(contract['source_url'], timeout=60) as response, archive.open('xb') as destination:
        remaining = 64 * 1024 * 1024
        while block := response.read(min(65536, remaining + 1)):
            remaining -= len(block)
            if remaining < 0:
                raise ValueError('AionRS source archive exceeds limit')
            destination.write(block)
    if digest(archive) != contract['source_sha256']:
        raise ValueError('AionRS source archive checksum mismatch')
    source = output / 'source'
    source.mkdir(mode=0o700)
    with tarfile.open(archive) as package:
        members = package.getmembers()
        roots = {Path(member.name).parts[0] for member in members if Path(member.name).parts}
        if len(roots) != 1 or any(
            not member.name or Path(member.name).is_absolute() or '..' in Path(member.name).parts
            or not (member.isfile() or member.isdir()) for member in members
        ):
            raise ValueError('Unsafe AionRS source archive')
        if sum(member.size for member in members) > 256 * 1024 * 1024:
            raise ValueError('AionRS extracted source exceeds limit')
        package.extractall(source, members=members)
    source = source / roots.pop()
    for name, expected in contract['patches'].items():
        patch = HERE / name
        if digest(patch) != expected:
            raise ValueError('AionRS source patch checksum mismatch')
        subprocess.run(['patch', '--batch', '--forward', '--fuzz=0', '-p1', '-d', str(source),
                        '-i', str(patch)], check=True, stdin=subprocess.DEVNULL)
    receipt = {'version': contract['version'], 'source_sha256': contract['source_sha256'],
               'patches': contract['patches'], 'prepared_tree_sha256': tree_digest(source)}
    if receipt['prepared_tree_sha256'] != contract['prepared_tree_sha256']:
        raise ValueError('AionRS patched source tree checksum mismatch')
    (output / 'source-receipt.json').write_text(json.dumps(receipt, indent=2) + '\n')
    return source, receipt


def verify_elf(path, machine):
    if path.is_symlink() or not path.is_file() or not os.access(path, os.X_OK):
        raise ValueError('Invalid AionRS executable')
    with path.open('rb') as source:
        header = source.read(20)
    if len(header) != 20 or header[:7] != b'\x7fELF\x02\x01\x01' or int.from_bytes(header[18:20], 'little') != machine:
        raise ValueError('AionRS ELF target mismatch')


def install(output, bridge, contract):
    target = f'{platform.machine()}-unknown-linux-gnu'
    if platform.system() != 'Linux' or target not in contract['targets']:
        raise ValueError('AionRS installation requires a native GNU/Linux release target')
    host = subprocess.run(['rustc', '-vV'], check=True, capture_output=True, text=True).stdout
    if f'host: {target}\n' not in host:
        raise ValueError('AionRS installation requires the matching native Rust host')
    machine = contract['targets'][target]
    verify_elf(bridge, machine)
    source, receipt = prepare(output / 'prepared', contract)
    build_target = Path(os.environ.get('CARGO_TARGET_DIR') or output / 'cargo-target').absolute()
    env = dict(os.environ, CARGO_TARGET_DIR=str(build_target), CARGO_BUILD_BUILD_DIR=str(build_target))
    subprocess.run(['cargo', 'build', '-j', '1', '--locked', '-p', 'aion-cli', '--bin', 'aionrs'],
                   cwd=source, env=env, check=True, stdin=subprocess.DEVNULL)
    runtime = output / contract['revision']
    runtime.mkdir(mode=0o700)
    for name, original in [('aionrs', build_target / 'debug/aionrs'), ('aionrs-acp', bridge)]:
        verify_elf(original, machine)
        shutil.copyfile(original, runtime / name)
        (runtime / name).chmod(0o700)
    receipt.update(target=target, sha256=digest(runtime / 'aionrs-acp'),
                   engine_sha256=digest(runtime / 'aionrs'),
                   patch_sha256=contract['patches']['read-only-skills.patch'],
                   linux_mcp_patch_sha256=contract['patches']['linux-mcp-call-id.patch'],
                   linux_relay_patch_sha256=contract['patches']['linux-unix-relay.patch'])
    receipt_path = runtime / 'build-receipt.json'
    receipt_path.write_text(json.dumps(receipt, indent=2) + '\n')
    receipt_path.chmod(0o600)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--prepare-only', action='store_true')
    parser.add_argument('--bridge', type=Path)
    args = parser.parse_args()
    contract = manifest()
    output = args.output.absolute()
    if args.prepare_only:
        prepare(output, contract)
    else:
        if args.bridge is None:
            parser.error('--bridge is required for installation')
        install(output, args.bridge.absolute(), contract)


if __name__ == '__main__':
    main()
