"""Pinned Ubuntu archive signature, package and ELF closure for Auggie Linux.

Only archive data is read. No maintainer script, ELF or supplier process runs.
The RSA archive key fingerprint is an explicit trust anchor from Ubuntu's
security documentation; the rest of the chain is authenticated by that key.
"""
import argparse
import base64
import ctypes
import hashlib
import hmac
from io import BytesIO
import json
import lzma
from pathlib import Path, PurePosixPath
import struct
import tarfile
import tempfile
from urllib.request import urlopen

ASSETS = Path(__file__).resolve().parent
FINGERPRINT = "F6ECB3762474EDA9D21B7022871920D1991BC93C"
HASHES = {8: ("sha256", "3031300d060960864801650304020105000420"),
          9: ("sha384", "3041300d060960864801650304020205000430"),
          10: ("sha512", "3051300d060960864801650304020305000440")}


def packets(data):
    offset = 0
    while offset < len(data):
        first = data[offset]; offset += 1
        if not first & 128:
            raise ValueError("Invalid OpenPGP packet")
        if first & 64:
            tag = first & 63
            length = data[offset]; offset += 1
            if 192 <= length < 224:
                length = (length - 192) * 256 + data[offset] + 192; offset += 1
            elif length == 255:
                length = int.from_bytes(data[offset:offset + 4], "big"); offset += 4
            elif length >= 224:
                raise ValueError("Partial OpenPGP packets are not accepted")
        else:
            tag, kind = (first >> 2) & 15, first & 3
            if kind == 3:
                raise ValueError("Indeterminate OpenPGP packets are not accepted")
            width = (1, 2, 4)[kind]
            length = int.from_bytes(data[offset:offset + width], "big"); offset += width
        body = data[offset:offset + length]; offset += length
        if len(body) != length:
            raise ValueError("Truncated OpenPGP packet")
        yield tag, body


def unarmor(data):
    if not data.startswith(b"-----BEGIN PGP "):
        return data
    lines = data.replace(b"\r\n", b"\n").split(b"\n")
    start = lines.index(b"") + 1
    encoded = []
    for line in lines[start:]:
        if line.startswith(b"=") or line.startswith(b"-----END"):
            break
        encoded.append(line)
    return base64.b64decode(b"".join(encoded), validate=True)


def mpi(data, offset):
    bits = int.from_bytes(data[offset:offset + 2], "big")
    size = (bits + 7) // 8
    value = data[offset + 2:offset + 2 + size]
    if len(value) != size or int.from_bytes(value, "big").bit_length() != bits:
        raise ValueError("Invalid OpenPGP MPI")
    return int.from_bytes(value, "big"), offset + 2 + size


def archive_key(data):
    matches = []
    for tag, key in packets(unarmor(data)):
        if tag != 6 or not key or key[0] != 4:
            continue
        fingerprint = hashlib.sha1(b"\x99" + len(key).to_bytes(2, "big") + key).hexdigest().upper()
        if fingerprint != FINGERPRINT:
            continue
        if key[5] != 1:
            raise ValueError("Ubuntu trust anchor is not RSA")
        modulus, offset = mpi(key, 6)
        exponent, offset = mpi(key, offset)
        if offset != len(key) or modulus.bit_length() != 4096 or exponent != 65537:
            raise ValueError("Unexpected Ubuntu archive RSA key")
        matches.append((modulus, exponent))
    if len(matches) != 1:
        raise ValueError("Missing or duplicate pinned Ubuntu archive key")
    return matches[0]


