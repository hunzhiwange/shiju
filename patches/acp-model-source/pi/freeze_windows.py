"""Freeze official Pi inputs into the existing Windows component installer format.

Reads the two original upstream locks. Never invokes npm, lifecycle scripts,
vendor processes, a compiler, an installer, or a packaging command.
"""
import argparse
import base64
import difflib
import gzip
import hashlib
import io
import json
from pathlib import Path, PurePosixPath, PureWindowsPath
import re
import struct
import tarfile
from urllib.request import urlopen

ROOT = Path(__file__).resolve().parents[3]
ASSETS = Path(__file__).resolve().parent
import sys
sys.path.insert(0, str(ROOT / "crates/libs/acp-agent-registry/src/managed_runtime"))
from windows_pi_components import member_path, validate_metadata
CONTRACT = ROOT / "crates/libs/acp-agent-registry/src/managed_runtime/windows/pi.json"
PATCH = CONTRACT.with_suffix(".patch")
LOCKS = {
    "adapter": (
        "https://raw.githubusercontent.com/svkozak/pi-acp/8be5f22769f71d759aa48d798416c56e8be101ef/package-lock.json",
        "e257ee4cbe345ee0de44714d34401ed2ed14de41abc2c6ed7511b1a3d923c606",
    ),
    "engine": (
        "https://raw.githubusercontent.com/badlogic/pi-mono/781152fc24841dc54b22284514604048ebe5e2c9/package-lock.json",
        "25db3fdf4e786beb588bc37b9203891fbfd987a55853896f9a34b69c683be6bb",
    ),
}
ENTRY = "node_modules/pi-acp/dist/index.js"
ENGINE = "engine/node_modules/@mariozechner/pi-coding-agent/dist/cli.js"
OMITTED = {"koffi": "optional interactive VT-input FFI; ACP RPC does not enable terminal VT input"}


def sha(data):
    return hashlib.sha256(data).hexdigest()


def fetch(url, cache):
    if not url.startswith("https://"):
        raise ValueError("Pi source must use HTTPS")
    path = cache / sha(url.encode())
    if not path.exists():
        with urlopen(url, timeout=60) as response:
            if not response.url.startswith("https://"):
                raise ValueError("Pi source redirect must use HTTPS")
            data = response.read(256 * 1024 * 1024 + 1)
        if len(data) > 256 * 1024 * 1024:
            raise ValueError("Pi source exceeds limit")
        path.write_bytes(data)
    return path.read_bytes()


def integrity(data, expected):
    algorithm, encoded = expected.split("-", 1)
    if algorithm not in ("sha512", "sha256") or base64.b64encode(
            hashlib.new(algorithm, data).digest()).decode() != encoded:
        raise ValueError("Pi archive differs from upstream lock integrity")


def supported(item, architecture):
    for field, target in (("os", "win32"), ("cpu", architecture)):
        values = item.get(field, [])
        positive = [value for value in values if not value.startswith("!")]
        if "!" + target in values or (positive and target not in positive and "any" not in positive):
            return False
    return True


def native_member(contents, architecture, dll):
    if len(contents) < 64 or contents[:2] != b"MZ":
        raise ValueError("Pi native member is not a PE image")
    offset, = struct.unpack_from("<I", contents, 60)
    if offset < 64 or offset + 26 > len(contents) or contents[offset:offset + 4] != b"PE\0\0":
        raise ValueError("Pi native member has an invalid PE header")
    machine, = struct.unpack_from("<H", contents, offset + 4)
    size, flags, magic = struct.unpack_from("<HHH", contents, offset + 20)
    if (machine != {"x64": 0x8664, "arm64": 0xaa64}[architecture]
            or size < 112 or not flags & 2 or bool(flags & 0x2000) != dll or magic != 0x20b):
        raise ValueError("Pi native member differs from target architecture or image kind")


def resolve(packages, context, name):
    parent = PurePosixPath(context)
    for base in (parent, *parent.parents):
        if base.name == "node_modules":
            continue
        key = (base / "node_modules" / name).as_posix()
        if key in packages:
            return key
    raise ValueError(f"Dependency absent from original lock: {context}: {name}")


