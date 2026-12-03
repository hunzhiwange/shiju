"""Production MSI install path with fixed data fixtures and mocked OS APIs only."""

import ast
from contextlib import contextmanager
import ctypes as C
import hashlib
import io
import json
from pathlib import Path
import struct
import sys
import tempfile
import time
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, patch
import urllib.request

SOURCE = Path(__file__).resolve().parents[2] / 'crates/libs/acp-agent-registry/src/managed_runtime'
sys.path.insert(0, str(SOURCE))
import windows_msi as msi


def sha(data):
    return hashlib.sha256(data).hexdigest()


def fixture():
    pe = bytearray(128)
    pe[:2], pe[60:64] = b'MZ', struct.pack('<I', 64)
    pe[64:70] = b'PE\0\0' + struct.pack('<H', 0x8664)
    pe[86:90] = struct.pack('<HH', 2, 0x20b)
    pe = bytes(pe)
    cab = (struct.pack('<4sIIIIIBBHHHHH', b'MSCF', 0, 71, 0, 44, 0, 3, 1, 1, 1, 0, 0, 0)
           + bytes(8) + struct.pack('<IIHHHH', len(pe), 0, 0, 0, 0, 0x20) + b'KiroCliExe\0')
    archive = b'signed MSI fixture'
    contract = json.loads((SOURCE / 'windows/kiro.json').read_text())['x86_64']
    contract['archive_size'], contract['archive_sha256'] = len(archive), sha(archive)
    contract['files']['kiro-cli.exe'] = sha(pe)
    contract['msi'].update(cabinet_size=len(cab), cabinet_sha256=sha(cab), file_size=len(pe))
    return contract, archive, cab, pe


class Response(io.BytesIO):
    def __init__(self, data):
        super().__init__(data)
        self.headers = {'Content-Length': str(len(data))}


def installer_namespace(assets, runtime, contract):
    (assets / 'contract.json').write_text(json.dumps({'key': 'kiro', 'x86_64': contract}))
    path = SOURCE / 'install.py'
    tree = ast.parse(path.read_text())
    functions = ast.Module(body=[node for node in tree.body if isinstance(node, ast.FunctionDef)
                                and node.name in ('copy_download', 'digest', 'install_windows_native')],
                           type_ignores=[])
    namespace = dict(assets=assets, runtime=runtime, agent='kiro', json=json, hashlib=hashlib,
                     os=SimpleNamespace(name='nt'), sys=sys, time=time)
    exec(compile(functions, str(path), 'exec'), namespace)
    return namespace


