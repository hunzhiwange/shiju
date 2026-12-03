"""Native tools and reviewed graph MCP through the installed Linux AionRS engine."""
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import re
import secrets
import time

from verify_acp_integration import require
from verify_acp_linux_model_mounts import CATALOG, review_policy
from verify_acp_skill_coexistence import make_skill
from .aionrs_linux_acceptance import PROFILE, body, events, get
from . import aionrs

GRAPH_TOOL = 'mcp__coexistence__rustcodegraph_node'


class ToolsProbe:
    def __init__(self, fixtures, *, rejected=False):
        self.prompt = 'AionRS Linux tools ' + secrets.token_hex(12)
        self.reply = 'AIONRS_TOOLS_' + secrets.token_hex(12)
        self.fixtures, self.rejected = fixtures, rejected
        self.failure, self.requests, self.pending, self.index = None, 0, None, 0
        self.steps = ['native', 'native_read', 'selected', 'selected_read', 'read', 'edit', 'edited_read', 'write', 'written_read', 'graph']
        if rejected:
            self.steps = ['write', 'graph']

    def response(self, payload):
        require(payload.get('model') == aionrs.MODEL and payload.get('stream') is True, 'AionRS tools model changed')
        self.requests += 1
        tools = {row['function']['name']: row['function'] for row in payload.get('tools', [])}
        if self.pending:
            step, _, _, call = self.pending
            results = [row for row in payload['messages'] if row['role'] == 'tool' and row.get('tool_call_id') == call]
            require(len(results) == 1, 'AionRS original tool result ID was lost')
            text = str(results[0]['content'])
            if self.rejected:
                require(re.search('denied|reject|cancel', text, re.I) is not None, 'Rejected AionRS tool did not return rejection')
                require(self.fixtures['graph_value'] not in text, 'Rejected graph returned source')
            elif step in ('native', 'selected', 'native_read', 'selected_read'):
                kind = step.removesuffix('_read')
                require(self.fixtures[kind]['attachment' if step.endswith('_read') else 'body'] in text, 'Skill was not read from the private view')
            elif step in ('read', 'edited_read', 'written_read', 'graph'):
                key = {'read': 'before', 'edited_read': 'after', 'written_read': 'written', 'graph': 'graph_value'}[step]
                require(self.fixtures[key] in text, 'Native file or isolated graph result missing')
            else:
                require(not re.search('denied|failed|error', text, re.I), 'Approved native write failed')
            self.index += 1
        else:
            envelope = json.dumps(payload)
            for kind in ('native', 'selected'):
                require(self.fixtures[kind]['name'] in envelope, 'Selected native skill catalog missing')
                require(all(self.fixtures[kind][key] not in envelope for key in ('body', 'attachment')), 'Skill activated before invocation')
            require(self.fixtures['unselected']['name'] not in envelope, 'Unselected skill leaked into the catalog')
            require(self.fixtures['graph_value'] not in envelope, 'Graph source leaked before invocation')
        if self.index == len(self.steps):
            self.pending = None
            return {'content': self.reply}, 'stop'
        step = self.steps[self.index]
        if step in ('native', 'selected'):
            name, arguments = 'Skill', {'skill': self.fixtures[step]['name']}
        elif step in ('native_read', 'selected_read'):
            kind = step.removesuffix('_read')
            root = Path('/tmp/work/.aionrs/skills') if kind == 'native' else Path('/run/shiju/skills/.aionrs/skills')
            name, arguments = 'Read', {'file_path': str(root / self.fixtures[kind]['name'] / 'references/value.txt')}
        elif step in ('read', 'edited_read', 'written_read'):
            name, arguments = 'Read', {'file_path': '/tmp/work/' + ('written.txt' if step == 'written_read' else 'edited.txt')}
        elif step == 'edit':
            name, arguments = 'Edit', {'file_path': '/tmp/work/edited.txt', 'old_string': self.fixtures['before'], 'new_string': self.fixtures['after']}
        elif step == 'write':
            name, arguments = 'Write', {'file_path': '/tmp/work/written.txt', 'content': self.fixtures['written']}
        else:
            name, arguments = GRAPH_TOOL, {'file': 'src/lib.rs', 'includeCode': True}
        require(name in tools, 'AionRS native or reviewed graph tool missing')
        call = 'call_' + secrets.token_hex(12)
        self.pending = step, name, arguments, call
        return {'tool_calls': [{'index': 0, 'id': call, 'type': 'function', 'function': {'name': name, 'arguments': json.dumps(arguments)}}]}, 'tool_calls'

    def snapshot(self):
        return {'errors': int(self.failure is not None), 'requests': [{'model': aionrs.MODEL, 'authenticated': True} for _ in range(self.requests)]}


