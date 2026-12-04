#!/usr/bin/env python3
"""Prepare pinned siGit sources; compilation is an explicit, separate native step."""
import argparse
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import platform
import re
import shutil
import stat
import subprocess
import tarfile
import tempfile

ASSETS = Path(__file__).resolve().parent
REPO = ASSETS.parents[2]


def digest(path):
    value = hashlib.sha256()
    with path.open('rb') as source:
        for block in iter(lambda: source.read(65536), b''):
            value.update(block)
    return value.hexdigest()


def verify(path, expected):
    if path.is_symlink() or not path.is_file() or digest(path) != expected:
        raise ValueError('siGit input digest mismatch: ' + path.name)


def manifest():
    return json.loads((ASSETS / 'linux-readonly.json').read_text())


def v6_source_manifest(*, unix_mcp=False):
    shared = manifest()
    v6 = json.loads((ASSETS / 'linux.json').read_text())
    if v6['version'] != shared['version'] or v6['source_sha256'] != shared['source_sha256']:
        raise ValueError('siGit source release differs between v6 and v7')
    contract = {
        **{name: shared[name] for name in ['source_root', 'lock_sha256', 'license_sha256', 'notice_sha256']},
        **{name: v6[name] for name in ['revision', 'source_url', 'source_sha256', 'prepared_tree_sha256']},
        'patches': [
            {'file': name, 'sha256': v6[key]}
            for name, key in [
                ('host-boundary.patch', 'base_patch_sha256'),
                ('linux-skills.patch', 'linux_patch_sha256'),
                ('linux-mcp.patch', 'linux_mcp_patch_sha256'),
            ]
        ],
    }
    if unix_mcp:
        variant = v6['unix_mcp_candidate']
        contract['revision'] = variant['revision']
        contract['version'] = v6['version']
        contract['prepared_tree_sha256'] = variant['prepared_tree_sha256']
        contract['rust_toolchain'] = shared['rust_toolchain']
        contract['targets'] = shared['targets']
        contract['patches'].extend([
            next(patch for patch in shared['patches'] if patch['file'] == 'linux-readonly.patch'),
            {'file': 'linux-unix-mcp.patch', 'sha256': variant['patch_sha256']},
        ])
    return contract


def skill_snapshot_manifest():
    base = v6_source_manifest(unix_mcp=True)
    variant = json.loads((ASSETS / 'linux-skill-snapshot.json').read_text())
    if (base['revision'], base['prepared_tree_sha256']) != (
            variant['base_revision'], variant['base_prepared_tree_sha256']):
        raise ValueError('siGit Skill snapshot base differs from the fixed v6 Unix MCP source')
    return {
        **base,
        'revision': variant['revision'],
        'prepared_tree_sha256': variant['prepared_tree_sha256'],
        'patches': [*base['patches'], {'file': 'linux-skill-snapshot.patch', 'sha256': variant['patch_sha256']}],
    }


def unpack(archive, destination, root):
    with tarfile.open(archive) as package:
        members = package.getmembers()
        names = set()
        for member in members:
            path = PurePosixPath(member.name)
            if (path.is_absolute() or '..' in path.parts or not path.parts
                    or path.parts[0] != root or '\\' in member.name
                    or str(path) in names
                    or not (member.isdir() or member.isfile() or member.issym())):
                raise ValueError('Invalid siGit archive namespace')
            names.add(str(path))
        # Upstream development symlinks are not build inputs. Never create them.
        for member in members:
            output = destination.joinpath(*PurePosixPath(member.name).parts)
            if member.isdir():
                output.mkdir(mode=0o700, parents=True, exist_ok=True)
            elif member.isfile():
                output.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
                with package.extractfile(member) as source, output.open('xb') as target:
                    shutil.copyfileobj(source, target)
                output.chmod(0o700 if member.mode & 0o111 else 0o600)


def tree_digest(source):
    value = hashlib.sha256()
    for path in sorted(source.rglob('*')):
        if path.is_symlink():
            raise ValueError('Linked siGit source input')
        if not path.is_file() and not path.is_dir():
            raise ValueError('Special siGit source input')
        if path.is_file():
            value.update(path.relative_to(source).as_posix().encode() + b'\0')
            value.update(digest(path).encode() + b'\0')
            value.update(b'x\0' if path.stat().st_mode & 0o111 else b'-\0')
    return value.hexdigest()


def source_identity(source, contract):
    for name, key in [('Cargo.lock', 'lock_sha256'), ('LICENSE', 'license_sha256'),
                      ('NOTICE', 'notice_sha256')]:
        verify(source / name, contract[key])


