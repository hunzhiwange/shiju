"""Exercise the production fixed-archive link conversion without vendor code."""

import gzip
import hashlib
import importlib.util
import io
import os
from pathlib import Path
import shutil
import subprocess
import tarfile
import tempfile
import unittest
from unittest.mock import patch

INSTALLER = (Path(__file__).resolve().parents[2] /
             "crates/libs/acp-agent-registry/src/managed_runtime/windows_tar.py")
SPEC = importlib.util.spec_from_file_location("cortex_windows_tar", INSTALLER)
TAR = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(TAR)
ROOT = "coco-1.2.46+175654.6f8561fd271f-windows-arm64"
LINK = "node_modules/@playwright/mcp/node_modules/.bin/playwright-core"
SOURCE = "node_modules/@playwright/mcp/node_modules/playwright-core/cli.js"
PROGRAM = SOURCE.removesuffix("cli.js") + "lib/program.js"
CLI = b"require('./lib/program');\n"
PROGRAM_BYTES = b"console.log(__filename);\n"
LINKS = {LINK: {"type": "symlink", "target": "../playwright-core/cli.js", "source": SOURCE}}


def archive_bytes(entries):
    output = io.BytesIO()
    with tarfile.open(fileobj=output, mode="w", format=tarfile.GNU_FORMAT) as archive:
        for name, kind, content in entries:
            member = tarfile.TarInfo(ROOT + '/' + name)
            member.type = kind
            if kind in (tarfile.REGTYPE, tarfile.AREGTYPE):
                member.size = len(content)
                archive.addfile(member, io.BytesIO(content))
            else:
                member.linkname = content if kind in (tarfile.SYMTYPE, tarfile.LNKTYPE) else ''
                archive.addfile(member)
    return output.getvalue()