def verify_inrelease(inrelease, key):
    data = inrelease.replace(b"\r\n", b"\n")
    prefix = b"-----BEGIN PGP SIGNED MESSAGE-----\n"
    if not data.startswith(prefix):
        raise ValueError("Expected a clear-signed Ubuntu InRelease")
    start = data.index(b"\n\n", len(prefix)) + 2
    end = data.index(b"\n-----BEGIN PGP SIGNATURE-----", start)
    clear = data[start:end]
    lines = [line[2:] if line.startswith(b"- ") else line for line in clear.split(b"\n")]
    canonical = b"\r\n".join(line.rstrip(b" \t") for line in lines)
    signatures = [body for tag, body in packets(unarmor(data[end + 1:])) if tag == 2]
    if len(signatures) != 1:
        raise ValueError("Expected one Ubuntu archive signature")
    sig = signatures[0]
    if sig[:3] != b"\x04\x01\x01" or sig[3] not in HASHES:
        raise ValueError("Unsupported Ubuntu archive signature")
    hashed_end = 6 + int.from_bytes(sig[4:6], "big")
    hashed = sig[:hashed_end]
    position = hashed_end + 2 + int.from_bytes(sig[hashed_end:hashed_end + 2], "big")
    check = sig[position:position + 2]
    signature, final = mpi(sig, position + 2)
    if final != len(sig):
        raise ValueError("Trailing OpenPGP signature data")
    hash_name, digest_info = HASHES[sig[3]]
    digest = hashlib.new(hash_name, canonical + hashed + b"\x04\xff" + len(hashed).to_bytes(4, "big")).digest()
    if digest[:2] != check:
        raise ValueError("Ubuntu archive signature digest mismatch")
    modulus, exponent = archive_key(key)
    if not 0 < signature < modulus:
        raise ValueError("Invalid Ubuntu RSA signature")
    encoded = pow(signature, exponent, modulus).to_bytes(512, "big")
    tail = bytes.fromhex(digest_info) + digest
    expected = b"\x00\x01" + b"\xff" * (512 - len(tail) - 3) + b"\x00" + tail
    if not hmac.compare_digest(encoded, expected):
        raise ValueError("Ubuntu archive RSA signature mismatch")
    return b"\n".join(lines) + b"\n"


def fields(data):
    result = {}; last = None
    for line in data.decode("utf-8").splitlines():
        if line.startswith((" ", "\t")):
            if last is None:
                raise ValueError("Invalid Debian continuation")
            result[last] += "\n" + line[1:]
        elif line:
            last, value = line.split(":", 1)
            if last in result:
                raise ValueError("Duplicate Debian field")
            result[last] = value.lstrip()
    return result


def release_index(release, arch):
    parsed = fields(release)
    if parsed.get("Origin") != "Ubuntu" or parsed.get("Codename") != "jammy":
        raise ValueError("Expected Ubuntu Jammy signed metadata")
    name = "main/binary-" + arch + "/Packages.xz"
    matches = [line.split() for line in parsed["SHA256"].splitlines() if line.split()[-1:] == [name]]
    if len(matches) != 1 or len(matches[0]) != 3:
        raise ValueError("Missing unique signed Packages digest")
    digest, size, _ = matches[0]
    return {"path": name, "sha256": digest, "size": int(size)}


def fetch(pin, cache):
    cache.mkdir(parents=True, exist_ok=True)
    path = cache / pin["sha256"]
    if "asset" in pin:
        if Path(pin["asset"]).name != pin["asset"]:
            raise ValueError("Invalid Ubuntu proof asset name")
        proof = ASSETS / pin["asset"]
        if proof.is_symlink() or not proof.is_file():
            raise ValueError("Missing regular Ubuntu proof asset")
        data = proof.read_bytes()
    elif path.exists() or path.is_symlink():
        if path.is_symlink() or not path.is_file():
            raise ValueError("Redirected Ubuntu artifact cache")
        data = path.read_bytes()
    else:
        with urlopen(pin["url"], timeout=45) as response:
            data = response.read(pin["size"] + 1)
        if len(data) != pin["size"] or hashlib.sha256(data).hexdigest() != pin["sha256"]:
            raise ValueError("Ubuntu artifact download digest mismatch")
        with tempfile.NamedTemporaryFile(dir=cache, delete=False) as temporary:
            temporary.write(data); temporary_path = Path(temporary.name)
        temporary_path.replace(path)
    if len(data) != pin["size"] or hashlib.sha256(data).hexdigest() != pin["sha256"]:
        raise ValueError("Ubuntu artifact cache digest mismatch")
    return data


