"""Offline security boundaries for the fixed Ubuntu data-only closure reader."""
import base64
import hashlib
import importlib.util
from io import BytesIO
import json
from pathlib import Path
import tarfile
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, patch

ASSETS = Path(__file__).resolve().parents[2] / "patches/acp-model-source/auggie"
spec = importlib.util.spec_from_file_location("auggie_ubuntu_closure", ASSETS / "ubuntu-closure.py")
closure = importlib.util.module_from_spec(spec)
spec.loader.exec_module(closure)


class SignatureTests(unittest.TestCase):
    def test_official_fixed_key_authenticates_the_frozen_jammy_release(self):
        key = (ASSETS / "ubuntu-closure-key.asc").read_bytes()
        release = (ASSETS / "ubuntu-closure-jammy-updates.InRelease").read_bytes()
        signed = closure.verify_inrelease(release, key)
        self.assertEqual(closure.fields(signed)["Origin"], "Ubuntu")
        pins = json.loads((ASSETS / "ubuntu-closure.json").read_text())
        for arch in ("x64", "arm64"):
            target = pins["targets"][arch]
            index = closure.release_index(signed, target["debian_arch"])
            for name in ("sha256", "size", "path"):
                self.assertEqual(index[name], target["index"][name])

    def test_modified_cleartext_or_rsa_signature_is_rejected(self):
        key = (ASSETS / "ubuntu-closure-key.asc").read_bytes()
        release = (ASSETS / "ubuntu-closure-jammy-updates.InRelease").read_bytes()
        with self.assertRaisesRegex(ValueError, "signature"):
            closure.verify_inrelease(release.replace(b"Origin: Ubuntu", b"Origin: Forged"), key)
        start = release.index(b"-----BEGIN PGP SIGNATURE-----")
        raw = bytearray(closure.unarmor(release[start:]))
        raw[-1] ^= 1
        forged = (release[:start] + b"-----BEGIN PGP SIGNATURE-----\n\n"
                  + base64.b64encode(raw) + b"\n-----END PGP SIGNATURE-----\n")
        with self.assertRaisesRegex(ValueError, "RSA signature"):
            closure.verify_inrelease(forged, key)

    def test_other_public_key_packets_cannot_replace_the_fingerprint_anchor(self):
        key = bytearray(closure.unarmor((ASSETS / "ubuntu-closure-key.asc").read_bytes()))
        key[20] ^= 1
        with self.assertRaisesRegex(ValueError, "pinned Ubuntu archive key"):
            closure.archive_key(key)
        with self.assertRaises(ValueError):
            closure.fields(b"Origin: Ubuntu\nOrigin: Forged\n")


