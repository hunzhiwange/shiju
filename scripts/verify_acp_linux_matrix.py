#!/usr/bin/env python3
"""Audit the ACP Linux release matrix without running acceptance probes."""

import argparse
from collections import Counter
import json
from pathlib import Path, PurePosixPath
import re

from verify_acp_linux_backend import (
    BINARIES, DRIVERS, ELF_MACHINES, MODEL_PHASES, OPTIONAL_PHASES, PHASES,
    canonical_keys, sha256,
)
import verify_acp_linux_backend as harness


ARCHITECTURES = tuple(ELF_MACHINES)
PREFIX = ("key", "任务", "候选版本", "验收记录")
SUFFIX = ("内置专用", "接续角色与缺口")
CAPABILITIES = {
    "installation": ("installation", ("install_or_discover", "runtime_identity")),
    "launch": ("launch", ("initialize", "session_new")),
    "cli_local": ("cli_local", ("source_readback", "model_request")),
    "session_model": ("session_model", ("capability_readback", "source_readback", "model_request")),
    "continuation": ("continuation", ("streaming", "prior_turn")),
    "recovery": ("recovery", ("restart", "session_binding")),
    "skill": ("mounts", ("capability_readback", "selected_skill", "unselected_skill_hidden")),
    "mcp": ("mounts", ("capability_readback", "tool_effect", "same_call_id")),
    "approval": ("approval", ("allow_effect", "deny_no_effect", "revocation")),
    "cancellation": ("cancellation", ("cancel_effect", "next_turn")),
    "cleanup": ("cleanup", ("process_cleanup", "isolated_state")),
}
SHARED = ("installation", "launch")
SCOPED = tuple(name for name in CAPABILITIES if name not in (*SHARED, *MODEL_PHASES))
LIFECYCLE = ("continuation", "cancellation", "cleanup")
MATRIX_PHASES = (*SHARED, *MODEL_PHASES,
                 *(f"{name}@{source}" for name in SCOPED for source in MODEL_PHASES))
STATUS = {"待", "阻", "否", "通"}
COUNTS = ("assertions", "gateway_requests", "effects", "rejections")
WORKBENCH_CHECKS = {
    "Linux": ("acp_integration", "platform_lifecycle", "workbench_gateway", "recovery_rejection"),
    "macOS": ("workbench_recovery", "platform_dispatch", "reviewed_mounts"),
}
PACKAGE_CHECKS = ("metadata", "native_binary", "dependencies", "permissions", "install_upgrade",
                  "installed_entrypoints", "desktop_gateway")


class MatrixError(ValueError):
    pass


def require(condition, message):
    if not condition:
        raise MatrixError(message)


def parse_status(cell):
    require(cell.strip(), "missing architecture status")
    default, *overrides = cell.split()
    require(default in ("待", "阻"), "architecture baseline must be 待 or 阻")
    result = dict.fromkeys(MATRIX_PHASES, default)
    seen = set()
    for override in overrides:
        capability, _, status = override.partition("=")
        fields = [capability]
        if capability in SCOPED:
            fields = [f"{capability}@{source}" for source in MODEL_PHASES]
            require(status in ("待", "阻"), f"{capability}: claim must specify a model source")
        require(all(field in result and field not in seen for field in fields) and status in STATUS,
                f"invalid or duplicate capability: {override}")
        for field in fields:
            result[field] = status
            seen.add(field)
    return result


