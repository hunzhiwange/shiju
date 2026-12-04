"""Exercise the installed managed AionRS Chat binding through the real gateway.

Only the provider is a loopback fixture. Installation, discovery, authorization,
model selection, the ACP bridge and the sandboxed native engine stay real.
"""
from concurrent.futures import ThreadPoolExecutor
import json
import re
from pathlib import Path
import secrets
import time
from threading import Event
from urllib.parse import urlencode

from verify_acp_approval import GatewayError
from verify_acp_integration import require
from verify_acp_linux_backend import PHASES, sha256, verify_elf
from verify_acp_model_source import ROOT
from verify_acp_skill_coexistence import model_server
from . import aionrs

AGENT = 'aionrs'
PROFILE = 'acp-aionrs'
PROVIDER = 'aionrs-linux-fixture'
INSTALL = '/desktop/acp-install/aionrs'


class LinuxModelHandler(aionrs.Handler):
    def observe_http(self):
        headers = getattr(self, 'headers', None) or {}
        row = {'method': self.command if self.command in ('GET', 'POST') else 'other',
               'route': {'/v1/models': 'models', '/v1/chat/completions': 'chat_completions'}.get(
                   getattr(self, 'path', None), 'other'),
               'authenticated': headers.get('Authorization') == 'Bearer ' + self.server.key,
               'elapsed_seconds': round(time.monotonic() - self.server.aionrs_http_started, 3)}
        self._fixture_exchange = row
        self.server.aionrs_http_observations.append(row)

    def send_response(self, code, message=None):
        if not getattr(self, '_fixture_exchange', None):
            self.observe_http()
        self._fixture_exchange['status'] = int(code)
        return super().send_response(code, message)

    def do_POST(self):
        # Count before the existing strict route/auth/body checks, without storing any of them.
        self.observe_http()
        super().do_POST()

    def do_GET(self):
        self.observe_http()
        if self.path != '/v1/models' or self.headers.get('Authorization') != 'Bearer ' + self.server.key:
            self.send_error(403)
            return
        content = json.dumps({'object': 'list', 'data': [{'id': aionrs.MODEL, 'object': 'model'}]}).encode()
        self.send_response(200)
        self.send_header('Content-Type', 'application/json')
        self.send_header('Content-Length', str(len(content)))
        self.end_headers()
        self.wfile.write(content)


def get(context, phase, route, body=None, *, method=None, **kwargs):
    try:
        return json.loads(context.request(phase, route, body, method=method, **kwargs))
    except GatewayError as error:
        context._candidate['failed_gateway_route'] = {
            'phase': phase, 'route': route.split('?', 1)[0], 'status': error.status,
            'reason': re.sub(r'[0-9a-fA-F]{64}', '[redacted]', str(error))[:1000]}
        raise


def events(stream):
    return [json.loads(line[6:]) for line in stream.splitlines() if line.startswith('data: {')]


def assert_revoked_turn(context, phase, scope, query, session, server, allowed_statuses):
    probe = server.probe
    observed = server.aionrs_http_observations
    before = len(observed)
    rejected = False
    try:
        stream = context.request(phase, '/chat/stream' + query, body(context, session, probe.prompt))
    except GatewayError as error:
        if error.status not in allowed_statuses:
            raise
        rejected = True
    else:
        rows = events(stream)
        rejected = (any(row['type'] == 'chat.error' for row in rows)
                    and all(row['type'] != 'chat.done' for row in rows))
    finally:
        requests = observed[before:]
        context._candidate.setdefault('revocation_upstream', {})[scope] = {
            'gateway_rejected_turn': rejected, 'http_start_index': before,
            'http_end_index': before + len(requests), 'http_requests': len(requests),
            'model_directory_gets': sum(row['method'] == 'GET' and row['route'] == 'models' for row in requests),
            'chat_posts': sum(row['method'] == 'POST' and row['route'] == 'chat_completions' for row in requests),
            'validated_chat_posts': probe.requests,
        }
    context.rejection(phase, rejected and not requests and probe.requests == 0)


class ChatProbe:
    def __init__(self, previous=(), hold=False, replay=False):
        self.prompt = 'AionRS private Chat probe ' + secrets.token_hex(12)
        self.reply = 'AIONRS_LINUX_' + secrets.token_hex(12)
        self.previous = previous
        self.replay = replay
        self.hold = hold
        self.started, self.release = Event(), Event()
        self.requests = 0
        self.failure = None
        self.observe = None
        self.observation_error = None

    def response(self, body):
        require(body.get('model') == aionrs.MODEL, 'AionRS selected model changed')
        require(body.get('stream') is True, 'AionRS did not use streaming Chat')
        messages = body['messages']
        require(any(row['role'] == 'user' and self.prompt in json.dumps(row.get('content'))
                    for row in messages), 'AionRS current prompt missing')
        for previous in self.previous:
            require(any((self.replay or row['role'] == 'assistant') and previous in json.dumps(row.get('content'))
                        for row in messages), 'AionRS continuation history missing')
        self.requests += 1
        self.started.set()
        if self.observe is not None:
            observe, self.observe = self.observe, None
            try:
                observe()
            except Exception as error:
                self.observation_error = error
        if self.hold:
            require(self.release.wait(25), 'AionRS cancellation fixture was not released')
        return {'content': self.reply}, 'stop'

    def snapshot(self):
        # Handler checks the exact route and Authorization before response().
        return {'errors': int(self.failure is not None), 'requests': [
            {'model': aionrs.MODEL, 'authenticated': True} for _ in range(self.requests)]}