def closure(packages, start, architecture):
    """Preserve original Node resolution, nested versions and workspace origins."""
    selected, omitted = {}, []

    def visit(key, optional=False):
        item = packages[key]
        if item.get("link"):
            key = item["resolved"]
            item = packages[key]
        if key in selected:
            return
        if not supported(item, architecture):
            if not optional:
                raise ValueError("Required dependency has no Windows target: " + key)
            omitted.append({"path": key, "reason": "other platform or architecture"})
            return
        selected[key] = item
        edges = dict(item.get("dependencies", {}))
        optional_edges = item.get("optionalDependencies", {})
        edges.update(optional_edges)
        for name in item.get("peerDependencies", {}):
            if not item.get("peerDependenciesMeta", {}).get(name, {}).get("optional"):
                edges.setdefault(name, item["peerDependencies"][name])
        for name in sorted(edges):
            is_optional = name in optional_edges
            if name.startswith("@types/"):
                omitted.append({"parent": key, "name": name, "path": resolve(packages, key, name),
                                "reason": "declarations only; verified to contain no runtime payload"})
                continue
            if is_optional and name in OMITTED:
                omitted.append({"parent": key, "name": name, "reason": OMITTED[name]})
                continue
            try:
                dependency = resolve(packages, key, name)
            except ValueError:
                if not is_optional:
                    raise
                omitted.append({"parent": key, "name": name, "reason": "absent from original lock"})
                continue
            visit(dependency, is_optional)

    visit(start)
    return selected, omitted


def runtime_path(name):
    parts = name.split("/")
    parent = ""
    for index, part in enumerate(parts):
        plain = part.removeprefix("@") if parent == "node_modules" and index < len(parts) - 1 else part
        if (not re.fullmatch(r"[A-Za-z0-9._-]+", plain) or plain in (".", "..")
                or plain.endswith(".") or PureWindowsPath(plain).is_reserved()
                or re.match(r"^(COM|LPT)[0-9](?:\.|$)", plain, re.I)):
            return False
        parent = part
    return True


def npm_component(data, url, prefix, omitted_declarations=None):
    members = {}
    aliases = {}
    redundant = None
    directories = set()
    with tarfile.open(fileobj=io.BytesIO(data), mode="r:gz") as archive:
        for entry in archive:
            if entry.isdir():
                if entry.name.rstrip("/") not in ("package", "package/."):
                    validate_metadata(entry)
                    directories.add(member_path(entry.name))
                continue
            if not entry.isfile() or not entry.name.startswith("package/"):
                raise ValueError(f"Pi npm archive contains non-regular member: {url}: {entry.name}: {entry.type!r}")
            try:
                validate_metadata(entry)
            except RuntimeError as error:
                raise ValueError(f"{url}: {entry.name}: {entry.pax_headers}") from error
            name = member_path(entry.name)
            if name.startswith("@types/") and name.endswith((".d.ts", ".d.ts.map")):
                if omitted_declarations is not None:
                    omitted_declarations.append({"path": name, "sha256": sha(archive.extractfile(entry).read())})
                continue
            if entry.name == "package/./dist/index.js":
                if redundant is not None:
                    raise ValueError("Repeated Pi redundant archive member")
                redundant = sha(archive.extractfile(entry).read())
                continue
            if not runtime_path(prefix + "/" + name) or name.casefold() in aliases:
                raise ValueError("Pi npm member violates Windows path contract: " + url + ": " + name)
            aliases[name.casefold()] = name
            contents = archive.extractfile(entry).read()
            members[name] = {"size": len(contents), "sha256": sha(contents)}
        if archive.pax_headers:
            raise ValueError("Pi npm archive contains global metadata overrides")
    parents = {parent.as_posix() for name in members for parent in PurePosixPath(name).parents}
    if directories - parents - {"@types"}:
        raise ValueError("Pi npm archive contains undeclared empty directories")
    if redundant is not None and members.get("dist/index.js", {}).get("sha256") != redundant:
        raise ValueError("Pi redundant archive member differs from canonical content")
    return {"format": "npm_tgz", "url": url, "size": len(data), "sha256": sha(data),
            "unpacked_size": len(gzip.decompress(data)), "prefix": prefix, "files": members}


