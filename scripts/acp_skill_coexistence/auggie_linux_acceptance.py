"""Check Auggie native discovery and the production Linux capability gates."""

from base64 import b64encode
import hashlib
from io import BytesIO
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tarfile
import tempfile
from urllib.error import URLError
from urllib.parse import urlencode
from urllib.request import urlopen

from verify_acp_approval import GatewayError
from verify_acp_integration import platform_process

from . import auggie

INSTALL_ROUTE = "/desktop/acp-install/auggie"
MAX_ARCHIVE_BYTES = 32 * 1024 * 1024


def blocked(reason):
    return {"status": "blocked", "reason": reason}


def check_source_gate(context, query, session):
    capabilities = json.loads(context.request("session_model", "/acp-model-source/auggie"))
    sources = capabilities["model_source_capabilities"]
    context.check("session_model", {"source": "cli_local", "status": "supported"} in sources)
    context.check("session_model", [item for item in sources if item["source"] == "session_model"]
                  == [{"source": "session_model", "status": "unsupported", "reason": "unsupported_cli"}])
    route = f"/session/{session}/acp-model-source" + query
    try:
        context.request("session_model", route,
                        {"agent": "auggie", "selection": {"source": "session_model"}}, method="PUT")
    except GatewayError as error:
        context.rejection("session_model", error.status == 400 and
                          "no verified entry point for the selected model source" in str(error))
    else:
        context.check("session_model", False)

    native = json.loads(context.request("cli_local", route,
        {"agent": "auggie", "selection": {"source": "cli_local"}}, method="PUT"))
    context.check("cli_local", native.get("selected_model") == {"source": "cli_local"})


def check_install_gate(context):
    phase = "installation"
    instructions = json.loads(context.request(phase, INSTALL_ROUTE))
    context.check(phase, instructions["supported"] is False and instructions["commands"] == [])
    try:
        context.request(phase, INSTALL_ROUTE + "?report=true", method="POST")
    except GatewayError as error:
        context.rejection(phase, error.status == 400 and "该 ACP 暂无一键安装命令" in str(error))
    else:
        context.check(phase, False)


def stage_native(payload, package, contract):
    integrity = "sha512-" + b64encode(hashlib.sha512(payload).digest()).decode("ascii")
    if integrity != contract["integrity"]:
        raise ValueError("Auggie archive integrity mismatch")
    names = ("package.json", contract["bin"])
    contents = {}
    with tarfile.open(fileobj=BytesIO(payload), mode="r:gz") as archive:
        for name in names:
            members = [member for member in archive.getmembers() if member.name == f"package/{name}"]
            if len(members) != 1 or not members[0].isfile():
                raise ValueError("Unexpected Auggie archive layout")
            with archive.extractfile(members[0]) as source:
                contents[name] = source.read()
    entry_bytes = contents[contract["bin"]]
    if hashlib.sha256(entry_bytes).hexdigest() != contract["original"][contract["bin"]]:
        raise ValueError("Auggie original entry digest mismatch")
    manifest = json.loads(contents["package.json"])
    if (manifest.get("name"), manifest.get("version")) != (contract["package"], contract["version"]):
        raise ValueError("Unexpected Auggie archive package")
    # A failed write must not leave a discoverable, partial package. Reuse only
    # an exact previous staging result; never repair an operator-modified cache.
    if package.exists() or package.is_symlink():
        if (package.is_symlink() or not package.is_dir()
                or {path.name for path in package.iterdir()} != set(contents)
                or any((package / name).is_symlink() or not (package / name).is_file()
                       or (package / name).read_bytes() != content
                       for name, content in contents.items())
                or not os.access(package / contract["bin"], os.X_OK)):
            raise ValueError("Auggie staged package differs from verified archive")
        return package / contract["bin"]
    package.parent.mkdir(parents=True, exist_ok=True, mode=0o700)
    with tempfile.TemporaryDirectory(prefix=".auggie-stage-", dir=package.parent) as directory:
        staged = Path(directory) / "package"
        staged.mkdir(mode=0o700)
        for name, content in contents.items():
            (staged / name).write_bytes(content)
        (staged / contract["bin"]).chmod(0o700)
        staged.rename(package)
    entry = package / contract["bin"]
    return entry


