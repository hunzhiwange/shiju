"""Bounded ACP reads from Windows anonymous pipes; owns no handles or threads."""

import ctypes
from ctypes import wintypes
import json
import os
from time import monotonic, sleep

LIMIT = 4 * 1024 * 1024
WAIT = object()


def available(stream):
    # Imported lazily so framing tests can also run on non-Windows hosts.
    import msvcrt

    kernel = ctypes.WinDLL('kernel32', use_last_error=True)
    peek = kernel.PeekNamedPipe
    peek.argtypes = (wintypes.HANDLE, wintypes.LPVOID, wintypes.DWORD,
                     wintypes.LPVOID, ctypes.POINTER(wintypes.DWORD), wintypes.LPVOID)
    peek.restype = wintypes.BOOL
    count = wintypes.DWORD()
    if not peek(msvcrt.get_osfhandle(stream.fileno()), None, 0, None,
                ctypes.byref(count), None):
        error = ctypes.get_last_error()
        if error in (109, 233):  # ERROR_BROKEN_PIPE / ERROR_PIPE_NOT_CONNECTED
            raise EOFError
        raise ctypes.WinError(error)
    return count.value


class PipeReader:
    def __init__(self, stream):
        self.stream = stream
        self.buffer = bytearray()

    def poll(self):
        if b'\n' not in self.buffer:
            try:
                count = available(self.stream)
            except EOFError:
                if self.buffer:
                    raise ValueError('Stakpak ACP frame is truncated') from None
                raise
            if not count:
                return WAIT
            data = os.read(self.stream.fileno(), min(count, 65536))
            if not data:
                if self.buffer:
                    raise ValueError('Stakpak ACP frame is truncated')
                raise EOFError
            self.buffer.extend(data)
        line, separator, rest = self.buffer.partition(b'\n')
        if len(line) > LIMIT:
            raise ValueError('Stakpak ACP frame exceeds limit')
        if not separator:
            return WAIT
        self.buffer = bytearray(rest)
        frame = json.loads(line)
        if not isinstance(frame, dict):
            raise ValueError('Stakpak ACP frame must be an object')
        return frame

    def read(self, timeout):
        deadline = monotonic() + timeout
        while monotonic() < deadline:
            frame = self.poll()
            if frame is not WAIT:
                return frame
            sleep(0.01)
        raise ValueError('Stakpak native initialization timed out')


def initialize(child, frame, send):
    send(child.stdin, frame)
    # Preserve any bytes read after the handshake for the relay. Restarted
    # processes get a new reader and cannot inherit an old process's frames.
    child._stakpak_reader = PipeReader(child.stdout)
    reply = child._stakpak_reader.read(15)
    if reply.get('id') != frame['id'] or reply.get('method'):
        raise ValueError('Stakpak native initialization response is invalid')
    return reply


def frames(child, host):
    readers = (('host', PipeReader(host)), ('native', child._stakpak_reader))
    while True:
        ready = False
        for source, reader in readers:
            try:
                frame = reader.poll()
            except EOFError:
                return
            if frame is not WAIT:
                ready = True
                yield source, frame
        if not ready:
            sleep(0.01)