def patch_adapter(original):
    replacements = [
        ('    const cmd = params.piCommand ?? "pi";\n'
         '    const args = ["--mode", "rpc", "--no-themes"];',
         '    if (params.piCommand) throw new Error("Windows Pi engine overrides are forbidden");\n'
         '    const cmd = process.execPath;\n'
         '    const { fileURLToPath } = await import("node:url");\n'
         '    const engine = fileURLToPath(new URL("../../../' + ENGINE + '", import.meta.url));\n'
         '    const args = [engine, "--mode", "rpc", "--no-themes"];\n'
         '    if (process.env.VW_PI_RELAY_TOKEN) {\n'
         '      args.push("--no-skills", "--no-extensions", "--no-prompt-templates");\n'
         '    }'),
        ('function getPiAcpDir() {\n  return join(homedir(), ".pi", "pi-acp");\n}',
         'function getPiAcpDir() {\n'
         '  const directory = process.env.PI_ACP_STATE_DIR;\n'
         '  if (directory !== undefined) {\n'
         '    if (!/^[A-Za-z]:[\\\\/]/.test(directory) || directory.includes("\\0")) {\n'
         '      throw new Error("Windows Pi requires an absolute private state directory");\n'
         '    }\n'
         '    if (process.env.VW_PI_RELAY_TOKEN) {\n'
         '      const home = process.env.PI_CODING_AGENT_DIR;\n'
         '      if (!home || !/^[A-Za-z]:[\\\\/]/.test(home) || home.includes("\\0")) {\n'
         '        throw new Error("Windows Pi requires an absolute private agent directory");\n'
         '      }\n'
         '      process.env.HOME = home;\n'
         '      process.env.USERPROFILE = home;\n'
         '    }\n'
         '    return directory;\n'
         '  }\n'
         '  return join(homedir(), ".pi", "pi-acp");\n}'),
    ]
    result = original.decode("utf-8")
    for before, after in replacements:
        if result.count(before) != 1:
            raise ValueError("Pi bundled adapter differs from reviewed patch anchor")
        result = result.replace(before, after)
    patch = "".join(difflib.unified_diff(original.decode().splitlines(True), result.splitlines(True),
                                         fromfile="a/" + ENTRY, tofile="b/" + ENTRY))
    return result.encode(), patch.encode()


