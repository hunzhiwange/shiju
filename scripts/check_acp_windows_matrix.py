#!/usr/bin/env python3
"""Check the Windows ACP delivery matrix and candidate-bound acceptance evidence."""
import argparse
from collections import Counter
import json
from pathlib import Path
import re
import sys
from zipfile import BadZipFile, Path as ZipPath, ZipFile

from acp_skill_coexistence import verify_turn
from verify_acp_windows import (
    MCP_TRANSPORTS, MODEL_SOURCES, PHASES, PROBES, ROOT, VERSION, canonical_keys,
    pe_architecture, sha256,
)

ARCHITECTURES = {"x64": "x86_64-pc-windows-msvc", "arm64": "aarch64-pc-windows-msvc"}
FORMATS = ("zip", "msi")
BOUNDARIES = ("loopback", "real")
STATUSES = ("passed", "upstream_not_applicable", "pending_environment",
            "pending_authorization", "implementation_missing")
CLOSED = STATUSES[:2]
SOURCES = (*MODEL_SOURCES, "authenticated_host")
CHECKS = {
    "install": ("fixed_artifact_identity", "clean_install", "cancel_and_retry", "idempotent_install",
                "tamper_rejected", "restart_discovery", "msi_gateway_path"),
    "session": ("initialize", "session_new", "stream_and_terminal", "sse_reconnect"),
    "resume": ("same_session_id", "history_preserved", "gateway_restart"),
    "lifecycle": ("stop", "timeout", "crash", "shutdown", "no_orphans"),
    "mount": ("declared_transports_and_rejections", "skills_projection", "selection_removed"),
    "permissions": ("default_restricted", "full_access_gate", "allow_once", "deny", "revoke"),
    "cli_local": ("gateway_capability", "model_readback", "model_request_no_fallback"),
    "session_model": ("gateway_capability", "model_readback", "model_request_no_fallback"),
    "authenticated_host": ("authenticated_product_chat", "original_session_reconnected",
                           "authenticated_stop", "generic_entry_rejected"),
}
PROFILE_CHECKS = ("login", "signed_out_rejected", "expired_login_rejected", "logout_and_relogin",
                  "account_or_model_switch", "concurrent_sessions", "tenant_isolation",
                  "native_tools", "file_and_terminal_permissions", "mount", "remove",
                  "registered_transport", "same_name_tool_selection", "allow_once", "deny",
                  "revoke", "current_selection_after_resume_or_reconnect",
                  "project_global_skill_precedence")
EMPLOYEE_CHECKS = ("host_authentication", "unauthorized_host_rejected", "tenant_isolation")
EMPLOYEE_CAPABILITY_CHECKS = {
    "mount": ("generic_mount_rejected", "product_tool_scope"),
    "permissions": ("host_authorized", "unauthorized_host_rejected", "host_revocation"),
}
PACKAGE_CHECKS = {
    "zip": ("native_desktop_gateway_acp", "clean_install", "unicode_path", "service_start",
            "upgrade", "local_desktop", "remote_gateway"),
    "msi": ("native_desktop_gateway_acp", "clean_install", "unicode_path", "service_start",
            "upgrade", "local_desktop", "remote_gateway", "shortcut_and_path", "repair", "cancel",
            "uninstall_preserves_user_files"),
}
MACOS_CHECKS = ("vw_acp_alias", "glm_skill_mount", "existing_gateway_compatibility")
RELEASE = {f"{arch}/{kind}" for arch in ARCHITECTURES for kind in FORMATS} | {"macos"}
OPTIONAL = {*SOURCES, "resume"}


class MatrixError(ValueError):
    pass


def require(condition, message):
    if not condition:
        raise MatrixError(message)


def matches(value, pattern):
    return isinstance(value, str) and re.fullmatch(pattern, value) is not None


def count(value, minimum=0):
    return type(value) is int and value >= minimum


def nonempty(value):
    return isinstance(value, str) and bool(value.strip())


def unique_fields(pairs):
    result = {}
    for key, value in pairs:
        require(key not in result, "duplicate JSON field")
        result[key] = value
    return result


def read_json(path):
    data = json.loads(path.read_text(encoding="utf-8"), object_pairs_hook=unique_fields)
    require(isinstance(data, dict), "expected a JSON object")
    return data


def fields(data, expected, label):
    require(isinstance(data, dict) and data.keys() == set(expected), f"{label}: unexpected fields")


def status_map(data, expected, optional, label):
    fields(data, expected, label)
    for name, status in data.items():
        require(status in STATUSES, f"{label}/{name}: invalid status")
        require(status != "upstream_not_applicable" or name in optional,
                f"{label}/{name}: required check cannot be marked upstream not applicable")