def body(context, session, prompt):
    request = {'session_id': session, 'agent': PROFILE, 'acp_model_source': 'session_model',
            'model': f'{PROVIDER}/{aionrs.MODEL}',
            'options': {'cwd': str(context.workspace), 'full_access': False},
            'messages': [{'role': 'user', 'content': prompt}]}
    if getattr(context, 'aionrs_text_replay_diagnostic', False):
        request['options'].update(acp_force_new_session=True, acp_history_strategy='full')
        if session in getattr(context, 'aionrs_completed_sessions', set()):
            query = '?' + urlencode({'directory': str(context.workspace)})
            persisted = get(context, 'continuation', f'/session/{session}/ui/without-raw' + query)
            history = [{'role': row['role'].lower(), 'content': row['content']}
                       for row in persisted['messages'] if row['role'].lower() in ('user', 'assistant')]
            request['messages'] = history + request['messages']

    return request


def select_session(context, phase, query):
    # A title commits the session immediately. Reserve first so source selection
    # is persisted before the first chat turn commits it.
    session = get(context, phase, '/session' + query, {})
    selected = get(context, phase, f"/session/{session['id']}/acp-model-source" + query,
                   {'agent': AGENT, 'selection': {'source': 'session_model',
                    'model': f'{PROVIDER}/{aionrs.MODEL}'}}, method='PUT', timeout=180)
    context.check(phase, selected['selected_model']['source'] == 'session_model'
                  and selected['selected_model']['model'] == f'{PROVIDER}/{aionrs.MODEL}')
    return session


def turn(context, phase, query, session, server, previous=(), *, replay=False):
    probe = server.probe = ChatProbe(previous, replay=True)
    from .aionrs_linux_observation import observe
    probe.observe = lambda: observe(context, context._candidate_executable.with_name('aionrs'))
    rows = events(context.request(phase, '/chat/stream' + query, body(context, session, probe.prompt)))
    text = ''.join(row['delta'] for row in rows if row['type'] == 'chat.delta')
    context._candidate['last_chat_probe'] = {
        'phase': phase, 'upstream_requests': probe.requests,
        'fixture_failed': probe.failure is not None,
        'fixture_error': str(probe.failure)[:300] if probe.failure else None,
        'events': [row['type'] for row in rows],
        'errors': [re.sub(r'[0-9a-fA-F]{64}', '[redacted]',
                       str(row.get('error', '')).replace(server.key, '[redacted]'))[:2000]
                   for row in rows if row['type'] == 'chat.error']}
    context.effect(phase, probe.failure is None and probe.requests > 0 and probe.reply in text
                   and sum(row['type'] == 'chat.done' for row in rows) == 1
                   and all(row['type'] != 'chat.error' for row in rows))
    if probe.observation_error is not None:
        raise probe.observation_error
    if phase == 'session_model':
        context.observe_loopback_model(phase, probe, after=0, model=aionrs.MODEL)
    context.aionrs_completed_sessions = getattr(context, 'aionrs_completed_sessions', set()) | {session}
    return probe.reply



def await_cancellation_upstream(context, probe):
    timeout = getattr(context, 'aionrs_cancellation_startup_timeout', 120)
    started = time.monotonic()
    observed = probe.started.wait(timeout)
    context._candidate['cancellation_timing'] = {
        'startup_limit_seconds': timeout,
        'startup_elapsed_seconds': round(time.monotonic() - started, 3),
        'upstream_observed': observed, 'upstream_requests': probe.requests,
        'stop_requested': False, 'stop_limit_seconds': 15,
    }
    context.check('cancellation', observed)


def stop_cancellation_turn(context, query, request_id, pending):
    timing = context._candidate['cancellation_timing']
    context.check('cancellation', timing['upstream_observed'])
    started = time.monotonic()
    timing['stop_requested'] = True
    try:
        stopped = get(context, 'cancellation', f'/chat/stream/{request_id}/stop' + query,
                      {}, method='POST', timeout=15)
        context.check('cancellation', stopped['cancelled'] is True)
        remaining = 15 - (time.monotonic() - started)
        context.check('cancellation', remaining > 0)
        rows = events(pending.result(timeout=remaining))
        context.effect('cancellation', sum(row['type'] == 'chat.error' and row.get('error') == 'cancelled'
                                          for row in rows) == 1
                       and all(row['type'] != 'chat.done' for row in rows))
    finally:
        elapsed = time.monotonic() - started
        timing['stop_elapsed_seconds'] = round(elapsed, 3)
    context.check('cancellation', elapsed <= 15)


