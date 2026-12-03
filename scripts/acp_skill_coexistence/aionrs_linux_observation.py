"""Observe actual reviewed Rust images across the current gateway's namespaces."""
import os
from pathlib import Path
from verify_acp_linux_backend import (
    linux_descendant_chain, linux_isolation, linux_process_stat, sha256,
)


def proof(proc, pid, owner, uid, bridge_sha, engine_sha):
    chain = linux_descendant_chain(proc, pid, owner)
    linux_isolation(proc, pid, owner, uid, filters=2)
    if sha256(proc / str(pid) / 'exe') != engine_sha:
        raise ValueError('Isolated image differs from reviewed native engine')
    bridge = None
    for identity in chain[1:]:
        directory = proc / str(identity['pid'])
        if sha256(directory / 'exe') == bridge_sha:
            status = dict(line.split(':', 1) for line in (directory / 'status').read_text().splitlines()
                          if ':' in line)
            if [int(value) for value in status.get('Uid', '').split()] != [uid] * 4:
                raise ValueError('Bridge belongs to another user')
            bridge = identity
            break
    if bridge is None:
        raise ValueError('Engine has no current reviewed host bridge ancestor')
    if any(linux_process_stat(proc, item['pid']) != item for item in chain) \
            or linux_process_stat(proc, owner['pid']) != owner:
        raise ValueError('Process identities changed during observation')
    return chain


def observe(context, engine):
    context.check('launch', context._gateway_identity is not None
                  and context._candidate_executable is not None)
    # Attribute a real public session lookup to launch, rather than a health ping.
    context.request('launch', '/session')
    proc = Path('/proc')
    engine_sha = context._candidate['reviewed_engine_sha256']
    context.check('launch', sha256(engine) == engine_sha)
    bridge_sha = context._candidate['executable_sha256']
    observed = None
    for entry in proc.iterdir():
        if not entry.name.isdecimal():
            continue
        try:
            observed = proof(proc, int(entry.name), context._gateway_identity, os.getuid(),
                             bridge_sha, engine_sha)
            break
        except (OSError, ValueError, IndexError, KeyError):
            continue
    context.effect('launch', observed is not None)
    context._observed_gateway_sid = context._gateway_sid
    context._sandbox_observed_sid = context._gateway_sid
    context._candidate['gateway_process'] = True
    context._candidate['sandbox'] = {'namespaces': ['user', 'net', 'pid'],
        'seccomp_filters_minimum': 2, 'bridge_sha256': bridge_sha, 'engine_sha256': engine_sha}
    for identity in observed:
        context._sandbox_workers[identity['pid']] = identity


def graph_proof(proc, pid, owner, uid, bridge_sha, graph_sha):
    chain = proof(proc, pid, owner, uid, bridge_sha, graph_sha)
    mounts = {}
    for row in (proc / str(pid) / 'mountinfo').read_text().splitlines():
        fields = row.split()
        mounts[fields[4]] = fields[5].split(',')
    if 'ro' not in mounts.get('/tmp/work', []) or 'rw' not in mounts.get('/tmp/work/.rustcodegraph', []):
        raise ValueError('Graph workspace or private index mount mode changed')
    return chain


def observe_graph(context):
    proc = Path('/proc')
    bridge_sha = context._candidate['executable_sha256']
    graph_sha = context._candidate['reviewed_graph_sha256']
    observed = None
    for entry in proc.iterdir():
        if not entry.name.isdecimal():
            continue
        try:
            chain = graph_proof(proc, int(entry.name), context._gateway_identity, os.getuid(), bridge_sha, graph_sha)
            observed = chain
            break
        except (OSError, ValueError, IndexError, KeyError):
            continue
    context.effect('mounts', observed is not None)
    context._candidate.setdefault('graph_processes', []).append({
        'worker': observed[0], 'bridge_sha256': bridge_sha, 'graph_sha256': graph_sha,
        'namespaces': ['user', 'net', 'pid'], 'seccomp_filters_minimum': 2,
        'workspace_read_only': True, 'private_index_writable': True})
    for identity in observed:
        context._sandbox_workers[identity['pid']] = identity
