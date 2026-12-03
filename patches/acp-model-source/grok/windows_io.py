"""Windows counterpart of private no-follow opens and flock for the Grok relay.

All path ancestors stay pinned without FILE_SHARE_DELETE while an operation runs.
The private leaf uses the same single-user DACL contract as config-runtime-paths.
"""
import ctypes as C
from ctypes import wintypes as W
from contextlib import contextmanager
import json
import msvcrt
import os
from pathlib import Path

K = C.WinDLL('kernel32', use_last_error=True)
A = C.WinDLL('advapi32', use_last_error=True)
P = C.c_void_p
D = W.DWORD
K.CreateFileW.argtypes = [W.LPCWSTR, D, D, P, D, D, W.HANDLE]
K.CreateFileW.restype = W.HANDLE
K.CloseHandle.argtypes = [W.HANDLE]
K.GetCurrentProcess.restype = W.HANDLE
K.LocalFree.argtypes = [P]
K.CreateDirectoryW.argtypes = [W.LPCWSTR, P]
A.OpenProcessToken.argtypes = [W.HANDLE, D, C.POINTER(W.HANDLE)]
A.GetTokenInformation.argtypes = [W.HANDLE, D, P, D, C.POINTER(D)]
A.GetSecurityInfo.argtypes = [W.HANDLE, D, D, C.POINTER(P), P, C.POINTER(P), P, C.POINTER(P)]
A.GetSecurityInfo.restype = D
A.GetSecurityDescriptorControl.argtypes = [P, C.POINTER(W.WORD), C.POINTER(D)]
A.GetAce.argtypes = [P, D, C.POINTER(P)]
A.EqualSid.argtypes = [P, P]
A.ConvertSidToStringSidW.argtypes = [P, C.POINTER(P)]
A.ConvertStringSecurityDescriptorToSecurityDescriptorW.argtypes = [W.LPCWSTR, D, C.POINTER(P), P]

class Info(C.Structure):
    _fields_ = [('attributes', D), ('created', W.FILETIME), ('accessed', W.FILETIME),
                ('written', W.FILETIME), ('volume', D), ('size_hi', D), ('size_lo', D),
                ('links', D), ('index_hi', D), ('index_lo', D)]

class Overlapped(C.Structure):
    _fields_ = [('internal', C.c_size_t), ('internal_hi', C.c_size_t),
                ('offset', D), ('offset_hi', D), ('event', W.HANDLE)]

class SecurityAttributes(C.Structure):
    _fields_ = [('length', D), ('descriptor', P), ('inherit', W.BOOL)]

K.GetFileInformationByHandle.argtypes = [W.HANDLE, C.POINTER(Info)]
K.LockFileEx.argtypes = [W.HANDLE, D, D, D, D, C.POINTER(Overlapped)]
K.UnlockFileEx.argtypes = [W.HANDLE, D, D, D, C.POINTER(Overlapped)]


def require(value):
    if not value:
        raise C.WinError(C.get_last_error())
    return value


def user():
    token = W.HANDLE()
    require(A.OpenProcessToken(K.GetCurrentProcess(), 8, C.byref(token)))
    try:
        length = D()
        A.GetTokenInformation(token, 1, None, 0, C.byref(length))
        buffer = C.create_string_buffer(length.value)
        require(A.GetTokenInformation(token, 1, buffer, length, C.byref(length)))
        sid = C.cast(buffer, C.POINTER(P))[0]
        value = P()
        require(A.ConvertSidToStringSidW(sid, C.byref(value)))
        try:
            return buffer, sid, C.wstring_at(value)
        finally:
            K.LocalFree(value)
    finally:
        K.CloseHandle(token)