def prepare(output, archive=None, *, contract=None):
    if contract is None:
        contract = manifest()
    if os.path.lexists(output):
        raise FileExistsError(output)
    for patch in contract['patches']:
        verify(ASSETS / patch['file'], patch['sha256'])
    output.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix='.sigit-prepare-', dir=output.parent) as temporary:
        stage = Path(temporary)
        if archive is None:
            archive = stage / 'source.tar.gz'
            subprocess.run(['curl', '--disable', '--fail', '--silent', '--show-error', '--location',
                            '--proto', '=https', '--proto-redir', '=https', '--max-time', '120',
                            '--output', str(archive), contract['source_url']], check=True, timeout=130)
        verify(archive, contract['source_sha256'])
        unpack(archive, stage, contract['source_root'])
        source = stage / contract['source_root']
        source_identity(source, contract)
        env = {'PATH': os.defpath, 'GIT_CEILING_DIRECTORIES': str(stage),
               'GIT_CONFIG_NOSYSTEM': '1', 'GIT_CONFIG_GLOBAL': os.devnull}
        for patch in contract['patches']:
            subprocess.run(['git', 'apply', '--unidiff-zero', str(ASSETS / patch['file'])],
                           cwd=source, env=env, check=True, timeout=30)
        source_identity(source, contract)
        measured = tree_digest(source)
        if measured != contract['prepared_tree_sha256']:
            raise ValueError('siGit prepared source tree digest mismatch')
        prepared = stage / 'prepared'
        prepared.mkdir(mode=0o700)
        source.rename(prepared / 'source')
        receipt = {'revision': contract['revision'], 'prepared_tree_sha256': measured,
                   'compiled': False, 'managed_launch': False}
        (prepared / 'source-receipt.json').write_text(json.dumps(receipt, sort_keys=True) + '\n')
        prepared.rename(output)


def verify_elf(path, machine):
    with path.open('rb') as source:
        header = source.read(20)
    if (header[:7] != b'\x7fELF\x02\x01\x01' or len(header) != 20
            or int.from_bytes(header[16:18], 'little') not in (2, 3)
            or int.from_bytes(header[18:20], 'little') != machine):
        raise ValueError('siGit native ELF architecture mismatch')


def bundle_libraries(binary, output, target, env):
    """Inspect ELF dependencies without executing the candidate or using ldd."""
    arch = target.removesuffix('-unknown-linux-gnu')
    loader = {'x86_64': 'ld-linux-x86-64.so.2', 'aarch64': 'ld-linux-aarch64.so.1'}[arch]
    roots = [Path('/lib') / (arch + '-linux-gnu'), Path('/usr/lib') / (arch + '-linux-gnu'),
             Path('/lib64'), Path('/lib'), Path('/usr/lib')]
    output.mkdir(mode=0o700)
    pending = [loader]
    pending += needed(binary, env)
    copied = set()
    while pending:
        name = pending.pop()
        if name in copied:
            continue
        if PurePosixPath(name).name != name or name.startswith('.'):
            raise ValueError('Invalid siGit ELF library name')
        original = next((root / name for root in roots if (root / name).is_file()), None)
        if original is None:
            raise ValueError('Unresolved siGit ELF library: ' + name)
        original = original.resolve(strict=True)
        for ancestor in (original, *original.parents):
            metadata = ancestor.stat()
            if metadata.st_uid != 0 or metadata.st_mode & 0o022:
                raise ValueError('Untrusted siGit system library ancestry')
        destination = output / name
        shutil.copyfile(original, destination)
        destination.chmod(0o700 if name == loader else 0o600)
        verify_elf(destination, {'x86_64': 62, 'aarch64': 183}[arch])
        pending += needed(destination, env)
        copied.add(name)
    return loader


def needed(binary, env):
    text = subprocess.check_output(['/usr/bin/readelf', '-d', str(binary)], env=env, text=True)
    # Search-path overrides would make the measured closure incomplete.
    if '(RPATH)' in text or '(RUNPATH)' in text:
        raise ValueError('siGit ELF contains an unreviewed library search path')
    return re.findall(r'\(NEEDED\).*\[([^\]]+)\]', text)


def check_source(prepared, contract):
    source = prepared / 'source'
    if source.resolve(strict=True) != source or not source.is_dir():
        raise ValueError('siGit prepared source path must be canonical')
    source_identity(source, contract)
    if tree_digest(source) != contract['prepared_tree_sha256']:
        raise ValueError('siGit prepared source was modified')
    # No caller-owned Cargo settings or wrappers may change the pinned build.
    for parent in source.parents:
        if any((parent / '.cargo' / name).exists() for name in ['config', 'config.toml']):
            raise ValueError('Ambient Cargo configuration outside siGit source')
    return source


