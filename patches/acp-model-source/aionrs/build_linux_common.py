"""Trusted build inputs for source-built AionRS/graph releases, not request config."""
import hashlib
import os
import pwd
from pathlib import Path
import re
import shutil
import stat
import subprocess

TOOLCHAIN = "1.99.1"
BASE_LIBRARIES = {"libc.so.6", "libm.so.6", "libgcc_s.so.1", "libpthread.so.0", "libdl.so.2", "librt.so.1", "ld-linux-x86-64.so.2", "ld-linux-aarch64.so.1"}


def digest(path):
    value = hashlib.sha256()
    with Path(path).open("rb") as stream:
        for block in iter(lambda: stream.read(65536), b""):
            value.update(block)
    return value.hexdigest()


def require_private_build_stage(path):
    try:
        metadata = path.lstat()
        canonical = path.is_absolute() and path.resolve(strict=True) == path
    except (OSError, RuntimeError) as error:
        raise ValueError("AionRS build stage must be a canonical private directory") from error
    if (not canonical or not stat.S_ISDIR(metadata.st_mode)
            or metadata.st_uid != os.geteuid() or stat.S_IMODE(metadata.st_mode) != 0o700):
        raise ValueError("AionRS build stage must be a canonical private directory")


def trusted(path, executable=True):
    path = Path(path).resolve(strict=True)
    for item in (path, *path.parents):
        metadata = item.stat()
        if metadata.st_uid not in (0, os.geteuid()) or metadata.st_mode & 0o022:
            raise ValueError("Untrusted toolchain or system-library path")
    if not path.is_file() or (executable and not os.access(path, os.X_OK)):
        raise ValueError("Missing trusted build executable")
    return path


def toolchain(target, private):
    # Never trust PATH, rustup overrides, RUSTC_WRAPPER, Cargo configuration, HOME
    # or CARGO_TARGET_DIR inherited from the caller. Pin the actual toolchain files.
    if os.geteuid() == 0:
        raise ValueError("AionRS source builds require an unprivileged account")
    root = Path(pwd.getpwuid(os.geteuid()).pw_dir) / ".rustup/toolchains" / f"{TOOLCHAIN}-{target}/bin"
    cargo, rustc = trusted(root / "cargo"), trusted(root / "rustc")
    private.mkdir(mode=0o700, parents=True, exist_ok=False)
    home, cache, build, temporary = (private / name for name in ("home", "cargo-home", "target", "tmp"))
    for directory in (home, cache, build, temporary):
        directory.mkdir(mode=0o700)
    env = {"PATH": "/usr/bin:/bin", "HOME": str(home), "CARGO_HOME": str(cache),
           "CARGO_TARGET_DIR": str(build), "CARGO_BUILD_BUILD_DIR": str(build), "TMPDIR": str(temporary),
           "RUSTC": str(rustc), "RUSTC_WRAPPER": "", "RUSTC_WORKSPACE_WRAPPER": "", "CC": "/usr/bin/cc", "CXX": "/usr/bin/c++", "AR": "/usr/bin/ar",
           "RUSTFLAGS": f"--remap-path-prefix={private.parent}=/build/shiju-aionrs",
           # Native dependencies use __FILE__ in assertions too. Rust remapping
           # does not reach their C/C++ compilers.
           "CFLAGS": f"-ffile-prefix-map={private.parent}=/build/shiju-aionrs",
           "CXXFLAGS": f"-ffile-prefix-map={private.parent}=/build/shiju-aionrs", "LC_ALL": "C"}
    version = subprocess.check_output([rustc, "-vV"], env=env, text=True)
    if f"release: {TOOLCHAIN}\n" not in version or f"host: {target}\n" not in version:
        raise ValueError("Rust release or host differs from the source recipe")
    return cargo, env, {"release": TOOLCHAIN, "rustc": version,
                        "rustc_sha256": digest(rustc), "cargo_sha256": digest(cargo)}



def reject_build_paths(binary, private):
    """A random source/cache root in an ELF invalidates independent reproduction."""
    needle = os.fsencode(private)
    tail = b''
    with binary.open('rb') as source:
        while block := source.read(65536):
            data = tail + block
            if needle in data:
                raise ValueError('Private build path remains in produced ELF')
            tail = data[-len(needle):]


def dependencies(binary, runtime, env):
    """Inspect the actual ELF and bundle its extra system-library closure."""
    program_headers = subprocess.check_output(["/usr/bin/readelf", "-l", binary], env=env, text=True)
    interpreters = re.findall(r"Requesting program interpreter: ([^\]]+)\]", program_headers)
    permitted = ("/lib64/ld-linux-x86-64.so.2", "/lib/ld-linux-aarch64.so.1")
    if len(interpreters) > 1 or (interpreters and interpreters[0] not in permitted):
        raise ValueError("Unreviewed ELF interpreter")
    dynamic = subprocess.check_output(["/usr/bin/readelf", "-d", binary], env=env, text=True)
    needed = re.findall(r"\(NEEDED\).*\[([^\]]+)\]", dynamic)
    if not needed:
        return {"needed": [], "interpreter": interpreters}
    # The just-built, source-pinned ELF has already passed interpreter review;
    # invoke only the fixed system loader inspector in the cleared environment.
    output = subprocess.check_output(["/usr/bin/ldd", binary], env=env, text=True)
    if "not found" in output:
        raise ValueError("Unresolved ELF dependency")
    libraries = {}
    bundle = runtime / "libraries"
    bundle.mkdir(mode=0o700, exist_ok=True)
    for line in output.splitlines():
        match = re.match(r"\s*(\S+)\s+=>\s+(/\S+)\s+\(", line)
        if match:
            name, original = match.groups()
        else:
            loader = re.match(r"\s*(/\S+)\s+\(", line)
            if not loader:
                continue
            original = loader[1]
            if original not in permitted or original not in interpreters:
                raise ValueError("Unreviewed direct ELF loader")
            name = Path(original).name
        original = Path(original).resolve(strict=True)
        if not any(original.is_relative_to(root) for root in (Path("/usr/lib"), Path("/lib"))):
            raise ValueError("ELF dependency is outside the system library tree")
        trusted(original, executable=False)
        value = digest(original)
        libraries[name] = value
        if name not in BASE_LIBRARIES:
            target = bundle / name
            if target.exists() and digest(target) != value:
                raise ValueError("Conflicting runtime library names")
            if not target.exists():
                shutil.copyfile(original, target)
                target.chmod(0o600)
    if not set(needed) <= libraries.keys():
        raise ValueError("ELF dependencies were not fully resolved")
    return {"needed": needed, "interpreter": interpreters, "system_libraries": libraries}


def file_map(root):
    result = {}
    for path in sorted(root.rglob("*")):
        metadata = path.lstat()
        if stat.S_ISDIR(metadata.st_mode):
            continue
        if not stat.S_ISREG(metadata.st_mode) or metadata.st_nlink != 1:
            raise ValueError("Runtime contains a link or special file")
        result[path.relative_to(root).as_posix()] = {
            "sha256": digest(path), "executable": bool(metadata.st_mode & 0o111)}
    return result


def reject_ambient_config(source):
    for parent in source.parents:
        for name in ("config", "config.toml"):
            if os.path.lexists(parent / ".cargo" / name):
                raise ValueError("Cargo configuration outside the pinned source tree")
