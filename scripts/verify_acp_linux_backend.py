#!/usr/bin/env python3
"""Verify one built-in ACP backend through a private production gateway on Linux GNU.

Drivers implement run(context) and return one dictionary per phase in PHASES.
For a passing phase, use context.request(phase, ...) for the gateway observation
and context.effect(phase, condition) for an independently observed effect.
For example, a model effect can compare the selected model with the model
actually received by context.model_fixture(). An HTTP success or a capability
declaration alone is insufficient. Use context.check(phase, condition) for
additional assertions. Drivers own their supplier-specific contexts and processes.

Return {"status": "passed"} for passing phases and add "upstream": "loopback"
or "supplier" to each passing model phase. For an observed versioned rejection,
return {"status": "not_supported", "reason": "unsupported_by_version"} after
checking the gateway response with context.rejection(phase, condition).
For missing evidence use "blocked" and a code from BLOCKED_REASONS. A failed
phase may use "failed" with no extra fields. No message text, paths, payloads,
or credentials belong in phase results.

Binary contracts: shiju --version, acp --build-version, and aionrs-acp --version.
The native acp query must report compiled metadata. Its package --version can
walk the build path looking for package.json and return 0.0.0-unknown. A binary
without its version query is blocked until the owning task provides the query.

Linux host baseline, on both x86_64 and aarch64, from the repository root:
  python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli --bin shiju && python3 scripts/verify_acp_integration.py --linux-platform --shiju "$CARGO_TARGET_DIR/debug/shiju"'
"""
import argparse
from contextlib import ExitStack, contextmanager, redirect_stderr, redirect_stdout
import hashlib
from importlib import import_module
import json
import os
from pathlib import Path
import platform
import re
import signal
import stat
import struct
import subprocess
import tempfile

from acp_model_source_fixture import ModelFixture
from verify_acp_approval import GatewayError, environment, gateway, request
from verify_acp_integration import ROOT, platform_process
from verify_acp_model_source import Unavailable
from verify_acp_skill_coexistence import mcp_server

REGISTRY = ROOT / "crates/libs/acp-agent-registry/src/agent_registry.rs"
DRIVERS = ROOT / "scripts/acp_skill_coexistence"
ELF_MACHINES = {"x86_64": 62, "aarch64": 183}
BINARIES = {
    "gateway": ("shiju", "--version"),
    "acp": ("vw-acp", "--build-version"),
    "aionrs": ("aionrs-acp", "--version"),
}
MODEL_PHASES = ("cli_local", "session_model")
PHASES = ("installation", "launch", *MODEL_PHASES, "continuation", "cancellation",
          "recovery", "mounts", "approval", "cleanup")
OPTIONAL_PHASES = frozenset((*MODEL_PHASES, "recovery", "mounts", "approval"))
BLOCKED_REASONS = frozenset((
    "artifact_unavailable", "credential_unavailable", "runtime_unavailable",
    "capability_unverified", "source_unverified", "gateway_route_unavailable",
))
VERSION = r"\d{1,9}\.\d{1,9}\.\d{1,9}(?:-(?:alpha|beta|rc|dev)(?:\.\d{1,9})?)?"


class AcceptanceError(Exception):
    def __init__(self, category, *, status="failed", phase=None, process_exit_code=None):
        super().__init__(category)
        self.category = category
        self.status = status
        self.phase = phase
        self.process_exit_code = process_exit_code


def canonical_keys():
    source = REGISTRY.read_text(encoding="utf-8")
    definitions = source.split("const BUILT_IN_AGENT_DEFINITIONS:", 1)[1].split("\n];", 1)[0]
    names = re.findall(r'^\s*name: ("[a-z0-9-]+"|[A-Z0-9_]+),$', definitions, re.M)
    keys = []
    for name in names:
        if not name.startswith('"'):
            name, = re.findall(rf'\bconst {name}: &str = ("[a-z0-9-]+");', source)
        keys.append(name.strip('"'))
    if len(keys) != definitions.count("BuiltInAgentDefinition {") or not keys:
        raise RuntimeError("Could not read canonical ACP keys from the built-in registry")
    return sorted(keys)


