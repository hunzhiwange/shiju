"""Operator-only staging of reviewed source outputs; never a production trust anchor."""
import copy
import hashlib
import json
from pathlib import Path
import shutil
import stat


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def stage(context, source, contract):
    target = f'{context.architecture}-unknown-linux-gnu'
    pins = contract['reviewed_files'][target]
    source = Path(source)
    if source.is_symlink() or not source.is_absolute() or source.resolve(strict=True) != source:
        raise ValueError('Preloaded source must be canonical and ordinary')
    template = copy.deepcopy(contract['reviewed_receipts'][target])
    if template['sha256'] is not None or template['files']['aionrs-acp']['sha256'] is not None:
        raise ValueError('Self-referential preloaded bridge template')
    expected = dict(contract['outputs'])
    expected.update({'libraries/' + name: False for name in contract['extra_libraries'][target]})
    if set(pins) != set(expected) - {'aionrs-acp', 'build-receipt.json'}:
        raise ValueError('Incomplete independently reviewed source file map')
    bridge = Path(context.aionrs_bin)
    bridge_sha = digest(bridge)
    template['sha256'] = bridge_sha
    template['files']['aionrs-acp']['sha256'] = bridge_sha
    content = (json.dumps(template, indent=2, sort_keys=True) + '\n').encode()
    runtime = Path(context.env['VIBEWINDOW_CONFIG_DIR']) / 'acp-runtime' / contract['revision']
    runtime.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
    runtime.mkdir(mode=0o700)
    for name, value in pins.items():
        original = source / name
        metadata = original.lstat()
        if not stat.S_ISREG(metadata.st_mode) or metadata.st_nlink != 1 or original.resolve(strict=True) != original or digest(original) != value:
            raise ValueError('Preloaded source differs from compiled review data')
        destination = runtime / name
        destination.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
        shutil.copyfile(original, destination)
        destination.chmod(0o700 if expected[name] else 0o600)
    shutil.copyfile(bridge, runtime / 'aionrs-acp')
    (runtime / 'aionrs-acp').chmod(0o700)
    (runtime / 'build-receipt.json').write_bytes(content)
    (runtime / 'build-receipt.json').chmod(0o600)
    complete = {**pins, 'aionrs-acp': bridge_sha, 'build-receipt.json': hashlib.sha256(content).hexdigest()}
    if any(digest(runtime / name) != value for name, value in complete.items()):
        raise ValueError('Preloaded runtime changed during staging')
    context._candidate['installation_mode'] = 'preloaded_reviewed_outputs_then_public_discovery_and_idempotent_install'
    context._candidate['fresh_empty_install'] = 'not_run'
    context._candidate['preloaded_source_bridge_ignored'] = True
    context._candidate['preloaded_runtime_files'] = complete
    return runtime
