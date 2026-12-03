"""Opt-in, bounded grant-expiry observation; never sends a diagnostic request."""
import json
import time

GRANT_TTL_SECONDS = 300
IDLE_SECONDS = 305
MAX_WAIT_SECONDS = 660


def successful_gets(server):
    return [(index, row) for index, row in enumerate(server.aionrs_http_observations)
            if row['method'] == 'GET' and row['route'] == 'models'
            and row['authenticated'] and row.get('status') == 200]


def begin(context, server):
    explicit = getattr(context, 'aionrs_catalog_expiry_diagnostic', False)
    gets = successful_gets(server)
    report = {'explicit_expiry_wait': explicit, 'grant_ttl_seconds': GRANT_TTL_SECONDS,
              'scope': 'independent_expiry_diagnostic' if explicit else 'passive_catalog_timing',
              'status': 'observing',
              'successful_gets_at_setup': len(gets), 'wait_seconds': 0,
              'diagnostic_requests_sent': 0, 'background_get_resets': 0,
              'grant_finish_instant': 'not_measured'}
    context._candidate['catalog_expiry_probe'] = report
    if explicit:
        context.check('mounts', bool(gets))
        started = anchor = time.monotonic()
        deadline = started + MAX_WAIT_SECONDS
        count = len(gets)
        report['status'] = 'waiting_without_requests'
        print(json.dumps({'aionrs_catalog_expiry_boundary': {
            'event': 'waiting_without_requests', 'idle_seconds': IDLE_SECONDS,
            'total_limit_seconds': MAX_WAIT_SECONDS, 'successful_models_gets': count}}), flush=True)
        while True:
            now = time.monotonic()
            current = successful_gets(server)
            if len(current) != count:
                # A real background refresh invalidates the previous quiet window.
                context.check('mounts', len(current) > count)
                count = len(current)
                anchor = now
                report['background_get_resets'] += 1
            if now > deadline:
                report['status'] = 'bounded_wait_exhausted'
                context.check('mounts', False)
            if now - anchor >= IDLE_SECONDS:
                break
            if now >= deadline:
                report['status'] = 'bounded_wait_exhausted'
                context.check('mounts', False)
            time.sleep(min(1, IDLE_SECONDS - (now - anchor), deadline - now))
        report.update(wait_seconds=round(now - started, 3),
                      quiet_after_setup_seconds=round(now - anchor, 3),
                      wait_limit_seconds=MAX_WAIT_SECONDS,
                      status='quiet_window_observed')
        context.check('mounts', now - anchor >= IDLE_SECONDS)
        print(json.dumps({'aionrs_catalog_expiry_boundary': {
            'event': 'quiet_window_observed', 'wait_seconds': report['wait_seconds'],
            'quiet_after_setup_seconds': report['quiet_after_setup_seconds'],
            'background_get_resets': report['background_get_resets']}}), flush=True)
    gets = successful_gets(server)
    report['previous_successful_get_elapsed_seconds'] = gets[-1][1]['elapsed_seconds'] if gets else None
    report['http_index_before_turn'] = len(server.aionrs_http_observations)
    now = time.monotonic() - server.aionrs_http_started
    report['turn_entry_fixture_elapsed_seconds'] = round(now, 3)
    previous = report['previous_successful_get_elapsed_seconds']
    report['get_age_at_turn_entry_seconds'] = round(now - previous, 3) if previous is not None else None
    return report


def finish(context, server, report, *, turn_succeeded):
    rows = server.aionrs_http_observations
    indexed = list(enumerate(rows))[report['http_index_before_turn']:]
    gets = [(index, row) for index, row in indexed
            if row['method'] == 'GET' and row['route'] == 'models'
            and row['authenticated'] and row.get('status') == 200]
    posts = [(index, row) for index, row in indexed
             if row['method'] == 'POST' and row['route'] == 'chat_completions'
             and row['authenticated'] and row.get('status') == 200]
    ordered = bool(gets and posts and gets[0][0] < posts[0][0])
    previous = report['previous_successful_get_elapsed_seconds']
    interval = (gets[0][1]['elapsed_seconds'] - previous) if gets and previous is not None else None
    report.update(authorized_new_gets=len(gets), authorized_model_posts=len(posts),
                  authorized_get_precedes_post=ordered,
                  observed_models_get_interval_seconds=round(interval, 3) if interval is not None else None,
                  crossed_observed_get_window=interval is not None and interval >= GRANT_TTL_SECONDS,
                  tools_turn_succeeded=turn_succeeded)
    if not turn_succeeded:
        report['status'] = 'tool_turn_failed'
    elif report['explicit_expiry_wait']:
        report['status'] = 'passed' if ordered else 'renewal_not_observed'
        context.check('mounts', ordered)
    else:
        # A normal tools pass never claims the independent expiry reproduction.
        report['status'] = 'tools_regression_only'
