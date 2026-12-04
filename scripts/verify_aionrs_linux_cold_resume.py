#!/usr/bin/env python3
"""Run the frozen AionRS install fixture across a source failure and cold retry."""
import argparse
from contextlib import contextmanager
import hashlib
from http.server import ThreadingHTTPServer
import json
import os
from pathlib import Path
from queue import Queue
import shutil
import sys
from threading import Thread
from urllib.parse import urlsplit

SOURCE_REVISION = '931f85e1b34be302242c87b7064b14f00ea0c04d'
INPUTS = {
    'scripts/verify_aionrs_linux_empty_install.py': 'ca194fa27fb8f792960607c260cb679bae8aeb8eae3831281192814c5e214b67',
    'scripts/verify_aionrs_linux_install_interruptions.py': 'c195515bdbe31cff11d161e77e0881af1f24279e1fb18049bc6b3dbdb3cce2ac',
    'scripts/verify_acp_approval.py': 'fdd256158f1f6ebb1b5ed4c0b3d5dc9e20e870973afb19bc8fa934ec4746e49e',
    'scripts/verify_acp_integration.py': 'efb235cfa49b7fa938bc97d0988600a08f008d993c0b0f939d43d1b6d7536df7',
    'scripts/verify_acp_linux_backend.py': 'a32a6dbe2c69de90fb01ba8a722b0d4d13e94864f771793e731801a7c9912f20',
    'scripts/cargo_slot.py': '5dc3c1cf720d2414a086c0d2b06ec152d3381c94da14bc1cc9bbd0cd3801f92f',
    'patches/acp-model-source/aionrs/linux.json': 'ac8bc80e9de86b086e8f83005a4c184ad1d5d32820394e4a0d221404a7f210eb',
    'patches/acp-model-source/aionrs/linux-rustcodegraph.json': 'b83059bfa18a44690e90edcf27b916272ec4b03da7df05c4f4d3101b807dd36f',
}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def canonical_directory(path):
    require(path.is_absolute() and path.resolve(strict=True) == path and path.is_dir(),
            'Expected a canonical absolute directory')
    return path


def identity(path):
    stat = path.stat()
    return [stat.st_dev, stat.st_ino]


def read_report(path):
    raw = path.read_bytes()
    return json.loads(raw), raw, hashlib.sha256(raw).hexdigest()


@contextmanager
def failure_proxy(handler, authority):
    with ThreadingHTTPServer(('127.0.0.1', 0), handler) as server:
        server.authority = authority
        server.fail = True
        server.connected = Queue()
        thread = Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            yield server
        finally:
            server.shutdown()
            thread.join(timeout=3)


