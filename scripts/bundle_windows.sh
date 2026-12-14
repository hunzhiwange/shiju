#!/bin/bash
set -euo pipefail

TARGET="${TARGET:-x86_64-pc-windows-msvc}"
PROFILE="${PROFILE:-release}"
# CI packages the binaries already produced by cargo-dist.
SKIP_BUILD="${SKIP_BUILD:-0}"
TARGET_ROOT="${CARGO_TARGET_DIR:-target-dir}"
OUT_DIR="${OUT_DIR:-dist/windows}"
MODE="${MODE:-app}"
CREATE_MSI="${CREATE_MSI:-0}"
CREATE_ZIP="${CREATE_ZIP:-1}"
DESKTOP_SOURCE_BIN_NAME="shi-ju.exe"
DESKTOP_BIN_NAME="shi-ju.exe"
CLI_SOURCE_BIN_NAME="shiju.exe"
CLI_BIN_NAME="shiju.exe"
CLI_COMPAT_BIN_NAME="vibe-agent.exe"
ACP_BIN_NAME="acp.exe"
WINDOWS_ICON_SOURCE="${WINDOWS_ICON_SOURCE:-assets/logo.png}"
WINDOWS_ICON_NAME="ShiJu.ico"
SERVICE_LAUNCHER_NAME="Start ShiJu Service.cmd"
INCLUDE_CLI_IN_APP="${INCLUDE_CLI_IN_APP:-1}"
INCLUDE_ACP_IN_APP="${INCLUDE_ACP_IN_APP:-1}"

if [ "$PROFILE" = "release" ]; then
  PROFILE_ARGS=(--release)
else
  PROFILE_ARGS=(--profile "$PROFILE")
fi

python_bin() {
  if command -v python3 >/dev/null 2>&1; then
    command -v python3
  elif command -v python >/dev/null 2>&1; then
    command -v python
  else
    echo "Error: python is required to package Windows artifacts" >&2
    exit 1
  fi
}

generate_windows_icon() {
  local dst="$OUT_DIR/$WINDOWS_ICON_NAME"
  if [ ! -f "$WINDOWS_ICON_SOURCE" ]; then
    echo "Error: Windows icon source not found at $WINDOWS_ICON_SOURCE" >&2
    exit 1
  fi

  "$(python_bin)" - "$WINDOWS_ICON_SOURCE" "$dst" <<'PY'
import struct
import sys
from pathlib import Path

src = Path(sys.argv[1])
dst = Path(sys.argv[2])
data = src.read_bytes()
if data[:8] != b"\x89PNG\r\n\x1a\n":
    raise SystemExit(f"icon source must be a PNG: {src}")

dst.parent.mkdir(parents=True, exist_ok=True)
header = struct.pack("<HHH", 0, 1, 1)
entry = struct.pack("<BBBBHHII", 0, 0, 0, 0, 1, 32, len(data), 22)
dst.write_bytes(header + entry + data)
PY
}

zip_from_out_dir() {
  local zip_name="$1"
  shift
  "$(python_bin)" - "$OUT_DIR" "$zip_name" "$@" <<'PY'
import sys
import zipfile
from pathlib import Path

out_dir = Path(sys.argv[1])
zip_name = sys.argv[2]
files = sys.argv[3:]
zip_path = out_dir / zip_name
if zip_path.exists():
    zip_path.unlink()
with zipfile.ZipFile(zip_path, "w", zipfile.ZIP_DEFLATED) as archive:
    for name in files:
        archive.write(out_dir / name, name)
PY
}

write_service_launcher() {
  "$(python_bin)" - "$OUT_DIR/$SERVICE_LAUNCHER_NAME" <<'PY'
import sys
from pathlib import Path

dst = Path(sys.argv[1])
dst.write_bytes((
    '@echo off\r\n'
    'if not exist "%~dp0shiju.exe" (\r\n'
    '  echo Missing shiju.exe. Extract the complete ShiJu package into one folder.\r\n'
    '  pause\r\n'
    '  exit /b 1\r\n'
    ')\r\n'
    '"%~dp0shiju.exe" service start\r\n'
    'if not errorlevel 1 exit /b 0\r\n'
    '"%~dp0shiju.exe" service install\r\n'
    'if errorlevel 1 goto failed\r\n'
    '"%~dp0shiju.exe" service start\r\n'
    'if errorlevel 1 goto failed\r\n'
    'exit /b 0\r\n'
    ':failed\r\n'
    'echo Failed to start ShiJu service. See the error above.\r\n'
    'pause\r\n'
    'exit /b 1\r\n'
).encode("utf-8"))
PY
}

