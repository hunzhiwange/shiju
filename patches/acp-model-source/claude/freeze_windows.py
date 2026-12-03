"""Freeze official Claude sources into a Windows component recipe; never install/run them."""

import argparse
import base64
from concurrent.futures import ThreadPoolExecutor
import gzip
import hashlib
import io
import json
from pathlib import Path, PureWindowsPath
import struct
import tarfile
from urllib.request import urlopen

ASSETS = Path(__file__).resolve().parent
LOCK_SHA256 = "802edeecfb557de722928cd4fe74443a3a2cee8513b2c6a8c109269f96a6f3f9"
COMMIT = "84e05eecc51f354a35205f7b3f9ab6caf0699927"
LOCK_URL = f"https://raw.githubusercontent.com/agentclientprotocol/claude-agent-acp/{COMMIT}/package-lock.json"
ADAPTER = "@agentclientprotocol/claude-agent-acp"
SDK = "@anthropic-ai/claude-agent-sdk"
NODE_VERSION = "22.22.3"
ADAPTER_SHA256 = "c30d39645d660445a1ec0ebae06505a6ae599baf2610b280e1b09cd249696e7e"
ADAPTER_INTEGRITY = "sha512-AHyMSwBWg5MOmsN3UZSsw2kEG7HEkFMSWtSGgw20UyTFv9nbM14YtR3ABpXLICKzw+SkZbN/Zlz6vBE8Sk8n+w=="
NODE_SHA256 = {"x64": "780f44f2c53c108bae261ada21a525b4bfe733c020ac85e41bfe94479090ac9b",
               "arm64": "65044d409333b941086486545992141d1145198d7f0e0fc0c3bf62080fd8ee51"}
ENTRY = f"node_modules/{ADAPTER}/dist/index.js"


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def read_lock():
    data = (ASSETS / "windows-upstream-package-lock.json").read_bytes()
    require(hashlib.sha256(data).hexdigest() == LOCK_SHA256, "upstream lock digest mismatch")
    lock = json.loads(data)
    require(lock["lockfileVersion"] == 3 and lock["packages"][""]["name"] == ADAPTER
            and lock["packages"][""]["version"] == "0.31.0", "upstream lock identity mismatch")
    return lock


def applies(record, architecture):
    def matches(values, target):
        return not values or ("!" + target not in values
                              and (target in values or all(v.startswith("!") for v in values)))
    return matches(record.get("os"), "win32") and matches(record.get("cpu"), architecture)


def resolve(packages, importer, name):
    # Preserve npm's original nested layout, including the SDK's own Anthropic SDK.
    parts = importer.split("/") if importer else []
    for length in range(len(parts), -1, -1):
        if length and parts[length - 1] == "node_modules":
            continue
        path = "/".join([*parts[:length], "node_modules", name])
        if path in packages:
            return path
    return None


def closure(lock, architecture):
    require(architecture in ("x64", "arm64"), "unsupported Windows architecture")
    packages = lock["packages"]
    selected, skipped, edges = set(), {}, {}
    pending = [""]
    while pending:
        importer = pending.pop()
        record = packages[importer]
        references = {}
        optional = record.get("optionalDependencies", {})
        dependencies = {**record.get("dependencies", {}), **optional}
        for name in record.get("peerDependencies", {}):
            dependencies.setdefault(name, record["peerDependencies"][name])
        for name in sorted(dependencies):
            optional_peer = record.get("peerDependenciesMeta", {}).get(name, {}).get("optional", False)
            path = resolve(packages, importer, name)
            if path is None:
                require(optional_peer and name not in record.get("dependencies", {})
                        and name not in optional, "missing locked runtime dependency: " + name)
                references[name] = None
                continue
            item = packages[path]
            if not applies(item, architecture):
                require(name in optional, "required dependency has wrong platform: " + path)
                skipped[path] = "non_target_optional_platform"
                continue
            require(not item.get("dev") and not item.get("link"), "runtime dependency is dev/link: " + path)
            require(item.get("resolved", "").startswith("https://registry.npmjs.org/")
                    and item.get("integrity", "").startswith("sha512-"), "unfixed npm source: " + path)
            references[name] = path
            if path not in selected:
                selected.add(path)
                pending.append(path)
        edges[importer] = references
    return sorted(selected), dict(sorted(skipped.items())), edges