def supported_node(env):
    node = shutil.which("node", path=env["PATH"])
    if node is None:
        return False
    try:
        result = subprocess.run([node, "--version"], env=env, stdin=subprocess.DEVNULL,
                                capture_output=True, timeout=10)
    except (OSError, subprocess.TimeoutExpired):
        return False
    version = re.fullmatch(rb"v(\d+)\.\d+\.\d+", result.stdout.strip())
    return result.returncode == 0 and version is not None and int(version[1]) >= 20


def prepare_candidate(entry, context, contract):
    candidate = context.root / "candidate"
    shutil.copytree(entry.parent, candidate)
    for script in ("apply.py", "apply-linux.py"):
        subprocess.run([sys.executable, "-I", str(auggie.PATCH_DIR / script), str(candidate)],
                       check=True, timeout=30, env=context.env, stdin=subprocess.DEVNULL,
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    return (candidate / contract["bin"]).read_bytes() != entry.read_bytes()


def check_native_discovery(context, bin_dir, contract):
    phase = "launch"
    if not supported_node(context.env):
        return "runtime_unavailable"
    version = contract["version"]
    url = f"https://registry.npmjs.org/@augmentcode/auggie/-/auggie-{version}.tgz"
    try:
        with urlopen(url, timeout=30) as response:
            payload = response.read(MAX_ARCHIVE_BYTES + 1)
    except URLError:
        return "artifact_unavailable"
    context.check(phase, len(payload) <= MAX_ARCHIVE_BYTES)
    package = context.root / "native" / contract["package"]
    entry = stage_native(payload, package, contract)
    context.check(phase, prepare_candidate(entry, context, contract))
    bin_dir.mkdir(mode=0o700)
    (bin_dir / "auggie").symlink_to(entry)
    spec = json.loads(context.request(phase, "/global/config/acp/defaults"))["auggie"]
    verified, _ = auggie.verify_package_entry(Path(spec["command"]), package, contract, original=True)
    context.check(phase, verified == entry and spec["args"] == ["--acp"])
    auggie.verify_version(verified, context.env)
    with platform_process([str(verified), *spec["args"]], context.workspace, context.env,
                          context.root / "auggie-native.log") as client:
        initialized, _ = client.call("initialize", {"protocolVersion": 1, "clientCapabilities": {}})
        context.check(phase, initialized["protocolVersion"] == 1)
    return "credential_unavailable"


def run(context):
    bin_dir = context.root / "native-bin"
    context.env["AUGMENT_DISABLE_AUTO_UPDATE"] = "1"
    context.env["PATH"] = str(bin_dir) + os.pathsep + context.env["PATH"]
    context.start_gateway()
    query = "?" + urlencode({"directory": str(context.workspace)})
    route = "/session" + query
    session = json.loads(context.request("launch", route, {"title": "Auggie Linux acceptance"}))["id"]
    check_source_gate(context, query, session)
    check_install_gate(context)
    contract = json.loads((auggie.MANAGED_DIR / "contracts.json").read_text())["auggie"]
    launch_gap = check_native_discovery(context, bin_dir, contract)

    context.request("cleanup", f"/session/{session}" + query)
    context.close_gateway()
    context.effect("cleanup", not context.cleanup_failed)
    return {
        "installation": blocked("artifact_unavailable"),
        "launch": blocked(launch_gap),
        "cli_local": blocked("credential_unavailable"),
        "session_model": blocked("source_unverified"),
        "continuation": blocked("credential_unavailable"),
        "cancellation": blocked("capability_unverified"),
        "recovery": blocked("capability_unverified"),
        "mounts": blocked("capability_unverified"),
        "approval": blocked("capability_unverified"),
        "cleanup": {"status": "passed"},
    }