class CortexWindowsTarTests(unittest.TestCase):
    def entries(self):
        # Link precedes its target and both names require GNU long-name headers.
        return [(LINK, tarfile.SYMTYPE, LINKS[LINK]['target']),
                (SOURCE, tarfile.REGTYPE, CLI), (PROGRAM, tarfile.REGTYPE, PROGRAM_BYTES),
                ('bundled_web/empty', tarfile.DIRTYPE, '')]

    def stage(self, entries=None, *, inputs=None, links=None, raw=None):
        directory = Path(self.enterContext(tempfile.TemporaryDirectory())).resolve()
        archive = directory / 'artifact.tar.gz'
        data = archive_bytes(self.entries() if entries is None else entries) if raw is None else raw
        archive.write_bytes(gzip.compress(data))
        runtime = directory / 'runtime'
        runtime.mkdir()
        if inputs is None:
            inputs = {LINK: hashlib.sha256(TAR.PLAYWRIGHT_FORWARD).hexdigest(),
                      SOURCE: hashlib.sha256(CLI).hexdigest(),
                      PROGRAM: hashlib.sha256(PROGRAM_BYTES).hexdigest()}
        TAR.extract(archive, runtime, inputs, ROOT, len(data), LINKS if links is None else links,
                    ['bundled_web/empty'])
        return runtime

    def test_pinned_link_is_regular_forwarder_and_original_module_stays_in_place(self):
        runtime = self.stage()
        self.assertEqual((runtime / LINK).read_bytes(), TAR.PLAYWRIGHT_FORWARD)
        self.assertFalse((runtime / LINK).is_symlink())
        self.assertEqual((runtime / SOURCE).read_bytes(), CLI)
        self.assertTrue((runtime / 'bundled_web/empty').is_dir())
        self.assertEqual({p.relative_to(runtime).as_posix() for p in runtime.rglob('*') if p.is_file()},
                         {LINK, SOURCE, PROGRAM})

    @unittest.skipUnless(shutil.which('node'), 'Node is required for the forwarding semantics check')
    def test_forwarding_retains_original_relative_require_resolution(self):
        runtime = self.stage()
        result = subprocess.run([shutil.which('node'), str(runtime / LINK)],
                                cwd=runtime.parent, check=True, capture_output=True, text=True)
        self.assertEqual(Path(result.stdout.strip()), runtime / PROGRAM)

    def test_rejects_changed_link_type_target_or_regular_replacement(self):
        for kind, content in [(tarfile.LNKTYPE, LINKS[LINK]['target']),
                              (tarfile.SYMTYPE, '/outside.js'),
                              (tarfile.SYMTYPE, '../../../../outside.js'),
                              (tarfile.SYMTYPE, SOURCE),
                              (tarfile.REGTYPE, TAR.PLAYWRIGHT_FORWARD)]:
            with self.subTest(kind=kind, content=content), self.assertRaises(RuntimeError):
                self.stage([(LINK, kind, content), *self.entries()[1:]])

    def test_rejects_dangling_cyclic_or_unpinned_link_contract(self):
        for field, value in [('source', LINK), ('source', 'missing.js'),
                             ('target', '../.bin/playwright-core'), ('type', 'hardlink')]:
            links = {LINK: {**LINKS[LINK], field: value}}
            with self.subTest(field=field, value=value), self.assertRaisesRegex(RuntimeError, 'CLI link'):
                self.stage(links=links)
        with self.assertRaisesRegex(RuntimeError, 'missing a reviewed file'):
            self.stage([entry for entry in self.entries() if entry[0] != SOURCE])

    def test_rejects_target_tampering_undeclared_and_duplicate_entries(self):
        changed = [(SOURCE, tarfile.REGTYPE, b"require('unreviewed');"), *self.entries()[2:]]
        with self.assertRaisesRegex(RuntimeError, 'Changed.*CLI target'):
            self.stage([self.entries()[0], *changed])
        for addition in [(LINK, tarfile.SYMTYPE, LINKS[LINK]['target']),
                         ('node_modules/extra.js', tarfile.REGTYPE, b'evil'),
                         ('bundled_web/empty/extra.js', tarfile.REGTYPE, b'evil'),
                         ('elsewhere', tarfile.SYMTYPE, '../outside')]:
            with self.subTest(addition=addition), self.assertRaises(RuntimeError):
                self.stage([*self.entries(), addition])

    def test_rejects_long_name_override_or_dangling_metadata(self):
        data = bytearray(archive_bytes(self.entries()))
        # First GNU long-name payload may name only a declared exact member.
        data[512] = ord('/')
        with self.assertRaisesRegex(RuntimeError, 'long name'):
            self.stage(raw=bytes(data))
        data = archive_bytes(self.entries())
        # Keep the long name, then replace its associated truncated header by
        # an unrelated valid one. This must not rename that unreviewed entry.
        unrelated = tarfile.TarInfo('unrelated').tobuf(format=tarfile.GNU_FORMAT)
        altered = data[:1024] + unrelated + data[1536:]
        with self.assertRaisesRegex(RuntimeError, 'long name'):
            self.stage(raw=altered)
        with self.assertRaisesRegex(RuntimeError, 'Dangling.*long name'):
            self.stage(raw=data[:1024] + bytes(1024))

    def test_materialization_refuses_preexisting_destination_and_redirected_target(self):
        runtime = self.stage()
        inputs = {LINK: hashlib.sha256(TAR.PLAYWRIGHT_FORWARD).hexdigest(),
                  SOURCE: hashlib.sha256(CLI).hexdigest()}
        with self.assertRaises(FileExistsError):
            TAR.materialize_links(runtime, inputs, LINKS)
        self.assertEqual((runtime / LINK).read_bytes(), TAR.PLAYWRIGHT_FORWARD)
        source = runtime / SOURCE
        source.unlink()
        try:
            source.symlink_to(runtime / PROGRAM)
        except OSError:
            self.skipTest('Creating filesystem symlinks requires OS permission')
        with self.assertRaisesRegex(RuntimeError, 'Redirected'):
            TAR.materialize_links(runtime, inputs, LINKS)

    def test_materialization_rejects_same_content_target_replacement_during_open(self):
        runtime = self.stage()
        (runtime / LINK).unlink()
        source = runtime / SOURCE
        replacement = runtime / 'replacement.js'
        replacement.write_bytes(CLI)
        inputs = {LINK: hashlib.sha256(TAR.PLAYWRIGHT_FORWARD).hexdigest(),
                  SOURCE: hashlib.sha256(CLI).hexdigest()}
        original_open = Path.open

        def replaced_open(path, *args, **kwargs):
            if path == source and args == ('rb',):
                os.replace(replacement, source)
            return original_open(path, *args, **kwargs)

        with patch.object(Path, 'open', replaced_open), self.assertRaisesRegex(RuntimeError, 'Replaced'):
            TAR.materialize_links(runtime, inputs, LINKS)
        self.assertFalse((runtime / LINK).exists())


if __name__ == '__main__':
    unittest.main()
