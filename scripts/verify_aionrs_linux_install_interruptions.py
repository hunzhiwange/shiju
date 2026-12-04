#!/usr/bin/env python3
"""Observe the real install API before any compiler, in a loopback-only namespace."""
import argparse
from concurrent.futures import ThreadPoolExecutor
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
from queue import Empty, Queue
from secrets import token_hex
from threading import Event, Thread
import time
from types import SimpleNamespace
from urllib.parse import urlsplit

import verify_acp_linux_backend as harness
from acp_skill_coexistence.aionrs_linux_preloaded import stage
from verify_acp_approval import gateway, request
from verify_aionrs_linux_empty_install import (
    BINARY_NAMES, INSTALL, ROOT, binary_pins, environment, measured_runtime, private_directory,
    require, save,
)

CANCELLED = 'ACP 安装已取消'
BUILD_STEP = 'Build pinned AionRS Linux runtime'


class SourceProxy(BaseHTTPRequestHandler):
    def log_message(self, *_args):
        pass

    def do_CONNECT(self):
        if self.path != self.server.authority:
            self.send_error(403)
            return
        self.server.connected.put(time.monotonic())
        if self.server.fail:
            self.send_error(503)
            return
        # Do not tunnel, supply an archive, or acknowledge the CONNECT.
        self.connection.settimeout(25)
        try:
            if self.connection.recv(1) == b'':
                self.server.closed.set()
        except TimeoutError:
            pass


def process_identity(pid):
    try:
        fields = (Path('/proc') / str(pid) / 'stat').read_text().rsplit(')', 1)[1].split()
        return int(fields[19]), int(fields[1])
    except (FileNotFoundError, ProcessLookupError):
        return None


def installer_identity(gateway_pid):
    for entry in Path('/proc').iterdir():
        if not entry.name.isdecimal():
            continue
        pid = int(entry.name)
        identity = process_identity(pid)
        if identity is None or identity[1] != gateway_pid:
            continue
        try:
            arguments = (entry / 'cmdline').read_bytes().split(b'\0')
        except (FileNotFoundError, ProcessLookupError):
            continue
        if arguments[:2] == [b'/usr/bin/python3', b'-I'] and b'install_linux.py' in arguments[2]:
            return pid, identity[0]
    return None