def host_architecture():
    machine = platform.machine()
    if (platform.system() != "Linux" or machine not in ELF_MACHINES
            or os.getuid() == 0 or os.geteuid() == 0):
        raise AcceptanceError("requires_non_root_linux_gnu", status="blocked")
    try:
        libc = os.confstr("CS_GNU_LIBC_VERSION")
    except ValueError:
        libc = None
    if not libc or not re.fullmatch(r"glibc \d+\.\d+", libc):
        raise AcceptanceError("requires_non_root_linux_gnu", status="blocked")
    return machine, libc.split()[1]


def sha256(path):
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def verify_elf(path, architecture):
    if not stat.S_ISREG(path.stat().st_mode) or not os.access(path, os.X_OK):
        raise AcceptanceError("binary_not_executable")
    with path.open("rb") as file:
        header = file.read(64)
    if len(header) != 64 or header[:7] != b"\x7fELF\x02\x01\x01":
        raise AcceptanceError("invalid_elf")
    kind, machine, version = struct.unpack_from("<HHI", header, 16)
    if kind not in (2, 3) or version != 1 or struct.unpack_from("<H", header, 52)[0] != 64:
        raise AcceptanceError("invalid_elf")
    if machine != ELF_MACHINES[architecture]:
        raise AcceptanceError("binary_architecture_mismatch")


def verify_binary(path, role, architecture, cwd, env):
    path = path.resolve(strict=True)
    verify_elf(path, architecture)
    name, flag = BINARIES[role]
    result = subprocess.run([str(path), flag], cwd=cwd, env=env, stdin=subprocess.DEVNULL,
                            stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, timeout=10)
    matched = re.fullmatch(rf"{re.escape(name)} ({VERSION})".encode(), result.stdout.strip())
    if result.returncode != 0 or not matched:
        raise AcceptanceError("binary_version_unverified", status="blocked",
                              process_exit_code=result.returncode)
    return path, {"version": matched[1].decode("ascii"), "sha256": sha256(path)}


def load_driver(agent):
    name = agent.replace("-", "_") + "_linux_acceptance"
    path = DRIVERS / (name + ".py")
    if not path.is_file():
        raise AcceptanceError("driver_missing", status="blocked")
    module = import_module("acp_skill_coexistence." + name)
    if not callable(getattr(module, "run", None)):
        raise AcceptanceError("driver_run_missing")
    return module.run, sha256(path)


@contextmanager
def private_process(env, workspace):
    """Keep implicit environment and cwd lookups by trusted drivers in the fixture."""
    original_env, original_cwd = os.environ.copy(), Path.cwd()
    try:
        os.environ.clear()
        os.environ.update(env)
        os.chdir(workspace)
        yield
    finally:
        os.chdir(original_cwd)
        os.environ.clear()
        os.environ.update(original_env)


class Context:
    """Private state and bound request tools for one backend and one execution.

    The gateway starts before run(context). Call start_gateway() again to restart
    it with the same state, or close_gateway() to check process cleanup explicitly.
    Use context.env for child processes, and keep credentials in memory.
    """

    model_fixture = staticmethod(ModelFixture)
    mcp_server = staticmethod(mcp_server)

    def __init__(self, agent, architecture, root, workspace, env, binaries, phases):
        self.agent = agent
        self.architecture = architecture
        self.root = root
        self.home = Path(env["HOME"])
        self.workspace = workspace
        self.env = env
        self.gateway_bin = binaries["gateway"]
        self.acp_bin = binaries["acp"]
        self.aionrs_bin = binaries["aionrs"]
        self._phases = phases
        self._gateway = ExitStack()
        self.gateway_url = None
        self.cleanup_failed = False

    def start_gateway(self):
        self.close_gateway()
        self.gateway_url = self._gateway.enter_context(gateway(
            str(self.gateway_bin), self.root, self.env, cwd=self.workspace,
            reuse_database=True, verify_cleanup=True,
        ))
        return self.gateway_url

    def close_gateway(self):
        self.gateway_url = None
        try:
            self._gateway.close()
        except Exception as error:
            self.cleanup_failed = True
            raise AcceptanceError("gateway_cleanup_failed", phase="cleanup") from error

    def request(self, phase, path, body=None, method=None, *, extra_headers=None):
        row = self._phases[phase]
        if self.gateway_url is None or not path.startswith("/") or path.startswith("//"):
            raise AcceptanceError("invalid_gateway_request", phase=phase)
        # The launcher probes health independently. Health alone is never stage evidence.
        evidence = path.split("?", 1)[0] != "/global/health"
        try:
            result = request(self.gateway_url, path, body, method, extra_headers=extra_headers)
        except GatewayError as error:
            row["gateway_requests"] += int(evidence)
            error.acceptance_phase = phase
            raise
        row["gateway_requests"] += int(evidence)
        return result

    def check(self, phase, condition):
        self._phases[phase]["assertions"] += 1
        if condition is not True:
            raise AcceptanceError("assertion_failed", phase=phase)

    def effect(self, phase, observed):
        self.check(phase, observed)
        self._phases[phase]["effects"] += 1

    def rejection(self, phase, observed):
        self.check(phase, observed)
        self._phases[phase]["rejections"] += 1

    def gateway_acp(self):
        return platform_process([str(self.gateway_bin), "acp"], self.workspace, self.env,
                                self.root / "acp.log")