def freeze(cache):
    cache.mkdir(parents=True, exist_ok=True)
    locks = {}
    sources = {}
    for name, (url, digest) in LOCKS.items():
        data = fetch(url, cache)
        if sha(data) != digest:
            raise ValueError("Original Pi lock identity mismatch")
        locks[name] = json.loads(data)["packages"]
        sources[name] = {"url": url, "sha256": digest}
    contract = json.loads(CONTRACT.read_text(encoding="utf-8"))
    receipt = {"original_locks": sources, "targets": {}}
    patch = None
    for architecture, key in (("x64", "x86_64"), ("arm64", "aarch64")):
        candidate = contract[key]["candidate"]
        # Node and its license are fixed raw components shared with Gemini.
        gemini = json.loads(CONTRACT.with_name("gemini.json").read_text(encoding="utf-8"))[key]
        components = [component for component in gemini["components"]
                      if component["format"] == "raw"]
        if components[0]["sha256"] != candidate["node"]["sha256"]:
            raise ValueError("Pi and Gemini fixed Node identities differ")
        # The verifier treats every .node suffix as a native addon. Preserve the
        # exact license bytes under a text filename, rather than a false PE path.
        for component in components:
            if "LICENSE.node" in component["files"]:
                component["files"]["LICENSE-Node.txt"] = component["files"].pop("LICENSE.node")
        provenance = []
        omitted = []
        for group, start in (("adapter", ""), ("engine", "packages/coding-agent")):
            packages = locks[group]
            selected, skips = closure(packages, start, architecture)
            for skip in skips:
                if skip.get("name", "").startswith("@types/"):
                    item = packages[skip["path"]]
                    declarations = fetch(item["resolved"], cache)
                    integrity(declarations, item["integrity"])
                    with tarfile.open(fileobj=io.BytesIO(declarations), mode="r:gz") as archive:
                        if any(not (member.isfile() or member.isdir()) or
                               (member.isfile() and not member.name.endswith((".ts", ".json", ".md", "/LICENSE")))
                               for member in archive):
                            raise ValueError("Type-only dependency unexpectedly contains runtime payload")
                    skip.update(url=item["resolved"], integrity=item["integrity"], sha256=sha(declarations))
            omitted.extend({"lock": group, **item} for item in skips)
            for location, item in sorted(selected.items()):
                workspace = location.startswith("packages/") and "/node_modules/" not in location
                if location == "":
                    name = "pi-acp"
                    prefix = "node_modules/pi-acp"
                elif workspace:
                    name = item["name"]
                    prefix = "engine/node_modules/" + name
                else:
                    name = location.rsplit("node_modules/", 1)[1]
                    prefix = ("engine/" if group == "engine" else "") + location
                    if group == "engine" and location.startswith("packages/"):
                        source_workspace, nested = location.split("/node_modules/", 1)
                        prefix = "engine/node_modules/" + packages[source_workspace]["name"] + "/node_modules/" + nested
                if location == "" or workspace:
                    meta = json.loads(fetch("https://registry.npmjs.org/" + name + "/" + item["version"], cache))
                    if meta["version"] != item["version"] or meta["name"] != name:
                        raise ValueError("Pi workspace publication identity mismatch")
                    if workspace and meta.get("gitHead") != candidate["engine"]["source_commit"]:
                        raise ValueError("Pi workspace publication differs from original source commit")
                    for field in ("dependencies", "optionalDependencies", "peerDependencies"):
                        if meta.get(field, {}) != item.get(field, {}):
                            raise ValueError("Pi published workspace differs from source lock: " + name)
                    url, sri = meta["dist"]["tarball"], meta["dist"]["integrity"]
                else:
                    url, sri = item["resolved"], item["integrity"]
                data = fetch(url, cache)
                integrity(data, sri)
                if name in ("pi-acp", "@mariozechner/pi-coding-agent"):
                    pin = candidate["adapter" if name == "pi-acp" else "engine"]
                    if sha(data) != pin["archive_sha256"] or len(data) != pin["size"] or sri != pin["integrity"]:
                        raise ValueError("Pi direct archive differs from previously fixed official input")
                declarations = []
                component = npm_component(data, url, prefix, declarations)
                with tarfile.open(fileobj=io.BytesIO(data), mode="r:gz") as archive:
                    for entry in archive:
                        if entry.isfile() and entry.name.lower().endswith((".exe", ".dll", ".node")):
                            native_member(archive.extractfile(entry).read(), architecture,
                                          not entry.name.lower().endswith(".exe"))
                    metadata = json.load(archive.extractfile("package/package.json"))
                    if metadata["name"] != name or metadata["version"] != item["version"]:
                        raise ValueError("Pi dependency identity differs from original lock")
                    if location == "":
                        original = archive.extractfile("package/dist/index.js").read()
                        if sha(original) != candidate["adapter"]["upstream_entry_sha256"]:
                            raise ValueError("Pi adapter entry differs from fixed official input")
                        output, current_patch = patch_adapter(original)
                        if patch is not None and patch != current_patch:
                            raise ValueError("Pi architectures produced different adapter patches")
                        patch = current_patch
                components.append(component)
                provenance.append({"lock": group, "location": location, "package": name,
                                   "version": item["version"], "integrity": sri,
                                   "license": metadata.get("license", item.get("license")),
                                   "url": url, "prefix": prefix, "sha256": sha(data),
                                   "omitted_declarations": declarations})
        files = {}
        for component in components:
            for name, item in component["files"].items():
                destination = component.get("prefix", "")
                destination = destination + "/" + name if destination else name
                if destination in files:
                    raise ValueError("Pi component destinations overlap")
                files[destination] = item["sha256"]
        if files[ENGINE] != candidate["engine"]["entry_sha256"]:
            raise ValueError("Pi engine differs from fixed official input")
        original = {ENTRY: files[ENTRY]}
        files[ENTRY] = sha(output)
        contract[key] = {
            "status": "reviewed", "candidate": candidate, "layout": "standalone",
            "package": "pi-acp", "version": "0.0.22-windows-native-v1",
            "bin": "node.exe", "script": ENTRY, "args": [], "archive_format": "components",
            "components": components, "files": dict(sorted(files.items())),
            "original": original, "patch_sha256": sha(patch),
            "cli_local": False, "session_model": False,
        }
        receipt["targets"][architecture] = {"packages": provenance, "omitted_optional": omitted}
    # Update only Pi-owned contracts after both target closures are complete.
    PATCH.write_bytes(patch)
    CONTRACT.write_text(json.dumps(contract, indent=2) + "\n", encoding="utf-8")
    (ASSETS / "windows-sources.json").write_text(json.dumps(receipt, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("cache", type=Path)
    freeze(cli.parse_args().cache)