def install_probe(call, active, output, gateway_pid, result, *, fail=False):
    query = '?install_id=' + token_hex(16)
    active.connected = Queue()
    active.closed = Event()
    active.fail = fail
    temp_before = set(Path('/tmp').iterdir())
    started = time.monotonic()
    with ThreadPoolExecutor(max_workers=1) as pool:
        pending = pool.submit(call, INSTALL + query + '&report=true', method='POST')
        try:
            while True:
                try:
                    result['first_source_connect_seconds'] = round(active.connected.get(timeout=0.1) - started, 3)
                    break
                except Empty:
                    # A 503 can finish the real POST just after CONNECT is queued.
                    if pending.done() and active.connected.empty():
                        result['post_report'] = pending.result()
                        raise ValueError('Real POST ended before first pinned source CONNECT')
                    require(time.monotonic() - started < 12, 'No first pinned source CONNECT observed')
            if not fail:
                result['live_installer'] = installer_identity(gateway_pid)
                progress = call(INSTALL + '/progress' + query)
                result['matching_progress'] = progress
                require(isinstance(progress, dict) and bool(progress['stage']) and result['live_installer'],
                        'Matching progress and live compiler-free installer required')
                other = '?install_id=' + token_hex(16)
                result['foreign_progress'] = call(INSTALL + '/progress' + other)
                result['foreign_delete'] = call(INSTALL + other, method='DELETE')
                require(result['foreign_progress'] is None and result['foreign_delete'] is False,
                        'Foreign install ID reached the active operation')
                result['matching_delete'] = call(INSTALL + query, method='DELETE')
                require(result['matching_delete'] is True, 'Matching DELETE did not signal cancellation')
            reply = pending.result(timeout=20)
            result['post_report'] = reply
            require(reply['success'] is False and BUILD_STEP in reply['steps'], 'Source build did not fail closed')
            if fail:
                require(reply['message'] != CANCELLED
                        and any('503' in step for step in reply['steps']),
                        'Expected the injected transport failure in the real installer report')
            else:
                require(reply['message'] == CANCELLED, 'Source POST did not report the official cancellation')
                result['proxy_disconnected'] = active.closed.wait(5)
                pid, start = result['live_installer']
                deadline = time.monotonic() + 5
                while (current := process_identity(pid)) is not None and current[0] == start:
                    if time.monotonic() >= deadline:
                        break
                    time.sleep(0.05)
                result['installer_identity_gone'] = current is None or current[0] != start
                require(result['proxy_disconnected'] and result['installer_identity_gone'],
                        'Installer process or connection survived cancellation')
        finally:
            if not pending.done():
                call(INSTALL + query, method='DELETE')
    result['elapsed_seconds'] = round(time.monotonic() - started, 3)
    result['progress_after_completion'] = call(INSTALL + '/progress' + query)
    result['delete_after_completion'] = call(INSTALL + query, method='DELETE')
    result['published_after_completion'] = output.exists()
    result['public_installed_after_completion'] = call('/global/config/acp/installed')['aionrs']
    result['staging_entries_after_completion'] = sorted(path.name for path in output.parent.iterdir())
    result['new_private_tmp_entries'] = sorted(path.name for path in set(Path('/tmp').iterdir()) - temp_before)
    require(result['progress_after_completion'] is None and result['delete_after_completion'] is False
            and not result['published_after_completion'] and result['public_installed_after_completion'] is False
            and not result['staging_entries_after_completion'], 'Interrupted operation retained release state or a lock')
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('state-root', 'private-tmp', 'bin-dir', 'binary-manifest', 'reviewed-runtime'):
        parser.add_argument('--' + name, type=Path, required=True)
    parser.add_argument('--source-revision', required=True)
    args = parser.parse_args()
    interfaces = {row.split(':', 1)[0].strip()
                  for row in Path('/proc/net/dev').read_text().splitlines()[2:]}
    require(os.getuid() != 0 and interfaces == {'lo'},
            'Run in a private unprivileged loopback-only network namespace')
    private_directory(args.private_tmp)
    require(Path('/tmp').samefile(args.private_tmp), 'Run with the fixture-owned private /tmp bind')
    root = args.state_root
    private_directory(root, create=True)
    os.umask(0o002)
    env = environment(root)
    workspace = root / 'workspace'
    private_directory(workspace, create=True)
    architecture, _ = harness.host_architecture()
    contract = json.loads((ROOT / 'patches/acp-model-source/aionrs/linux.json').read_text())
    graph = json.loads((ROOT / 'patches/acp-model-source/aionrs/linux-rustcodegraph.json').read_text())
    authority = urlsplit(graph['source_url']).hostname + ':443'
    pins = binary_pins(args.binary_manifest)
    identities = {}
    for role, name in BINARY_NAMES.items():
        _, identity = harness.verify_binary(args.bin_dir / name, role, architecture, workspace, env)
        require(identity['sha256'] == pins[name], 'Formal binary differs from fixed manifest')
        identities[role] = identity
    bridge = args.bin_dir / 'aionrs-acp'
    runtime = Path(env['VIBEWINDOW_CONFIG_DIR']) / 'acp-runtime' / contract['revision']
    report = {'source_revision': args.source_revision, 'binaries': identities, 'architecture': architecture,
              'scope': 'source download boundary, matching install ID and same-root retry admission',
              'original_root_identity': [root.stat().st_dev, root.stat().st_ino],
              'no_source_archive_served': True, 'cold_source_retry_to_publication': 'not_run'}
    path = root / 'report.json'
    try:
        with ThreadingHTTPServer(('127.0.0.1', 0), SourceProxy) as proxy:
            proxy.authority = authority
            thread = Thread(target=proxy.serve_forever, daemon=True)
            thread.start()
            env['HTTPS_PROXY'] = f'http://127.0.0.1:{proxy.server_port}'
            try:
                owner = []
                with gateway(str(args.bin_dir / 'shiju'), root, env, cwd=workspace, reuse_database=True,
                             verify_cleanup=True, on_started=owner.append) as url:
                    def call(route, **options):
                        return json.loads(request(url, route, timeout=30, **options))
                    require(call(INSTALL)['supported'] and
                            call('/global/config/acp/installed')['aionrs'] is False and not runtime.exists(),
                            'The root was not empty and installable')
                    report['initial_installed'] = False
                    for name in ('cancel', 'failure', 'same_root_retry_admitted'):
                        report[name] = {}
                        install_probe(call, proxy, runtime, owner[0], report[name], fail=name == 'failure')
                        save(path, report)
                    require([root.stat().st_dev, root.stat().st_ino] == report['original_root_identity'],
                            'Retry replaced the private root')
                    # This separate observation uses the already reviewed candidate, so it
                    # proves usable same-root recovery without claiming a successful cold rebuild.
                    context = SimpleNamespace(architecture=architecture, aionrs_bin=bridge, env=env, _candidate={})
                    stage(context, args.reviewed_runtime, contract)
                    scopes = []
                    for _ in range(2):
                        reply = call(INSTALL + '?report=true&install_id=' + token_hex(16), method='POST')
                        require(reply['success'] and BUILD_STEP not in reply['steps'],
                                'Same-root reviewed runtime was not accepted without a build')
                        scopes.append(reply)
                    spec = call('/global/config/acp/defaults')['aionrs']
                    require(Path(spec['command']) == runtime / 'aionrs-acp' and spec.get('args', []) == []
                            and call('/global/config/acp/installed')['aionrs'] is True,
                            'Same-root candidate not discovered through the public API')
                    report['same_root_reviewed_recovery'] = {'scope': 'reviewed preplacement; idempotent POST and discovery',
                        'files': measured_runtime(runtime, contract, architecture, bridge), 'post_reports': scopes}
                    report['gateway_pid'] = owner[0]
                report['gateway_cleanup'] = 'passed'
            finally:
                proxy.shutdown()
                thread.join(timeout=3)
    except (Exception, KeyboardInterrupt) as error:
        report['error'] = {'type': type(error).__name__, 'message': str(error)[:1000]}
        return 1
    finally:
        save(path, report)
    print(path)
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
