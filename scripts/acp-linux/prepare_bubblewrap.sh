#!/bin/sh
set -eu
PATH=/usr/bin:/bin
export PATH

if [ "$#" -lt 1 ] || [ "$#" -gt 2 ] || [ "$(id -u)" -eq 0 ]; then
  echo "Usage as an ordinary Jammy user: sh $0 OUTPUT [UPSTREAM_ARCHIVE]" >&2
  exit 2
fi
output=$1
archive=${2-}
case "$output" in /*) ;; *) output=$PWD/$output ;; esac
. /etc/os-release
if [ "${ID-}:${VERSION_ID-}:$(getconf GNU_LIBC_VERSION)" != "ubuntu:22.04:glibc 2.35" ]; then
  echo "Build the reviewed Bubblewrap on Ubuntu 22.04 with GNU libc 2.35" >&2
  exit 2
fi
case "$(uname -m)" in
  x86_64|aarch64) ;;
  *) echo "Expected the Linux x86_64 or aarch64 target" >&2; exit 2 ;;
esac

version=0.13.1
digest=0e85c8702248b8dd64144f594147553650cdd0e4c951690345faace79c217c4d
url="https://github.com/containers/bubblewrap/releases/download/v$version/bubblewrap-$version.tar.xz"
umask 077
work=$(mktemp -d)
staged=
trap 'rm -rf -- "$work"; if [ -n "$staged" ]; then rm -f -- "$staged"; fi' EXIT
if [ -n "$archive" ]; then
  cp -- "$archive" "$work/source.tar.xz"
else
  curl --fail --silent --show-error --location --proto '=https' --proto-redir '=https' \
    --connect-timeout 15 --max-time 120 "$url" -o "$work/source.tar.xz"
fi
printf '%s  %s\n' "$digest" "$work/source.tar.xz" | sha256sum --check
tar --extract --xz --file "$work/source.tar.xz" --directory "$work" --no-same-owner
env -i PATH="$PATH" HOME="$work" LC_ALL=C meson setup "$work/build" "$work/bubblewrap-$version" \
  --buildtype=release -Dtests=false -Dman=disabled -Dbash_completion=disabled \
  -Dzsh_completion=disabled -Dselinux=enabled
env -i PATH="$PATH" HOME="$work" LC_ALL=C meson compile -C "$work/build" -j 1 bwrap

binary=$work/build/bwrap
test "$(env -i LC_ALL=C "$binary" --version)" = "bubblewrap $version"
help=$(env -i LC_ALL=C "$binary" --help)
for flag in --disable-userns --assert-userns-disabled --bind-fd --ro-bind-fd --seccomp; do
  printf '%s\n' "$help" | awk -v flag="$flag" '$1 == flag { found = 1 } END { exit !found }'
done
staged=$(mktemp "$(dirname "$output")/.shiju-bwrap.XXXXXX")
install -m 0755 -- "$binary" "$staged"
ln -T -- "$staged" "$output"
rm -f -- "$staged"
staged=
sha256sum "$output"