def package_record(index, name, arch, version=None):
    records = []
    for paragraph in lzma.decompress(index).split(b"\n\n"):
        if paragraph.startswith(("Package: " + name + "\n").encode()):
            record = fields(paragraph)
            if record.get("Architecture") in (arch, "all") and (version is None or record.get("Version") == version):
                records.append(record)
    if len(records) != 1:
        raise ValueError("Missing unique pinned Ubuntu package: " + name)
    return records[0]


def deb_members(data):
    if not data.startswith(b"!<arch>\n"):
        raise ValueError("Invalid Debian archive")
    offset = 8; payloads = []
    while offset < len(data):
        header = data[offset:offset + 60]
        if len(header) != 60 or header[-2:] != b"`\n":
            raise ValueError("Invalid Debian ar header")
        size = int(header[48:58]); name = header[:16].decode().strip().rstrip("/")
        body = data[offset + 60:offset + 60 + size]
        if len(body) != size:
            raise ValueError("Truncated Debian ar member")
        if name.startswith("data.tar."):
            payloads.append(body)
        offset += 60 + size + size % 2
    if len(payloads) != 1:
        raise ValueError("Missing unique Debian data archive")
    payload = payloads[0]
    try:
        archive = tarfile.open(fileobj=BytesIO(payload), mode="r:*")
    except tarfile.ReadError:
        if payload.startswith(b"\x28\xb5\x2f\xfd"):
            archive = tarfile.open(fileobj=BytesIO(decompress_zstd(payload)), mode="r:")
        else:
            raise ValueError("Unsupported Ubuntu data archive compression")
    result = {}
    with archive:
        for member in archive.getmembers():
            name = str(PurePosixPath(member.name.removeprefix("./")))
            if name.startswith("/") or ".." in PurePosixPath(name).parts or name in result:
                raise ValueError("Unsafe or duplicate Debian data member")
            if member.isfile():
                result[name] = {"data": archive.extractfile(member).read()}
            elif member.issym() or member.islnk():
                result[name] = {"link": member.linkname, "hardlink": member.islnk()}
            elif not member.isdir():
                raise ValueError("Special Debian data member")
    return result


def decompress_zstd(payload):
    candidates = ["/usr/lib/x86_64-linux-gnu/libzstd.so.1", "/usr/lib/aarch64-linux-gnu/libzstd.so.1",
                  "/lib/x86_64-linux-gnu/libzstd.so.1", "/lib/aarch64-linux-gnu/libzstd.so.1",
                  "/opt/homebrew/lib/libzstd.dylib", "/usr/local/lib/libzstd.dylib"]
    library = next((Path(path) for path in candidates if Path(path).is_file()), None)
    if library is not None:
        zstd = ctypes.CDLL(str(library))
        zstd.ZSTD_decompressBound.argtypes = [ctypes.c_void_p, ctypes.c_size_t]
        zstd.ZSTD_decompressBound.restype = ctypes.c_uint64
        zstd.ZSTD_decompress.argtypes = [ctypes.c_void_p, ctypes.c_size_t, ctypes.c_void_p, ctypes.c_size_t]
        zstd.ZSTD_decompress.restype = ctypes.c_size_t
        zstd.ZSTD_isError.argtypes = [ctypes.c_size_t]
        zstd.ZSTD_isError.restype = ctypes.c_uint
        source = ctypes.create_string_buffer(payload)
        bound = zstd.ZSTD_decompressBound(source, len(payload))
        # The fixed Ubuntu packages need at most 14 MiB. Refuse unbounded or
        # pathological frames before allocating memory; never execute an ELF.
        if not 0 < bound <= 128 * 1024 * 1024:
            raise ValueError("Ubuntu zstd archive exceeds the bounded reader")
        output = ctypes.create_string_buffer(bound)
        size = zstd.ZSTD_decompress(output, bound, source, len(payload))
        if zstd.ZSTD_isError(size) or size > bound:
            raise ValueError("Invalid Ubuntu zstd archive")
        return output.raw[:size]
    raise ValueError("Reading Ubuntu zstd archives requires the system libzstd data reader")