class Evidence:
    def __init__(self, root, candidate):
        self.root = root.resolve()
        self.candidate = candidate
        self.used = set()

    def path(self, relative):
        path = self.root / relative
        require(path.is_file() and path.resolve() == path, f"missing or linked evidence: {relative}")
        return path

    def review(self, relative, platform, architecture):
        report = read_json(self.path(relative))
        require(self.candidate is not None and report.get("candidate_commit") == self.candidate,
                f"{relative}: candidate commit mismatch")
        require(report.get("schema") == 1 and report.get("platform") == platform
                and report.get("architecture") == architecture and report.get("native") is True,
                f"{relative}: missing native platform identity")
        if platform == "windows":
            require(count(report.get("windows_build"), 22000)
                    and report.get("rust_host") == ARCHITECTURES[architecture],
                    f"{relative}: missing Windows 11 or native MSVC host identity")
        return report

    def file(self, directory, ref, extension):
        fields(ref, ("file", "sha256"), "evidence reference")
        require(matches(ref["file"], rf"[A-Za-z0-9][A-Za-z0-9_.-]*\.{extension}")
                and matches(ref["sha256"], r"[0-9a-f]{64}"), "invalid evidence reference")
        path = self.path(directory / ref["file"])
        require(sha256(path) == ref["sha256"], "evidence digest mismatch")
        require(ref["sha256"] not in self.used, "reused evidence digest")
        self.used.add(ref["sha256"])
        return path


def verify_checks(observations, names):
    fields(observations, names, "review checks")
    for name, observation in observations.items():
        fields(observation, ("exit_code", "assertions", "observation_id"), name)
        require(type(observation["exit_code"]) is int and observation["exit_code"] == 0
                and count(observation["assertions"], 1)
                and matches(observation["observation_id"], r"[0-9a-f]{20}"),
                f"{name}: missing completed assertions or redacted observation ID")


def verify_package(evidence, arch, kind):
    directory = Path(arch)
    review = evidence.review(directory / f"{kind}.review.json", "windows", arch)
    require(review.get("execution") == "installed_package" and review.get("format") == kind
            and matches(review.get("gateway_sha256"), r"[0-9a-f]{64}"),
            "missing installed package identity")
    artifact = evidence.file(directory, review.get("artifact"), kind)
    if kind == "zip":
        with ZipFile(artifact) as archive:
            entries = archive.namelist()
            for name in ("shi-ju.exe", "vw-webview.exe", "shiju.exe", "acp.exe"):
                binary = ZipPath(archive, name)
                require(entries.count(name) == 1 and pe_architecture(binary) == arch,
                        f"ZIP: missing or mismatched native {name}")
            require(sha256(ZipPath(archive, "shiju.exe")) == review["gateway_sha256"],
                    "ZIP: gateway digest differs from installed identity")
    else:
        with artifact.open("rb") as stream:
            require(stream.read(8) == bytes.fromhex("d0cf11e0a1b11ae1"),
                    "MSI: invalid compound-file header")
    verify_checks(review.get("checks"), PACKAGE_CHECKS[kind])
    return review["gateway_sha256"]


def verify_macos(evidence):
    review = evidence.review(Path("macos/gateway.review.json"), "macos", "arm64")
    require(review.get("execution") == "gateway_workbench"
            and matches(review.get("gateway_sha256"), r"[0-9a-f]{64}"),
            "missing macOS shared gateway identity")
    verify_checks(review.get("checks"), MACOS_CHECKS)


