#!/usr/bin/env python3
"""Public HTTP source installation, with retained state and a physical Cargo slot.

This deliberately runs the real source recipe. Run only in its assigned heavy
window. It never preloads a runtime, edits a recipe or copies a compiled cache.
"""
import argparse
import fcntl
from copy import deepcopy
import json
import os
from pathlib import Path
import pwd
from queue import Queue, Empty
import secrets
import stat
from threading import Thread
import time

import cargo_slot
import verify_acp_linux_backend as harness
from verify_acp_approval import gateway, request

ROOT = Path(__file__).resolve().parents[1]
INSTALL = '/desktop/acp-install/aionrs'
BINARY_NAMES = {'gateway': 'shiju', 'acp': 'acp', 'aionrs': 'aionrs-acp'}
CLIENT_SECONDS = {'aarch64': 960, 'x86_64': 2800}
SERVER_SECONDS = {'aarch64': 910, 'x86_64': 2700}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def save(path, value):
    temporary = path.with_name('.' + path.name + '.' + secrets.token_hex(8))
    with os.fdopen(os.open(temporary, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600), 'w') as output:
        json.dump(value, output, indent=2)
        output.write('\n')
    temporary.replace(path)


def private_directory(path, *, create=False):
    require(path.is_absolute() and path.parent.resolve(strict=True) == path.parent,
            'Private directory parent must be canonical')
    if create:
        path.mkdir(mode=0o700)
    metadata = path.lstat()
    require(path.resolve(strict=True) == path and stat.S_ISDIR(metadata.st_mode)
            and metadata.st_uid == os.getuid() and stat.S_IMODE(metadata.st_mode) == 0o700,
            'Private directory must be ordinary, owned and mode 0700')


def environment(root):
    env = {'PATH': '/usr/local/bin:/usr/bin:/bin', 'LANG': 'C.UTF-8'}
    for variable, name in [('HOME', 'home'), ('VIBEWINDOW_CONFIG_DIR', 'config'),
                           ('TMPDIR', 'tmp'), ('XDG_CONFIG_HOME', 'xdg-config'),
                           ('XDG_DATA_HOME', 'xdg-data'), ('XDG_CACHE_HOME', 'xdg-cache'),
                           ('XDG_STATE_HOME', 'xdg-state'), ('XDG_RUNTIME_DIR', 'xdg-runtime')]:
        directory = root / name
        private_directory(directory, create=not os.path.lexists(directory))
        env[variable] = str(directory)
    return env


def binary_pins(path):
    entries = {}
    for line in path.read_text().splitlines():
        digest, name = line.split()
        name = name.removeprefix('*')
        require(len(digest) == 64 and all(c in '0123456789abcdef' for c in digest)
                and name in BINARY_NAMES.values() and name not in entries,
                'Unexpected or duplicate binary digest entry')
        entries[name] = digest
    require(set(entries) == set(BINARY_NAMES.values()), 'Three formal binary pins required')
    return entries


def trusted_toolchain(contract, target):
    compiler = contract['reviewed_receipts'][target]['compiler']
    root = Path(pwd.getpwuid(os.getuid()).pw_dir) / '.rustup/toolchains' / (contract['toolchain'] + '-' + target)
    result = {}
    for name in ('cargo', 'rustc'):
        path = root / 'bin' / name
        require(path.resolve(strict=True) == path, 'Toolchain must be canonical')
        for ancestor in (path, *path.parents):
            metadata = ancestor.stat()
            require(metadata.st_uid in (0, os.getuid()) and not metadata.st_mode & 0o022,
                    'Toolchain has an untrusted owner or writable ancestor')
        require(path.is_file() and os.access(path, os.X_OK)
                and harness.sha256(path) == compiler[name + '_sha256'],
                'Toolchain bytes differ from the reviewed native build')
        result[name] = compiler[name + '_sha256']
    return result


