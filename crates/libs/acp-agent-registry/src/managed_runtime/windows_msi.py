"""Read one pinned, signed MSI/CAB payload. Never run an MSI installation."""

from contextlib import contextmanager
import ctypes as C
import hashlib
from pathlib import Path
import re
import stat
import struct
import uuid

U32, U16, PTR = C.c_uint32, C.c_uint16, C.c_void_p


def dll(name):
    # Resolve system libraries without consulting the current directory or PATH.
    return C.WinDLL(name, use_last_error=True, winmode=0x800)


def bind(library, name, args, result=U32):
    function = getattr(library, name)
    function.argtypes, function.restype = args, result
    return function


def checked(code):
    if code != 0:
        raise RuntimeError(f'Windows ACP MSI reader failed ({code})')


def ordinary(path):
    metadata = path.lstat()
    if not stat.S_ISREG(metadata.st_mode) or getattr(metadata, 'st_file_attributes', 0) & 0x400:
        raise RuntimeError('Windows ACP MSI input is redirected or not a regular file')
    return metadata


def verify_file(path, size, expected):
    if ordinary(path).st_size != size:
        raise RuntimeError('Windows ACP MSI payload size mismatch')
    digest = hashlib.sha256()
    with path.open('rb') as source:
        for block in iter(lambda: source.read(1024 * 1024), b''):
            digest.update(block)
    if digest.hexdigest() != expected:
        raise RuntimeError('Windows ACP MSI payload checksum mismatch')


@contextmanager
def locked_input(path):
    """Deny write/delete sharing while trust and the MSI reader inspect the file."""
    ordinary(path)
    kernel = dll('kernel32.dll')
    create = bind(kernel, 'CreateFileW', [C.c_wchar_p, U32, U32, PTR, U32, U32, PTR], PTR)
    close = bind(kernel, 'CloseHandle', [PTR], C.c_int)
    handle = create(str(path), 0x80000000, 1, None, 3, 0x200000, None)
    if handle in (None, C.c_void_p(-1).value):
        raise RuntimeError('Cannot lock Windows ACP MSI input')
    try:
        yield handle
    finally:
        close(handle)


def verify_signature(path, handle):
    """Require Windows Authenticode trust, including revocation, with no UI."""
    class FileInfo(C.Structure):
        _fields_ = [('size', U32), ('path', C.c_wchar_p), ('file', PTR), ('subject', PTR)]

    class TrustData(C.Structure):
        _fields_ = [('size', U32), ('policy', PTR), ('sip', PTR), ('ui', U32),
                    ('revocation', U32), ('choice', U32), ('file', C.POINTER(FileInfo)),
                    ('action', U32), ('state', PTR), ('url', C.c_wchar_p),
                    ('flags', U32), ('context', U32), ('settings', PTR)]

    action = (C.c_ubyte * 16).from_buffer_copy(
        uuid.UUID('00aac56b-cd44-11d0-8cc2-00c04fc295ee').bytes_le)
    file = FileInfo(C.sizeof(FileInfo), str(path), handle, None)
    data = TrustData()
    data.size, data.ui, data.revocation, data.choice = C.sizeof(TrustData), 2, 1, 1
    data.file, data.action = C.pointer(file), 1  # WTD_STATEACTION_VERIFY
    verify = bind(dll('wintrust.dll'), 'WinVerifyTrust', [PTR, PTR, C.POINTER(TrustData)], C.c_int32)
    try:
        if verify(C.c_void_p(-1), C.byref(action), C.byref(data)) != 0:
            raise RuntimeError('Windows ACP MSI Authenticode trust verification failed')
    finally:
        data.action = 2  # WTD_STATEACTION_CLOSE, also release failed verification state.
        verify(C.c_void_p(-1), C.byref(action), C.byref(data))