class KiroMsiInstallTests(unittest.TestCase):
    def install(self, change=None, *, trust_error=False, extracted=None):
        contract, archive, cab, pe = fixture()
        if change:
            change(contract)
        root = Path(self.enterContext(tempfile.TemporaryDirectory())).resolve()
        assets, runtime = root / 'assets', root / 'runtime'
        assets.mkdir()
        namespace = installer_namespace(assets, runtime, contract)
        trace = self.trace = []

        @contextmanager
        def locked(path):
            self.assertIn(path.name, ('artifact.msi', 'cab1.cab'))
            trace.append('lock')
            yield 77
            trace.append('unlock')

        def trust(path, handle):
            self.assertEqual(handle, 77)
            self.assertEqual(path.read_bytes(), archive)
            trace.append('trust')
            if trust_error:
                raise RuntimeError('untrusted signature')

        class Database:
            def __init__(self, path):
                trace.append('database')
            def __enter__(self):
                return self
            def __exit__(self, *_):
                trace.append('close_database')
            def rows(self, query, types):
                if 'Property' in query:
                    return [('3.0.0.0',)]
                if 'Media' in query:
                    return [(1, 1, '#cab1.cab')]
                return [('KiroCliExe', 'kiro-cli.exe', len(pe), 1, 512)]
            def template(self):
                return 'x64;1033'
            def cabinet(self, name, destination, size):
                trace.append('cabinet')
                with destination.open('xb') as stream:
                    stream.write(cab)

        def extract(cabinet, destination, recipe):
            trace.append('extract')
            self.assertEqual(cabinet.read_bytes(), cab)
            destination.write_bytes(pe if extracted is None else extracted)

        self.database = Database
        opener = Mock()
        opener.open.return_value = Response(archive)
        with patch('urllib.request.build_opener', return_value=opener), \
                patch.object(msi, 'locked_input', locked), patch.object(msi, 'verify_signature', trust), \
                patch.object(msi, 'Database', Database), patch.object(msi, 'extract_cabinet', extract), \
                patch('subprocess.run', side_effect=AssertionError('no install actions or shell')):
            namespace['install_windows_native']('x86_64')
        return runtime, contract

    def test_production_download_reads_signed_database_and_publishes_only_pinned_pe(self):
        runtime, contract = self.install()
        self.assertEqual(self.trace, ['lock', 'trust', 'database', 'cabinet', 'close_database',
                                     'lock', 'extract', 'unlock', 'unlock'])
        self.assertEqual([p.name for p in runtime.iterdir()], ['kiro-cli.exe'])
        self.assertEqual(sha((runtime / 'kiro-cli.exe').read_bytes()), contract['files']['kiro-cli.exe'])

    def test_signature_failure_precedes_database_or_extraction(self):
        with self.assertRaisesRegex(RuntimeError, 'untrusted signature'):
            self.install(trust_error=True)
        self.assertEqual(self.trace, ['lock', 'trust'])

    def test_download_length_or_digest_failure_precedes_native_calls(self):
        for field, value in [('archive_size', 1), ('archive_sha256', '0' * 64)]:
            with self.subTest(field=field), self.assertRaisesRegex(RuntimeError, 'size mismatch|checksum mismatch'):
                self.install(lambda contract: contract.update({field: value}))
            self.assertEqual(self.trace, [])

    def test_product_media_member_size_and_cabinet_digest_are_bound(self):
        for field, value, reason in [
            ('product_version', '4.0.0.0', 'product identity'),
            ('cabinet', 'other.cab', 'media identity'),
            ('member', 'OtherExe', 'file identity'),
            ('file_size', 129, 'file identity'),
            ('cabinet_sha256', '0' * 64, 'checksum mismatch'),
        ]:
            with self.subTest(field=field), self.assertRaisesRegex(RuntimeError, reason):
                self.install(lambda contract: contract['msi'].update({field: value}))
            self.assertNotIn('extract', self.trace)

    def test_arm64_paths_and_model_flags_cannot_reuse_x64_recipe(self):
        cases = [lambda c: c['msi'].update(template='Arm64;1033'),
                 lambda c: c['msi'].update(cabinet='../outside.cab'),
                 lambda c: c['msi'].update(member="name' OR 1=1"),
                 lambda c: c.update(cli_local=True), lambda c: c.update(session_model=True)]
        for change in cases:
            with self.subTest(change=change), self.assertRaises(RuntimeError):
                self.install(change)
            self.assertEqual(self.trace, [])

    def test_wrong_extracted_bytes_or_architecture_never_succeed(self):
        _, _, _, pe = fixture()
        with self.assertRaisesRegex(RuntimeError, 'checksum mismatch'):
            self.install(extracted=pe[:-1] + b'X')
        arm = bytearray(pe)
        arm[68:70] = struct.pack('<H', 0xaa64)
        def pin_wrong_arch(contract):
            contract['files']['kiro-cli.exe'] = sha(arm)
        with self.assertRaisesRegex(RuntimeError, 'PE identity'):
            self.install(pin_wrong_arch, extracted=arm)

    def test_cabinet_header_rejects_extra_members_spanning_and_name_redirection(self):
        contract, _, cab, _ = fixture()
        root = Path(self.enterContext(tempfile.TemporaryDirectory())).resolve()
        path = root / 'input.cab'
        path.write_bytes(cab)
        msi.cabinet_identity(path, contract['msi'])
        for offset, replacement in [(28, b'\x02\0'), (30, b'\x01\0'), (34, b'\x01\0'),
                                    (60, b'../outside'), (48, b'\x01\0\0\0')]:
            changed = bytearray(cab)
            changed[offset:offset + len(replacement)] = replacement
            path.write_bytes(changed)
            with self.subTest(offset=offset), self.assertRaises(RuntimeError):
                msi.cabinet_identity(path, contract['msi'])