def install_once(call, identifier, *, timeout, remember, poll_seconds=1):
    """Observe one bounded POST without replacing its result with progress."""
    replies = Queue()
    query = '?install_id=' + identifier
    def post():
        try:
            replies.put((True, call(INSTALL + query + '&report=true', method='POST', timeout=timeout)))
        except Exception as error:
            replies.put((False, error))
    Thread(target=post, daemon=True).start()
    deadline = time.monotonic() + timeout
    scoped = False
    observed = False
    try:
        while True:
            try:
                success, result = replies.get(timeout=poll_seconds)
            except Empty:
                require(time.monotonic() < deadline, 'Installation HTTP observation deadline exceeded')
                progress = call(INSTALL + '/progress' + query, timeout=30)
                remember(progress)
                if progress is not None:
                    require(isinstance(progress, dict) and isinstance(progress.get('stage'), str),
                            'Invalid public installation progress')
                    observed = observed or bool(progress['stage'].strip())
                    if not scoped:
                        foreign = '?install_id=' + identifier + '-foreign'
                        require(call(INSTALL + '/progress' + foreign, timeout=30) is None,
                                'Other install ID can read current progress')
                        require(call(INSTALL + foreign, method='DELETE', timeout=30) is False,
                                'Other install ID cancelled current installation')
                        scoped = True
                continue
            if not success:
                raise result
            require(isinstance(result, dict) and isinstance(result.get('success'), bool),
                    'Installation POST did not return its report')
            return result, observed, scoped
    except BaseException:
        try:
            call(INSTALL + query, method='DELETE', timeout=30)
        except Exception:
            pass
        raise


def measured_runtime(runtime, contract, architecture, bridge):
    """Match actual published files to the compiled review template plus sibling."""
    target = architecture + '-unknown-linux-gnu'
    expected = dict(contract['reviewed_files'][target])
    template = deepcopy(contract['reviewed_receipts'][target])
    require(template['sha256'] is None and template['files']['aionrs-acp']['sha256'] is None,
            'Receipt template is self-referential')
    template['sha256'] = template['files']['aionrs-acp']['sha256'] = harness.sha256(bridge)
    from hashlib import sha256
    expected['aionrs-acp'] = template['sha256']
    expected['build-receipt.json'] = sha256((json.dumps(template, indent=2, sort_keys=True) + '\n').encode()).hexdigest()
    private_directory(runtime)
    modes = dict(contract['outputs'])
    modes.update({'libraries/' + name: False for name in contract['extra_libraries'][target]})
    actual = {}
    for path in runtime.rglob('*'):
        metadata = path.lstat()
        require(not path.is_symlink() and metadata.st_uid == os.getuid(), 'Unsafe published runtime path')
        if stat.S_ISREG(metadata.st_mode):
            require(metadata.st_nlink == 1, 'Published file is hard linked')
            name = str(path.relative_to(runtime))
            require(name in modes and stat.S_IMODE(metadata.st_mode) == (0o700 if modes[name] else 0o600),
                    'Published file permissions differ from the private runtime contract')
            actual[name] = harness.sha256(path)
        else:
            require(stat.S_ISDIR(metadata.st_mode), 'Unexpected published runtime object')
    require(actual == expected, 'Published runtime differs from the reviewed six-file graph')
    for name in ('aionrs', 'aionrs-acp', 'rustcodegraph'):
        harness.verify_elf(runtime / name, architecture)
    return actual