render_wix_template() {
  local template="release/windows/vibewindow.wxs"
  local dst="$OUT_DIR/vibewindow.wxs"
  if [ ! -f "$template" ]; then
    echo "Error: WiX template not found at $template" >&2
    exit 1
  fi

  local version
  version="$(bash "$(dirname "${BASH_SOURCE[0]}")/switch_version.sh" --current)"
  "$(python_bin)" - "$template" "$dst" "$version" <<'PY'
import sys
from pathlib import Path

template = Path(sys.argv[1])
dst = Path(sys.argv[2])
version = sys.argv[3]

text = template.read_text(encoding="utf-8")
text = text.replace("{{ .Version }}", version)
text = text.replace("{{ .Binary }}", "shi-ju")
extensions = (template.parent.parent / "text-extensions.txt").read_text(encoding="ascii").split()
text = text.replace("{{ .TextExtensions }}", ";".join(extensions))
dst.write_text(text, encoding="utf-8")

# WixUI ships a placeholder EULA; display the repository's actual license instead.
license_text = Path("LICENSE").read_text(encoding="utf-8")
license_text = license_text.replace("\\", "\\\\").replace("{", "\\{").replace("}", "\\}")
license_rtf = "{\\rtf1\\ansi\\deff0{\\fonttbl{\\f0 Segoe UI;}}\\f0\\fs18\n"
license_rtf += license_text.replace("\n", "\\par\n") + "}"
(dst.parent / "License.rtf").write_text(license_rtf, encoding="ascii")
PY
}

build_msi() {
  if ! command -v wix >/dev/null 2>&1; then
    echo "Error: WiX Toolset 'wix' command is required to build MSI" >&2
    exit 1
  fi

  local wix_arch
  case "$TARGET" in
    x86_64-pc-windows-msvc) wix_arch=x64 ;;
    aarch64-pc-windows-msvc) wix_arch=arm64 ;;
    *)
      echo "Error: unsupported Windows MSI target: $TARGET" >&2
      return 1
      ;;
  esac

  render_wix_template
  local msi_name="ShiJu-$TARGET-$PROFILE.msi"
  rm -f "$OUT_DIR/$msi_name"
  (cd "$OUT_DIR" && wix build vibewindow.wxs -arch "$wix_arch" -ext WixToolset.UI.wixext -out "$msi_name")
  echo "$OUT_DIR/$msi_name"
}

# Plain cargo cannot configure the Windows SDK and C compiler on Unix hosts.
build_windows_package() {
  if [ "$SKIP_BUILD" = "1" ]; then
    return
  fi

  if command -v cargo-xwin >/dev/null 2>&1; then
    cargo xwin build "${PROFILE_ARGS[@]}" --target "$TARGET" "$@"
    return
  fi

  case "$(uname -s)" in
    MINGW*|MSYS*|CYGWIN*|Windows_NT)
      cargo build "${PROFILE_ARGS[@]}" --target "$TARGET" "$@"
      ;;
    *)
      echo "Error: cargo-xwin is required to build Windows targets on this host." >&2
      echo "Install it with: cargo install cargo-xwin --locked" >&2
      echo "See scripts/BUILDING.md for LLVM and Windows target prerequisites." >&2
      return 1
      ;;
  esac
}

build_cli_binaries() {
  build_windows_package -p vw-cli --bin shiju --bin vibe-agent --all-features
}

build_cli_binary() {
  build_windows_package -p vw-cli --bin shiju --all-features
}

build_cli_compat_binary() {
  build_windows_package -p vw-cli --bin vibe-agent --all-features
}

build_app_binaries() {
  build_windows_package -p vw-desktop --bin shi-ju --all-features
  build_windows_package -p vw-webview --bin vw-webview --all-features
}

build_acp_binary() {
  build_windows_package -p vw-acp --bin acp --all-features
}

verify_prebuilt_executables() {
  "$(python_bin)" - "$TARGET" "$BIN_DIR" "$@" <<'PY'
from pathlib import Path
import sys

target, directory, *names = sys.argv[1:]
machines = {"x86_64-pc-windows-msvc": 0x8664, "aarch64-pc-windows-msvc": 0xAA64}
if target not in machines:
    sys.exit(f"Error: unsupported prebuilt Windows target: {target}")
for name in names:
    path = Path(directory) / name
    with path.open("rb") as executable:
        dos = executable.read(64)
        if len(dos) != 64 or dos[:2] != b"MZ":
            sys.exit(f"Error: invalid prebuilt Windows executable: {path}")
        offset = int.from_bytes(dos[60:64], "little")
        executable.seek(offset)
        pe = executable.read(24)
        if offset < 64 or len(pe) != 24 or pe[:4] != b"PE\0\0":
            sys.exit(f"Error: invalid prebuilt Windows executable: {path}")
        if int.from_bytes(pe[4:6], "little") != machines[target]:
            sys.exit(f"Error: prebuilt executable architecture does not match {target}: {path}")
        optional_size = int.from_bytes(pe[20:22], "little")
        flags = int.from_bytes(pe[22:24], "little")
        optional_header = executable.read(112)
        if (
            optional_size < 112 or len(optional_header) != 112
            or not flags & 2 or flags & 0x2000 or optional_header[:2] != b"\x0b\x02"
        ):
            sys.exit(f"Error: invalid prebuilt Windows executable: {path}")
        if name == "shi-ju.exe":
            # SizeOfStackReserve is an eight-byte field at offset 72 in PE32+.
            stack_reserve = int.from_bytes(optional_header[72:80], "little")
            if stack_reserve < 8 * 1024 * 1024:
                sys.exit(
                    "Error: desktop executable requires at least 8 MiB of stack reserve, "
                    f"found {stack_reserve} bytes: {path}"
                )
PY
}