def verify_probe(report, key, arch, source, boundary, gateway, probe_digest):
    require(report.get("schema") == 1 and report.get("agent") == key
            and report.get("architecture") == arch and report.get("model") == boundary
            and report.get("probe_sha256") == probe_digest
            and count(report.get("windows_build"), 22000), "probe identity or model boundary mismatch")
    require(report.get("stage") == "complete" and "first_failure" in report
            and report["first_failure"] is None and type(report.get("exit_code")) is int
            and report["exit_code"] == 0 and "private_cleanup_failed" not in report,
            "probe did not finish successfully")
    identity = report["gateway"]
    require(identity.get("sha256") == gateway and matches(identity.get("version"), VERSION)
            and identity.get("job_terminated") is True and identity.get("cleanup_failed") is None
            and type(identity.get("process_exit_code")) is int and identity["process_exit_code"] == 1
            and type(identity.get("remaining_processes")) is int and identity["remaining_processes"] == 0,
            "gateway identity or job cleanup mismatch")
    adapters = report.get("adapters")
    require(isinstance(adapters, list) and adapters and all(
        adapter.get("architecture") == arch and matches(adapter.get("version"), VERSION)
        and matches(adapter.get("sha256"), r"[0-9a-f]{64}") for adapter in adapters
    ), "missing native adapter identity")
    require(type(report.get("turn_count")) is int, "missing turn count")
    if source == "authenticated_host":
        employee = report["employee"]
        require(employee.get("authenticated_host_diagnostics") is True and report["turn_count"] == 3,
                "missing authenticated host diagnostics")
        turns = employee["turns"]
        fields(turns, ("authenticated", "reconnected", "stopped"), "employee turns")
        original = turns["authenticated"]
        require(all(matches(original.get(field), r"[0-9a-f]{20}")
                    for field in ("session", "acp_session")), "missing redacted employee session IDs")
        for phase, turn in turns.items():
            fields(turn, ("session", "acp_session", "cancelled"), f"employee {phase}")
            require(turn.get("cancelled") is (phase == "stopped")
                    and all(turn.get(field) == original[field] for field in ("session", "acp_session")),
                    "employee session continuity or stop evidence missing")
        return {original["session"], original["acp_session"]}

    require(report["turn_count"] == len(PHASES) and report.get("mcp_transport") in MCP_TRANSPORTS,
            "missing four-turn probe or MCP transport")
    turns = report["turns"]
    fields(turns, PHASES, "probe turns")
    calls = set()
    sessions = set()
    for phase, turn in turns.items():
        fields(turn, ("model_source", "session", "model_requests", "done", "errors", "mcp_calls",
                      "mcp_decisions", "calls"), phase)
        require(turn.get("model_source") == source and matches(turn.get("session"), r"[0-9a-f]{20}")
                and all(count(turn.get(name)) for name in ("model_requests", "done", "errors", "mcp_calls"))
                and all(matches(value, r"[0-9a-f]{20}") for value in turn["calls"].values())
                and calls.isdisjoint(turn["calls"].values()), f"{phase}: invalid or reused turn identity")
        verify_turn(turn, phase in ("mounted", "rejected"), phase == "rejected")
        calls.update(turn["calls"].values())
        sessions.add(turn["session"])
    return calls | sessions


def verify_cell(evidence, key, arch, claims, packages, seen_ids):
    directory = Path(arch) / key
    review = evidence.review(directory / "acceptance.review.json", "windows", arch)
    gateway = review.get("gateway_sha256")
    require(review.get("agent") == key and review.get("execution") == "formal_gateway"
            and review.get("package") in FORMATS and packages.get(review["package"]) is not None
            and packages[review["package"]] == gateway, "wrong adapter or unverified installed gateway")
    observations = review["observations"]
    fields(observations, claims, "review observations")
    for capability, status in claims.items():
        observation = observations[capability]
        require(observation.get("status") == status, "review status disagrees with the matrix")
        if status == "upstream_not_applicable":
            contract = observation.get("upstream_contract")
            fields(contract, ("version", "basis"), "upstream contract")
            require(nonempty(contract["version"]) and nonempty(contract["basis"]),
                    "missing upstream version and protocol or mode basis")
            verify_checks(observation.get("checks"), ("formal_gateway_rejection_or_omission",))
        elif capability in SOURCES:
            verify_checks(observation.get("checks"), CHECKS[capability])
            fields(observation.get("models"), BOUNDARIES, "model boundaries")
            probe = PROBES / (key.replace("-", "_") + ".py")
            require(review.get("harness_sha256") == sha256(ROOT / "scripts/verify_acp_windows.py"),
                    "stale Windows harness digest")
            probe_digest = sha256(probe)
            for boundary, run in observation["models"].items():
                verify_checks(run.get("checks"), EMPLOYEE_CHECKS if key == "employee-acp" else PROFILE_CHECKS)
                raw = read_json(evidence.file(directory, run.get("report"), "json"))
                ids = verify_probe(raw, key, arch, capability, boundary, gateway, probe_digest)
                require(seen_ids.isdisjoint(ids), "reused probe session or tool IDs across runs")
                seen_ids.update(ids)
        else:
            names = CHECKS[capability]
            if key == "employee-acp":
                names = EMPLOYEE_CAPABILITY_CHECKS.get(capability, names)
            verify_checks(observation.get("checks"), names)