class Database:
    """Only database/query/record APIs; no session, install or action APIs."""
    def __init__(self, path):
        library = dll('msi.dll')
        self.close = bind(library, 'MsiCloseHandle', [U32])
        self.open = bind(library, 'MsiOpenDatabaseW', [C.c_wchar_p, C.c_wchar_p, C.POINTER(U32)])
        self.view = bind(library, 'MsiDatabaseOpenViewW', [U32, C.c_wchar_p, C.POINTER(U32)])
        self.execute = bind(library, 'MsiViewExecute', [U32, U32])
        self.fetch = bind(library, 'MsiViewFetch', [U32, C.POINTER(U32)])
        self.string = bind(library, 'MsiRecordGetStringW', [U32, U32, C.c_wchar_p, C.POINTER(U32)])
        self.integer = bind(library, 'MsiRecordGetInteger', [U32, U32], C.c_int32)
        self.read = bind(library, 'MsiRecordReadStream', [U32, U32, PTR, C.POINTER(U32)])
        self.summary_open = bind(library, 'MsiGetSummaryInformationW',
                                 [U32, C.c_wchar_p, U32, C.POINTER(U32)])
        self.summary_get = bind(library, 'MsiSummaryInfoGetPropertyW',
                                [U32, U32, C.POINTER(U32), C.POINTER(C.c_int32), PTR,
                                 C.c_wchar_p, C.POINTER(U32)])
        self.handle = U32()
        # MSIDBOPEN_READONLY = 0. No database writes and no installation session.
        checked(self.open(str(path), None, C.byref(self.handle)))

    def __enter__(self):
        return self

    def __exit__(self, *_):
        self.close(self.handle)

    @contextmanager
    def records(self, query):
        view = U32()
        checked(self.view(self.handle, query, C.byref(view)))
        try:
            checked(self.execute(view, 0))

            def records():
                while True:
                    record = U32()
                    status = self.fetch(view, C.byref(record))
                    if status == 259:  # ERROR_NO_MORE_ITEMS
                        return
                    checked(status)
                    try:
                        yield record
                    finally:
                        self.close(record)
            iterator = records()
            try:
                yield iterator
            finally:
                iterator.close()
        finally:
            self.close(view)

    def rows(self, query, types):
        rows = []
        with self.records(query) as records:
            for record in records:
                row = []
                for column, kind in enumerate(types, 1):
                    if kind is int:
                        row.append(self.integer(record, column))
                    else:
                        # All queried identity fields are short, fixed MSI names.
                        buffer, size = C.create_unicode_buffer(1024), U32(1024)
                        checked(self.string(record, column, buffer, C.byref(size)))
                        row.append(buffer.value)
                rows.append(tuple(row))
                if len(rows) > 1:
                    raise RuntimeError('Windows ACP MSI identity contains extra rows')
        return rows

    def template(self):
        handle = U32()
        checked(self.summary_open(self.handle, None, 0, C.byref(handle)))
        try:
            buffer, size, kind, integer = C.create_unicode_buffer(128), U32(128), U32(), C.c_int32()
            # PID_TEMPLATE = 7. A zero update count keeps summary data read-only.
            checked(self.summary_get(handle, 7, C.byref(kind), C.byref(integer), None,
                                     buffer, C.byref(size)))
            if kind.value != 30:  # VT_LPSTR, converted by the W API.
                raise RuntimeError('Windows ACP MSI template type mismatch')
            return buffer.value
        finally:
            self.close(handle)

    def cabinet(self, name, output, expected_size):
        # The caller has validated this identifier; never follow external media.
        query = "SELECT `Data` FROM `_Streams` WHERE `Name` = '" + name + "'"
        with self.records(query) as records:
            record = next(records, None)
            if record is None:
                raise RuntimeError('Windows ACP MSI embedded cabinet is missing')
            with output.open('xb') as destination:
                total, buffer = 0, C.create_string_buffer(256 * 1024)
                while True:
                    size = U32(C.sizeof(buffer))
                    checked(self.read(record, 1, buffer, C.byref(size)))
                    if size.value == 0:
                        break
                    total += size.value
                    if total > expected_size:
                        raise RuntimeError('Windows ACP MSI cabinet exceeds the reviewed size')
                    destination.write(buffer.raw[:size.value])
            if total != expected_size or next(records, None) is not None:
                raise RuntimeError('Windows ACP MSI cabinet size or row count mismatch')