def checked_cargo_cache(cache, output_parent):
    scratch = cache.parent
    if (cache.name != 'cargo-home' or not scratch.name.startswith('.sigit-build-')
            or scratch.parent != output_parent.resolve(strict=True)
            or cache.resolve(strict=True) != cache):
        raise ValueError('siGit retry requires its original private Cargo cache')
    uid = os.geteuid()
    for directory in [scratch, cache]:
        metadata = directory.stat()
        if not stat.S_ISDIR(metadata.st_mode) or metadata.st_uid != uid or stat.S_IMODE(metadata.st_mode) != 0o700:
            raise ValueError('Untrusted siGit retry cache directory')
    files = {'.global-cache', '.package-cache', '.package-cache-mutate'}
    for path in cache.iterdir():
        metadata = path.lstat()
        expected = (stat.S_ISDIR(metadata.st_mode) if path.name == 'registry'
                    else path.name in files and stat.S_ISREG(metadata.st_mode) and metadata.st_nlink == 1)
        if not expected or metadata.st_uid != uid:
            raise ValueError('siGit retry cache has unexpected content')
    registry = cache / 'registry'
    if not registry.is_dir():
        raise ValueError('siGit retry Cargo registry is missing')
    for name in ['cache', 'index', 'src']:
        path = registry / name
        metadata = path.lstat()
        if not stat.S_ISDIR(metadata.st_mode) or metadata.st_uid != uid:
            raise ValueError('Untrusted siGit retry registry')
    return cache


def build(prepared, output, cargo_slot_root=REPO, *, unix_mcp=False, skill_snapshot=False,
          cargo_slot=None, reuse_cargo_home=None):
    if unix_mcp and skill_snapshot:
        raise ValueError('Select one siGit candidate build')
    if skill_snapshot:
        contract = skill_snapshot_manifest()
    else:
        contract = v6_source_manifest(unix_mcp=True) if unix_mcp else manifest()
    target = platform.machine() + '-unknown-linux-gnu'
    if (platform.system() != 'Linux' or os.geteuid() == 0 or target not in contract['targets']
            or not (os.confstr('CS_GNU_LIBC_VERSION') or '').startswith('glibc ')):
        raise ValueError('siGit build requires a non-root native GNU Linux host')
    if os.path.lexists(output):
        raise FileExistsError(output)
    if reuse_cargo_home is not None and not (unix_mcp or skill_snapshot):
        raise ValueError('Private Cargo cache reuse requires an independent v6 candidate')
    source = check_source(prepared, contract)
    if cargo_slot_root.resolve(strict=True) != cargo_slot_root or not cargo_slot_root.is_dir():
        raise ValueError('siGit Cargo slot root must be an existing canonical directory')
    import pwd
    toolbin = Path(pwd.getpwuid(os.geteuid()).pw_dir) / '.rustup/toolchains' / (contract['rust_toolchain'] + '-' + target) / 'bin'
    for tool in ['cargo', 'rustc']:
        path = (toolbin / tool).resolve(strict=True)
        for ancestor in (path, *path.parents):
            metadata = ancestor.stat()
            if metadata.st_uid not in (0, os.geteuid()) or metadata.st_mode & 0o022:
                raise ValueError('Untrusted siGit Rust toolchain ancestry')
    output.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
    # The repository slot owns both caches and process cleanup. Preserve this
    # private source tree on failure: a retained slot may still have children.
    cargo_home = checked_cargo_cache(reuse_cargo_home, output.parent) if reuse_cargo_home is not None else None
    private = Path(tempfile.mkdtemp(prefix='.sigit-build-', dir=output.parent))
    home = private / 'home'
    home.mkdir(mode=0o700)
    if cargo_home is None:
        cargo_home = private / 'cargo-home'
        cargo_home.mkdir(mode=0o700)
    env = {'PATH': '/usr/bin:/bin', 'HOME': str(home), 'CARGO_HOME': str(cargo_home),
           'RUSTC': str(toolbin / 'rustc'), 'RUSTC_WRAPPER': '', 'RUSTC_WORKSPACE_WRAPPER': '',
           'RUSTFLAGS': '--remap-path-prefix=' + str(prepared) + '=/build/shiju-sigit',
           'LC_ALL': 'C', 'GIT_CONFIG_NOSYSTEM': '1', 'GIT_CONFIG_GLOBAL': os.devnull,
           'GIT_CEILING_DIRECTORIES': str(prepared), 'MISTRALRS_METAL_PRECOMPILE': '0'}
    version = subprocess.check_output([str(toolbin / 'rustc'), '-vV'], env=env, text=True)
    if f'host: {target}\n' not in version or f"release: {contract['rust_toolchain']}\n" not in version:
        raise ValueError('siGit Rust host or release mismatch')
    stage = private / 'runtime'; stage.mkdir(mode=0o700)
    (stage / 'package').mkdir(mode=0o700)
    import shlex
    command = [str(toolbin / 'cargo'), 'build', '--locked', '-j', '1', '--release',
               '--target', target, '-p', 'sigit', '--bin', 'sigit']
    if reuse_cargo_home is not None:
        command.append('--offline')
    copier = 'import os,pathlib,shutil,sys; shutil.copyfile(pathlib.Path(os.environ["CARGO_TARGET_DIR"])/sys.argv[1]/"release/sigit",sys.argv[2])'
    commands = ('cd ' + shlex.quote(str(source)) + ' && ' + shlex.join(command) + ' && '
                + shlex.join(['/usr/bin/python3', '-c', copier, target, str(stage / 'package/sigit')]))
    runner = """
from pathlib import Path
import sys

sys.path.insert(0, sys.argv[1])
from cargo_slot import run

sys.exit(run(sys.argv[4:], root=Path(sys.argv[2]), number=int(sys.argv[3]) if sys.argv[3] else None))
"""
    subprocess.run(['/usr/bin/python3', '-I', '-c', runner, str(REPO / 'scripts'),
                    str(cargo_slot_root), '' if cargo_slot is None else str(cargo_slot),
                    'sh', '-c', commands], env=env, check=True)
    if skill_snapshot:
        check_source(prepared, contract)
    else:
        source_identity(source, contract)
    binary = stage / 'package/sigit'; binary.chmod(0o700)
    verify_elf(binary, contract['targets'][target])
    loader = bundle_libraries(binary, stage / 'libraries', target, env)
    for name in ['LICENSE', 'NOTICE']:
        shutil.copyfile(source / name, stage / name); (stage / name).chmod(0o600)
    files = {p.relative_to(stage).as_posix(): {'sha256': digest(p), 'executable': bool(p.stat().st_mode & 0o111)}
             for p in sorted(stage.rglob('*')) if p.is_file()}
    receipt = {'revision': contract['revision'], 'version': contract['version'], 'target': target,
               'prepared_tree_sha256': contract['prepared_tree_sha256'], 'files': files,
               'loader': loader, 'candidate_only': True, 'managed_launch': False}
    (stage / 'build-receipt.json').write_text(json.dumps(receipt, sort_keys=True) + '\n')
    (stage / 'build-receipt.json').chmod(0o600)
    stage.rename(output)
    shutil.rmtree(private)