def package_name(path):
    return path.rsplit("node_modules/", 1)[-1]


def download(url, cache):
    require(url.startswith(("https://registry.npmjs.org/", "https://nodejs.org/",
                            "https://raw.githubusercontent.com/")), "unapproved source")
    path = cache / hashlib.sha256(url.encode()).hexdigest()
    if not path.exists():
        with urlopen(url, timeout=60) as source:
            data = source.read()
        path.write_bytes(data)
    return path.read_bytes()


def inspect_npm(data, record, name, architecture=None):
    integrity = "sha512-" + base64.b64encode(hashlib.sha512(data).digest()).decode()
    require(integrity == record["integrity"], "npm integrity mismatch: " + name)
    files, metadata, identities = {}, None, {}
    unpacked = gzip.decompress(data)
    with tarfile.open(fileobj=io.BytesIO(data), mode="r:gz") as archive:
        for member in archive:
            require(not member.pax_headers and (member.isfile() or member.isdir()), "unsupported npm member")
            parts = member.name.rstrip("/").split("/")
            require(parts[0] == "package" and all(
                part not in ("", ".", "..") and not part.endswith((".", " "))
                and not PureWindowsPath(part).is_reserved()
                and all(c.isascii() and (c.isalnum() or c in "._-@") for c in part)
                for part in parts), "unsupported Windows npm path: " + member.name)
            for end in range(1, len(parts) + 1):
                prefix = "/".join(parts[:end])
                kind = "file" if end == len(parts) and member.isfile() else "directory"
                previous = identities.setdefault(prefix.casefold(), (prefix, kind))
                require(previous == (prefix, kind), "ambiguous Windows npm path")
            if member.isdir():
                continue
            path = "/".join(parts[1:])
            require(path and path not in files, "duplicate npm member")
            payload = archive.extractfile(member).read()
            files[path] = {"size": len(payload), "sha256": hashlib.sha256(payload).hexdigest()}
            if path == "package.json":
                metadata = json.loads(payload)
            if architecture and path.lower().endswith((".exe", ".dll", ".node")):
                require(pe_architecture(payload) == architecture, "native npm member architecture mismatch")
    require(metadata and metadata["name"] == name and metadata["version"] == record["version"],
            "npm package identity mismatch: " + name)
    for field in ("dependencies", "optionalDependencies", "peerDependencies", "peerDependenciesMeta", "os", "cpu"):
        require(metadata.get(field, {}) == record.get(field, {}), "lock declaration differs: " + name + ":" + field)
    return files, len(unpacked), metadata


def pe_architecture(data):
    require(len(data) >= 64 and data[:2] == b"MZ", "not a PE image")
    offset = struct.unpack_from("<I", data, 60)[0]
    require(offset >= 64 and offset + 26 <= len(data) and data[offset:offset + 4] == b"PE\0\0"
            and data[offset + 24:offset + 26] == b"\x0b\x02", "invalid PE header")
    return {0x8664: "x64", 0xAA64: "arm64"}.get(struct.unpack_from("<H", data, offset + 4)[0])