def exercise(call, runtime, contract, architecture, bridge, report, checkpoint):
    def remember(value):
        snapshots = report['current_attempt']['progress']
        if not snapshots or snapshots[-1] != value:
            snapshots.append(value)
            checkpoint()
    installed_value = call('/global/config/acp/installed', timeout=180).get('aionrs')
    installed = installed_value is True
    cold = not os.path.lexists(runtime)
    report['current_attempt']['before_install'] = {'public_installed': installed_value,
        'runtime_exists': not cold}
    checkpoint()
    if not report.get('initial_disk_empty_http_observation'):
        require(report['initial_runtime_absent'] and cold,
                'First observation must have no managed runtime payload')
        report['initial_empty_http_observation'] = not installed
        report['initial_discovered_spec'] = call('/global/config/acp/defaults', timeout=180)['aionrs']
        checkpoint()
        require(not installed or report.get('bridge_installed_diagnostic', False),
                'First observation must have installed=false; raw state retained')
        report['initial_disk_empty_http_observation'] = True
    checkpoint()
    initial, observed, scoped = install_once(call, secrets.token_hex(16),
        timeout=CLIENT_SECONDS[architecture], remember=remember)
    report['current_attempt'].update(post_report=initial, active_progress_observed=observed,
                                     foreign_install_id_rejected=scoped)
    checkpoint()
    require(initial['success'], 'Public source installation failed; retained state may be resumed')
    if cold:
        require(observed and scoped, 'Cold installation lacked live, scoped public progress')
        require(any('install_linux.py' in str(step) and str(bridge) in str(step)
                    for step in initial.get('steps', [])),
                'Cold installation did not run the source recipe with the current companion')
    before = measured_runtime(runtime, contract, architecture, bridge)
    require(call('/global/config/acp/installed', timeout=180).get('aionrs') is True,
            'Public discovery did not accept reviewed publication')
    spec = call('/global/config/acp/defaults', timeout=180)['aionrs']
    require(Path(spec['command']) == runtime / 'aionrs-acp' and spec.get('args', []) == [],
            'Default discovery did not select the canonical managed entry')
    repeats = []
    for _ in range(2):
        result, _, _ = install_once(call, secrets.token_hex(16), timeout=CLIENT_SECONDS[architecture], remember=remember)
        require(not any('Build pinned AionRS Linux runtime' in str(step) or 'install_linux.py' in str(step)
                        for step in result.get('steps', [])),
                'Idempotent installation unexpectedly rebuilt the source')
        require(result['success'] and measured_runtime(runtime, contract, architecture, bridge) == before,
                'Repeated public installation changed reviewed bytes')
        repeats.append(result)
    report['current_attempt'].update(status='passed', idempotent_repeats=repeats, files=before)
    return before



def complete_scope(report):
    report['cold_installation_effects'] = 'passed'
    report['passed'] = report.get('initial_empty_http_observation') is True and not report.get('bridge_installed_diagnostic', False)
    report['exit_code'] = 0 if report['passed'] else 1