def matrix_rows(path, evidence_root, keys):
    rows = {}
    tasks = set()
    header = False
    for line in path.read_text(encoding="utf-8").splitlines():
        if not line.startswith("|"):
            continue
        cells = tuple(cell.strip() for cell in line.strip("|").split("|"))
        if cells[:1] == ("key",):
            require(not header and cells == (*PREFIX, *ARCHITECTURES, *SUFFIX),
                    "invalid or duplicate matrix architecture columns")
            header = True
        elif header and cells[0].startswith("`"):
            require(len(cells) == len(PREFIX) + len(ARCHITECTURES) + len(SUFFIX),
                    "incomplete matrix row")
            key, task, version, link, *status = cells
            key = key.strip("`")
            require(key in keys, f"unknown key: {key}")
            require(key not in rows, f"duplicate key: {key}")
            require(task in {str(number) for number in range(5, 47)} and task not in tasks,
                    f"{key}: invalid or duplicate source task")
            tasks.add(task)
            href = re.fullmatch(r"\[[^\]]+\]\(([^)]+)\)", link)
            record = evidence_root / (key + ".md")
            require(href and (path.parent / href[1]).resolve() == record.resolve()
                    and record.is_file(), f"{key}: missing adapter record")
            require(version and (status[-2] == "—") == (key != "employee-acp") and status[-1],
                    f"{key}: missing ownership or invalid built-in column")
            rows[key] = dict(zip(ARCHITECTURES, map(parse_status, status[:-2])))
    require(header, "missing architecture columns")
    missing = sorted(set(keys) - rows.keys())
    require(not missing, f"missing key: {', '.join(missing)}")
    return rows


def no_duplicate_fields(pairs):
    fields = {}
    for key, value in pairs:
        require(key not in fields, f"duplicate JSON field: {key}")
        fields[key] = value
    return fields


def read_report(path):
    report = json.loads(path.read_text(encoding="utf-8"), object_pairs_hook=no_duplicate_fields)
    require(isinstance(report, dict), f"{path.name}: expected JSON object")
    return report


def digest(value):
    return isinstance(value, str) and re.fullmatch(r"[0-9a-f]{64}", value) is not None


def count(value, minimum=0):
    return type(value) is int and value >= minimum


def verify_receipt(directory, observation, label):
    require(isinstance(observation, dict) and observation.get("passed") is True
            and type(observation.get("exit_code")) is int and observation["exit_code"] == 0
            and count(observation.get("assertions"), 1), f"{label}: no completed assertions")
    filename = observation.get("report")
    require(isinstance(filename, str) and re.fullmatch(r"[a-zA-Z0-9_.-]+\.(json|md|txt)", filename)
            and not filename.endswith(".review.json"), f"{label}: invalid receipt name")
    raw = directory / filename
    require(raw.is_file() and not raw.is_symlink() and digest(observation.get("report_sha256"))
            and observation["report_sha256"] == sha256(raw), f"{label}: receipt digest mismatch")
    return raw


def identified(entry):
    return (isinstance(entry, dict) and isinstance(entry.get("version"), str)
            and bool(entry["version"].strip()) and digest(entry.get("sha256")))


def candidate_matches(record, candidate):
    return (isinstance(candidate, str) and re.fullmatch(r"[0-9a-f]{40}", candidate)
            and record.get("candidate_commit") == candidate)


def verify_harness_report(report, key):
    require(isinstance(report.get("glibc"), str) and re.fullmatch(r"\d+\.\d+", report["glibc"]),
            "missing native GNU libc version")
    binaries = report.get("binaries")
    require(isinstance(binaries, dict) and binaries.keys() == BINARIES.keys()
            and all(identified(binary) for binary in binaries.values()), "missing binary identity")
    driver = DRIVERS / (key.replace("-", "_") + "_linux_acceptance.py")
    source = report.get("source")
    require(driver.is_file() and source == {
        "harness_sha256": sha256(Path(harness.__file__)), "driver_sha256": sha256(driver),
    }, "harness or adapter driver digest mismatch")
    phases = report.get("phases")
    require(isinstance(phases, dict) and phases.keys() == set(PHASES), "incomplete phases")
    for phase, row in phases.items():
        require(isinstance(row, dict) and row.get("status") in
                ("passed", "not_supported", "blocked", "failed")
                and all(count(row.get(field)) for field in COUNTS)
                and row["effects"] + row["rejections"] <= row["assertions"],
                f"{phase}: invalid completion fields")
    total = sum(row["assertions"] for row in phases.values())
    complete = any(phases[phase]["status"] == "passed" for phase in MODEL_PHASES) and all(
        row["status"] == "passed" or (phase in OPTIONAL_PHASES and row["status"] == "not_supported")
        for phase, row in phases.items()
    )
    require(report.get("gateway_cleanup") == "passed" and total > 0
            and count(report.get("assertions"), 1) and report["assertions"] == total
            and count(report.get("exit_code"))
            and report.get("passed") is complete
            and (report["exit_code"] == 0) == complete
            and (("error" not in report) if complete else
                 report.get("error", {}).get("category") == "incomplete_acceptance"),
            "inconsistent report completion, assertions or cleanup")
    return phases


