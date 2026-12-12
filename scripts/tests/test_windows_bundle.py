"""Check Windows package inputs without compiling or requiring WiX."""

import os
import json
from pathlib import Path
import shutil
import struct
import subprocess
import tempfile
import unittest
import xml.etree.ElementTree as ET
import zipfile


REPO = Path(__file__).resolve().parents[2]
MACHINES = {"x86_64-pc-windows-msvc": 0x8664, "aarch64-pc-windows-msvc": 0xAA64}


def fixture_pe(target, name, *, stack_reserve=None):
    dos = bytearray(64)
    dos[:2] = b"MZ"
    dos[60:64] = (64).to_bytes(4, "little")
    pe = struct.pack("<4sH14xHH", b"PE\0\0", MACHINES[target], 112, 2)
    if stack_reserve is None:
        stack_reserve = (8 if name == "shi-ju.exe" else 1) * 1024 * 1024
    optional_header = struct.pack("<H70xQ32x", 0x20B, stack_reserve)
    return bytes(dos) + pe + optional_header + name.encode()


class WindowsBundleTests(unittest.TestCase):
    def test_prebuilt_packages_skip_cargo_and_reject_missing_inputs(self):
        for mode, binaries in (
            ("app", ("shi-ju.exe", "vw-webview.exe", "shiju.exe", "acp.exe", "vibe-agent.exe")),
            ("cli", ("shiju.exe", "vibe-agent.exe")),
        ):
            for target in ("x86_64-pc-windows-msvc", "aarch64-pc-windows-msvc"):
                with self.subTest(mode=mode, target=target), tempfile.TemporaryDirectory() as temp:
                    root = Path(temp)
                    binary_dir = root / "target-dir" / target / "dist"
                    binary_dir.mkdir(parents=True)
                    for name in binaries:
                        (binary_dir / name).write_bytes(fixture_pe(target, name))
                    commands = root / "bin"
                    commands.mkdir()
                    cargo_marker = root / "cargo-called"
                    cargo = commands / "cargo"
                    cargo.write_text(f'#!/bin/sh\ntouch "{cargo_marker}"\nexit 42\n')
                    cargo.chmod(0o755)
                    output = root / "output"
                    env = dict(
                        os.environ, PATH=f"{commands}:{os.environ['PATH']}",
                        TARGET=target, PROFILE="dist", MODE=mode, SKIP_BUILD="1",
                        CARGO_TARGET_DIR=str(root / "target-dir"), OUT_DIR=str(output),
                        CREATE_ZIP="1", CREATE_MSI="0", INCLUDE_CLI_IN_APP="1",
                        INCLUDE_ACP_IN_APP="1", INCLUDE_CLI_COMPAT_IN_APP="1",
                        WINDOWS_ICON_SOURCE=str(REPO / "assets/logo.png"),
                    )
                    result = subprocess.run(
                        ["bash", str(REPO / "scripts/bundle_windows.sh")],
                        cwd=root, env=env, capture_output=True, text=True, check=False,
                    )
                    self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
                    with zipfile.ZipFile(next(output.glob("*.zip"))) as archive:
                        for name in binaries:
                            self.assertEqual(archive.read(name), fixture_pe(target, name))
                    shutil.rmtree(output)
                    if mode == "app":
                        desktop = binary_dir / "shi-ju.exe"
                        desktop.write_bytes(fixture_pe(target, desktop.name, stack_reserve=1024 * 1024))
                        result = subprocess.run(
                            ["bash", str(REPO / "scripts/bundle_windows.sh")],
                            cwd=root, env=env, capture_output=True, text=True, check=False,
                        )
                        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
                        self.assertIn("requires at least 8 MiB of stack reserve, found 1048576 bytes", result.stderr)
                        self.assertFalse(output.exists())
                        desktop.write_bytes(fixture_pe(target, desktop.name))
                    for name in binaries:
                        with self.subTest(missing=name):
                            (binary_dir / name).unlink()
                            result = subprocess.run(
                                ["bash", str(REPO / "scripts/bundle_windows.sh")],
                                cwd=root, env=env, capture_output=True, text=True, check=False,
                            )
                            self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
                            self.assertIn(f"expected prebuilt executable not found: {binary_dir / name}", result.stderr)
                            self.assertFalse(output.exists())
                            alternate = next(candidate for candidate in MACHINES if candidate != target)
                            (binary_dir / name).write_bytes(fixture_pe(alternate, name))
                            result = subprocess.run(
                                ["bash", str(REPO / "scripts/bundle_windows.sh")],
                                cwd=root, env=env, capture_output=True, text=True, check=False,
                            )
                            self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
                            self.assertIn("prebuilt executable architecture does not match", result.stderr)
                            self.assertIn(name, result.stderr)
                            self.assertFalse(output.exists())
                            (binary_dir / name).write_bytes(fixture_pe(target, name))
                    self.assertFalse(cargo_marker.exists())

    def test_packaging_finishes_when_script_changes_during_build(self):
        for mode in ("app", "cli"):
            with self.subTest(mode=mode), tempfile.TemporaryDirectory() as temp:
                root = Path(temp)
                script = root / "bundle_windows.sh"
                shutil.copyfile(REPO / "scripts/bundle_windows.sh", script)
                commands = root / "bin"
                commands.mkdir()
                for name, body in (
                    ("uname", "#!/bin/sh\necho Windows_NT\n"),
                    ("cargo-xwin", "#!/bin/sh\nexit 0\n"),
                    ("cargo", """#!/usr/bin/env python3
import os, sys
from pathlib import Path
script = Path(os.environ['BUNDLE_SCRIPT'])
marker = script.with_suffix('.changed')
if not marker.exists():
    script.write_text('# changed during compilation\\n' * 512 + script.read_text())
    marker.touch()
args = sys.argv[1:]
output = Path(os.environ['CARGO_TARGET_DIR']) / os.environ['TARGET'] / os.environ['PROFILE']
output.mkdir(parents=True, exist_ok=True)
for index, argument in enumerate(args):
    if argument == '--bin':
        name = args[index + 1] + '.exe'
        (output / name).write_text(name)
"""),
                ):
                    command = commands / name
                    command.write_text(body)
                    command.chmod(0o755)
                output = root / "output"
                env = dict(
                    os.environ, PATH=f"{commands}:{os.environ['PATH']}",
                    TARGET="x86_64-pc-windows-msvc", PROFILE="release", MODE=mode,
                    OUT_DIR=str(output), CARGO_TARGET_DIR=str(root / "target"),
                    CREATE_ZIP="1", CREATE_MSI="0", INCLUDE_CLI_IN_APP="1",
                    INCLUDE_ACP_IN_APP="1", INCLUDE_CLI_COMPAT_IN_APP="0",
                    WINDOWS_ICON_SOURCE=str(REPO / "assets/logo.png"),
                    BUNDLE_SCRIPT=str(script),
                )
                result = subprocess.run(
                    ["/bin/bash", str(script)], cwd=root, env=env,
                    capture_output=True, text=True, check=False, timeout=30,
                )
                self.assertTrue(script.with_suffix('.changed').exists())
                self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
                archives = list(output.glob("*.zip"))
                self.assertEqual(len(archives), 1)
                binaries = (
                    ("shi-ju.exe", "vw-webview.exe", "shiju.exe", "acp.exe")
                    if mode == "app" else ("shiju.exe", "vibe-agent.exe")
                )
                with zipfile.ZipFile(archives[0]) as archive:
                    for name in binaries:
                        self.assertEqual(archive.read(name).decode(), name)

    def test_msi_build_supplies_architecture_ui_and_license(self):
        for target, architecture in (
            ("x86_64-pc-windows-msvc", "x64"),
            ("aarch64-pc-windows-msvc", "arm64"),
        ):
            with self.subTest(target=target), tempfile.TemporaryDirectory() as temp:
                root = Path(temp)
                (root / "Cargo.toml").write_text('[workspace.package]\nversion = "1.2.3"\n')
                for name in ("release/windows/vibewindow.wxs", "release/text-extensions.txt", "LICENSE"):
                    destination = root / name
                    destination.parent.mkdir(parents=True, exist_ok=True)
                    shutil.copyfile(REPO / name, destination)
                commands = root / "bin"
                commands.mkdir()
                for name, body in (
                    ("uname", "#!/bin/sh\necho Windows_NT\n"),
                    ("cargo", "#!/bin/sh\necho 'unexpected cargo invocation' >&2\nexit 42\n"),
                    ("wix", """#!/usr/bin/env python3
import json, sys
from pathlib import Path
Path('wix-arguments.json').write_text(json.dumps(sys.argv[1:]))
Path(sys.argv[sys.argv.index('-out') + 1]).write_text('fixture MSI')
"""),
                ):
                    command = commands / name
                    command.write_text(body)
                    command.chmod(0o755)
                output = root / "安装包 output"
                binary_dir = root / "target" / target / "dist"
                binary_dir.mkdir(parents=True)
                for name in ("shi-ju.exe", "vw-webview.exe", "shiju.exe", "acp.exe"):
                    (binary_dir / name).write_bytes(fixture_pe(target, name))
                env = dict(
                    os.environ, PATH=f"{commands}:{os.environ['PATH']}", TARGET=target,
                    PROFILE="dist", MODE="app", SKIP_BUILD="1", OUT_DIR=str(output),
                    CARGO_TARGET_DIR=str(root / "target"), CREATE_ZIP="0", CREATE_MSI="1",
                    INCLUDE_CLI_IN_APP="1", INCLUDE_ACP_IN_APP="1", INCLUDE_CLI_COMPAT_IN_APP="0",
                    WINDOWS_ICON_SOURCE=str(REPO / "assets/logo.png"),
                )
                result = subprocess.run(
                    ["bash", str(REPO / "scripts/bundle_windows.sh")],
                    cwd=root, env=env, capture_output=True, text=True, check=False,
                )
                self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
                arguments = json.loads((output / "wix-arguments.json").read_text())
                self.assertEqual(arguments[arguments.index("-arch") + 1], architecture)
                self.assertEqual(arguments[arguments.index("-ext") + 1], "WixToolset.UI.wixext")
                self.assertTrue((output / f"ShiJu-{target}-dist.msi").is_file())
                document = ET.parse(output / arguments[1])
                namespaces = {"w": "http://wixtoolset.org/schemas/v4/wxs", "ui": "http://wixtoolset.org/schemas/v4/wxs/ui"}
                self.assertEqual(document.find("w:Package", namespaces).attrib["Version"], "1.2.3")
                ui = document.find("w:Package/ui:WixUI", namespaces)
                folder = ui.attrib["InstallDirectory"]
                files = document.findall(f".//w:Directory[@Id='{folder}']/w:Component/w:File", namespaces)
                self.assertEqual({file.attrib["Name"] for file in files}, {"shi-ju.exe", "vw-webview.exe", "shiju.exe", "acp.exe", "Start ShiJu Service.cmd"})
                for file in files:
                    self.assertTrue((output / file.attrib["Source"]).is_file())
                launcher = document.find(".//w:Shortcut[@Id='ShiJuServiceShortcut']", namespaces)
                self.assertEqual(launcher.attrib["Target"], "[INSTALLFOLDER]Start ShiJu Service.cmd")
                path = document.find(".//w:Environment[@Id='PathEnv']", namespaces)
                self.assertEqual((path.attrib["System"], path.attrib["Permanent"]), ("yes", "no"))
                license_variable = document.find(".//w:WixVariable[@Id='WixUILicenseRtf']", namespaces)
                license_rtf = (output / license_variable.attrib["Value"]).read_text()
                self.assertTrue(license_rtf.startswith(r"{\rtf1"))
                self.assertIn((root / "LICENSE").read_text().replace("\n", "\\par\n"), license_rtf)

    def test_cross_build_requires_xwin_before_invoking_cargo(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            commands = root / "bin"
            commands.mkdir()
            for name, body in (
                ("uname", "echo Darwin"),
                ("cargo", 'echo "unexpected cargo invocation" >&2; exit 42'),
            ):
                command = commands / name
                command.write_text(f"#!/bin/sh\n{body}\n")
                command.chmod(0o755)
            env = dict(os.environ, PATH=str(commands), MODE="cli", CARGO_TARGET_DIR=str(root / "target"))
            result = subprocess.run(
                ["/bin/bash", str(REPO / "scripts/bundle_windows.sh")],
                cwd=root, env=env, capture_output=True, text=True, check=False,
            )
            self.assertEqual(result.returncode, 1)
            self.assertIn("cargo install cargo-xwin --locked", result.stderr)
            self.assertNotIn("unexpected cargo invocation", result.stderr)

    def test_desktop_package_rejects_missing_runtime_components(self):
        for option in ("INCLUDE_CLI_IN_APP", "INCLUDE_ACP_IN_APP"):
            with self.subTest(option=option), tempfile.TemporaryDirectory() as temp:
                env = dict(os.environ, MODE="app", OUT_DIR=temp)
                env[option] = "0"
                result = subprocess.run(
                    ["bash", str(REPO / "scripts/bundle_windows.sh")],
                    cwd=REPO, env=env, capture_output=True, text=True, check=False,
                )
                self.assertEqual(result.returncode, 1)
                self.assertIn("desktop packages require bundled shiju.exe and acp.exe", result.stderr)
                self.assertEqual(list(Path(temp).iterdir()), [])

    def test_packages_cargo_target_directory(self):
        for target in ("aarch64-pc-windows-msvc", "x86_64-pc-windows-msvc"):
            for override in (None, "relative", "absolute"):
                for mode in ("app", "cli"):
                    with self.subTest(target=target, override=override, mode=mode), tempfile.TemporaryDirectory() as temp:
                        root = Path(temp)
                        binaries = (
                            ("shi-ju.exe", "vw-webview.exe", "shiju.exe", "acp.exe")
                            if mode == "app" else ("shiju.exe", "vibe-agent.exe")
                        )
                        target_root = "target-dir" if override is None else "custom target"
                        binary_dir = root / target_root / target / "dist"
                        binary_dir.mkdir(parents=True)
                        for name in binaries:
                            (binary_dir / name).write_text("stale:" + name)
                        commands = root / "bin"
                        commands.mkdir()
                        cargo = commands / "cargo"
                        cargo.write_text("""#!/usr/bin/env python3
import os, sys
from pathlib import Path
args = sys.argv[1:]
root = Path(os.environ.get("CARGO_TARGET_DIR", "target-dir"))
target = args[args.index("--target") + 1]
profile = args[args.index("--profile") + 1] if "--profile" in args else "release"
output = root / target / profile
output.mkdir(parents=True, exist_ok=True)
for index, argument in enumerate(args):
    if argument == "--bin":
        name = args[index + 1] + ".exe"
        (output / name).write_text(name)
""")
                        cargo.chmod(0o755)
                        host = commands / "uname"
                        host.write_text("#!/bin/sh\necho Windows_NT\n")
                        host.chmod(0o755)
                        env = {key: value for key, value in os.environ.items() if key not in ("CARGO_TARGET_DIR", "INCLUDE_CLI_IN_APP", "INCLUDE_ACP_IN_APP")}
                        env.update(
                            PATH=f"{commands}:{env['PATH']}", TARGET=target, PROFILE="dist",
                            MODE=mode, OUT_DIR=str(root / "output"), CREATE_ZIP="1", CREATE_MSI="0",
                            INCLUDE_CLI_COMPAT_IN_APP="0",
                            WINDOWS_ICON_SOURCE=str(REPO / "assets/logo.png"),
                        )
                        if override:
                            env["CARGO_TARGET_DIR"] = (
                                str(root / target_root) if override == "absolute" else target_root
                            )
                        result = subprocess.run(
                            ["bash", str(REPO / "scripts/bundle_windows.sh")],
                            cwd=root, env=env, capture_output=True, text=True, check=False,
                        )
                        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
                        archives = list((root / "output").glob("*.zip"))
                        self.assertEqual(len(archives), 1)
                        with zipfile.ZipFile(archives[0]) as archive:
                            for name in binaries:
                                self.assertEqual(archive.read(name).decode(), name)
                            self.assertIn("ShiJu.ico", archive.namelist())
                            if mode == "app":
                                launcher_bytes = archive.read("Start ShiJu Service.cmd")
                                self.assertNotIn(b"\r\r\n", launcher_bytes)
                                launcher = launcher_bytes.decode()
                                self.assertIn('if not exist "%~dp0shiju.exe"', launcher)
                                self.assertIn('"%~dp0shiju.exe" service install', launcher)
                                self.assertEqual(launcher.count('"%~dp0shiju.exe" service start'), 2)
                                self.assertIn("if errorlevel 1 goto failed", launcher)
                                self.assertNotIn("Start ShiJu Gateway.cmd", archive.namelist())


if __name__ == "__main__":
    unittest.main()