if __name__ == '__main__':
    cli = argparse.ArgumentParser(description=__doc__)
    modes = cli.add_subparsers(dest='mode', required=True)
    prep = modes.add_parser('prepare'); prep.add_argument('output', type=Path); prep.add_argument('--archive', type=Path)
    check = modes.add_parser('check-source'); check.add_argument('prepared', type=Path)
    for source_mode in [prep, check]:
        candidate = source_mode.add_mutually_exclusive_group()
        candidate.add_argument('--v6', action='store_true', help='use the standalone Skill/MCP candidate source')
        candidate.add_argument('--v6-unix-mcp', action='store_true', help='use the isolated v6 Unix MCP candidate source')
        candidate.add_argument('--v6-skill-snapshot', action='store_true', help='prepare the independent v6 Skill snapshot source')
    native = modes.add_parser('build'); native.add_argument('prepared', type=Path); native.add_argument('output', type=Path)
    native.add_argument('--cargo-slot-root', type=Path, default=REPO)
    native.add_argument('--cargo-slot', type=int, choices=range(1, 21), metavar='NUMBER')
    native_candidate = native.add_mutually_exclusive_group()
    native_candidate.add_argument('--v6-unix-mcp', action='store_true', help='build the independent Unix MCP candidate')
    native_candidate.add_argument('--v6-skill-snapshot', action='store_true', help='build the independent Skill snapshot candidate')
    native.add_argument('--reuse-cargo-home', type=Path, help='retry v6 offline with its existing private Cargo cache')
    options = cli.parse_args()
    if options.mode in ('prepare', 'check-source'):
        if options.v6_skill_snapshot:
            contract = skill_snapshot_manifest()
        elif options.v6 or options.v6_unix_mcp:
            contract = v6_source_manifest(unix_mcp=options.v6_unix_mcp)
        else:
            contract = manifest()
    if options.mode == 'prepare':
        prepare(options.output.absolute(), options.archive, contract=contract)
    elif options.mode == 'check-source':
        check_source(options.prepared.absolute(), contract)
        print(contract['prepared_tree_sha256'])
    else:
        build(options.prepared.absolute(), options.output.absolute(), options.cargo_slot_root.absolute(),
              unix_mcp=options.v6_unix_mcp, skill_snapshot=options.v6_skill_snapshot, cargo_slot=options.cargo_slot,
              reuse_cargo_home=options.reuse_cargo_home.absolute() if options.reuse_cargo_home else None)