# Parse the workflow before Cargo runs so edits during compilation cannot shift reads.
main() {
  BIN_DIR="$TARGET_ROOT/$TARGET/$PROFILE"

  if [ "$SKIP_BUILD" = "1" ]; then
    if [ "$MODE" = "cli" ]; then
      required_binaries=("$CLI_SOURCE_BIN_NAME" "$CLI_COMPAT_BIN_NAME")
    else
      required_binaries=("$DESKTOP_SOURCE_BIN_NAME" vw-webview.exe "$CLI_SOURCE_BIN_NAME" "$ACP_BIN_NAME")
      if [ "${INCLUDE_CLI_COMPAT_IN_APP:-0}" = "1" ]; then
        required_binaries+=("$CLI_COMPAT_BIN_NAME")
      fi
    fi
    for binary_name in "${required_binaries[@]}"; do
      if [ ! -f "$BIN_DIR/$binary_name" ]; then
        echo "Error: expected prebuilt executable not found: $BIN_DIR/$binary_name" >&2
        exit 1
      fi
    done
    verify_prebuilt_executables "${required_binaries[@]}"
    echo "Packaging prebuilt Windows binaries from $BIN_DIR..."
  fi

  if [ "$MODE" = "cli" ]; then
    build_cli_binaries
    mkdir -p "$OUT_DIR"
    generate_windows_icon
    cp "$BIN_DIR/$CLI_SOURCE_BIN_NAME" "$OUT_DIR/$CLI_BIN_NAME"
    cp "$BIN_DIR/$CLI_COMPAT_BIN_NAME" "$OUT_DIR/$CLI_COMPAT_BIN_NAME"
    ZIP_NAME="ShiJu-CLI-$TARGET-$PROFILE.zip"
    zip_from_out_dir "$ZIP_NAME" "$CLI_BIN_NAME" "$CLI_COMPAT_BIN_NAME" "$WINDOWS_ICON_NAME"
    echo "$OUT_DIR/$ZIP_NAME"
    exit 0
  fi

  if [ "$INCLUDE_CLI_IN_APP" != "1" ] || [ "$INCLUDE_ACP_IN_APP" != "1" ]; then
    echo "Error: desktop packages require bundled shiju.exe and acp.exe; INCLUDE_CLI_IN_APP and INCLUDE_ACP_IN_APP must be 1." >&2
    exit 1
  fi

  # Local builds check source freshness; CI explicitly opts into prebuilt inputs.
  build_app_binaries

  mkdir -p "$OUT_DIR"
  generate_windows_icon
  write_service_launcher
  cp "$BIN_DIR/$DESKTOP_SOURCE_BIN_NAME" "$OUT_DIR/$DESKTOP_BIN_NAME"
  cp "$BIN_DIR/vw-webview.exe" "$OUT_DIR/"
  ZIP_FILES=("$DESKTOP_BIN_NAME" "vw-webview.exe" "$WINDOWS_ICON_NAME" "$SERVICE_LAUNCHER_NAME")
  if [ "${INCLUDE_CLI_IN_APP}" = "1" ]; then
    build_cli_binary
    cp "$BIN_DIR/$CLI_SOURCE_BIN_NAME" "$OUT_DIR/$CLI_BIN_NAME"
    ZIP_FILES+=("$CLI_BIN_NAME")
    if [ "${INCLUDE_CLI_COMPAT_IN_APP:-0}" = "1" ]; then
      build_cli_compat_binary
      cp "$BIN_DIR/$CLI_COMPAT_BIN_NAME" "$OUT_DIR/$CLI_COMPAT_BIN_NAME"
      ZIP_FILES+=("$CLI_COMPAT_BIN_NAME")
    fi
  fi
  if [ "${INCLUDE_ACP_IN_APP}" = "1" ]; then
    build_acp_binary
    cp "$BIN_DIR/$ACP_BIN_NAME" "$OUT_DIR/$ACP_BIN_NAME"
    ZIP_FILES+=("$ACP_BIN_NAME")
  fi

  if [ "$CREATE_ZIP" = "1" ]; then
    ZIP_NAME="ShiJu-$TARGET-$PROFILE.zip"
    zip_from_out_dir "$ZIP_NAME" "${ZIP_FILES[@]}"
    echo "$OUT_DIR/$ZIP_NAME"
  fi

  if [ "$CREATE_MSI" = "1" ]; then
    build_msi
  fi
}

# Exit in the same parsed list instead of reading a possibly modified script again.
main "$@"; exit
