"""Private Windows binding for the reviewed Vibe overlay; no Unix UID assumptions.

The assembler installs Grok's audited windows_io.py unchanged beside this module.
Handles pin the credential and persistent history paths for the native process.
"""
import atexit
from contextlib import ExitStack
import os
from pathlib import Path
import re
import tomllib

from . import _shiju_windows_io as win

_pins = ExitStack()
atexit.register(_pins.close)
_bindings = {}
_histories = {}


def read_model_binding(path, home):
    if not path.is_absolute() or path.parent != home or path.name != "session-model.toml":
        raise ValueError("invalid Windows Vibe private binding path")
    # A retained handle rejects hard links, DACL/owner mismatch and reparse paths.
    # Parse every read, so a failed read never yields stale model selection.
    if path not in _bindings:
        _bindings[path] = _pins.enter_context(win.private_file(path))
    file = _bindings[path]
    file.seek(0)
    data = file.read(1024 * 1024 + 1)
    if len(data) > 1024 * 1024:
        raise ValueError("Windows Vibe private binding exceeds limit")
    return tomllib.loads(data.decode("utf-8"))


def history_directory(reference):
    match = re.fullmatch(r"vw-session-model:([0-9a-f]{64})", reference)
    if match is None:
        raise ValueError("invalid managed Vibe session reference")
    configured = os.environ.get("SHIJU_VIBE_HISTORY")
    if not configured:
        raise ValueError("missing Windows Vibe history binding")
    history = Path(configured)
    scope, namespace = history.parent, history.parent.parent
    if (not history.is_absolute() or history.name != "sessions"
            or scope.name != match[1] or namespace.name != "acp-vibe-state"):
        raise ValueError("Windows Vibe history differs from the session reference")
    if history not in _histories:
        # Host-created protected DACLs are checked separately at all three levels.
        # Nothing is created, repaired, or redirected to a global temp fallback.
        with ExitStack() as pending:
            for directory in (namespace, scope, history):
                pending.enter_context(win.parents(directory / ".shiju-history-pin"))
            _histories[history] = pending.pop_all()
            _pins.callback(_histories[history].close)
    return history