def prepare_gateway_log(root, report, attempt):
    log = root / 'gateway.log'
    if os.path.lexists(log):
        metadata = log.lstat()
        require(stat.S_ISREG(metadata.st_mode) and metadata.st_uid == os.getuid()
                and metadata.st_nlink == 1, 'Unsafe retained gateway log')
        archive = root / ('gateway-before-attempt-' + str(len(report['attempts'])) + '-' + secrets.token_hex(4) + '.log')
        log.rename(archive)
        for previous in reversed(report['attempts'][:-1]):
            if previous.get('gateway_log') == 'gateway.log':
                previous['gateway_log'] = archive.name
                break
    log.touch(mode=0o600, exist_ok=False)
    attempt['gateway_log'] = 'gateway.log'


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for role in BINARY_NAMES:
        parser.add_argument('--' + role + '-bin', type=Path, required=True)
    parser.add_argument('--binary-manifest', type=Path, required=True)
    parser.add_argument('--state-root', type=Path, required=True)
    parser.add_argument('--cargo-slot-root', type=Path, required=True)
    parser.add_argument('--source-revision', required=True)
    parser.add_argument('--resume', action='store_true')
    parser.add_argument('--bridge-installed-diagnostic', action='store_true',
                        help='Record initial installed=true with no runtime; diagnostic success never passes the full check')
    args = parser.parse_args()
    root = args.state_root.absolute()
    private_directory(root, create=not args.resume)
    lock = os.open(root / '.empty-install.lock', os.O_CREAT | os.O_RDWR | os.O_NOFOLLOW, 0o600)
    metadata = os.fstat(lock)
    require(metadata.st_uid == os.getuid() and metadata.st_nlink == 1
            and stat.S_ISREG(metadata.st_mode) and stat.S_IMODE(metadata.st_mode) == 0o600,
            'Unsafe empty-install state lock')
    fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
    report_path = root / 'empty-install-report.json'
    report = json.loads(report_path.read_text()) if args.resume else {'attempts': []}
    attempt = {'status': 'running', 'progress': []}
    report['attempts'].append(attempt)
    report['current_attempt'] = attempt
    report.update(installation_scope='fresh_empty_source_install_and_two_idempotent_repeats',
                  supplier_authorization='not_run', model_and_tools='not_run', exit_code=1,
                  bridge_installed_diagnostic=args.bridge_installed_diagnostic, passed=False)
    report['state_directory_ancestry'] = [
        {'path': str(path), 'uid': path.stat().st_uid, 'mode': oct(stat.S_IMODE(path.stat().st_mode))}
        for path in (root, *root.parents)]
    report['process_umask'] = next((line.partition(':')[2].strip()
        for line in Path('/proc/self/status').read_text().splitlines() if line.startswith('Umask:')), 'unavailable')
    checkpoint = lambda: save(report_path, report)
    checkpoint()
    try:
        architecture, _ = harness.host_architecture()
        contract = json.loads((ROOT / 'patches/acp-model-source/aionrs/linux.json').read_text())
        env = environment(root)
        workspace = root / 'workspace'
        private_directory(workspace, create=not os.path.lexists(workspace))
        pins = binary_pins(args.binary_manifest)
        binaries, evidence = {}, {}
        for role, name in BINARY_NAMES.items():
            path, record = harness.verify_binary(getattr(args, role + '_bin'), role, architecture, workspace, env)
            require(record['sha256'] == pins[name], 'Formal binary differs from fixed manifest')
            binaries[role], evidence[role] = path, record
        require(len({p.parent for p in binaries.values()}) == 1, 'Formal companion binaries must be siblings')
        identity = {'binaries': evidence, 'source_revision': args.source_revision,
                    'architecture': architecture, 'toolchain': trusted_toolchain(contract, architecture + '-unknown-linux-gnu')}
        if args.resume:
            require(report['identity'] == identity and report['initial_runtime_absent'],
                    'Retry must retain its original scope and formal artifacts')
        else:
            require(not os.path.lexists(Path(env['VIBEWINDOW_CONFIG_DIR']) / 'acp-runtime'),
                    'Fresh state already contains managed runtime data')
            report.update(identity=identity, initial_runtime_absent=True)
        report['timeouts'] = {'server_seconds': SERVER_SECONDS[architecture], 'client_seconds': CLIENT_SECONDS[architecture]}
        bin_dir = root / 'bin'
        private_directory(bin_dir, create=not os.path.lexists(bin_dir))
        for role, name in BINARY_NAMES.items():
            link = bin_dir / name
            if not os.path.lexists(link):
                link.symlink_to(binaries[role])
            require(link.is_symlink() and link.resolve(strict=True) == binaries[role], 'Companion binding changed')
        env['PATH'] = str(bin_dir) + os.pathsep + env['PATH']
        prepare_gateway_log(root, report, attempt)
        checkpoint()
        with cargo_slot.slot(args.cargo_slot_root, number=1):
            with gateway(str(binaries['gateway']), root, env, cwd=workspace,
                         reuse_database=True, verify_cleanup=True) as url:
                call = lambda path, **options: json.loads(request(url, path, **options))
                require(call(INSTALL)['supported'] is True, 'Public source recipe is unavailable')
                runtime = Path(env['VIBEWINDOW_CONFIG_DIR']) / 'acp-runtime' / contract['revision']
                exercise(call, runtime, contract, architecture, binaries['aionrs'], report, checkpoint)
            report['gateway_cleanup'] = 'passed'
        complete_scope(report)
    except (Exception, KeyboardInterrupt) as error:
        report['exit_code'] = 130 if isinstance(error, KeyboardInterrupt) else 1
        attempt.update(status='failed', error_type=type(error).__name__, error=str(error)[:2000])
    finally:
        try:
            checkpoint()
        finally:
            os.close(lock)
    print(json.dumps({'exit_code': report['exit_code'], 'retained_state': str(root)}))
    return report['exit_code']


if __name__ == '__main__':
    raise SystemExit(main())