def classify_phases(results, phases):
    if type(results) is not dict or results.keys() != phases.keys():
        raise AcceptanceError("incomplete_phase_report")
    for phase, row in phases.items():
        result = results[phase]
        if type(result) is not dict or type(result.get("status")) is not str:
            raise AcceptanceError("invalid_phase_report", phase=phase)
        status = result["status"]
        reason = result.get("reason")
        fields = {"status"}
        if status == "passed":
            if phase in MODEL_PHASES:
                fields.add("upstream")
                upstream = result.get("upstream")
                if type(upstream) is not str or upstream not in ("loopback", "supplier"):
                    raise AcceptanceError("missing_model_source_evidence", phase=phase)
        elif status == "not_supported":
            fields.add("reason")
            if (phase not in OPTIONAL_PHASES or type(reason) is not str
                    or reason != "unsupported_by_version"):
                raise AcceptanceError("unverified_unsupported_phase", phase=phase)
        elif status == "blocked":
            fields.add("reason")
            if type(reason) is not str or reason not in BLOCKED_REASONS:
                raise AcceptanceError("unknown_evidence_gap", phase=phase)
        elif status != "failed":
            raise AcceptanceError("invalid_phase_status", phase=phase)
        if result.keys() != fields:
            raise AcceptanceError("unexpected_phase_fields", phase=phase)
        if status in ("passed", "not_supported"):
            observation = "effects" if status == "passed" else "rejections"
            if not all(row[field] > 0 for field in ("assertions", "gateway_requests", observation)):
                raise AcceptanceError("missing_phase_evidence", phase=phase)
        row.pop("reason", None)
        row.update(result)

    if not any(phases[phase]["status"] == "passed" for phase in MODEL_PHASES):
        return False
    return all(row["status"] in ("passed", "not_supported") for row in phases.values())


