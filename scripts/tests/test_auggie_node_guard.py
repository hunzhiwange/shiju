"""Static guard artifact tests. Kernel enforcement needs the Linux integration run."""

import hashlib
import importlib.util
import json
from pathlib import Path
import struct
import unittest

ASSETS = Path(__file__).resolve().parents[2] / "patches/acp-model-source/auggie"
spec = importlib.util.spec_from_file_location("auggie_guard_builder", ASSETS / "native/build.py")
builder = importlib.util.module_from_spec(spec)
spec.loader.exec_module(builder)


def instructions(image, audit):
    prefix = struct.pack("<HBBI", 0x20, 0, 0, 4) + struct.pack("<HBBI", 0x15, 1, 0, audit)
    if image.count(prefix) != 1:
        raise AssertionError("guard must contain exactly one native-ABI filter")
    offset = image.index(prefix)
    program = []
    for pos in range(offset, offset + 16 * 8, 8):
        instruction = struct.unpack_from("<HBBI", image, pos)
        program.append(instruction)
        if instruction == (0x06, 0, 0, 0x7fff0000):
            return program
    raise AssertionError("guard filter has no bounded ALLOW terminator")


def evaluate(program, audit, syscall):
    accumulator, pos = 0, 0
    while pos < len(program):
        code, yes, no, constant = program[pos]
        if code == 0x20:
            accumulator = {0: syscall, 4: audit}[constant]
        elif code == 0x15:
            pos += yes if accumulator == constant else no
        elif code == 0x45:
            pos += yes if accumulator & constant else no
        elif code == 0x06:
            return constant
        else:
            raise AssertionError("unreviewed guard BPF instruction")
        pos += 1
    raise AssertionError("guard filter fell through")


class GuardArtifactTests(unittest.TestCase):
    def setUp(self):
        self.manifest = json.loads((ASSETS / "guard-artifacts.json").read_text())

    def test_pins_the_source_builder_and_official_headers(self):
        for key, path in [
            ("source_sha256", ASSETS / "native/exec-lock.c"),
            ("builder_sha256", ASSETS / "native/build.py"),
            ("header_manifest_sha256", ASSETS / "native/headers.json"),
        ]:
            self.assertEqual(hashlib.sha256(path.read_bytes()).hexdigest(), self.manifest[key])
        headers = json.loads((ASSETS / "native/headers.json").read_text())
        for name, pin in headers["files"].items():
            self.assertEqual(builder.sha256(ASSETS / "native/include" / name), pin["sha256"])

    def test_pins_each_artifact_and_rejects_an_external_dependency(self):
        for arch, target in self.manifest["targets"].items():
            with self.subTest(arch=arch):
                image = (ASSETS / target["path"]).read_bytes()
                self.assertEqual(hashlib.sha256(image).hexdigest(), target["sha256"])
                self.assertEqual(len(image), target["size"])
                self.assertEqual(builder.validate_elf(image, target["elf"]["elf_machine"]), target["elf"])
                with self.assertRaises(ValueError):
                    builder.validate_elf(image, 183 if arch == "x64" else 62)
                mutable = bytearray(image)
                phoff = struct.unpack_from("<Q", image, 32)[0]
                phsize, phnum = struct.unpack_from("<HH", image, 54)
                dynamic = next(struct.unpack_from("<Q", image, phoff + n * phsize + 8)[0]
                               for n in range(phnum)
                               if struct.unpack_from("<I", image, phoff + n * phsize)[0] == 2)
                struct.pack_into("<q", mutable, dynamic, 1)  # Introduce DT_NEEDED.
                with self.assertRaisesRegex(ValueError, "external dependencies"):
                    builder.validate_elf(mutable, target["elf"]["elf_machine"])

    def test_compiled_filters_deny_reexec_and_foreign_abis(self):
        for arch, audit, calls, read in [
            ("x64", 0xc000003e, [59, 322], 0),
            ("arm64", 0xc00000b7, [221, 281], 63),
        ]:
            with self.subTest(arch=arch):
                image = (ASSETS / self.manifest["targets"][arch]["path"]).read_bytes()
                program = instructions(image, audit)
                for syscall in calls:
                    self.assertEqual(evaluate(program, audit, syscall), 0x00050001)
                self.assertEqual(evaluate(program, audit, read), 0x7fff0000)
                self.assertEqual(evaluate(program, audit ^ 1, read), 0x80000000)
                if arch == "x64":
                    self.assertEqual(evaluate(program, audit, (1 << 30) | 59), 0x80000000)