def resolve_member(members, name):
    original = name; seen = set()
    while True:
        if name in seen or name not in members:
            raise ValueError("Missing or circular Ubuntu SONAME: " + original)
        seen.add(name); member = members[name]
        if "data" in member:
            return name, member["data"]
        link = member["link"]
        path = PurePosixPath(link.lstrip("/")) if link.startswith("/") or member.get("hardlink") else PurePosixPath(name).parent / link
        parts = []
        for part in path.parts:
            if part == "..":
                if not parts:
                    raise ValueError("Escaping Ubuntu archive link")
                parts.pop()
            elif part != ".":
                parts.append(part)
        name = "/".join(parts)


class Elf:
    def __init__(self, data):
        if len(data) < 64 or data[:6] != b"\x7fELF\x02\x01":
            raise ValueError("Expected little-endian ELF64")
        self.data = data
        self.machine = struct.unpack_from("<H", data, 18)[0]
        self.loads = []; dynamic = None; self.interpreter = None
        phoff = struct.unpack_from("<Q", data, 32)[0]
        size, count = struct.unpack_from("<HH", data, 54)
        for index in range(count):
            kind, _, offset, address, _, filesz, _, _ = struct.unpack_from("<IIQQQQQQ", data, phoff + size * index)
            if kind == 1: self.loads.append((address, offset, filesz))
            if kind == 2: dynamic = (offset, filesz)
            if kind == 3: self.interpreter = data[offset:offset + filesz].rstrip(b"\x00").decode()
        tags = {}
        if dynamic:
            for position in range(dynamic[0], sum(dynamic), 16):
                tag, value = struct.unpack_from("<qQ", data, position)
                if tag == 0: break
                tags.setdefault(tag, []).append(value)
        self.tags = tags
        self.strings = self.va(tags[5][0]) if 5 in tags else None
        self.needed = [self.string(value) for value in tags.get(1, [])]
        self.soname = self.string(tags[14][0]) if 14 in tags else None
        self.rpaths = [self.string(value) for tag in (15, 29) for value in tags.get(tag, [])]
        self.version_needs = {}; self.version_definitions = set()
        needed_versions = {}; defined_versions = {}
        position = self.va(tags[0x6ffffffe][0]) if 0x6ffffffe in tags else 0
        for _ in range(tags.get(0x6fffffff, [0])[0]):
            _, count, file, aux, next_entry = struct.unpack_from("<HHIII", data, position)
            names = set(); current = position + aux
            for _ in range(count):
                _, _, version_id, name, next_aux = struct.unpack_from("<IHHII", data, current)
                version_name = self.string(name)
                names.add(version_name)
                needed_versions[version_id & 0x7fff] = (self.string(file), version_name)
                current += next_aux
            self.version_needs[self.string(file)] = names; position += next_entry
        position = self.va(tags[0x6ffffffc][0]) if 0x6ffffffc in tags else 0
        for _ in range(tags.get(0x6ffffffd, [0])[0]):
            _, _, version_id, count, _, aux, next_entry = struct.unpack_from("<HHHHIII", data, position)
            current = position + aux
            for index in range(count):
                name, next_aux = struct.unpack_from("<II", data, current)
                version_name = self.string(name)
                self.version_definitions.add(version_name)
                if index == 0:
                    defined_versions[version_id & 0x7fff] = version_name
                current += next_aux
            position += next_entry
        self.imports = set(); self.exports = set()
        self.import_versions = {}; self.export_versions = {}; self.default_exports = set()
        shoff = struct.unpack_from("<Q", data, 40)[0]
        shsize, shcount = struct.unpack_from("<HH", data, 58)
        sections = [struct.unpack_from("<IIQQQQIIQQ", data, shoff + shsize * index) for index in range(shcount)]
        for section_index, section in enumerate(sections):
            if section[1] != 11: continue
            strings = sections[section[6]]
            version_section = next((candidate for candidate in sections
                                    if candidate[1] == 0x6fffffff and candidate[6] == section_index), None)
            for pos in range(section[4], section[4] + section[5], section[9]):
                name, info, other, index, _, _ = struct.unpack_from("<IBBHQQ", data, pos)
                offset = strings[4] + name
                symbol = data[offset:data.index(b"\x00", offset)].decode()
                if not symbol: continue
                symbol_index = (pos - section[4]) // section[9]
                version = struct.unpack_from("<H", data, version_section[4] + symbol_index * 2)[0] if version_section else 1
                if index == 0 and info >> 4 == 1:
                    self.imports.add(symbol)
                    if version & 0x7fff > 1:
                        if version & 0x7fff not in needed_versions:
                            raise ValueError("Missing imported ELF symbol version")
                        self.import_versions.setdefault(symbol, set()).add(needed_versions[version & 0x7fff])
                if index != 0 and info >> 4 in (1, 2) and other & 3 in (0, 3):
                    self.exports.add(symbol)
                    self.export_versions.setdefault(symbol, set()).add(defined_versions.get(version & 0x7fff))
                    if not version & 0x8000:
                        self.default_exports.add(symbol)

    def va(self, address):
        for virtual, offset, size in self.loads:
            if virtual <= address < virtual + size:
                return offset + address - virtual
        raise ValueError("Unmapped ELF address")

    def string(self, offset):
        start = self.strings + offset
        return self.data[start:self.data.index(b"\x00", start)].decode()

    def metadata(self):
        return {"elf_machine": self.machine, "soname": self.soname, "needed": self.needed,
                "interpreter": self.interpreter, "rpaths": self.rpaths,
                "version_needs": {name: sorted(versions) for name, versions in sorted(self.version_needs.items())},
                "version_definitions": sorted(self.version_definitions),
                "strong_imports": len(self.imports), "exports": len(self.exports)}