def check_observation(capability, status, phases, route, scope=""):
    phase, required = CAPABILITIES[capability]
    row = phases[phase]
    expected = "passed" if status == "通" else "not_supported"
    message = "phase did not pass" if status == "通" else "phase has no verified rejection"
    scoped_rejection = bool(scope and status == "否" and row.get("status") == "passed")
    require(row.get("status") == expected or scoped_rejection, f"{phase}: {message}")
    observation = "effects" if status == "通" else "rejections"
    require(all(count(row.get(field), 1) for field in ("assertions", "gateway_requests", observation)),
            f"{capability}: missing gateway observations")
    require(identified(route) and isinstance(route.get("entrypoint"), str)
            and PurePosixPath(route["entrypoint"]).is_absolute(),
            f"{capability}: missing observed adapter version, digest or absolute entrypoint")
    if capability in MODEL_PHASES:
        require(route.get("source") == capability, f"{capability}: missing source identity")
        if status == "通":
            require(row.get("upstream") in ("loopback", "supplier")
                    and route.get("upstream") == row["upstream"], f"{capability}: upstream mismatch")
    if status == "否":
        require(phase in OPTIONAL_PHASES
                and (scoped_rejection or row.get("reason") == "unsupported_by_version")
                and isinstance(route.get("version_contract"), str) and route["version_contract"].strip(),
                f"{capability}: missing upstream version contract and protocol rejection")
        required = ("formal_rejection",)
    checks = route.get("checks")
    require(isinstance(checks, list) and all(check in checks for check in required),
            f"{capability}: missing production checks ({', '.join(required)})")


def verify_managed_readback(directory, key, route):
    path = verify_receipt(directory, route.get("capability_receipt"), "session_model capability")
    result = read_report(path)
    response = result.get("response")
    require(result.get("endpoint") == f"/v1/acp-model-source/{key}"
            and result.get("http_status") == 200 and isinstance(response, dict),
            "session_model: missing formal capability response")
    capabilities = response.get("model_source_capabilities")
    require(isinstance(capabilities, list), "session_model: missing model source capability list")
    entries = [entry for entry in capabilities
               if isinstance(entry, dict) and entry.get("source") == "session_model"]
    require(len(entries) == 1 and entries[0].get("status") == "supported",
            "session_model: formal capability still denies this source")


def verify_adapter(root, arch, key, statuses, candidate):
    raw_path = root / arch / (key + ".json")
    review_path = raw_path.with_suffix(".review.json")
    claims = {name: status for name, status in statuses.items() if status in ("通", "否")}
    if not raw_path.exists() and not review_path.exists() and not claims:
        return
    require(raw_path.is_file(), "missing reviewed evidence (formal gateway JSON)")
    report = read_report(raw_path)
    require(report.get("agent") == key and report.get("architecture") == arch,
            "report key or architecture mismatch")
    if not review_path.exists() and not claims:
        return
    require(review_path.is_file(), "missing reviewed evidence (review JSON)")
    review = read_report(review_path)
    require(review.get("architecture") == arch and candidate_matches(review, candidate)
            and review.get("native") is True and review.get("report_sha256") == sha256(raw_path),
            "review candidate, native architecture or report digest mismatch")
    require(review.get("execution") == "formal_gateway", "evidence must use formal_gateway")
    phases = verify_harness_report(report, key)
    observations = review.get("observations")
    require(isinstance(observations, dict) and observations.keys() == claims.keys(),
            "review observations must match the matrix claims")
    for field, status in claims.items():
        capability, _, scope = field.partition("@")
        route = observations[field]
        check_observation(capability, status, phases, route, scope)
        verify_receipt(review_path.parent, route.get("receipt"), field)
        if scope:
            origin = observations.get(scope)
            require(claims.get(scope) == "通" and route.get("source") == scope
                    and all(route.get(name) == origin.get(name)
                            for name in ("entrypoint", "version", "sha256")),
                    f"{field}: route must match the verified model source")
        if capability == "session_model" and status == "通":
            verify_managed_readback(review_path.parent, key, route)
        if key == "employee-acp" and capability == "cli_local" and status == "通":
            require(route.get("upstream") == "supplier" and "authorized_product" in route["checks"],
                    "employee product flow requires authorized product evidence")


