#!/usr/bin/env python3
"""Exercise public managed routes with preloaded reviewed outputs, without Cargo.

This is not empty-state installation evidence. Private diagnostics are retained
under a private home directory; no supplier credentials are requested or inherited.
"""
import argparse
from functools import partial
import json
from pathlib import Path
import signal
import os
import stat
import tempfile
import time

import verify_acp_linux_backend as harness




def request_boundary(phase, path, body, method, elapsed):
    return {'phase': phase, 'method': method or ('POST' if body is not None else 'GET'),
            'path': path.split('?', 1)[0], 'elapsed_seconds': round(elapsed, 3)}


def gateway_failure(phase, path, body, method, elapsed, error):
    return {**request_boundary(phase, path, body, method, elapsed),
            'http_status': getattr(error, 'status', None), 'error_type': type(error).__name__}


def selected_timing(phase, path, body, method, elapsed):
    row = request_boundary(phase, path, body, method, elapsed)
    if (row['method'] == 'PATCH' and row['path'] == '/global/config'
            or row['method'] == 'PUT' and row['path'].endswith('/acp-model-source')
            or row['path'].startswith('/chat/stream')
            or row['path'].startswith('/desktop/acp-install/aionrs')
            or row['path'].startswith('/global/config/acp')):
        return row
    return None


def trace_boundary(event, timing):
    if timing is not None:
        print(json.dumps({'aionrs_gateway_boundary': {'event': event, **timing}}), flush=True)