def check_closure(libraries, programs):
    all_elf = dict(libraries); all_elf.update(programs)
    exports = set().union(*(elf.default_exports for elf in all_elf.values()))
    symbol_versions = {}
    for elf in all_elf.values():
        for symbol, versions in elf.export_versions.items():
            symbol_versions.setdefault(symbol, set()).update(versions)
    for name, elf in all_elf.items():
        if elf.rpaths:
            raise ValueError("Unexpected ELF search path: " + name)
        for dependency in elf.needed:
            if dependency not in libraries:
                raise ValueError("Unresolved DT_NEEDED: " + name + ":" + dependency)
        for dependency, versions in elf.version_needs.items():
            if dependency not in libraries or versions - libraries[dependency].version_definitions:
                raise ValueError("Unsatisfied ELF version: " + name + ":" + dependency)
        for symbol, bindings in elf.import_versions.items():
            for provider, version in bindings:
                # The named dependency's version node was checked above. Symbol
                # lookup uses the global loaded scope: glibc 2.34 moved pthread
                # implementations into libc while retaining libpthread's nodes.
                if provider not in libraries or version not in symbol_versions.get(symbol, set()):
                    raise ValueError("Unsatisfied ELF symbol version: " + name + ":" + symbol + "@" + version)
        missing = elf.imports - set(elf.import_versions) - exports
        if missing:
            raise ValueError("Unresolved strong ELF imports: " + name + ":" + ",".join(sorted(missing)))