def verify(handle, directory=False, private=True):
    info = Info()
    require(K.GetFileInformationByHandle(handle, C.byref(info)))
    if info.attributes & 0x400 or bool(info.attributes & 0x10) != directory or (not directory and info.links != 1):
        raise OSError('Grok private path is redirected or multiply linked')
    if not private:
        return
    owner, dacl, descriptor = P(), P(), P()
    error = A.GetSecurityInfo(handle, 1, 5, C.byref(owner), None, C.byref(dacl), None, C.byref(descriptor))
    if error:
        raise C.WinError(error)
    try:
        control, revision = W.WORD(), D()
        require(A.GetSecurityDescriptorControl(descriptor, C.byref(control), C.byref(revision)))
        token_buffer, sid, _ = user()
        if (not owner or not dacl or not A.EqualSid(owner, sid)
                or (directory and not control.value & 0x1000)
                or C.cast(dacl, C.POINTER(W.WORD))[2] != 1):
            raise OSError('Grok private owner or DACL mismatch')
        ace = P()
        require(A.GetAce(dacl, 0, C.byref(ace)))
        header = C.cast(ace, C.POINTER(C.c_ubyte))
        mask = C.cast(ace.value + 4, C.POINTER(D))[0]
        flags_valid = header[1] == 3 if directory else header[1] & ~0x10 == 0
        if header[0] != 0 or not flags_valid or mask != 0x1f01ff or not A.EqualSid(ace.value + 8, sid):
            raise OSError('Grok private ACE mismatch')
    finally:
        K.LocalFree(descriptor)


def raw_open(path, *, directory=False, create=False):
    handle = K.CreateFileW(str(path), 0x20000 | (0x80 if directory else 0xc0000000),
                           3, None, 4 if create else 3, 0x02200000, None)
    if handle == W.HANDLE(-1).value:
        raise C.WinError(C.get_last_error())
    return handle


@contextmanager
def parents(path, private_parent=True):
    path = Path(path)
    drive = path.drive.removeprefix(chr(92) * 2 + '?' + chr(92))
    local_drive = len(drive) == 2 and drive[0].isascii() and drive[0].isalpha() and drive[1] == ':'
    name = path.name
    reserved = name.split('.')[0].upper() in {'CON', 'PRN', 'AUX', 'NUL', *[f'COM{i}' for i in range(1, 10)], *[f'LPT{i}' for i in range(1, 10)]}
    if not path.is_absolute() or not local_drive or '..' in path.parts or not name or ':' in name or name[-1] in ' .' or reserved:
        raise OSError('Grok requires an absolute local private path')
    handles = []
    try:
        for ancestor in reversed(path.parent.parents):
            handle = raw_open(ancestor, directory=True)
            handles.append(handle)
            verify(handle, directory=True, private=False)
        handle = raw_open(path.parent, directory=True)
        handles.append(handle)
        verify(handle, directory=True, private=private_parent)
        yield
    finally:
        for handle in reversed(handles):
            K.CloseHandle(handle)


@contextmanager
def private_file(path, create=False):
    with parents(path):
        handle = raw_open(path, create=create)
        try:
            verify(handle)
            fd = msvcrt.open_osfhandle(handle, os.O_RDWR | os.O_BINARY)
        except BaseException:
            K.CloseHandle(handle)
            raise
        with os.fdopen(fd, 'r+b', buffering=0) as file:
            yield file


@contextmanager
def locked_file(path, exclusive=False, nonblocking=False, create=False):
    with private_file(path, create=create) as file:
        handle = msvcrt.get_osfhandle(file.fileno())
        overlap = Overlapped()
        flags = (2 if exclusive else 0) | (1 if nonblocking else 0)
        require(K.LockFileEx(handle, flags, 0, 1, 0, C.byref(overlap)))
        try:
            yield file
        finally:
            require(K.UnlockFileEx(handle, 0, 1, 0, C.byref(overlap)))


def mkdir(path):
    with parents(path, private_parent=False):
        token_buffer, sid, sid_string = user()
        descriptor = P()
        require(A.ConvertStringSecurityDescriptorToSecurityDescriptorW(
            f'O:{sid_string}D:P(A;OICI;FA;;;{sid_string})', 1, C.byref(descriptor), None))
        try:
            attributes = SecurityAttributes(C.sizeof(SecurityAttributes), descriptor, False)
            if not K.CreateDirectoryW(str(path), C.byref(attributes)) and C.get_last_error() != 183:
                raise C.WinError(C.get_last_error())
        finally:
            K.LocalFree(descriptor)
        handle = raw_open(path, directory=True)
        try:
            verify(handle, directory=True)
        finally:
            K.CloseHandle(handle)


def revoke(path):
    # A stable file replaces Unix unlink/nlink semantics. Exclusive byte locking
    # orders revocation after prior dispatches and before all later dispatches.
    with locked_file(path, exclusive=True) as file:
        file.seek(0)
        file.write(b'{"active":false}')
        file.truncate()
        file.flush()
        os.fsync(file.fileno())


def active(file):
    file.seek(0)
    return json.load(file).get('active') is True
