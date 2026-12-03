"""Assemble the compiled Codex Windows identity offline; never launch or publish it."""

import argparse
import ast
import base64
import hashlib
import importlib.util
import json
from pathlib import Path
import re
import struct
import shutil
import zipfile

ROOT = Path(__file__).resolve().parents[1]
RUNTIME = ROOT / 'crates/libs/acp-agent-registry/src/managed_runtime'


def installer_functions():
    # Load only pure file/patch helpers; install.py's module body is a CLI.
    source = RUNTIME / 'install.py'
    tree = ast.parse(source.read_text(encoding='utf-8'))
    names = {'digest', 'check_files', 'apply_reviewed_patch', 'extract_reviewed_windows_zip'}
    scope = {'hashlib': hashlib, 're': re, 'shutil': shutil}
    exec(compile(ast.Module(body=[node for node in tree.body
                                 if isinstance(node, ast.FunctionDef) and node.name in names],
                            type_ignores=[]), str(source), 'exec'), scope)
    return scope


def verify_pe(path, arch):
    with path.open('rb') as stream:
        dos = stream.read(64)
        if len(dos) != 64 or dos[:2] != b'MZ':
            raise ValueError('Invalid Codex runtime PE image')
        offset, = struct.unpack_from('<I', dos, 60)
        if offset < 64:
            raise ValueError('Invalid Codex runtime PE offset')
        stream.seek(offset)
        pe = stream.read(26)
    machine = {'x86_64': 0x8664, 'aarch64': 0xaa64}[arch]
    dll = path.suffix.lower() in ('.dll', '.node')
    if (len(pe) != 26 or pe[:4] != b'PE\0\0' or struct.unpack_from('<H', pe, 4)[0] != machine
            or struct.unpack_from('<H', pe, 24)[0] != 0x20b
            or struct.unpack_from('<H', pe, 22)[0] & 0x2002 != (0x2002 if dll else 2)):
        raise ValueError('Codex runtime PE architecture or image kind mismatch')


def prepare(inputs, output, arch):
    functions = installer_functions()
    digest = functions['digest']
    spec = importlib.util.spec_from_file_location('windows_archive_components',
                                                 RUNTIME / 'windows_archive_components.py')
    component_module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(component_module)
    contract = json.loads((RUNTIME / 'windows/codex.json').read_text(encoding='utf-8'))[arch]
    if contract['cli_local'] or contract['session_model']:
        raise ValueError('Offline preparation cannot authorize model capabilities')
    for label in ('adapter', 'engine'):
        path = inputs / f'{label}-{arch}.tgz'
        reviewed = contract['candidate'][label]
        if (path.is_symlink() or path.stat().st_size != reviewed['size']
                or digest(path) != reviewed['sha256']):
            raise ValueError('Codex input checksum or size mismatch')
        sha512 = hashlib.sha512()
        with path.open('rb') as stream:
            for block in iter(lambda: stream.read(1024 * 1024), b''):
                sha512.update(block)
        if 'sha512-' + base64.b64encode(sha512.digest()).decode() != reviewed['integrity']:
            raise ValueError('Codex npm integrity mismatch')
    node = inputs / f'node-{arch}.zip'
    if node.is_symlink() or node.stat().st_size != contract['archive_size'] or digest(node) != contract['archive_sha256']:
        raise ValueError('Node input checksum or size mismatch')
    node_name = contract['archive_url'].rsplit('/', 1)[1]
    if contract['archive_sha256'] + '  ' + node_name not in (inputs / 'SHASUMS256.txt').read_text():
        raise ValueError('Node official checksum table mismatch')
    patch = RUNTIME / 'windows/codex.patch'
    if digest(patch) != contract['patch_sha256']:
        raise ValueError('Codex combined patch checksum mismatch')
    # A new owner-only output tree contains no account state or credentials.
    output.mkdir(mode=0o700)
    runtime = output / 'runtime'
    runtime.mkdir(mode=0o700)
    components = contract['archive_components']
    inputs_map = contract['files'] | contract['original']
    supplemental = {name for item in components for name in item['members'].values()}
    functions['extract_reviewed_windows_zip'](node, runtime, {
        name: value for name, value in inputs_map.items() if name not in supplemental
    })
    if len(components) != 2:
        raise ValueError('Codex requires exactly the adapter and engine components')
    for label, component in zip(('adapter', 'engine'), components):
        component_module.extract_component(inputs / f'{label}-{arch}.tgz', runtime, component, inputs_map)
    functions['check_files'](runtime, inputs_map)
    functions['apply_reviewed_patch'](runtime, patch, contract['original'])
    functions['check_files'](runtime, contract['files'])
    actual = {path.relative_to(runtime).as_posix() for path in runtime.rglob('*') if path.is_file()}
    if actual != contract['files'].keys():
        raise ValueError('Codex runtime closure differs from compiled contract')
    native = []
    for name in sorted(actual):
        path = runtime / name
        if path.suffix.lower() in ('.exe', '.dll', '.node'):
            verify_pe(path, arch)
            native.append(name)
    review = {'arch': arch, 'files': len(actual), 'native_images': native,
              'version': contract['version'], 'entry': contract['bin'],
              'args': [str((runtime / contract['script']).resolve())],
              'patch_sha256': contract['patch_sha256'], 'files_sha256': contract['files'],
              'cli_local': False, 'session_model': False,
              'native_execution': False, 'cargo_or_tests': False}
    (output / 'review.json').write_text(json.dumps(review, indent=2) + '\n', encoding='utf-8')
    print(json.dumps({'arch': arch, 'runtime': str(runtime), 'files': len(actual),
                      'native_images': len(native), 'native_execution': False}))


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--inputs', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--arch', choices=('x86_64', 'aarch64'), required=True)
    args = parser.parse_args()
    prepare(args.inputs.resolve(), args.output.absolute(), args.arch)