def cabinet_identity(path, recipe):
    """Reject spanning cabinets and any extra member before asking SetupAPI to extract."""
    with path.open('rb') as source:
        header = source.read(36)
        if len(header) != 36:
            raise RuntimeError('Windows ACP MSI cabinet header mismatch')
        magic, r1, size, r2, offset, r3, minor, major, folders, files, flags, set_id, index = (
            struct.unpack('<4sIIIIIBBHHHHH', header))
        if (magic != b'MSCF' or size != recipe['cabinet_size'] or any((r1, r2, r3, flags, set_id, index))
                or (minor, major, folders, files, offset) != (3, 1, 1, 1, 44)):
            raise RuntimeError('Windows ACP MSI cabinet layout mismatch')
        source.seek(offset)
        metadata = source.read(16)
        if len(metadata) != 16:
            raise RuntimeError('Windows ACP MSI cabinet member is missing')
        length, start, folder, _, _, attributes = struct.unpack('<IIHHHH', metadata)
        name = source.read(len(recipe['member']) + 1)
        if (length != recipe['file_size'] or start != 0 or folder != 0 or attributes != 0x20
                or name != recipe['member'].encode('ascii') + b'\0'):
            raise RuntimeError('Windows ACP MSI cabinet member identity mismatch')


def extract_cabinet(cabinet, destination, recipe):
    class CabinetFile(C.Structure):
        _fields_ = [('name', C.c_wchar_p), ('size', U32), ('error', U32),
                    ('date', U16), ('time', U16), ('attributes', U16),
                    ('target', C.c_wchar * 260)]

    class FilePaths(C.Structure):
        _fields_ = [('target', C.c_wchar_p), ('source', C.c_wchar_p), ('error', U32), ('flags', U32)]

    if not destination.is_absolute() or len(str(destination).encode('utf-16le')) // 2 >= 260:
        raise RuntimeError('Windows ACP MSI private extraction path is too long or relative')
    if destination.exists() or destination.is_symlink():
        raise RuntimeError('Windows ACP MSI extraction target already exists')
    seen, completed, failures = [], [], []

    def notify(_context, notification, param1, _param2):
        try:
            if notification == 0x10:  # SPFILENOTIFY_CABINETINFO
                return 0
            if notification == 0x11:  # SPFILENOTIFY_FILEINCABINET
                info = C.cast(param1, C.POINTER(CabinetFile)).contents
                if (seen or info.name != recipe['member'] or info.size != recipe['file_size']
                        or info.error or info.attributes != 0x20):
                    raise RuntimeError('Windows ACP MSI extraction member mismatch')
                seen.append(info.name)
                info.target = str(destination)
                return 1  # FILEOP_DOIT, using only our fixed private target.
            if notification == 0x13:  # SPFILENOTIFY_FILEEXTRACTED
                info = C.cast(param1, C.POINTER(FilePaths)).contents
                if not seen or completed or info.error or info.target != str(destination):
                    raise RuntimeError('Windows ACP MSI extraction result mismatch')
                completed.append(True)
                return 0
            # In particular reject SPFILENOTIFY_NEEDNEWCABINET, no external paths.
            raise RuntimeError('Windows ACP MSI unexpected cabinet notification')
        except Exception as error:
            failures.append(error)
            return 0 if notification == 0x11 else 13  # FILEOP_ABORT / ERROR_INVALID_DATA

    callback_type = C.WINFUNCTYPE(U32, PTR, U32, C.c_size_t, C.c_size_t)
    callback = callback_type(notify)
    iterate = bind(dll('setupapi.dll'), 'SetupIterateCabinetW',
                   [C.c_wchar_p, U32, callback_type, PTR], C.c_int)
    success = iterate(str(cabinet), 0, callback, None)
    if failures:
        raise failures[0]
    if not success or len(seen) != 1 or len(completed) != 1:
        raise RuntimeError('Windows ACP MSI cabinet extraction failed')