def turn(context, query, session, server, probe):
    server.probe = probe
    decisions, seen = [], set()
    request = body(context, session, probe.prompt)
    request['options']['acp_permission_mode'] = 'approve-reads'
    with ThreadPoolExecutor(max_workers=1) as pool:
        pending = pool.submit(context.request, 'mounts', '/chat/stream' + query, request, timeout=240)
        deadline = time.monotonic() + 240
        while not pending.done():
            require(time.monotonic() < deadline, 'AionRS mounted turn timed out')
            for row in get(context, 'approval', '/permission' + query):
                if row['session_id'] != session or row['id'] in seen:
                    continue
                metadata = row['metadata']
                require(probe.pending is not None, 'Unexpected AionRS approval')
                step, name, arguments, _ = probe.pending
                require(metadata.get('title') == name and metadata.get('requested_channel') == 'desktop-acp', 'Unexpected AionRS approval identity')
                # Workspace tools intentionally redact content in the approval UI.
                if name in ('Skill', GRAPH_TOOL):
                    require(metadata.get('arguments') == arguments, 'AionRS mounted approval arguments changed')
                decision = 'reject' if probe.rejected and step in ('write', 'graph') else 'once'
                context.check('approval', get(context, 'approval', f"/permission/{row['id']}/reply" + query, {'reply': decision}) is True)
                decisions.append((step, decision))
                seen.add(row['id'])
            time.sleep(0.03)
        rows = events(pending.result())
    text = ''.join(row['delta'] for row in rows if row['type'] == 'chat.delta')
    context.effect('mounts', probe.failure is None and probe.reply in text and sum(row['type'] == 'chat.done' for row in rows) == 1 and all(row['type'] != 'chat.error' for row in rows))
    context.check('approval', decisions.count(('graph', 'reject' if probe.rejected else 'once')) == 1 and decisions.count(('write', 'reject' if probe.rejected else 'once')) == 1)


def run(context, query, server, runtime, policy, token):
    fixtures = {'native': make_skill(context.workspace / '.aionrs/skills', 'native'),
                'selected': make_skill(context.workspace / '.skills', 'selected'),
                'unselected': make_skill(context.workspace / '.skills', 'unselected')}
    for key in ('before', 'after', 'written', 'graph_value'):
        fixtures[key] = key.upper() + '_' + secrets.token_hex(12)
    (context.workspace / 'edited.txt').write_text(fixtures['before'])
    (context.workspace / 'src').mkdir(exist_ok=True)
    (context.workspace / 'src/lib.rs').write_text('pub fn isolated_probe() -> &\'static str { "' + fixtures['graph_value'] + '" }\n')
    graph = runtime / 'rustcodegraph'
    arguments = ['serve', '--mcp', '--path', str(context.workspace), '--no-watch']
    (context.workspace / '.vwacprc.json').write_text(json.dumps({'mcpServers': [{
        'name': 'coexistence', 'command': str(graph), 'args': arguments, 'env': [],
        '_meta': {'shiju.aionrs.toolPolicy': {'allow': ['rustcodegraph_node'], 'deny': []}},
    }]}))
    context.request('mounts', '/global/config', {'agents': {PROFILE: {
        'enabled': True, 'runtime': {'kind': 'acp', 'backend': 'aionrs'},
        'defaults': {'skills': {'mode': 'fixed', 'value': [fixtures['selected']['name']]}, 'mcp': {'mode': 'fixed', 'value': ['coexistence']}}}}}, method='PATCH')
    def create(phase):
        session = get(context, phase, '/session' + query, {'title': 'AionRS isolated tools'})
        from .aionrs_linux_acceptance import PROVIDER
        selected = get(context, phase, f"/session/{session['id']}/acp-model-source" + query,
                       {'agent': 'aionrs', 'selection': {'source': 'session_model', 'model': f'{PROVIDER}/{aionrs.MODEL}'}}, method='PUT')
        context.check(phase, selected['selected_model']['source'] == 'session_model')
        return session
    first = create('mounts')
    review_policy(policy, context.home, token, first['projectID'])
    headers = {'X-Agent-Apps-Token': token}
    record = get(context, 'mounts', CATALOG, {'projectId': first['projectID'], 'id': 'coexistence',
        'connection': {'transport': 'stdio', 'command': str(graph), 'args': arguments, 'env': {}, 'cwd': str(context.workspace)}}, extra_headers=headers)['record']
    from verify_acp_linux_backend import sha256
    get(context, 'mounts', CATALOG + '/coexistence', {'projectId': first['projectID'], 'expectedRevision': record['revision'],
        'linuxStdioSelection': {'action': 'select', 'sha256': sha256(graph), 'allowedTools': ['rustcodegraph_node']}}, method='PUT', extra_headers=headers)
    for rejected in (False, True):
        session = first if not rejected else create('approval')
        turn(context, query, session['id'], server, ToolsProbe(fixtures, rejected=rejected))
        context.effect('mounts', (context.workspace / 'edited.txt').read_text() == fixtures['after'] and (context.workspace / 'written.txt').read_text() == fixtures['written'])
    # Revocation applies to existing selections before any next model request.
    get(context, 'approval', CATALOG + '/coexistence', {'projectId': first['projectID'], 'expectedRevision': record['revision'],
        'linuxStdioSelection': {'action': 'disable'}}, method='PUT', extra_headers=headers)
    probe = server.probe = ToolsProbe(fixtures)
    try:
        stream = context.request('approval', '/chat/stream' + query, body(context, first['id'], probe.prompt))
    except Exception as error:
        from verify_acp_approval import GatewayError
        if not isinstance(error, GatewayError) or error.status not in (400, 403, 409):
            raise
        rejected = True
    else:
        rows = events(stream)
        rejected = any(row['type'] == 'chat.error' for row in rows) and all(row['type'] != 'chat.done' for row in rows)
    context.rejection('approval', rejected and probe.requests == 0)