class NativeReadOnlyApiTests(unittest.TestCase):
    def test_stream_read_is_bounded_and_releases_records_on_success_or_failure(self):
        for expected, payload in [(4, b'CAB!'), (3, b'CAB!'), (5, b'CAB!')]:
            root = Path(self.enterContext(tempfile.TemporaryDirectory())).resolve()
            database = msi.Database.__new__(msi.Database)
            database.handle = msi.U32(80)
            closed, queries = [], []
            fetched = iter([0, 259])
            chunks = iter([payload, b''])

            def view(_handle, query, output):
                queries.append(query)
                output._obj.value = 81
                return 0

            def fetch(_handle, output):
                output._obj.value = 82
                return next(fetched)

            def read(_record, field, buffer, length):
                self.assertEqual(field, 1)
                block = next(chunks)
                C.memmove(buffer, block, len(block))
                length._obj.value = len(block)
                return 0

            database.view, database.fetch, database.read = view, fetch, read
            database.execute = lambda _view, parameter: 0 if parameter == 0 else 13
            database.close = lambda handle: closed.append(handle.value)
            with self.subTest(expected=expected):
                if expected == len(payload):
                    database.cabinet('cab1.cab', root / 'output.cab', expected)
                    self.assertEqual((root / 'output.cab').read_bytes(), payload)
                else:
                    with self.assertRaisesRegex(RuntimeError, 'exceeds|size or row count'):
                        database.cabinet('cab1.cab', root / 'output.cab', expected)
            self.assertEqual(closed, [82, 81])
            self.assertEqual(queries, ["SELECT `Data` FROM `_Streams` WHERE `Name` = 'cab1.cab'"])

    def test_database_uses_readonly_mode_and_closes_handle(self):
        opened, closed = [], []
        def open_database(path, mode, output):
            opened.append((path, mode))
            output._obj.value = 81
            return 0
        functions = {}
        def fake_bind(_library, name, _args, _result=msi.U32):
            if name == 'MsiOpenDatabaseW':
                return open_database
            if name == 'MsiCloseHandle':
                return lambda handle: closed.append(handle.value)
            functions[name] = Mock(side_effect=AssertionError('unexpected MSI API'))
            return functions[name]
        with patch.object(msi, 'dll', return_value=object()), patch.object(msi, 'bind', fake_bind):
            with msi.Database(Path('fixed.msi')):
                pass
        self.assertEqual(opened, [('fixed.msi', None)])
        self.assertEqual(closed, [81])
        self.assertFalse(any('Install' in name or 'Action' in name for name in functions))

    def test_trust_requires_zero_status_and_always_closes_state(self):
        for status in [0, 1, -2146762496]:
            calls = []
            def verify(_window, _action, raw_data):
                data = raw_data._obj
                calls.append((data.action, data.ui, data.revocation, data.file.contents.file))
                return status
            with self.subTest(status=status), patch.object(msi, 'dll', return_value=object()), \
                    patch.object(msi, 'bind', return_value=verify):
                if status == 0:
                    msi.verify_signature(Path('fixed.msi'), 77)
                else:
                    with self.assertRaisesRegex(RuntimeError, 'Authenticode trust'):
                        msi.verify_signature(Path('fixed.msi'), 77)
            self.assertEqual(calls, [(1, 2, 1, 77), (2, 2, 1, 77)])

    def test_cabinet_callbacks_extract_one_fixed_target_and_reject_external_cabinets(self):
        contract, _, _, pe = fixture()
        root = Path(self.enterContext(tempfile.TemporaryDirectory())).resolve()
        target = root / 'kiro-cli.exe'
        for mode in ['ok', 'duplicate', 'traversal', 'extra_cabinet', 'bad_result', 'no_result']:
            target.unlink(missing_ok=True)
            def iterate(_cab, _reserved, callback, _context):
                class File(C.Structure):
                    _fields_ = [('name', C.c_wchar_p), ('size', msi.U32), ('error', msi.U32),
                                ('date', msi.U16), ('time', msi.U16), ('attributes', msi.U16),
                                ('target', C.c_wchar * 260)]
                class Paths(C.Structure):
                    _fields_ = [('target', C.c_wchar_p), ('source', C.c_wchar_p),
                                ('error', msi.U32), ('flags', msi.U32)]
                info = File()
                info.name = '../outside' if mode == 'traversal' else 'KiroCliExe'
                info.size, info.attributes = len(pe), 0x20
                if mode == 'extra_cabinet':
                    return not callback(None, 0x12, 0, 0)
                if callback(None, 0x11, C.addressof(info), 0) != 1:
                    return 0
                self.assertEqual(info.target, str(target))
                if mode == 'duplicate':
                    return callback(None, 0x11, C.addressof(info), 0)
                target.write_bytes(pe)
                if mode != 'no_result':
                    paths = Paths(str(target), 'KiroCliExe', int(mode == 'bad_result'), 0)
                    callback(None, 0x13, C.addressof(paths), 0)
                return 1
            with self.subTest(mode=mode), patch.object(C, 'WINFUNCTYPE', C.CFUNCTYPE, create=True), \
                    patch.object(msi, 'dll', return_value=object()), patch.object(msi, 'bind', return_value=iterate):
                if mode == 'ok':
                    msi.extract_cabinet(root / 'cab1.cab', target, contract['msi'])
                    self.assertEqual(target.read_bytes(), pe)
                else:
                    with self.assertRaises(RuntimeError):
                        msi.extract_cabinet(root / 'cab1.cab', target, contract['msi'])
