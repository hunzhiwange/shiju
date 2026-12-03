"""Prepare the fixed DeepAgents Windows tree without npm, native execution or publication."""
import argparse
import base64
import hashlib
import importlib.util
import json
from pathlib import Path
import urllib.request
import zipfile

from prepare_codex_windows import installer_functions, verify_pe

ROOT = Path(__file__).resolve().parents[1]
MANAGED = ROOT / 'crates/libs/acp-agent-registry/src/managed_runtime'
CONTRACT = MANAGED / 'windows/deepagents.json'


def component_module():
    spec = importlib.util.spec_from_file_location('deepagents_archive_components',
                                                 MANAGED / 'windows_archive_components.py')
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def input_name(component):
    # All mappings of one npm archive have the same locked install prefix.
    source = next(iter(component['members']))
    prefix = 'json-schema/' if source.startswith('json-schema/') else 'package/'
    tail = source.removeprefix(prefix)
    destination = component['members'][source]
    package = destination[:-(len(tail) + 1)]
    return hashlib.sha256(package.encode()).hexdigest()[:16] + '.tgz'


def download(path, url, expected_size, expected_hash):
    if path.exists():
        return
    if not url.startswith('https://'):
        raise ValueError('Only fixed HTTPS inputs are accepted')
    temporary = path.with_suffix(path.suffix + '.part')
    with urllib.request.urlopen(url, timeout=60) as response, temporary.open('xb') as output:
        if not response.url.startswith('https://'):
            raise ValueError('Insecure input redirect')
        remaining = expected_size
        digest = hashlib.sha256()
        while block := response.read(min(1024 * 1024, remaining + 1)):
            remaining -= len(block)
            if remaining < 0:
                raise ValueError('Input exceeds fixed size')
            digest.update(block)
            output.write(block)
    if remaining or digest.hexdigest() != expected_hash:
        raise ValueError('Input size or checksum mismatch')
    temporary.rename(path)


def prepare(inputs, output, arch, fetch=False):
    target = json.loads(CONTRACT.read_text(encoding='utf-8'))[arch]
    if target['cli_local'] or target['session_model']:
        raise ValueError('Preparation cannot authorize model capabilities')
    helpers = installer_functions()
    digest = helpers['digest']
    patch = MANAGED / 'windows/deepagents.patch'
    if digest(patch) != target['patch_sha256']:
        raise ValueError('DeepAgents fixed patch mismatch')
    module = component_module()
    recipes = [(f'node-{arch}.zip', target['archive_url'], target['archive_size'], target['archive_sha256'])]
    recipes += [(input_name(c), c['archive_url'], c['archive_size'], c['archive_sha256'])
                for c in target['archive_components']]
    inputs.mkdir(mode=0o700, parents=True, exist_ok=True)
    for name, url, size, checksum in recipes:
        file = inputs / name
        if fetch:
            download(file, url, size, checksum)
        if file.is_symlink() or file.stat().st_size != size or digest(file) != checksum:
            raise ValueError('DeepAgents input size or checksum mismatch')
    lock = json.loads((MANAGED / 'deepagents-lock.json').read_text(encoding='utf-8'))
    if digest(MANAGED / 'deepagents-lock.json') != target['candidate']['lock_sha256']:
        raise ValueError('DeepAgents dependency lock mismatch')
    components = target['archive_components']
    if len(components) != len(lock['packages']) - 1:
        raise ValueError('DeepAgents dependency closure mismatch')
    for location, package in lock['packages'].items():
        if not location:
            continue
        name = hashlib.sha256(location.encode()).hexdigest()[:16] + '.tgz'
        file = inputs / name
        sri = 'sha512-' + base64.b64encode(hashlib.sha512(file.read_bytes()).digest()).decode()
        matching = [c for c in components if input_name(c) == name]
        if (sri != package['integrity'] or len(matching) != 1
                or matching[0]['archive_url'] != package['resolved']):
            raise ValueError('DeepAgents dependency integrity or source mismatch')
    output.mkdir(mode=0o700)
    runtime = output / 'runtime'
    runtime.mkdir(mode=0o700)
    original = target['files'] | target['original']
    supplemental = {name for c in components for name in c['members'].values()}
    helpers['extract_reviewed_windows_zip'](inputs / f'node-{arch}.zip', runtime,
                                           {k: v for k, v in original.items() if k not in supplemental})
    for component in components:
        module.extract_component(inputs / input_name(component), runtime, component, original)
    helpers['check_files'](runtime, original)
    helpers['apply_reviewed_patch'](runtime, patch, target['original'])
    helpers['check_files'](runtime, target['files'])
    actual = {p.relative_to(runtime).as_posix() for p in runtime.rglob('*') if p.is_file()}
    if actual != target['files'].keys():
        raise ValueError('DeepAgents prepared tree differs from fixed closure')
    natives = []
    for name in sorted(actual):
        if Path(name).suffix.lower() in ('.exe', '.dll', '.node'):
            verify_pe(runtime / name, arch)
            natives.append(name)
    archive = output / f'deepagents-{target["version"]}-{arch}.zip'
    with zipfile.ZipFile(archive, 'x', compression=zipfile.ZIP_DEFLATED) as bundle:
        for name in sorted(actual):
            item = zipfile.ZipInfo(name, date_time=(2026, 12, 2, 0, 0, 0))
            item.compress_type = zipfile.ZIP_DEFLATED
            item.external_attr = 0o100600 << 16
            bundle.writestr(item, (runtime / name).read_bytes())
    review = {'arch': arch, 'version': target['version'], 'entry': target['bin'],
              'script': target['script'], 'components': len(components), 'files': len(actual),
              'native_images': natives, 'archive': archive.name, 'archive_sha256': digest(archive),
              'contract_sha256': digest(CONTRACT), 'patch_sha256': digest(patch),
              'cli_local': False, 'session_model': False, 'native_execution': False,
              'cargo_or_tests': False}
    (output / 'review.json').write_text(json.dumps(review, indent=2) + '\n', encoding='utf-8')
    print(json.dumps(review))


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--inputs', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--arch', choices=('x86_64', 'aarch64'), required=True)
    parser.add_argument('--download', action='store_true')
    args = parser.parse_args()
    prepare(args.inputs.resolve(), args.output.absolute(), args.arch, args.download)