def audit(matrix, evidence_root, keys, candidate=None):
    fields(matrix, ("schema", "release", "agents"), "matrix")
    require(type(matrix["schema"]) is int and matrix["schema"] == 1, "unsupported matrix schema")
    require(candidate is None or matches(candidate, r"[0-9a-f]{40}"), "invalid release candidate commit")
    require(len(keys) == len(set(keys)), "duplicate canonical key")
    status_map(matrix["release"], RELEASE, (), "release")
    require(isinstance(matrix["agents"], list), "agents must be a list")
    evidence = Evidence(evidence_root, candidate)
    packages = {arch: {} for arch in ARCHITECTURES}
    seen_ids = set()
    for arch in ARCHITECTURES:
        for kind in FORMATS:
            if matrix["release"][f"{arch}/{kind}"] == "passed":
                packages[arch][kind] = verify_package(evidence, arch, kind)
        require(len(set(packages[arch].values())) <= 1, f"{arch}: ZIP and MSI gateway digests differ")
    if matrix["release"]["macos"] == "passed":
        verify_macos(evidence)
    totals = Counter(dict.fromkeys(STATUSES, 0))
    model_totals = Counter(dict.fromkeys(BOUNDARIES, 0))
    gaps = 0
    cells = Counter(dict.fromkeys(ARCHITECTURES, 0))
    seen_keys = set()
    for row in matrix["agents"]:
        fields(row, ("key", "receipt", "architectures"), "agent")
        key = row["key"]
        require(isinstance(key, str) and key in keys and key not in seen_keys,
                "unknown or duplicate matrix key")
        seen_keys.add(key)
        require(row["receipt"] == key + ".md"
                and (ROOT / "docs/dev/acp/windows" / row["receipt"]).is_file(),
                f"{key}: missing per-agent redacted receipt")
        fields(row["architectures"], ARCHITECTURES, f"{key} architectures")
        for arch, cell in row["architectures"].items():
            label = f"{key}/{arch}"
            fields(cell, ("architecture", "capabilities", "first_gap", "rerun"), label)
            require(cell["architecture"] == arch and nonempty(cell["rerun"]),
                    f"{label}: wrong native architecture or missing rerun command")
            capabilities = cell["capabilities"]
            status_map(capabilities, CHECKS, OPTIONAL, label)
            missing = sum(status not in CLOSED for status in capabilities.values())
            applicable = ("authenticated_host",) if key == "employee-acp" else MODEL_SOURCES
            require(all(capabilities[source] != "passed" for source in SOURCES if source not in applicable),
                    f"{label}: unsupported product/model route")
            viable = any(capabilities[source] == "passed" for source in applicable)
            if not viable and all(capabilities[source] in CLOSED for source in applicable):
                missing += 1
            require(nonempty(cell["first_gap"]) if missing else cell["first_gap"] is None,
                    f"{label}: first gap disagrees with coverage")
            claims = {name: status for name, status in capabilities.items() if status in CLOSED}
            if claims:
                try:
                    verify_cell(evidence, key, arch, claims, packages[arch], seen_ids)
                except (ValueError, OSError, AssertionError, KeyError, TypeError, AttributeError) as error:
                    raise MatrixError(f"{label}: {error}") from error
                for source in applicable:
                    if claims.get(source) == "passed":
                        model_totals.update(BOUNDARIES)
            totals.update(capabilities.values())
            gaps += missing
            cells[arch] += 1
    missing_keys = sorted(set(keys) - seen_keys)
    require(not missing_keys, f"missing canonical keys: {', '.join(missing_keys)}")
    release_gaps = sum(status != "passed" for status in matrix["release"].values())
    return {
        "keys": len(seen_keys), "native_cells": sum(cells.values()), "cells_by_architecture": dict(cells),
        "capabilities": dict(totals), "verified_model_runs": dict(model_totals),
        "unresolved_required_capabilities": gaps, "release_checks": matrix["release"],
        "release_ready": gaps == 0 and release_gaps == 0,
    }


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--matrix", type=Path, required=True)
    parser.add_argument("--evidence-root", type=Path, default=ROOT / "docs/dev/acp/windows/evidence")
    parser.add_argument("--candidate", help="full Git commit of the release candidate under review")
    parser.add_argument("--strict", action="store_true", help="fail on any open release requirement")
    args = parser.parse_args(argv)
    try:
        keys = canonical_keys()
        require(len(keys) == 42, f"expected 42 canonical keys, found {len(keys)}")
        result = audit(read_json(args.matrix), args.evidence_root, keys, args.candidate)
    except (ValueError, OSError, KeyError, RuntimeError, TypeError, AttributeError,
            IndexError, BadZipFile) as error:
        print(f"Windows ACP matrix: {error}", file=sys.stderr)
        return 1
    print(json.dumps(result, ensure_ascii=False, indent=2))
    return int(args.strict and not result["release_ready"])


if __name__ == "__main__":
    sys.exit(main())