def freeze(cache, previous):
    lock = read_lock()
    adapter_record = json.loads(download(f"https://registry.npmjs.org/{ADAPTER}/0.31.0", cache))
    require(adapter_record["dist"]["integrity"] == ADAPTER_INTEGRITY, "fixed adapter integrity changed")
    adapter = {**lock["packages"][""], "resolved": adapter_record["dist"]["tarball"],
               "integrity": adapter_record["dist"]["integrity"]}
    sums_url = f"https://nodejs.org/dist/v{NODE_VERSION}/SHASUMS256.txt"
    sums = {line.split()[1]: line.split()[0] for line in download(sums_url, cache).decode().splitlines()}
    license_url = f"https://raw.githubusercontent.com/nodejs/node/v{NODE_VERSION}/LICENSE"
    license_data = download(license_url, cache)
    require(hashlib.sha256(license_data).hexdigest()
            == "c738ae413cf561f174e34f6961f8ca458aae2369a73640dda6234c629b98bcc4", "Node license changed")
    result = {"key": "claude"}
    for arch, architecture in (("x86_64", "x64"), ("aarch64", "arm64")):
        paths, skipped, edges = closure(lock, architecture)
        components, packages = [], {}
        def raw(url, data, path):
            digest = hashlib.sha256(data).hexdigest()
            return {"format": "raw", "url": url, "size": len(data), "sha256": digest,
                    "files": {path: {"size": len(data), "sha256": digest}}}
        node_url = f"https://nodejs.org/dist/v{NODE_VERSION}/win-{architecture}/node.exe"
        node = download(node_url, cache)
        require(hashlib.sha256(node).hexdigest() == sums[f"win-{architecture}/node.exe"] == NODE_SHA256[architecture]
                and pe_architecture(node) == architecture, "official Node identity mismatch")
        components.extend([raw(node_url, node, "node.exe"), raw(license_url, license_data, "LICENSE.node")])
        records = [(f"node_modules/{ADAPTER}", ADAPTER, adapter)]
        records.extend((path, package_name(path), lock["packages"][path]) for path in paths)
        def npm_component(item):
            path, name, record = item
            data = download(record["resolved"], cache)
            if name == ADAPTER:
                require(hashlib.sha256(data).hexdigest() == ADAPTER_SHA256, "fixed adapter digest changed")
            files, unpacked_size, metadata = inspect_npm(data, record, name, architecture)
            require(metadata.get("license"), "package has no declared license: " + name)
            return path, {"format": "npm_tgz", "url": record["resolved"], "size": len(data),
                          "sha256": hashlib.sha256(data).hexdigest(), "prefix": path,
                          "unpacked_size": unpacked_size, "files": files}, {
                              "name": name, "version": record["version"], "integrity": record["integrity"],
                              "license": metadata["license"], "metadata_sha256": files["package.json"]["sha256"]}
        with ThreadPoolExecutor(max_workers=4) as pool:
            for path, component, package in pool.map(npm_component, records):
                components.append(component)
                packages[path] = package
        files = {}
        for component in components:
            for name, entry in component["files"].items():
                path = component.get("prefix", "") + "/" + name if component.get("prefix") else name
                require(path not in files, "overlapping component file")
                files[path] = entry["sha256"]
        engine = f"node_modules/{SDK}-win32-{architecture}/claude.exe"
        require(ENTRY in files and engine in files, "missing fixed ACP/engine entry")
        effort = previous[arch]["candidate"]["effort"]
        for category in ("adapter", "sdk", "engine"):
            baseline = effort[category]
            source = next(c for c in components if c.get("prefix") == "node_modules/" + baseline["package"])
            require(source["sha256"] == baseline["sha256"] and source["size"] == baseline["size"]
                    and all(source["files"][name]["sha256"] == digest
                            for name, digest in baseline["files"].items()), "historical fixed identity changed")
        result[arch] = {"status": "reviewed", "layout": "standalone", "package": ADAPTER,
                        "version": "0.31.0-windows-stock-components-v1", "bin": "node.exe",
                        "script": ENTRY, "engine": engine, "args": [], "archive_format": "components",
                        "cli_local": False, "session_model": False, "components": components,
                        "files": dict(sorted(files.items())), "candidate": previous[arch]["candidate"],
                        "dependency_lock": {"source": LOCK_URL, "sha256": LOCK_SHA256,
                                            "node_version": NODE_VERSION, "node_checksums_source": sums_url,
                                            "node_checksums_sha256": hashlib.sha256(download(sums_url, cache)).hexdigest(),
                                            "adapter_version": "0.31.0", "sdk_version": "0.2.119",
                                            "code_version": "2.1.119", "packages": packages,
                                            "edges": edges, "excluded": skipped,
                                            "assembly_scope": "user_gateway_only",
                                            "lifecycle_scripts_executed": False}}
    return result


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--cache", type=Path, required=True, help="source-only download cache")
    cli.add_argument("--contract", type=Path, required=True, help="Claude per-key contract to update")
    args = cli.parse_args()
    args.cache.mkdir(parents=True, exist_ok=True)
    previous = json.loads(args.contract.read_text(encoding="utf-8"))
    require(previous["key"] == "claude", "wrong contract key")
    result = freeze(args.cache, previous)
    args.contract.write_text(json.dumps(result, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
