"""Independent startup and tool budgets with payload-free failure labels."""
import time
from urllib.error import HTTPError, URLError

from verify_acp_approval import GatewayError

TOOL_SECONDS = 240


class BudgetExceeded(AssertionError):
    def __init__(self, phase):
        self.phase = phase
        super().__init__('AionRS tool budget exceeded: ' + phase)


class Budget:
    def __init__(self, startup_seconds=None, *, clock=None):
        self.clock = clock or time.monotonic
        self.started = self.clock()
        self.startup_seconds = startup_seconds
        self.finished_at = None

    def state(self, probe, *, final=False):
        now = self.finished_at if final and self.finished_at is not None else self.clock()
        first = probe.first_post_at
        if self.startup_seconds is None:
            phase, deadline = 'legacy_total', self.started + TOOL_SECONDS
        elif first is None or first >= self.started + self.startup_seconds:
            phase, deadline = 'startup', self.started + self.startup_seconds
        else:
            phase, deadline = 'tool_execution', first + TOOL_SECONDS
        return now, deadline, {
            'phase': phase, 'startup_limit_seconds': self.startup_seconds,
            'tool_execution_limit_seconds': TOOL_SECONDS, 'socket_read_timeout_seconds': TOOL_SECONDS,
            'elapsed_seconds': round(now - self.started, 3),
            'first_post_elapsed_seconds': round(first - self.started, 3) if first is not None else None,
            'after_first_post_seconds': round(now - first, 3) if first is not None else None,
            'first_post_boundary': 'matching model/stream POST body, before live observations',
        }

    def check(self, probe, *, final=False):
        now, deadline, snapshot = self.state(probe, final=final)
        if now >= deadline:
            raise BudgetExceeded(snapshot['phase'])


def failure_observation(error, budget, probe, decisions):
    if isinstance(error, BudgetExceeded):
        kind = error.phase + '_deadline'
    elif isinstance(error, (GatewayError, HTTPError)):
        kind = 'http_status'
    elif isinstance(error, TimeoutError) or (isinstance(error, URLError)
                                           and isinstance(error.reason, TimeoutError)):
        kind = 'read_or_socket_timeout'
    elif isinstance(error, URLError):
        kind = 'transport_error'
    elif isinstance(error, AssertionError):
        known = {'AionRS mounted turn timed out': 'legacy_total_deadline',
                 'Unexpected AionRS approval': 'approval_without_pending_call',
                 'Unexpected AionRS approval identity': 'approval_identity',
                 'AionRS mounted approval arguments changed': 'approval_arguments'}
        message = error.args[0] if len(error.args) == 1 and isinstance(error.args[0], str) else None
        kind = known.get(message, 'tool_assertion')
    else:
        kind = 'fixture_error'
    return {**budget.state(probe)[2], 'kind': kind, 'error_type': type(error).__name__,
            'http_status': (error.status if isinstance(error, GatewayError)
                            else error.code if isinstance(error, HTTPError) else None),
            'upstream_requests': probe.requests, 'completed_steps': probe.index,
            'approval_decisions': len(decisions)}
