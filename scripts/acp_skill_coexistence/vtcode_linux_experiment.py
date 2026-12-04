"""Derive the ARM64 VT Code isolation receipt and overlay for a detached gateway experiment."""
import argparse
import hashlib
import json
import os
from pathlib import Path

from verify_acp_integration import require
from verify_acp_linux_backend import sha256
from .vtcode_linux_reviewed import (
    ARM64_REFERENCE, CONTRACT, LAUNCHER, PINS, TARGET, preflight, read_json, source_contract, verify_candidate,
)

ROOT = CONTRACT.parents[3]
MANIFEST = CONTRACT.relative_to(ROOT)
EVIDENCE = ROOT / "docs/dev/acp/mcp-acceptance/linux/evidence/vtcode"
EXPERIMENT = EVIDENCE.parents[1] / "vtcode-arm64-gateway-experiment.json"
NATIVE = "2026-12-04-arm64-exec-lock-candidate.json"
BINDING = "2026-12-04-arm64-gateway-binding-revocation.json"
OBSERVATIONS = {
    NATIVE: "7c49a9be9c65ea9f1acc2a9eb481c025618b08061ac190ba4b46a840d1cbe6c7",
    BINDING: "c929cd35183476de727764686e06f1ad1678d84dc4697a9b94f877657062b8fc",
}
NATIVE_CHECKS = ("bubblewrap", "user_namespace", "seccomp", "readonly_config", "unix_relay")


def json_bytes(value):
    return (json.dumps(value, indent=2) + "\n").encode()


def isolation_receipt(candidate):
    build = verify_candidate(candidate)
    for name, digest in OBSERVATIONS.items():
        require(sha256(EVIDENCE / name) == digest, f"original evidence digest mismatch for {name}")
    native, binding = (read_json(EVIDENCE / name) for name in (NATIVE, BINDING))
    require(native["passed"] is True and native["stage"] == "complete" and native["non_root"] is True
            and native["target"] == binding["target"] == build["target"] == TARGET
            and native["executable_sha256"] == ARM64_REFERENCE["vtcode"]
            and native["build_receipt_sha256"] == ARM64_REFERENCE["build-receipt.json"]
            and native["launcher_sha256"] == binding["launcher_sha256"] == LAUNCHER
            and binding["artifacts"] == ARM64_REFERENCE and native["acp_version"] == build["version"]
            and native["readonly_probe_exit"] == 0 and native["model_requests"] == 2
            and native["candidate_seccomp_filters"] >= 2,
            "native evidence does not match the fixed ARM64 candidate")

    revoked = binding["gateway_binding"]
    bound_native = revoked["native"]
    require(binding["mode"] == "revocation" and binding["status"] == bound_native["status"] == "passed"
            and binding["test_exit"] == 0 and binding["test_count"] == 1
            and bound_native["acp_handshake"] is True and bound_native["native_model_reply"] is True
            and bound_native["readonly_mounts"] is True
            and bound_native["candidate_seccomp_filters"] == native["candidate_seccomp_filters"],
            "binding evidence did not observe the fixed sandboxed candidate")

    connection_revoked = (revoked["pre_delete_chat_posts"] == 2 and revoked["connection_delete_status"] == 200
                          and revoked["binding_accepted_token_after_delete"] is True
                          and revoked["revoked_relay_status"] == 409 and revoked["revoked_upstream_calls"] == 0)
    cleanup = (native["checks"]["cleanup"] is True
               and native["remaining_observed_processes"] == bound_native["remaining_observed_processes"] == 0
               and revoked["relay_directory_removed"] is True)
    checks = {name: native["checks"][name] for name in NATIVE_CHECKS}
    checks.update(revocation=connection_revoked, cleanup=cleanup)
    require(all(passed is True for passed in checks.values()), "incomplete VT Code isolation evidence")
    return {
        "target": TARGET,
        "non_root": native["non_root"],
        "executable_sha256": native["executable_sha256"],
        "build_receipt_sha256": native["build_receipt_sha256"],
        "checks": checks,
        "evidence_sha256": OBSERVATIONS,
        "launcher_sha256": native["launcher_sha256"],
        "gateway_binding_test_sha256": binding["test_sha256"],
    }


def prepare(checkout, payload):
    require(checkout.resolve(strict=True) == checkout and not checkout.is_relative_to(ROOT)
            and not any(os.path.lexists(path / ".git") for path in (checkout, *checkout.parents)),
            "VT Code experiment requires a separate extracted source archive")
    envelope = read_json(EXPERIMENT)
    require(envelope["experimental_only"] is True and envelope["production_approved"] is False
            and envelope["target"] == TARGET, "invalid VT Code ARM64 experiment input")
    for name, digest in envelope["snapshot_files"].items():
        path = checkout / name
        require(path.resolve(strict=True) == path and sha256(path) == digest, f"snapshot digest mismatch for {name}")
    manifest = checkout / MANIFEST
    require(manifest.resolve(strict=True) == manifest and manifest.stat().st_nlink == 1
            and sha256(manifest) == envelope["production_manifest_sha256"],
            "experiment must start from the closed VT Code contract")
    receipt = payload / "isolation-receipt.json"
    require(receipt.read_bytes() == json_bytes(isolation_receipt(payload)), "payload isolation receipt differs from the observations")
    review = {key: sha256(payload / name) for name, key in PINS.items()}
    require(review == envelope["review"], "candidate package differs from experiment input")
    contract = source_contract(payload, manifest)
    require(contract["managed_source_candidate"]["patched_tree_sha256"] == envelope["source_tree_sha256"],
            "experiment source tree digest mismatch")
    contract["managed_runtime"]["targets"][TARGET] = review
    preflight(payload, contract)
    content = json_bytes(contract)
    require(hashlib.sha256(content).hexdigest() == envelope["experiment_manifest_sha256"],
            "generated experiment contract digest mismatch")
    manifest.write_bytes(content)
    print(envelope["experiment_manifest_sha256"])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="mode", required=True)
    receipt = commands.add_parser("receipt")
    receipt.add_argument("--candidate", type=Path, required=True)
    receipt.add_argument("--output", type=Path, required=True)
    overlay = commands.add_parser("prepare")
    overlay.add_argument("--checkout", type=Path, required=True)
    overlay.add_argument("--payload", type=Path, required=True)
    args = parser.parse_args()
    if args.mode == "receipt":
        content = json_bytes(isolation_receipt(args.candidate))
        with args.output.open("xb") as output:
            output.write(content)
        return
    prepare(args.checkout, args.payload)


if __name__ == "__main__":
    main()