def run(context):
    results = {phase: {'status': 'blocked', 'reason': 'capability_unverified'} for phase in PHASES}
    contract = json.loads((ROOT / 'patches/acp-model-source/aionrs/linux.json').read_text())
    policy, token = context.root / 'aionrs-mcp-access.json', secrets.token_urlsafe(32)
    context.env['SHIJU_AGENT_APPS_ACCESS_FILE'] = str(policy)
    preloaded = getattr(context, 'aionrs_preloaded', None)
    if preloaded is not None:
        from .aionrs_linux_preloaded import stage
        stage(context, preloaded, contract)
    context.start_gateway()
    instructions = get(context, 'installation', INSTALL)
    target = f'{context.architecture}-unknown-linux-gnu'
    if target not in contract['reviewed_files']:
        context.check('installation', instructions['supported'] is True)
        capabilities = get(context, 'session_model', '/acp-model-source/aionrs')['model_source_capabilities']
        context.rejection('session_model', len(capabilities) == 2
                          and {row['source'] for row in capabilities} == {'cli_local', 'session_model'}
                          and all(row['status'] == 'unsupported' for row in capabilities))
        results['installation']['reason'] = 'source_unverified'
        results['session_model']['reason'] = 'source_unverified'
        return results
    context.check('installation', instructions['supported'] is True)
    if preloaded is not None:
        # Stop before POST if public discovery rejects staging; do not fall into
        # source compilation while another architecture owns the heavy slot.
        context.check('installation', get(context, 'installation', '/global/config/acp/installed').get(AGENT) is True)
    installed = get(context, 'installation', INSTALL + '?report=true', method='POST', timeout=2400)
    if not installed.get('success'):
        context._candidate['install_failure'] = installed
        results['installation']['reason'] = 'artifact_unavailable'
        return results
    spec = get(context, 'installation', '/global/config/acp/defaults')[AGENT]
    context._candidate['discovered_spec'] = spec
    context._candidate['reviewed_engine_sha256'] = contract['reviewed_files'][target]['aionrs']
    context._candidate['reviewed_graph_sha256'] = contract['reviewed_files'][target]['rustcodegraph']
    runtime = Path(context.env['VIBEWINDOW_CONFIG_DIR']) / 'acp-runtime' / contract['revision']
    explicit = getattr(context, 'aionrs_explicit_entry', False)
    if explicit:
        spec = {'command': str(runtime / 'aionrs-acp'), 'args': []}
        context.request('installation', '/global/config', {'acp': {AGENT: spec}}, method='PATCH')
    entry = Path(spec['command']).resolve(strict=True)
    engine = runtime / 'aionrs'
    context.check('installation', entry == (runtime / 'aionrs-acp').resolve(strict=True)
                  and spec.get('args', []) == [] and sha256(entry) == sha256(context.aionrs_bin))
    verify_elf(engine, context.architecture)
    receipt = json.loads((runtime / 'build-receipt.json').read_text())
    context.check('installation', receipt['engine_sha256'] == sha256(engine)
                  and receipt['patches'] == contract['patches']
                  and receipt['prepared_tree_sha256'] == contract['prepared_tree_sha256'])
    before = {name: sha256(runtime / name) for name in contract['outputs']}
    again = get(context, 'installation', INSTALL + '?report=true', method='POST', timeout=2400)
    context.effect('installation', again.get('success') is True and all(sha256(runtime / name) == value for name, value in before.items()))
    if explicit:
        configured = get(context, 'installation', '/global/config')['acp'][AGENT]
        context._candidate['configured_spec'] = configured
        context.effect('installation', configured['command'] == str(entry)
                       and configured.get('args', []) == [])
        context._candidate['configured_installed'] = get(
            context, 'installation', '/global/config/acp/installed').get(AGENT)
        context._candidate_executable = entry
        context._candidate.update(executable_sha256=sha256(entry),
                                  discovery='explicit_public_configuration',
                                  default_discovery='failed')
        results['installation'] = {'status': 'blocked', 'reason': 'capability_unverified'}
    else:
        evidence = dict(context._candidate)
        context.discover_candidate(entry, entry)
        context._candidate.update(evidence)
        results['installation'] = {'status': 'passed'}
    capabilities = get(context, 'cli_local', '/acp-model-source/aionrs')['model_source_capabilities']
    context.rejection('cli_local', any(row['source'] == 'cli_local' and row['status'] == 'unsupported' for row in capabilities))
    results['cli_local'] = {'status': 'not_supported', 'reason': 'unsupported_by_version'}
    query = '?' + urlencode({'directory': str(context.workspace)})
    with model_server(LinuxModelHandler, secrets.token_hex(24)) as server:
        server.aionrs_http_started = time.monotonic()
        server.aionrs_http_observations = []
        context._candidate['fixture_http'] = {
            'counting_boundary': 'parsed HTTP handler entry, before route/auth/body checks',
            'requests': server.aionrs_http_observations,
        }
        configured_at = time.monotonic()
        context.request('session_model', '/global/config', {
            'workspace_dir': str(context.workspace), 'acp': {AGENT: spec},
            'agents': {PROFILE: {'enabled': True, 'runtime': {'kind': 'acp', 'backend': AGENT},
                                'defaults': {'skills': {'mode': 'fixed', 'value': []},
                                             'mcp': {'mode': 'fixed', 'value': []}}}},
            'providers': {PROVIDER: {'api': f'http://127.0.0.1:{server.server_port}/v1',
                                    'adapter': 'openai-compatible',
                                    'models': {aionrs.MODEL: {'status': 'active', 'tool_call': True,
                                                             'limit': {'context': 100000, 'output': 1024}}}}},
        }, method='PATCH')
        context._candidate['configuration_patch'] = {'method': 'PATCH', 'path': '/global/config',
            'elapsed_seconds': round(time.monotonic() - configured_at, 3), 'success': True}
        if getattr(context, 'aionrs_configuration_only', False):
            configured = get(context, 'session_model', '/global/config')
            context.check('session_model', configured['acp'][AGENT]['command'] == spec['command']
                          and configured['agents'][PROFILE]['runtime']['backend'] == AGENT
                          and configured['providers'][PROVIDER]['api'] == f'http://127.0.0.1:{server.server_port}/v1')
            context._candidate['configuration_patch']['readback_verified'] = True
            return results
        connection = get(context, 'session_model', '/provider/connections', {
            'provider_id': PROVIDER, 'method_id': 'api-key', 'input': {'key': server.key}})['connection']
        identifier = connection['connection_id']
        get(context, 'session_model', f'/provider/connections/{identifier}/select', None, method='POST')
        if getattr(context, 'aionrs_tools_only_diagnostic', False):
            from .aionrs_linux_tools_acceptance import run as tools_run
            tools_run(context, query, server, runtime, policy, token)
            results['mounts'] = results['approval'] = {'status': 'passed'}
            context.check('cleanup', get(context, 'cleanup', '/permission' + query) == [])
            context.close_gateway()
            context.effect('cleanup', not context.cleanup_failed)
            results['cleanup'] = {'status': 'passed'}
            return results
        session = select_session(context, 'session_model', query)['id']
        first = turn(context, 'session_model', query, session, server)
        second = turn(context, 'continuation', query, session, server, (first,))
        results['session_model'] = {'status': 'passed', 'upstream': 'loopback'}
        results['launch'] = results['continuation'] = {'status': 'passed'}

        probe = server.probe = ChatProbe(hold=True)
        request_id = secrets.token_hex(16)
        with ThreadPoolExecutor(max_workers=1) as pool:
            pending = pool.submit(context.request, 'cancellation', '/chat/stream' + query,
                                  body(context, session, probe.prompt),
                                  extra_headers={'X-VW-Stream-Request-ID': request_id})
            try:
                # Startup is separately bounded; it never extends the stop deadline.
                await_cancellation_upstream(context, probe)
                stop_cancellation_turn(context, query, request_id, pending)
            finally:
                probe.release.set()
        turn(context, 'continuation', query, session, server, (first, second))
        results['cancellation'] = {'status': 'passed'}
        context.start_gateway()
        restored = get(context, 'recovery', f'/session/{session}/acp-options' + query)
        context.check('recovery', restored['selected_model']['source'] == 'session_model')
        turn(context, 'recovery', query, session, server, (first, second), replay=True)
        results['recovery'] = {'status': 'passed'}
        from .aionrs_linux_tools_acceptance import run as tools_run
        tools_run(context, query, server, runtime, policy, token)
        results['mounts'] = results['approval'] = {'status': 'passed'}
        # A fresh probe must remain untouched after revoking the selected connection.
        server.probe = ChatProbe()
        context.request('session_model', f'/provider/connections/{identifier}', method='DELETE')
        assert_revoked_turn(context, 'session_model', 'model_connection', query, session, server, (400, 401, 403))
        context.check('cleanup', get(context, 'cleanup', '/permission' + query) == [])
        context.close_gateway()
        context.effect('cleanup', not context.cleanup_failed)
        results['cleanup'] = {'status': 'passed'}
    return results
