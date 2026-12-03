#!/bin/sh
set -eu
PATH=/usr/bin:/bin
export PATH

if [ "$#" -ne 1 ] || [ "$(id -u)" -eq 0 ]; then
  echo "Usage as an ordinary Jammy user: sh $0 /absolute/path/to/bwrap" >&2
  exit 2
fi
case "$1" in /*) ;; *) exit 2 ;; esac
tool=$1
umask 077
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
mkdir "$work/ro" "$work/rw"
printf 'approved\n' > "$work/ro/input"
cat > "$work/probe.c" <<'C'
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <sched.h>
#include <signal.h>
#include <stdio.h>
#include <sys/syscall.h>
#include <sys/wait.h>
#include <unistd.h>

static int denied(int error)
{
    return error == EPERM || error == ENOSPC || error == EUSERS;
}

int main(void)
{
    char input[10] = {0};
    int fd = open("/ro/input", O_RDONLY);
    if (fd < 0 || read(fd, input, sizeof(input) - 1) != 9 || close(fd) != 0)
        return 1;
    if (open("/ro/input", O_WRONLY) != -1 || errno != EROFS)
        return 2;
    fd = open("/rw/output", O_CREAT | O_EXCL | O_WRONLY, 0600);
    if (fd < 0 || write(fd, input, 9) != 9 || close(fd) != 0)
        return 3;
    if (unshare(CLONE_NEWUSER) != -1 || !denied(errno))
        return 4;
    long child = syscall(SYS_clone, CLONE_NEWUSER | SIGCHLD, NULL, NULL, NULL, 0UL);
    if (child == 0)
        _exit(1);
    if (child > 0) {
        waitpid(child, NULL, 0);
        return 5;
    }
    if (!denied(errno))
        return 6;
    puts("FD mounts verified; nested user namespaces denied by clone and unshare");
    return 0;
}
C
cc -static -O2 -Wall -Wextra -Werror "$work/probe.c" -o "$work/probe"
"$tool" --version
"$tool" --unshare-user --disable-userns --assert-userns-disabled \
  --unshare-pid --unshare-net --unshare-ipc --unshare-uts --die-with-parent \
  --cap-drop ALL --clearenv \
  --perms 0555 --ro-bind-data 3 /probe --ro-bind-fd 4 /ro --bind-fd 5 /rw \
  -- /probe 3<"$work/probe" 4<"$work/ro" 5<"$work/rw"
cmp "$work/ro/input" "$work/rw/output"