class ArtifactTests(unittest.TestCase):
    def test_zstd_bound_is_checked_before_allocating_or_decoding(self):
        library = SimpleNamespace(ZSTD_decompressBound=Mock(return_value=129 * 1024 * 1024),
                                  ZSTD_decompress=Mock(), ZSTD_isError=Mock(return_value=0))
        with patch.object(Path, "is_file", return_value=True), \
                patch.object(closure.ctypes, "CDLL", return_value=library):
            with self.assertRaisesRegex(ValueError, "bounded reader"):
                closure.decompress_zstd(b"frame")
            library.ZSTD_decompress.assert_not_called()

    def test_bad_cache_digest_and_symlink_never_fall_back_to_network(self):
        with tempfile.TemporaryDirectory() as directory:
            cache = Path(directory)
            data = b"reviewed data"
            pin = {"sha256": hashlib.sha256(data).hexdigest(), "size": len(data), "url": "https://unused.invalid"}
            path = cache / pin["sha256"]
            path.write_bytes(data)
            with patch.object(closure, "urlopen") as network:
                self.assertEqual(closure.fetch(pin, cache), data)
                path.write_bytes(b"modified")
                with self.assertRaisesRegex(ValueError, "cache digest"):
                    closure.fetch(pin, cache)
                path.unlink()
                path.symlink_to(cache / "outside")
                with self.assertRaisesRegex(ValueError, "cache"):
                    closure.fetch(pin, cache)
                network.assert_not_called()

    def test_archive_links_resolve_only_within_the_package(self):
        members = {"usr/lib/libx.so.1": {"link": "libx.so.1.2", "hardlink": False},
                   "usr/lib/libx.so.1.2": {"data": b"library"}}
        self.assertEqual(closure.resolve_member(members, "usr/lib/libx.so.1"),
                         ("usr/lib/libx.so.1.2", b"library"))
        members["usr/lib/libx.so.1"]["link"] = "../../../outside"
        with self.assertRaisesRegex(ValueError, "Escaping"):
            closure.resolve_member(members, "usr/lib/libx.so.1")
        members["usr/lib/libx.so.1"]["link"] = "libx.so.1"
        with self.assertRaisesRegex(ValueError, "circular"):
            closure.resolve_member(members, "usr/lib/libx.so.1")

    def test_debian_reader_rejects_traversal_and_does_not_execute_scripts(self):
        output = BytesIO()
        with tarfile.open(fileobj=output, mode="w:xz") as archive:
            member = tarfile.TarInfo("../outside")
            member.size = 1
            archive.addfile(member, BytesIO(b"x"))
        payload = output.getvalue()
        header = ("data.tar.xz/".ljust(16) + "0".ljust(12) + "0".ljust(6)
                  + "0".ljust(6) + "100644".ljust(8) + str(len(payload)).ljust(10) + "`\n").encode()
        package = b"!<arch>\n" + header + payload + (b"\n" if len(payload) % 2 else b"")
        with patch("subprocess.run") as process:
            with self.assertRaisesRegex(ValueError, "Unsafe"):
                closure.deb_members(package)
            process.assert_not_called()


class AbiTests(unittest.TestCase):
    def elf(self, *, needed=(), requires=None, defines=(), imports=(), exports=(), rpaths=()):
        return SimpleNamespace(needed=list(needed), version_needs=requires or {},
                               version_definitions=set(defines), imports=set(imports),
                               exports=set(exports), default_exports=set(exports),
                               import_versions={}, export_versions={name: {None} for name in exports},
                               rpaths=list(rpaths))

    def test_recursive_dependency_symbol_and_version_closure_is_required(self):
        libc = self.elf(defines=["GLIBC_2.35"], exports=["function"])
        node = self.elf(needed=["libc.so.6"], requires={"libc.so.6": {"GLIBC_2.35"}}, imports=["function"])
        closure.check_closure({"libc.so.6": libc}, {"node": node})
        with self.assertRaisesRegex(ValueError, "DT_NEEDED"):
            closure.check_closure({}, {"node": node})
        libc.version_definitions.clear()
        with self.assertRaisesRegex(ValueError, "ELF version"):
            closure.check_closure({"libc.so.6": libc}, {"node": node})
        libc.version_definitions.add("GLIBC_2.35")
        libc.exports.clear()
        libc.default_exports.clear()
        with self.assertRaisesRegex(ValueError, "strong ELF imports"):
            closure.check_closure({"libc.so.6": libc}, {"node": node})
        with self.assertRaisesRegex(ValueError, "search path"):
            closure.check_closure({"libc.so.6": self.elf(rpaths=["/host/lib"])}, {})

    def test_a_version_tag_on_another_symbol_does_not_satisfy_the_import(self):
        libc = self.elf(defines=["GLIBC_2.35"], exports=["function"])
        libc.export_versions = {"function": {"GLIBC_2.34"}}
        node = self.elf(needed=["libc.so.6"], requires={"libc.so.6": {"GLIBC_2.35"}}, imports=["function"])
        node.import_versions = {"function": {("libc.so.6", "GLIBC_2.35")}}
        with self.assertRaisesRegex(ValueError, "symbol version"):
            closure.check_closure({"libc.so.6": libc}, {"node": node})
        libc.export_versions["function"].add("GLIBC_2.35")
        closure.check_closure({"libc.so.6": libc}, {"node": node})

    def test_foreign_architecture_is_rejected_before_any_fetch(self):
        with patch.object(closure, "fetch") as fetch:
            with self.assertRaisesRegex(ValueError, "architecture"):
                closure.stage_libraries("riscv64", Path("unused"), Path("unused"))
            fetch.assert_not_called()