def verify_release_report(root, directory, name, candidate, checks, *, package=False):
    path = root / directory / (name + ".review.json")
    if not path.exists():
        return False
    record = read_report(path)
    platform, arch = ("macOS", "arm64") if directory == "macos-arm64" else ("Linux", directory)
    require(record.get("platform") == platform and record.get("architecture") == arch
            and candidate_matches(record, candidate) and record.get("native") is True,
            "candidate or native architecture mismatch")
    require(record.get("execution") == ("installed_package" if package else "gateway_workbench"),
            "release evidence must use the installed package or gateway workbench")
    observations = record.get("checks")
    require(isinstance(observations, dict) and observations.keys() == set(checks),
            "incomplete release checks")
    if package:
        package_arch = {"x86_64": "amd64", "aarch64": "arm64"}[arch] if name == "deb" else arch
        require(record.get("package") == name and record.get("package_architecture") == package_arch
                and identified(record.get("artifact")), "missing package format, architecture or identity")
    for check, observation in observations.items():
        verify_receipt(path.parent, observation, check)
    return True


def audit(path, root, keys, candidate=None):
    require(len(keys) == len(set(keys)), "duplicate key in canonical registry")
    rows = matrix_rows(path, root, set(keys))
    macos = verify_release_report(root, "macos-arm64", "gateway-workbench", candidate,
                                  WORKBENCH_CHECKS["macOS"])
    result = {"keys": len(rows), "macos_regression": macos, "architectures": {}}
    for arch in ARCHITECTURES:
        available = 0
        closed = True
        phase_totals = {name: Counter(dict.fromkeys(sorted(STATUS), 0)) for name in MATRIX_PHASES}
        for key, targets in rows.items():
            statuses = targets[arch]
            try:
                verify_adapter(root, arch, key, statuses, candidate)
            except (ValueError, OSError, TypeError, AttributeError) as error:
                raise MatrixError(f"{key}/{arch}: {error}") from error
            for name, status in statuses.items():
                phase_totals[name][status] += 1
            sources = [source for source in MODEL_PHASES if statuses[source] == "通"]
            available += all(statuses[name] == "通" for name in SHARED) and any(
                all(statuses[f"{name}@{source}"] == "通" for name in LIFECYCLE)
                for source in sources)
            closed &= all(statuses[source] in ("通", "否") for source in MODEL_PHASES) and all(
                statuses[f"{name}@{source}"] in ("通", "否")
                for source in sources for name in SCOPED)
        packages = {
            kind: verify_release_report(root, arch, kind, candidate, PACKAGE_CHECKS, package=True)
            for kind in ("deb", "rpm")
        }
        workbench = verify_release_report(root, arch, "gateway-workbench", candidate,
                                          WORKBENCH_CHECKS["Linux"])
        result["architectures"][arch] = {
            "available": available, "restricted": len(rows) - available, "capabilities": phase_totals,
            "packages": packages, "workbench_regression": workbench,
            "release_ready": bool(closed and available == len(rows) and macos and workbench
                                  and all(packages.values())),
        }
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--matrix", required=True, type=Path)
    parser.add_argument("--evidence-root", required=True, type=Path)
    parser.add_argument("--candidate", help="full commit of the candidate under review")
    args = parser.parse_args()
    try:
        require(args.candidate is None or re.fullmatch(r"[0-9a-f]{40}", args.candidate),
                "--candidate must be a full lowercase Git commit")
        keys = canonical_keys()
        require(len(keys) == 42, f"expected 42 canonical keys, got {len(keys)}")
        summary = audit(args.matrix, args.evidence_root, keys, args.candidate)
    except (ValueError, OSError, RuntimeError, TypeError, AttributeError, IndexError) as error:
        parser.exit(1, f"Linux ACP matrix: {error}\n")
    print(json.dumps(summary, ensure_ascii=False, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
