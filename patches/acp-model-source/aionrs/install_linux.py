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
import tempfile
import sys
from urllib.request import urlopen

HERE = Path(__file__).resolve().parent
# -I deliberately removes local imports. Load only the co-staged, digest-bound helpers.
sys.path.insert(0, str(HERE))
from build_linux_common import (
    toolchain, dependencies, file_map, reject_ambient_config, reject_build_paths,
    require_private_build_stage,
)
from prepare_graph_linux import build as build_graph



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
        subprocess.run(['/usr/bin/patch', '--batch', '--forward', '--fuzz=0', '-p1', '-d', str(source),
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
    if len(header) != 20 or header[:7] != b'\x7fELF\x02\x01\x01' or int.from_bytes(header[16:18], 'little') not in (2, 3) or int.from_bytes(header[18:20], 'little') != machine:
        raise ValueError('AionRS ELF target mismatch')


def recipe_digest(contract):
    value = {key: item for key, item in contract.items() if key not in ('reviewed_files', 'reviewed_receipts', 'reviewed_engine_sha256')}
    return hashlib.sha256(json.dumps(value, sort_keys=True, separators=(',', ':')).encode()).hexdigest()


def review_record(receipt, actual, target):
    reviewed = {name: row['sha256'] for name, row in actual.items()
                if name not in ('aionrs-acp', 'build-receipt.json')}
    template = json.loads(json.dumps(receipt))
    template['sha256'] = None
    template['files']['aionrs-acp']['sha256'] = None
    return {'reviewed_files': {target: reviewed}, 'reviewed_receipts': {target: template}}


def install(output, bridge, contract):
    target = f'{platform.machine()}-unknown-linux-gnu'
    if platform.system() != 'Linux' or target not in contract['targets']:
        raise ValueError('AionRS installation requires a native GNU/Linux release target')
    for name, expected in contract['helpers'].items():
        if digest(HERE / name) != expected:
            raise ValueError('AionRS build helper checksum mismatch')
    machine = contract['targets'][target]
    verify_elf(bridge, machine)
    require_private_build_stage(output)
    # The registry removes this entire stage when cancelling the installer group.
    with tempfile.TemporaryDirectory(prefix='shiju-aionrs-build-', dir=output) as temporary:
        temporary = Path(temporary)
        # Validate and build the graph dependency before the much larger engine.
        graph = temporary / 'graph'
        graph_receipt = build_graph(graph, target, scratch_parent=temporary)
        source, receipt = prepare(temporary / 'prepared', contract)
        reject_ambient_config(source)
        cargo, env, compiler = toolchain(target, temporary / 'build')
        subprocess.run([str(cargo), 'build', '-j', '1', '--locked', '--release',
                        '--target', target, '-p', 'aion-cli', '--bin', 'aionrs'],
                       cwd=source, env=env, check=True, stdin=subprocess.DEVNULL)
        runtime = output / contract['revision']
        runtime.mkdir(mode=0o700)
        for name, original in [('aionrs', Path(env['CARGO_TARGET_DIR']) / target / 'release/aionrs'), ('aionrs-acp', bridge)]:
            verify_elf(original, machine)
            if name == 'aionrs':
                reject_build_paths(original, temporary)
            shutil.copyfile(original, runtime / name)
            (runtime / name).chmod(0o700)
        linkage = {name: dependencies(runtime / name, runtime, env) for name in ('aionrs', 'aionrs-acp')}
        for item in graph.iterdir():
            if item.is_dir():
                for library in item.iterdir():
                    destination = runtime / 'libraries' / library.name
                    destination.parent.mkdir(mode=0o700, exist_ok=True)
                    if destination.exists() and digest(destination) != digest(library):
                        raise ValueError('Graph and engine library closures conflict')
                    if not destination.exists(): shutil.copyfile(library, destination)
                    destination.chmod(0o600)
            else:
                shutil.copyfile(item, runtime / item.name)
                (runtime / item.name).chmod(0o700 if item.name == 'rustcodegraph' else 0o600)
        expected_libraries = set(contract['extra_libraries'][target])
        actual_libraries = {p.name for p in (runtime / 'libraries').iterdir()} if (runtime / 'libraries').exists() else set()
        if actual_libraries != expected_libraries:
            raise ValueError('Actual ELF library closure differs from the reviewed output layout')
        if not actual_libraries and (runtime / 'libraries').exists():
            (runtime / 'libraries').rmdir()
        receipt.update(target=target, sha256=digest(runtime / 'aionrs-acp'),
                       engine_sha256=digest(runtime / 'aionrs'), graph=graph_receipt,
                       compiler=compiler, linkage=linkage, recipe_sha256=recipe_digest(contract),
                       patch_sha256=contract['patches']['read-only-skills.patch'],
                       linux_mcp_patch_sha256=contract['patches']['linux-mcp-call-id.patch'],
                       linux_relay_patch_sha256=contract['patches']['linux-unix-relay.patch'],
                       linux_host_fs_patch_sha256=contract['patches']['linux-host-fs.patch'])
        receipt['files'] = file_map(runtime)
        receipt_path = runtime / 'build-receipt.json'
        receipt_path.write_text(json.dumps(receipt, indent=2, sort_keys=True) + '\n')
        receipt_path.chmod(0o600)
        actual = file_map(runtime)
        expected = dict(contract['outputs'])
        expected.update({'libraries/' + name: False for name in expected_libraries})
        if {name: row['executable'] for name, row in actual.items()} != expected:
            raise ValueError('AionRS produced unexpected runtime files')
        # A reviewable sidecar is intentionally outside the published payload.
        # The packaged bridge contains this manifest. Keep that measurement
        # dynamic, anchored to the trusted sibling rather than self-hashing data.
        review = review_record(receipt, actual, target)
        (output / 'candidate-review.json').write_text(json.dumps(review, indent=2, sort_keys=True) + '\n')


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