def accept(args):
    phases = {phase: {"status": "blocked", "reason": "not_run", "assertions": 0,
                      "gateway_requests": 0, "effects": 0, "rejections": 0} for phase in PHASES}
    report = {"agent": args.agent, "architecture": None, "glibc": None, "binaries": {},
              "source": {}, "phases": phases, "gateway_cleanup": "blocked", "passed": False,
              "assertions": 0, "exit_code": 1}
    stage = "host"
    try:
        if args.agent not in canonical_keys():
            report["agent"] = None
            raise AcceptanceError("unknown_agent")
        architecture, libc = host_architecture()
        report.update(architecture=architecture, glibc=libc)
        with tempfile.TemporaryDirectory(prefix="shiju-acp-linux-") as directory:
            stage = "environment"
            root = Path(directory).resolve()
            env = environment(root)
            workspace = root / "workspace"
            workspace.mkdir(mode=0o700)
            for variable, name in (("XDG_CONFIG_HOME", "xdg-config"), ("XDG_DATA_HOME", "xdg-data"),
                                   ("XDG_CACHE_HOME", "xdg-cache"), ("XDG_STATE_HOME", "xdg-state"),
                                   ("XDG_RUNTIME_DIR", "xdg-runtime")):
                path = root / name
                path.mkdir(mode=0o700)
                env[variable] = str(path)
            for variable in ("CARGO_TARGET_DIR", "CARGO_BUILD_BUILD_DIR"):
                env.pop(variable, None)
            env.update(PATH="/usr/local/bin:/usr/bin:/bin", LANG="C.UTF-8")
            with private_process(env, workspace), (root / "driver.log").open("w") as log:
                with redirect_stdout(log), redirect_stderr(log):
                    stage = "driver"
                    run, driver_digest = load_driver(args.agent)
                    report["source"] = {"harness_sha256": sha256(Path(__file__).resolve()),
                                        "driver_sha256": driver_digest}
                    binaries, missing_versions = {}, []
                    for role in BINARIES:
                        stage = role + "_binary"
                        try:
                            binaries[role], report["binaries"][role] = verify_binary(
                                getattr(args, role + "_bin"), role, architecture, workspace, env,
                            )
                        except AcceptanceError as error:
                            if error.category != "binary_version_unverified":
                                raise
                            missing_versions.append(role)
                            report["binaries"][role] = {"status": error.status, "reason": error.category,
                                                        "version_exit_code": error.process_exit_code}
                    if missing_versions:
                        stage = missing_versions[0] + "_binary"
                        raise AcceptanceError("binary_version_unverified", status="blocked")
                    bin_dir = root / "bin"
                    bin_dir.mkdir(mode=0o700)
                    for role, command in (("gateway", "shiju"), ("acp", "acp"), ("aionrs", "aionrs-acp")):
                        (bin_dir / command).symlink_to(binaries[role])
                    env["PATH"] = os.environ["PATH"] = str(bin_dir) + os.pathsep + env["PATH"]
                    context = Context(args.agent, architecture, root, workspace, env, binaries, phases)
                    stage = "gateway"
                    context.start_gateway()
                    try:
                        stage = "driver"
                        results = run(context)
                    finally:
                        report["gateway_cleanup"] = "failed"
                        context.close_gateway()
                        if context.cleanup_failed:
                            raise AcceptanceError("gateway_cleanup_failed", phase="cleanup")
                        report["gateway_cleanup"] = "passed"
                    stage = "report"
                    passed = classify_phases(results, phases)
                    if not passed:
                        raise AcceptanceError("incomplete_acceptance", status=(
                            "failed" if any(row["status"] == "failed" for row in phases.values())
                            else "blocked"))
        report.update(passed=True, exit_code=0)
    except KeyboardInterrupt:
        report.update(error={"stage": stage, "category": "interrupted", "status": "blocked"},
                      exit_code=130)
    except AcceptanceError as error:
        if error.phase:
            phases[error.phase].update(status=error.status, reason=error.category)
        if error.category == "gateway_cleanup_failed":
            report["gateway_cleanup"] = "failed"
        report["error"] = {"stage": error.phase or stage, "category": error.category,
                           "status": error.status}
    except GatewayError as error:
        phase = getattr(error, "acceptance_phase", None)
        if phase:
            phases[phase].update(status="failed", reason="gateway_request_failed")
        report["error"] = {"stage": phase or stage, "category": "gateway_request_failed",
                           "status": "failed", "http_status": error.status}
    except Unavailable:
        report["error"] = {"stage": stage, "category": "dependency_unavailable", "status": "blocked"}
    except FileNotFoundError:
        report["error"] = {"stage": stage, "category": "file_unavailable", "status": "blocked"}
    except subprocess.SubprocessError as error:
        report["error"] = {"stage": stage, "category": "process_failed", "status": "failed"}
        if isinstance(error, subprocess.CalledProcessError):
            report["error"]["process_exit_code"] = error.returncode
    except AssertionError:
        report["error"] = {"stage": stage, "category": "assertion_failed", "status": "failed"}
    except Exception:
        report["error"] = {"stage": stage, "category": "unexpected_failure", "status": "failed"}
    report["assertions"] = sum(row["assertions"] for row in phases.values())
    return report


def write_report(path, report):
    path.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(mode="w", encoding="utf-8", dir=path.parent,
                                     prefix=".acp-linux-", delete=False) as temporary:
        pending = Path(temporary.name)
        try:
            json.dump(report, temporary, indent=2)
            temporary.write("\n")
            temporary.close()
            pending.replace(path)
        finally:
            pending.unlink(missing_ok=True)


def interrupt(_signum, _frame):
    raise KeyboardInterrupt


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--agent", choices=canonical_keys(), required=True)
    for role in BINARIES:
        parser.add_argument("--" + role + "-bin", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    for role in BINARIES:
        name = role + "_bin"
        setattr(args, name, getattr(args, name).absolute())
    previous = signal.signal(signal.SIGTERM, interrupt)
    try:
        report = accept(args)
        try:
            write_report(args.output, report)
        except OSError:
            parser.exit(1, "Could not write Linux ACP acceptance report.\n")
        return report["exit_code"]
    finally:
        signal.signal(signal.SIGTERM, previous)


if __name__ == "__main__":
    raise SystemExit(main())