def launch(cold, args, observed_sessions, state_id, *, proxy=None, resume=False):
    from verify_acp_integration import owned_session_pids

    def prepare_environment(root):
        env = original_environment(root)
        current = {'state': identity(root), 'config': identity(root / 'config')}
        if resume:
            require(current == state_id, 'Cold retry changed the original state or configuration inode')
        else:
            state_id.update(current)
            env['HTTPS_PROXY'] = f'http://127.0.0.1:{proxy.server_port}'
        return env

    def launch_observed(*positional, **options):
        return original_gateway(*positional, **options, on_started=observed_sessions.append)

    original_environment, original_gateway = cold.environment, cold.gateway
    original_arguments = sys.argv
    try:
        cold.environment = prepare_environment
        cold.gateway = launch_observed
        sys.argv = ['verify_aionrs_linux_empty_install.py', *args] + (['--resume'] if resume else [])
        return cold.main()
    finally:
        cold.environment, cold.gateway = original_environment, original_gateway
        sys.argv = original_arguments
        if any(owned_session_pids(pid) for pid in observed_sessions):
            raise cold.cargo_slot.SlotCleanupError('Gateway or owned installation process remains')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('source-root', 'artifacts', 'cargo-slot-root', 'state-root'):
        parser.add_argument('--' + name, required=True, type=Path)
    args = parser.parse_args()
    require(sys.platform.startswith('linux') and os.getuid() != 0, 'Use the target as its regular user')
    source, artifacts, slot_root = map(canonical_directory, (args.source_root, args.artifacts, args.cargo_slot_root))
    state = args.state_root
    canonical_directory(state.parent)
    require(not os.path.lexists(state), 'Choose a fresh state path for the two-attempt experiment')
    require((slot_root / 'target/rust-slot-1').is_dir(), 'Use the existing physical slot root')
    require(not os.path.lexists(slot_root / 'target/rust-slot-locks/slot-1.lock'),
            'Physical slot 1 is still locked')
    for name, expected in INPUTS.items():
        path = source / name
        require(path.resolve(strict=True) == path and hashlib.sha256(path.read_bytes()).hexdigest() == expected,
                'Frozen validation input differs: ' + name)
    sys.path.insert(0, str(source / 'scripts'))
    import verify_aionrs_linux_empty_install as cold
    from verify_aionrs_linux_install_interruptions import SourceProxy
    cold.private_directory(state.parent)

    # The gateway-owned stage now shares these parents with both Cargo invocations.
    for parent in (state.parent, *state.parent.parents):
        require(not any(os.path.lexists(parent / '.cargo' / name) for name in ('config', 'config.toml')),
                'Existing ancestor Cargo configuration would invalidate the cold build')
    contract = json.loads((source / 'patches/acp-model-source/aionrs/linux.json').read_text())
    graph = json.loads((source / 'patches/acp-model-source/aionrs/linux-rustcodegraph.json').read_text())
    authority = urlsplit(graph['source_url']).hostname + ':443'
    manifest = artifacts / 'binaries.sha256'
    cold.binary_pins(manifest)
    original_argv = [
        '--gateway-bin', str(artifacts / 'bin/shiju'), '--acp-bin', str(artifacts / 'bin/acp'),
        '--aionrs-bin', str(artifacts / 'bin/aionrs-acp'), '--binary-manifest', str(manifest),
        '--source-revision', SOURCE_REVISION, '--cargo-slot-root', str(slot_root), '--state-root', str(state),
    ]
    proof_path = state.with_name(state.name + '.cold-resume.json')
    require(not os.path.lexists(proof_path), 'The previous proof path is occupied')
    proof = {'source_revision': SOURCE_REVISION, 'input_digests': INPUTS,
             'state': str(state), 'slot_root': str(slot_root),
             'free_bytes_before': {'state_parent': shutil.disk_usage(state.parent).free,
                                   'slot_root': shutil.disk_usage(slot_root).free},
             'passed': False}
    cold.save(proof_path, proof)
    report_path = state / 'empty-install-report.json'
    state_id = {}
    failure_sessions, resume_sessions = [], []
    os.umask(0o002)
    env_keys = ('CARGO_TARGET_DIR', 'CARGO_BUILD_BUILD_DIR', 'SHIJU_CARGO_SLOT_TOKEN', 'SHIJU_CARGO_SLOT_ACTIVE')
    require(not any(os.environ.get(key) for key in env_keys), 'Start without an inherited slot environment')
    try:
        with cold.cargo_slot.slot(slot_root, number=1) as env:
            require(Path(env['CARGO_TARGET_DIR']) == slot_root / 'target/rust-slot-1',
                    'Refusing to use a different physical slot')
            os.environ.update({key: env[key] for key in env_keys})
            try:
                with failure_proxy(SourceProxy, authority) as proxy:
                    failure = launch(cold, original_argv, failure_sessions, state_id, proxy=proxy)
                    connects = proxy.connected.qsize()
                first, first_raw, first_sha = read_report(report_path)
                proof['first_attempt'] = {'exit_code': failure, 'connects': connects,
                                          'original_report_sha256': first_sha,
                                          'gateway_pids': failure_sessions,
                                          'remaining_processes_after_exit': [] if failure_sessions else None}
                cold.save(proof_path, proof)
                post = first['attempts'][0].get('post_report', {})
                require(failure == 1 and len(failure_sessions) == 1 and connects == 1
                        and first['initial_empty_http_observation'] is True
                        and post.get('success') is False
                        and any('Tunnel connection failed: 503' in step for step in post.get('steps', ())),
                        'First attempt did not prove the actual pinned-source transport failure')
                runtime_parent = state / 'config' / 'acp-runtime'
                require(runtime_parent.is_dir() and not any(runtime_parent.iterdir()),
                        'Failed first attempt left a stage or published runtime')
                original = state / 'cold-original-failure.json'
                with os.fdopen(os.open(original, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600), 'wb') as file:
                    file.write(first_raw)

                resumed = launch(cold, original_argv, resume_sessions, state_id, resume=True)
                final, _, final_sha = read_report(report_path)
                require(state_id == {'state': identity(state), 'config': identity(state / 'config')},
                        'Cold publication replaced the original state or configuration inode')
                require(final['attempts'][0]['post_report'] == post and final['identity'] == first['identity'],
                        'Retry changed the first response or the frozen binaries and toolchain')
                attempt = final['current_attempt']
                proof['resume'] = {'exit_code': resumed, 'report_sha256': final_sha, 'identity': state_id,
                                   'gateway_pids': resume_sessions,
                                   'remaining_processes_after_exit': [] if resume_sessions else None}
                expected = contract['reviewed_files'][final['identity']['architecture'] + '-unknown-linux-gnu']
                require(resumed == 0 and len(resume_sessions) == 1 and final['passed']
                        and final['gateway_cleanup'] == 'passed'
                        and attempt['before_install'] == {'public_installed': False, 'runtime_exists': False}
                        and attempt['active_progress_observed'] and attempt['foreign_install_id_rejected']
                        and len(attempt['idempotent_repeats']) == 2
                        and {name: attempt['files'][name] for name in expected} == expected,
                        'Resume did not produce verified cold publication and idempotence')
                require(sorted(path.name for path in runtime_parent.iterdir()) == [contract['revision']],
                        'Cold publication left a staging tree')
                proof['passed'] = True
            finally:
                for key in env_keys:
                    os.environ.pop(key)
    finally:
        proof['free_bytes_after'] = {'state_parent': shutil.disk_usage(state.parent).free,
                                     'slot_root': shutil.disk_usage(slot_root).free}
        cold.save(proof_path, proof)
    print(proof_path)


if __name__ == '__main__':
    main()