def stage_libraries(arch, cache_dir, dest, manifest=None, programs=None):
    if arch not in ("x64", "arm64"):
        raise ValueError("Unsupported Ubuntu closure architecture")
    pins = manifest or json.loads((ASSETS / "linux-runtime.json").read_text())
    if "system_libraries" in pins:
        proof = pins["system_libraries"]
        if Path(proof["manifest"]).name != proof["manifest"]:
            raise ValueError("Invalid Ubuntu closure manifest filename")
        encoded = (ASSETS / proof["manifest"]).read_bytes()
        if hashlib.sha256(encoded).hexdigest() != proof["manifest_sha256"]:
            raise ValueError("Ubuntu closure manifest differs from reviewed runtime")
        pins = json.loads(encoded)
    target = pins["targets"][arch]
    key = (ASSETS / "ubuntu-closure-key.asc").read_bytes()
    if hashlib.sha256(key).hexdigest() != pins["key"]["sha256"]:
        raise ValueError("Ubuntu archive key asset differs from pin")
    archive_key(key)
    keyring = pins["keyring"]
    keyring_release = verify_inrelease(fetch(keyring["release"], cache_dir), key)
    signed_keyring_index = release_index(keyring_release, "amd64")
    if any(keyring["index"][field] != signed_keyring_index[field] for field in ("sha256", "size", "path")):
        raise ValueError("Ubuntu keyring index differs from signed release")
    keyring_index = fetch(keyring["index"], cache_dir)
    keyring_pin = keyring["package"]
    keyring_record = package_record(keyring_index, "ubuntu-keyring", "amd64", keyring_pin["version"])
    if (keyring_record["SHA256"] != keyring_pin["sha256"] or int(keyring_record["Size"]) != keyring_pin["size"]
            or keyring_record["Filename"] != keyring_pin["filename"]):
        raise ValueError("Ubuntu keyring package differs from signed index")
    keyring_bytes = deb_members(fetch(keyring_pin, cache_dir))[keyring["member"]]["data"]
    if hashlib.sha256(keyring_bytes).hexdigest() != keyring["member_sha256"] or archive_key(keyring_bytes) != archive_key(key):
        raise ValueError("Ubuntu keyring differs from pinned trust anchor")
    release_pin = target["release"]
    release = verify_inrelease(fetch(release_pin, cache_dir), key)
    index_pin = target["index"]
    signed_index = release_index(release, target["debian_arch"])
    if any(index_pin[field] != signed_index[field] for field in ("sha256", "size", "path")):
        raise ValueError("Ubuntu Packages pin differs from signed release")
    index = fetch(index_pin, cache_dir)
    packages = {}
    for name, pin in target["packages"].items():
        record = package_record(index, name, target["debian_arch"], pin["version"])
        if record["SHA256"] != pin["sha256"] or int(record["Size"]) != pin["size"] or record["Filename"] != pin["filename"]:
            raise ValueError("Ubuntu package pin differs from authenticated Packages")
        packages[name] = deb_members(fetch(pin, cache_dir))
    if dest.exists() or dest.is_symlink():
        raise ValueError("Ubuntu closure destination already exists")
    dest.parent.mkdir(parents=True, exist_ok=True, mode=0o700)
    with tempfile.TemporaryDirectory(prefix=".ubuntu-closure-", dir=dest.parent) as directory:
        staged = Path(directory) / "libraries"; staged.mkdir(mode=0o700)
        libraries = {}
        for soname, pin in target["libraries"].items():
            member, data = resolve_member(packages[pin["package"]], pin["member"])
            if member != pin["resolved_member"] or hashlib.sha256(data).hexdigest() != pin["sha256"]:
                raise ValueError("Ubuntu SONAME file differs from pin")
            elf = Elf(data)
            if elf.machine != target["elf_machine"] or elf.metadata() != pin["elf"]:
                raise ValueError("Ubuntu library ELF differs from pin")
            libraries[soname] = elf
            path = staged / soname
            if path.name != soname or soname in (".", ".."):
                raise ValueError("Invalid Ubuntu SONAME filename")
            path.write_bytes(data); path.chmod(0o500 if soname == target["loader"]["soname"] else 0o400)
        verified_programs = {}
        for name, data in (programs or {}).items():
            pin = target["program_abi"][name]
            elf = Elf(data)
            if hashlib.sha256(data).hexdigest() != pin["sha256"] or elf.metadata() != {key: value for key, value in pin.items() if key != "sha256"}:
                raise ValueError("Auggie Node or PTY ABI differs from pin")
            verified_programs[name] = elf
        check_closure(libraries, verified_programs)
        staged.rename(dest)
    return target["loader"]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--arch", choices=("x64", "arm64"), required=True)
    parser.add_argument("--cache", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    stage_libraries(args.arch, args.cache, args.output)


if __name__ == "__main__":
    main()
