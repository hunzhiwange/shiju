#!/usr/bin/env python3
"""Prepare pinned VT Code sources; build a candidate only with the explicit build command."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import shlex
import shutil
import subprocess
import tarfile
import tempfile

ASSETS = Path(__file__).resolve().parent
REPO = ASSETS.parents[2]


def digest(path):
    result = hashlib.sha256()
    with path.open('rb') as source:
        for block in iter(lambda: source.read(65536), b''):
            result.update(block)
    return result.hexdigest()


def verify(path, expected):
    if path.is_symlink() or not path.is_file() or digest(path) != expected:
        raise ValueError(f'VT Code digest mismatch: {path.name}')


def contract():
    return json.loads((ASSETS / 'linux.json').read_text())


def unpack(archive, output, name):
    with tarfile.open(archive) as package:
        for member in package:
            path = Path(member.name)
            if (path.is_absolute() or '..' in path.parts or not path.parts
                    or path.parts[0] != name or not (member.isdir() or member.isfile())):
                raise ValueError('Unexpected VT Code source archive member')
            destination = output / path
            if member.isdir():
                destination.mkdir(parents=True, exist_ok=True)
            else:
                destination.parent.mkdir(parents=True, exist_ok=True)
                with package.extractfile(member) as source, destination.open('xb') as target:
                    shutil.copyfileobj(source, target)
                destination.chmod(0o700 if member.mode & 0o111 else 0o600)


def tree_digest(source):
    if source.is_symlink() or not source.is_dir():
        raise ValueError('Invalid VT Code source directory')
    result = hashlib.sha256()
    for path in sorted(source.rglob('*')):
        if path.is_symlink():
            raise ValueError('Linked VT Code source member')
        if path.is_file():
            result.update(path.relative_to(source).as_posix().encode() + b'\0')
            result.update(digest(path).encode() + b'\0')
    return result.hexdigest()


def prepare(output, archive=None):
    manifest = contract()
    pin = manifest['managed_source_candidate']
    if os.path.lexists(output):
        raise FileExistsError(output)
    for patch in pin['patches_in_order']:
        verify(ASSETS / patch['file'], patch['sha256'])
    output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix='.vtcode-prepare-', dir=output.parent) as temporary:
        stage = Path(temporary)
        if archive is None:
            archive = stage / 'source.tar.gz'
            subprocess.run(['curl', '--disable', '--fail', '--silent', '--show-error', '--location',
                            '--proto', '=https', '--proto-redir', '=https', '--max-time', '120',
                            '--output', str(archive), pin['source_url']], check=True, timeout=130)
        verify(archive, pin['archive_sha256'])
        name = f"VTCode-{manifest['version']}"
        unpack(archive, stage, name)
        source = stage / name
        verify(source / 'Cargo.lock', pin['cargo_lock_sha256'])
        # Do not let git discover the enclosing ShiJu repository or user configuration.
        env = {'PATH': os.defpath, 'GIT_CEILING_DIRECTORIES': str(stage),
               'GIT_CONFIG_NOSYSTEM': '1', 'GIT_CONFIG_GLOBAL': os.devnull}
        for patch in pin['patches_in_order']:
            subprocess.run(['git', 'apply', '--unidiff-zero', str(ASSETS / patch['file'])],
                           cwd=source, env=env, check=True, timeout=30)
        verify(source / 'Cargo.lock', pin['cargo_lock_sha256'])
        patched_digest = tree_digest(source)
        if patched_digest != pin['patched_tree_sha256']:
            raise ValueError('VT Code patched tree digest mismatch')
        receipt = {'version': manifest['version'], 'source': pin,
                   'patched_tree_sha256': patched_digest}
        result = stage / 'prepared'
        result.mkdir(mode=0o700)
        source.rename(result / 'source')
        (result / 'source-receipt.json').write_text(json.dumps(receipt, sort_keys=True) + '\n')
        result.rename(output)


def verify_elf(path, target):
    machine = {'x86_64-unknown-linux-gnu': 62, 'aarch64-unknown-linux-gnu': 183}[target]
    with path.open('rb') as source:
        header = source.read(20)
    if (len(header) != 20 or header[:7] != b'\x7fELF\x02\x01\x01'
            or int.from_bytes(header[16:18], 'little') not in (2, 3)
            or int.from_bytes(header[18:20], 'little') != machine):
        raise ValueError('VT Code ELF target mismatch')


def build(prepared, output, *, slot_root=REPO, slot_number=None, thin_lto=False):
    manifest = contract()
    pin = manifest['managed_source_candidate']
    target = f'{platform.machine()}-unknown-linux-gnu'
    if (platform.system() != 'Linux' or os.geteuid() == 0
            or target not in {entry['triple'] for entry in manifest['targets'].values()}
            or not (os.confstr('CS_GNU_LIBC_VERSION') or '').startswith('glibc ')):
        raise ValueError('VT Code build requires a non-root native GNU Linux host')
    if os.path.lexists(output):
        raise FileExistsError(output)
    source = prepared / 'source'
    receipt = json.loads((prepared / 'source-receipt.json').read_text())
    if (receipt['version'] != manifest['version'] or receipt['source'] != pin
            or receipt['patched_tree_sha256'] != pin['patched_tree_sha256']
            or pin['patched_tree_sha256'] != tree_digest(source)):
        raise ValueError('VT Code prepared source identity mismatch')
    verify(source / 'Cargo.lock', pin['cargo_lock_sha256'])
    rust = subprocess.check_output(['rustc', '+' + pin['rust_toolchain'], '-vV'], text=True)
    if (f'host: {target}\n' not in rust
            or f"release: {pin['rust_toolchain']}\n" not in rust):
        raise ValueError('VT Code Rust host or toolchain mismatch')
    output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix='.vtcode-build-', dir=output.parent) as temporary:
        stage = Path(temporary)
        # The existing slot wrapper owns both absolute Cargo caches and the lease.
        command = ['cargo', '+' + pin['rust_toolchain'], 'build', '--locked', '-j', '1',
                   '--release', '--target', target, '-p', 'vtcode', '--bin', 'vtcode']
        if thin_lto:
            command.extend(['--config', 'profile.release.lto="thin"'])
        copy_script = 'import os,pathlib,shutil,sys; shutil.copyfile(pathlib.Path(os.environ["CARGO_TARGET_DIR"])/sys.argv[1]/"release/vtcode",sys.argv[2])'
        build_command = 'cd ' + shlex.quote(str(source)) + ' && ' + shlex.join(command)
        copy_command = shlex.join(['python3', '-c', copy_script, target, str(stage / 'vtcode')])
        env = dict(os.environ, GIT_CEILING_DIRECTORIES=str(prepared),
                   GIT_CONFIG_NOSYSTEM='1', GIT_CONFIG_GLOBAL=os.devnull)
        # The slot runner starts children at its cache root; change into the
        # pinned source inside the lease so Cargo also sees its .cargo config.
        runner = (
            'from pathlib import Path\n'
            'import runpy, sys\n'
            'script, root, number, *command = sys.argv[1:]\n'
            'sys.exit(runpy.run_path(script)["run"](command, Path(root), int(number) if number else None))'
        )
        subprocess.run(['python3', '-c', runner, str(REPO / 'scripts/cargo_slot.py'),
                        str(slot_root), str(slot_number) if slot_number is not None else '',
                        'sh', '-c', build_command + ' && ' + copy_command], env=env, check=True)
        binary = stage / 'vtcode'
        binary.chmod(0o700)
        verify_elf(binary, target)
        receipt.update(target=target, rustc=rust, executable_sha256=digest(binary))
        if thin_lto:
            receipt['release_lto'] = 'thin'
        (stage / 'build-receipt.json').write_text(json.dumps(receipt, sort_keys=True) + '\n')
        # A build receipt is candidate evidence, never a production approval.
        stage.rename(output)
        print(json.dumps({'target': target, 'executable_sha256': receipt['executable_sha256'],
                          'build_receipt_sha256': digest(output / 'build-receipt.json'),
                          'isolation_receipt_sha256': None}, sort_keys=True))


if __name__ == '__main__':
    cli = argparse.ArgumentParser(description=__doc__)
    modes = cli.add_subparsers(dest='mode', required=True)
    preparation = modes.add_parser('prepare')
    preparation.add_argument('output', type=Path)
    preparation.add_argument('--archive', type=Path)
    building = modes.add_parser('build')
    building.add_argument('prepared', type=Path)
    building.add_argument('output', type=Path)
    building.add_argument('--slot-root', type=Path, default=REPO)
    building.add_argument('--slot', type=int)
    building.add_argument('--thin-lto', action='store_true',
                          help='use and record ThinLTO if the upstream release profile exhausts memory')
    options = cli.parse_args()
    if options.mode == 'prepare':
        prepare(options.output.absolute(), options.archive)
    else:
        build(options.prepared.absolute(), options.output.absolute(),
              slot_root=options.slot_root.absolute(), slot_number=options.slot,
              thin_lto=options.thin_lto)