def mark_preloaded_scope(report):
    """A successful loopback run cannot establish supplier authorization."""
    report['installation_scope'] = 'preloaded_discovery_and_idempotent_install_only'
    report['fresh_empty_install'] = 'not_run'
    report['supplier_authorization'] = 'not_run'
    report['full'] = {'status': 'blocked', 'passed': False,
                      'authorization_gaps': ['supplier_authorization_not_run'],
                      'installation_gaps': ['fresh_empty_install_not_run']}
    report['passed'] = False
    # Keep offline status and exit code exactly as measured by the harness.


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for role in ('gateway', 'acp', 'aionrs'):
        parser.add_argument('--' + role + '-bin', type=Path, required=True)
    parser.add_argument('--reviewed-runtime', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--explicit-reviewed-entry', action='store_true',
                        help='Diagnose runtime through public configuration when default discovery fails')
    parser.add_argument('--configuration-only-diagnostic', action='store_true',
                        help='Stop after verified public configuration; never claim model or tool acceptance')
    parser.add_argument('--tools-only-diagnostic', action='store_true',
                        help='Run tool diagnostics separately; model lifecycle phases remain unverified')
    parser.add_argument('--catalog-expiry-diagnostic', action='store_true',
                        help='Tools-only opt-in: wait beyond the grant TTL without diagnostic requests')
    parser.add_argument('--text-replay-diagnostic', action='store_true',
                        help='Explicitly request public full text replay while diagnosing older binaries')
    parser.add_argument('--diagnostics-root', type=Path,
                        help='Explicit private root for component diagnosis; reported separately')
    parser.add_argument('--gateway-ready-timeout', type=float, default=30,
                        help='Bound only gateway health readiness; protocol/model cancellation deadlines stay independent')
    parser.add_argument('--cancellation-startup-timeout', type=float, default=120,
                        help='Bound only the wait for the cancellation fixture upstream; stop remains 15 seconds')
    parser.add_argument('--tools-startup-timeout', type=float,
                        help='Opt-in first matching POST startup budget; tools after it remain bounded to 240 seconds')
    parser.add_argument('--timeout', type=int, default=240)
    args = parser.parse_args()
    if not 0 < args.gateway_ready_timeout <= 600:
        parser.error('--gateway-ready-timeout must be finite and between 0 and 600 seconds')
    if not 0 < args.cancellation_startup_timeout <= 600:
        parser.error('--cancellation-startup-timeout must be finite and between 0 and 600 seconds')
    if args.tools_startup_timeout is not None and not 0 < args.tools_startup_timeout <= 600:
        parser.error('--tools-startup-timeout must be finite and between 0 and 600 seconds')
    if not 0 < args.timeout <= 7200:
        parser.error('--timeout must be between 1 and 7200 seconds')
    if args.catalog_expiry_diagnostic and not args.tools_only_diagnostic:
        parser.error('--catalog-expiry-diagnostic requires --tools-only-diagnostic')
    if args.configuration_only_diagnostic and (args.tools_only_diagnostic or args.text_replay_diagnostic):
        parser.error('Configuration-only probing cannot also request tools or history replay')
    private = args.diagnostics_root if args.diagnostics_root is not None else Path.home() / '.shiju-aionrs-preloaded-diagnostics'
    if not private.is_absolute():
        raise ValueError('Diagnostics root must be absolute')
    private.mkdir(mode=0o700, parents=True, exist_ok=True)
    metadata = private.lstat()
    if private.resolve(strict=True) != private or not stat.S_ISDIR(metadata.st_mode) \
            or metadata.st_uid != os.getuid() or stat.S_IMODE(metadata.st_mode) != 0o700:
        raise ValueError('Private diagnostics must be canonical, owned and mode 0700')
    retained = []
    original_directory = tempfile.TemporaryDirectory
    original_context = harness.Context
    original_gateway = harness.gateway

    class Directory(original_directory):
        def __init__(self, *values, **options):
            options.setdefault('dir', str(private))
            super().__init__(*values, **options)
            retained.append(self.name)

        def __exit__(self, *_):
            self._finalizer.detach()

    class Context(original_context):
        def __init__(self, *values, **options):
            super().__init__(*values, **options)
            self.aionrs_preloaded = args.reviewed_runtime.resolve(strict=True)
            self.aionrs_explicit_entry = args.explicit_reviewed_entry
            self.aionrs_text_replay_diagnostic = args.text_replay_diagnostic
            self.aionrs_tools_only_diagnostic = args.tools_only_diagnostic
            self.aionrs_configuration_only = args.configuration_only_diagnostic
            self.aionrs_catalog_expiry_diagnostic = args.catalog_expiry_diagnostic
            self.aionrs_tools_startup_timeout = args.tools_startup_timeout
            self.aionrs_cancellation_startup_timeout = args.cancellation_startup_timeout

        def request(self, phase, path, body=None, method=None, **options):
            started = time.monotonic()
            trace_boundary('started', selected_timing(phase, path, body, method, 0))
            try:
                result = super().request(phase, path, body, method, **options)
                timing = selected_timing(phase, path, body, method, time.monotonic() - started)
                if timing is not None:
                    self._candidate.setdefault('gateway_transport_timings', []).append(timing)
                    trace_boundary('completed', timing)
                return result
            except Exception as error:
                failure = gateway_failure(phase, path, body, method, time.monotonic() - started, error)
                self._candidate.setdefault('first_gateway_error', failure)
                if selected_timing(phase, path, body, method, 0) is not None:
                    trace_boundary('failed', failure)
                raise

    tempfile.TemporaryDirectory = Directory
    harness.Context = Context
    harness.gateway = partial(original_gateway, ready_timeout=args.gateway_ready_timeout)
    args.agent = 'aionrs'
    args.offline_only = True
    args.require_candidate_evidence = False
    args.environment_kind = 'native_host'
    for role in ('gateway', 'acp', 'aionrs'):
        setattr(args, role + '_bin', getattr(args, role + '_bin').absolute())
    previous_alarm = signal.signal(signal.SIGALRM, harness.expire)
    signal.setitimer(signal.ITIMER_REAL, args.timeout)
    try:
        report = harness.accept(args)
    finally:
        signal.setitimer(signal.ITIMER_REAL, 0)
        signal.signal(signal.SIGALRM, previous_alarm)
        tempfile.TemporaryDirectory = original_directory
        harness.Context = original_context
        harness.gateway = original_gateway
    mark_preloaded_scope(report)
    report['gateway_ready_timeout_seconds'] = args.gateway_ready_timeout
    report['cancellation_startup_timeout_seconds'] = args.cancellation_startup_timeout
    report['overall_timeout_seconds'] = args.timeout
    report['tools_startup_timeout_seconds'] = args.tools_startup_timeout
    report['tools_execution_timeout_seconds'] = 240
    report['explicit_reviewed_entry'] = args.explicit_reviewed_entry
    report['diagnostics_root_override'] = args.diagnostics_root is not None
    report['text_replay_diagnostic'] = args.text_replay_diagnostic
    report['tools_only_diagnostic'] = args.tools_only_diagnostic
    report['configuration_only_diagnostic'] = args.configuration_only_diagnostic
    report['catalog_expiry_diagnostic'] = args.catalog_expiry_diagnostic
    if args.tools_only_diagnostic:
        phases = report.get('phases', {})
        passed = (all(phases.get(name, {}).get('status') == 'passed'
                      for name in ('mounts', 'approval', 'cleanup'))
                  and report.get('gateway_cleanup') == 'passed')
        report['tools_diagnostic'] = {'passed': passed, 'scope': 'mounted_tools_only',
                                      'complete_backend_acceptance': False}
    report['private_diagnostics'] = retained
    harness.write_report(args.output, report)
    print(json.dumps({'exit_code': report['exit_code'], 'error': report.get('error'), 'diagnostics': retained}))
    return report['exit_code']


if __name__ == '__main__':
    raise SystemExit(main())
