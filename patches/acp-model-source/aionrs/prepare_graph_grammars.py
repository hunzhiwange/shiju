"""Prepare graph grammars from fixed gitlinks and reviewed build tools; no npm."""
import gzip
import hashlib
import os
from pathlib import Path
import shutil
import subprocess
import tarfile
from urllib.request import urlopen

LIMIT = 256 * 1024 * 1024


def digest(path):
    value = hashlib.sha256()
    with path.open('rb') as stream:
        for block in iter(lambda: stream.read(65536), b''):
            value.update(block)
    return value.hexdigest()


def download(record, destination):
    with urlopen(record['url'], timeout=60) as source, destination.open('xb') as output:
        remaining = 64 * 1024 * 1024
        while block := source.read(min(65536, remaining + 1)):
            remaining -= len(block)
            if remaining < 0:
                raise ValueError('Oversized grammar build input')
            output.write(block)
    if digest(destination) != record['sha256']:
        raise ValueError('Grammar build input checksum mismatch')


def extract_source(archive, destination):
    with tarfile.open(archive) as package:
        members = package.getmembers()
        roots = {Path(member.name).parts[0] for member in members if Path(member.name).parts}
        if len(roots) != 1 or sum(member.size for member in members) > LIMIT or any(
            not member.name or Path(member.name).is_absolute() or '..' in Path(member.name).parts
            or not (member.isfile() or member.isdir()) for member in members
        ):
            raise ValueError('Unsafe grammar source archive')
        if destination.is_symlink() or (destination.exists() and any(destination.iterdir())):
            raise ValueError('Grammar source directory is not fresh')
        destination.mkdir(mode=0o700, parents=True, exist_ok=True)
        for member in members:
            relative = Path(*Path(member.name).parts[1:])
            target = destination / relative
            if member.isdir():
                target.mkdir(mode=0o700, parents=True, exist_ok=True)
            else:
                target.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
                with package.extractfile(member) as source, target.open('xb') as output:
                    shutil.copyfileobj(source, output)
                target.chmod(0o600)


def stage_tool(archive, record, destination, compressed):
    if compressed:
        with gzip.open(archive, 'rb') as source:
            content = source.read(LIMIT + 1)
    else:
        with tarfile.open(archive) as package:
            matches = [member for member in package if member.name == record['entry']]
            if len(matches) != 1 or not matches[0].isfile() or matches[0].size > LIMIT:
                raise ValueError('Invalid reviewed Node entry')
            content = package.extractfile(matches[0]).read(LIMIT + 1)
    if len(content) > LIMIT or hashlib.sha256(content).hexdigest() != record['executable_sha256']:
        raise ValueError('Grammar build executable checksum mismatch')
    with destination.open('xb') as output:
        output.write(content)
    destination.chmod(0o700)


def verify_tool(path, target):
    header = path.read_bytes()[:20]
    if target == 'darwin-arm64':
        valid = header[:4] == b'\xcf\xfa\xed\xfe' and int.from_bytes(header[4:8], 'little') == 0x0100000c
    else:
        machine = {'aarch64-unknown-linux-gnu': 183, 'x86_64-unknown-linux-gnu': 62}[target]
        valid = (header[:7] == b'\x7fELF\x02\x01\x01' and int.from_bytes(header[16:18], 'little') in (2, 3)
                 and int.from_bytes(header[18:20], 'little') == machine)
    if not valid:
        raise ValueError('Grammar build executable target mismatch')


def prepare(source, private, target, contract):
    private.mkdir(mode=0o700, exist_ok=False)
    if os.path.lexists(source / '.grammar-build'):
        raise ValueError('Refusing an inherited grammar build cache')
    for name, record in contract['submodules'].items():
        if name not in ('terraform', 'solidity', 'erlang', 'vbnet', 'cobol', 'cfml', 'arkts'):
            raise ValueError('Unexpected graph grammar source')
        archive = private / (name + '.tar.gz')
        download(record, archive)
        extract_source(archive, source / 'vendor' / ('tree-sitter-' + name))
    tools = contract['grammar_tools']['targets'][target]
    binary = private / 'bin'
    binary.mkdir(mode=0o700)
    for name in ('node', 'generator'):
        archive = private / (name + '.gz')
        download(tools[name], archive)
        executable = binary / ('node' if name == 'node' else 'tree-sitter')
        stage_tool(archive, tools[name], executable, name == 'generator')
        verify_tool(executable, target)
    script = source / 'scripts/prepare-grammars.mjs'
    content = script.read_text()
    original = "run('npx', ['--yes', `--package=tree-sitter-cli@${generatorVersion}`, 'tree-sitter', 'generate'], dest);"
    if content.count(original) != 1:
        raise ValueError('Graph grammar preparation script changed')
    script.write_text(content.replace(original, "run(process.env.SHIJU_REVIEWED_TREE_SITTER, ['generate'], dest);"))
    home = private / 'home'
    home.mkdir(mode=0o700)
    env = {'PATH': str(binary) + ':/usr/bin:/bin', 'HOME': str(home), 'LC_ALL': 'C', 'TZ': 'UTC',
           'GIT_CONFIG_NOSYSTEM': '1', 'GIT_CONFIG_SYSTEM': '/dev/null', 'GIT_CONFIG_GLOBAL': '/dev/null',
           'GIT_TERMINAL_PROMPT': '0', 'SHIJU_REVIEWED_TREE_SITTER': str(binary / 'tree-sitter')}
    subprocess.run([str(binary / 'node'), str(script)], cwd=source, env=env,
                   stdin=subprocess.DEVNULL, check=True)