def verify_pe(path, architecture):
    with path.open('rb') as source:
        dos = source.read(64)
        if len(dos) != 64 or dos[:2] != b'MZ':
            raise RuntimeError('Windows ACP MSI payload is not a PE executable')
        offset = struct.unpack_from('<I', dos, 60)[0]
        if offset < 64:
            raise RuntimeError('Windows ACP MSI PE header offset is invalid')
        source.seek(offset)
        pe = source.read(26)
    machine = {'x86_64': 0x8664, 'aarch64': 0xaa64}.get(architecture)
    if (len(pe) != 26 or pe[:4] != b'PE\0\0' or struct.unpack_from('<H', pe, 4)[0] != machine
            or pe[24:26] != b'\x0b\x02' or struct.unpack_from('<H', pe, 22)[0] & 0x2002 != 2):
        raise RuntimeError('Windows ACP MSI PE identity mismatch')


def extract(archive, runtime, contract, architecture):
    recipe = contract['msi']
    # These are literal database/member names, never install paths or SQL fragments.
    for name in (recipe['cabinet'], recipe['member'], contract['bin']):
        if not re.fullmatch(r'[A-Za-z0-9_-][A-Za-z0-9_.-]*', name) or name.endswith('.'):
            raise RuntimeError('Windows ACP MSI identity name is invalid')
    if (contract['archive_format'] != 'msi' or contract['files'].keys() != {contract['bin']}
            or contract.get('cli_local') or contract.get('session_model')
            or recipe['template'] != {'x86_64': 'x64;1033', 'aarch64': 'Arm64;1033'}.get(architecture)):
        raise RuntimeError('Windows ACP MSI contract mismatch')
    metadata = runtime.lstat()
    if (not stat.S_ISDIR(metadata.st_mode) or getattr(metadata, 'st_file_attributes', 0) & 0x400
            or runtime.is_symlink() or any(runtime.iterdir())):
        raise RuntimeError('Windows ACP MSI runtime must be an empty private stage')
    cabinet = archive.parent / recipe['cabinet']
    destination = runtime / contract['bin']
    with locked_input(archive) as handle:
        verify_file(archive, contract['archive_size'], contract['archive_sha256'])
        verify_signature(archive, handle)
        with Database(archive) as database:
            if (database.rows("SELECT `Value` FROM `Property` WHERE `Property` = 'ProductVersion'", (str,))
                    != [(recipe['product_version'],)] or database.template() != recipe['template']):
                raise RuntimeError('Windows ACP MSI product identity mismatch')
            if database.rows('SELECT `DiskId`, `LastSequence`, `Cabinet` FROM `Media`', (int, int, str)) != [
                    (1, 1, '#' + recipe['cabinet'])]:
                raise RuntimeError('Windows ACP MSI media identity mismatch')
            if database.rows('SELECT `File`, `FileName`, `FileSize`, `Sequence`, `Attributes` FROM `File`',
                             (str, str, int, int, int)) != [
                    (recipe['member'], contract['bin'], recipe['file_size'], 1, 512)]:
                raise RuntimeError('Windows ACP MSI file identity mismatch')
            database.cabinet(recipe['cabinet'], cabinet, recipe['cabinet_size'])
        with locked_input(cabinet):
            verify_file(cabinet, recipe['cabinet_size'], recipe['cabinet_sha256'])
            cabinet_identity(cabinet, recipe)
            extract_cabinet(cabinet, destination, recipe)
        verify_file(destination, recipe['file_size'], contract['files'][contract['bin']])
        verify_pe(destination, architecture)
