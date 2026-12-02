#!/usr/bin/env python3
"""Hold one Cargo slot across a command and all of its foreground children."""
import json
import os
from pathlib import Path
import signal
import re
import stat
import subprocess
import sys
import time
import uuid
from contextlib import ExitStack, contextmanager

ROOT = Path(__file__).resolve().parents[1]
WINDOWS = os.name == 'nt'


class SlotCleanupError(RuntimeError):
    pass


def linked_path(path):
    if not WINDOWS:
        return path.is_symlink()
    try:
        return bool(path.lstat().st_file_attributes & stat.FILE_ATTRIBUTE_REPARSE_POINT)
    except FileNotFoundError:
        return False


def owner_is_ancestor(pid, started=None):
    if type(pid) is not int or pid <= 1:
        return False
    ancestor = os.getpid()
    if WINDOWS:
        parents = windows_parent_pids()
        chain = []
        visited = set()
        while ancestor > 1 and ancestor not in visited:
            visited.add(ancestor)
            chain.append(ancestor)
            if ancestor == pid:
                break
            ancestor = parents.get(ancestor, 0)
        if not chain or chain[-1] != pid:
            return False
        # A snapshot gives parent PIDs, which can have been reused. Each
        # live parent must predate its child and the recorded owner must match.
        child_start = None
        for ancestor in chain:
            parent_start = windows_process_start(ancestor)
            if child_start is not None and parent_start > child_start:
                return False
            child_start = parent_start
        return started is None or (type(started) is int and started == child_start)
    while ancestor > 1 and ancestor != pid:
        ancestor = int(subprocess.check_output(
            ['ps', '-o', 'ppid=', '-p', str(ancestor)], text=True).strip())
    return ancestor == pid


def check_owner_pid(pid):
    if WINDOWS:
        windows_process_start(pid)
    else:
        os.kill(pid, 0)


@contextmanager
def slot(root=ROOT, number=None, *, check_interrupt=None):
    if number is not None and number not in range(1, 21):
        raise RuntimeError('Cargo slot number must be between 1 and 20')
    root = root.resolve()
    locks = root / 'target/rust-slot-locks'
    if linked_path(root / 'target') or linked_path(locks):
        raise RuntimeError('Refusing Cargo slots through a symlink or reparse point')
    locks.mkdir(parents=True, exist_ok=True)
    inherited = os.environ.get('SHIJU_CARGO_SLOT_TOKEN')
    if os.environ.get('CARGO_TARGET_DIR'):
        target = Path(os.environ.get('CARGO_TARGET_DIR', ''))
        if (not target.is_absolute() or target.parent != root / 'target'
                or target.name not in {f'rust-slot-{n}' for n in range(1, 21)}
                or linked_path(target)):
            raise RuntimeError('Invalid inherited Cargo slot path')
        lock = locks / f'slot-{target.name.removeprefix("rust-slot-")}.lock'
        if linked_path(lock) or (WINDOWS and (
                linked_path(lock / 'owner.json') or linked_path(lock / 'owner'))):
            raise RuntimeError('Refusing Cargo slot owner through a symlink or reparse point')
        if inherited:
            receipt = json.loads((lock / 'owner.json').read_text())
            if receipt['token'] != inherited:
                raise RuntimeError('Inherited Cargo slot owner does not match')
            if WINDOWS:
                if not owner_is_ancestor(receipt['pid'], receipt.get('started')):
                    raise RuntimeError('Inherited Cargo slot is not owned by this process or an ancestor')
            else:
                check_owner_pid(receipt['pid'])
        else:
            # Existing task plans record ownership as either JSON or plain text.
            owner = lock / 'owner.json'
            started = None
            if owner.is_file():
                receipt = json.loads(owner.read_text())
                pid = receipt['pid']
                started = receipt.get('started')
            else:
                match = re.search(r'\bpid[=:]\s*(\d+)', (lock / 'owner').read_text(), re.I)
                if not match:
                    raise RuntimeError('Inherited Cargo slot has no owner PID')
                pid = int(match[1])
            if not owner_is_ancestor(pid, started):
                raise RuntimeError('Inherited Cargo slot is not owned by this process or an ancestor')
        env = os.environ.copy()
        env['CARGO_BUILD_BUILD_DIR'] = str(target)
        env['SHIJU_CARGO_SLOT_ACTIVE'] = '1'
        yield env
        return
    candidates = (number,) if number is not None else range(1, 21)
    next_notice = 0
    while True:
        if check_interrupt is not None:
            check_interrupt()
        attempted = candidates
        for number in attempted:
            lock = locks / f'slot-{number}.lock'
            try:
                lock.mkdir()
            except FileExistsError:
                if linked_path(lock):
                    raise RuntimeError(f'Refusing Cargo slot lock through a symlink or reparse point: {lock}')
                if len(candidates) == 1:
                    try:
                        owner = lock / 'owner.json'
                        if WINDOWS and linked_path(owner):
                            raise RuntimeError('Refusing Cargo slot owner through a symlink or reparse point')
                        pid = json.loads(owner.read_text())['pid']
                        if type(pid) is int and pid > 1:
                            check_owner_pid(pid)
                    except ProcessLookupError:
                        # An orphaned child may still use the old cache.
                        print(f'Cargo slot {number} owner PID {pid} exited; using a free slot.',
                              file=sys.stderr, flush=True)
                        candidates = tuple(n for n in range(1, 21) if n != number)
                    except (OSError, ValueError, KeyError, TypeError):
                        pass
                continue
            break
        else:
            if attempted != candidates:
                continue
            now = time.monotonic()
            if now >= next_notice:
                location = lock if len(candidates) == 1 else locks
                print(f'Waiting for Cargo slot: {location} (Ctrl-C to cancel)',
                      file=sys.stderr, flush=True)
                next_notice = now + 15
            time.sleep(1)
            continue
        break
    release = True
    try:
        target = root / f'target/rust-slot-{number}'
        if linked_path(target):
            raise RuntimeError('Refusing Cargo slot target through a symlink or reparse point')
        token = uuid.uuid4().hex
        receipt = dict(
            plan='开发缓存统一', task='command', session=token, token=token,
            pid=os.getpid())
        if WINDOWS:
            receipt['started'] = windows_process_start(receipt['pid'])
        (lock / 'owner.json').write_text(json.dumps(receipt))
        env = os.environ.copy()
        env.update(CARGO_TARGET_DIR=str(target), CARGO_BUILD_BUILD_DIR=str(target),
                   SHIJU_CARGO_SLOT_TOKEN=token, SHIJU_CARGO_SLOT_ACTIVE='1')
        print(f'Cargo slot {number}: {target}', file=sys.stderr, flush=True)
        yield env
    except SlotCleanupError:
        release = False
        raise
    finally:
        if release:
            (lock / 'owner.json').unlink(missing_ok=True)
            lock.rmdir()
        else:
            print(f'Retaining Cargo slot lock: {lock}', file=sys.stderr, flush=True)


def group_alive(pid):
    states = subprocess.check_output(['ps', '-ax', '-o', 'pgid=,stat='], text=True)
    return any(int(fields[0]) == pid and not fields[1].startswith('Z')
               for line in states.splitlines() if len(fields := line.split()) == 2)


def signal_group(pid, signum):
    try:
        os.killpg(pid, signum)
    except ProcessLookupError:
        pass
    except PermissionError:
        # During macOS exit/reparenting the group can briefly reject signals
        # before ps stops reporting its live members. Wait for that transition;
        # a persistently live group still raises the original permission error.
        for _ in range(20):
            if not group_alive(pid):
                return
            time.sleep(0.01)
        raise


@contextmanager
def stop_on_signal(stop):
    previous = {}
    try:
        # A closed terminal sends SIGHUP to the supervisor. Children in their
        # own session need the same cleanup as on Ctrl+C.
        signals = (signal.SIGINT, signal.SIGBREAK) if WINDOWS else (
            signal.SIGINT, signal.SIGTERM, signal.SIGHUP)
        for signum in signals:
            previous[signum] = signal.signal(signum, stop)
        yield
    finally:
        for signum, handler in previous.items():
            signal.signal(signum, handler)


@contextmanager
def foreground_process(command, cwd, env, *, shutdown_timeout=10):
    if WINDOWS:
        with windows_interrupts() as check:
            with windows_job(command, cwd, env, shutdown_timeout, check) as child:
                yield child
            check()
        return
    child = None
    interrupted = False
    cleaning_up = False

    def stop(_signum, _frame):
        nonlocal interrupted
        # If a signal arrives during Popen, wait until we have the group ID.
        interrupted = True
        if child is not None and not cleaning_up:
            raise KeyboardInterrupt

    with stop_on_signal(stop):
        try:
            child = subprocess.Popen(command, cwd=cwd, env=env, start_new_session=True)
            if interrupted:
                raise KeyboardInterrupt
            yield child
        finally:
            cleaning_up = True
            if child is not None:
                signal_group(child.pid, signal.SIGTERM)
                try:
                    child.wait(timeout=shutdown_timeout)
                except subprocess.TimeoutExpired:
                    signal_group(child.pid, signal.SIGKILL)
                    child.wait()
                # Descendants can outlive the leader. Wait until the group
                # has no live process that can keep using the slot.
                signal_group(child.pid, signal.SIGKILL)
                while group_alive(child.pid):
                    time.sleep(0.05)
            cleaning_up = False
            if interrupted:
                raise KeyboardInterrupt


def run_foreground(command, cwd, env, *, shutdown_timeout=10):
    with foreground_process(command, cwd, env, shutdown_timeout=shutdown_timeout) as child:
        return child.wait()


def run(command, root=ROOT, number=None):
    if not command:
        raise RuntimeError('Usage: python3 scripts/cargo_slot.py COMMAND [ARGS...]')
    if WINDOWS:
        # Defer console signals across mkdir and lock removal. The foreground
        # wait uses the same check and leaves its Job handle open through cleanup.
        with windows_interrupts() as check:
            with slot(root, number=number, check_interrupt=check) as env:
                with windows_job(command, root, env, 10, check) as child:
                    status = child.wait()
            check()
            return status
    if os.name != 'posix':
        raise RuntimeError('Cargo slot runner currently supports macOS/Linux')

    def stop(_signum, _frame):
        raise KeyboardInterrupt

    # Also handle interruption while waiting to claim the slot.
    with stop_on_signal(stop):
        with slot(root, number=number) as env:
            return run_foreground(command, root, env)


if WINDOWS:
    import _winapi
    import ctypes as C
    from ctypes import wintypes as W
    import msvcrt

    KERNEL32 = C.WinDLL('kernel32', use_last_error=True)
    SIZE_T = C.c_size_t
    ERROR_INVALID_PARAMETER = 87
    ERROR_NO_MORE_FILES = 18
    ERROR_INSUFFICIENT_BUFFER = 122
    TH32CS_SNAPPROCESS = 0x00000002
    PROCESS_QUERY_LIMITED_INFORMATION = 0x1000
    SYNCHRONIZE = 0x00100000
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE = 0x00002000
    JOB_OBJECT_BASIC_ACCOUNTING_INFORMATION = 1
    JOB_OBJECT_EXTENDED_LIMIT_INFORMATION = 9
    PROC_THREAD_ATTRIBUTE_HANDLE_LIST = 0x00020002
    PROC_THREAD_ATTRIBUTE_JOB_LIST = 0x0002000D
    CREATE_UNICODE_ENVIRONMENT = 0x00000400
    EXTENDED_STARTUPINFO_PRESENT = 0x00080000
    INVALID_HANDLE_VALUE = C.c_void_p(-1).value

    class ProcessEntry(C.Structure):
        _fields_ = [
            ('size', W.DWORD), ('usage', W.DWORD), ('pid', W.DWORD),
            ('default_heap', SIZE_T), ('module_id', W.DWORD), ('threads', W.DWORD),
            ('parent_pid', W.DWORD), ('base_priority', W.LONG), ('flags', W.DWORD),
            ('executable', W.WCHAR * 260),
        ]

    class JobBasicLimits(C.Structure):
        _fields_ = [
            ('process_user_time', C.c_longlong), ('job_user_time', C.c_longlong),
            ('flags', W.DWORD), ('min_working_set', SIZE_T), ('max_working_set', SIZE_T),
            ('active_process_limit', W.DWORD), ('affinity', SIZE_T),
            ('priority_class', W.DWORD), ('scheduling_class', W.DWORD),
        ]

    class JobExtendedLimits(C.Structure):
        _fields_ = [
            ('basic', JobBasicLimits), ('io_counters', C.c_ulonglong * 6),
            ('process_memory_limit', SIZE_T), ('job_memory_limit', SIZE_T),
            ('peak_process_memory', SIZE_T), ('peak_job_memory', SIZE_T),
        ]

    class JobAccounting(C.Structure):
        _fields_ = [
            ('user_time', C.c_longlong), ('kernel_time', C.c_longlong),
            ('period_user_time', C.c_longlong), ('period_kernel_time', C.c_longlong),
            ('page_faults', W.DWORD), ('processes', W.DWORD),
            ('active_processes', W.DWORD), ('terminated_processes', W.DWORD),
        ]

    class StartupInfo(C.Structure):
        _fields_ = [
            ('size', W.DWORD), ('reserved', W.LPWSTR), ('desktop', W.LPWSTR),
            ('title', W.LPWSTR), ('x', W.DWORD), ('y', W.DWORD),
            ('width', W.DWORD), ('height', W.DWORD), ('columns', W.DWORD),
            ('rows', W.DWORD), ('fill_attribute', W.DWORD), ('flags', W.DWORD),
            ('show_window', W.WORD), ('reserved_size', W.WORD), ('reserved_bytes', W.LPVOID),
            ('stdin', W.HANDLE), ('stdout', W.HANDLE), ('stderr', W.HANDLE),
        ]

    class StartupInfoEx(C.Structure):
        _fields_ = [('startup', StartupInfo), ('attributes', W.LPVOID)]

    class ProcessInfo(C.Structure):
        _fields_ = [
            ('process', W.HANDLE), ('thread', W.HANDLE),
            ('pid', W.DWORD), ('thread_id', W.DWORD),
        ]

    def win_api(name, result, *args):
        function = getattr(KERNEL32, name)
        function.restype = result
        function.argtypes = args
        return function

    snapshot_processes = win_api('CreateToolhelp32Snapshot', W.HANDLE, W.DWORD, W.DWORD)
    first_process = win_api('Process32FirstW', W.BOOL, W.HANDLE, C.POINTER(ProcessEntry))
    next_process = win_api('Process32NextW', W.BOOL, W.HANDLE, C.POINTER(ProcessEntry))
    open_process = win_api('OpenProcess', W.HANDLE, W.DWORD, W.BOOL, W.DWORD)
    filetime_pointer = C.POINTER(W.FILETIME)
    process_times = win_api('GetProcessTimes', W.BOOL, W.HANDLE, *([filetime_pointer] * 4))
    create_job = win_api('CreateJobObjectW', W.HANDLE, W.LPVOID, W.LPCWSTR)
    set_job = win_api('SetInformationJobObject', W.BOOL, W.HANDLE, C.c_int, W.LPVOID, W.DWORD)
    query_job = win_api('QueryInformationJobObject', W.BOOL, W.HANDLE, C.c_int,
                        W.LPVOID, W.DWORD, W.LPVOID)
    terminate_job = win_api('TerminateJobObject', W.BOOL, W.HANDLE, W.UINT)
    init_attributes = win_api('InitializeProcThreadAttributeList', W.BOOL, W.LPVOID, W.DWORD,
                              W.DWORD, C.POINTER(SIZE_T))
    update_attribute = win_api('UpdateProcThreadAttribute', W.BOOL, W.LPVOID, W.DWORD,
                               SIZE_T, W.LPVOID, SIZE_T, W.LPVOID, W.LPVOID)
    delete_attributes = win_api('DeleteProcThreadAttributeList', None, W.LPVOID)
    create_process = win_api('CreateProcessW', W.BOOL, W.LPCWSTR, W.LPWSTR, W.LPVOID,
                             W.LPVOID, W.BOOL, W.DWORD, W.LPVOID, W.LPCWSTR,
                             C.POINTER(StartupInfoEx), C.POINTER(ProcessInfo))


def require_win(result):
    if not result:
        raise C.WinError(C.get_last_error())
    return result


def windows_parent_pids():
    snapshot = snapshot_processes(TH32CS_SNAPPROCESS, 0)
    if snapshot == INVALID_HANDLE_VALUE:
        raise C.WinError(C.get_last_error())
    try:
        entry = ProcessEntry(size=C.sizeof(ProcessEntry))
        require_win(first_process(snapshot, C.byref(entry)))
        parents = {}
        while True:
            parents[entry.pid] = entry.parent_pid
            if not next_process(snapshot, C.byref(entry)):
                error = C.get_last_error()
                if error != ERROR_NO_MORE_FILES:
                    raise C.WinError(error)
                return parents
    finally:
        _winapi.CloseHandle(snapshot)


def windows_process_start(pid):
    if type(pid) is not int or not 1 < pid <= 0xFFFFFFFF:
        raise ValueError('Invalid Cargo slot owner PID')
    process = open_process(PROCESS_QUERY_LIMITED_INFORMATION | SYNCHRONIZE, False, pid)
    if not process:
        error = C.get_last_error()
        if error == ERROR_INVALID_PARAMETER:
            raise ProcessLookupError(f'Cargo slot owner PID {pid} no longer exists')
        raise C.WinError(error)
    try:
        created, exited, kernel, user = (W.FILETIME() for _ in range(4))
        require_win(process_times(process, C.byref(created), C.byref(exited),
                                  C.byref(kernel), C.byref(user)))
        if _winapi.WaitForSingleObject(process, 0) == _winapi.WAIT_OBJECT_0:
            raise ProcessLookupError(f'Cargo slot owner PID {pid} exited')
        return (created.dwHighDateTime << 32) | created.dwLowDateTime
    finally:
        _winapi.CloseHandle(process)


@contextmanager
def windows_interrupts():
    interrupted = False

    def stop(_signum, _frame):
        nonlocal interrupted
        interrupted = True

    def check():
        if interrupted:
            raise KeyboardInterrupt

    with stop_on_signal(stop):
        yield check


class WindowsChild:
    def __init__(self, info, command, check_interrupt):
        self.pid = info.pid
        self.handle = info.process
        self.command = command
        self.check_interrupt = check_interrupt

    def poll(self):
        self.check_interrupt()
        if _winapi.WaitForSingleObject(self.handle, 0) == _winapi.WAIT_OBJECT_0:
            return _winapi.GetExitCodeProcess(self.handle)
        return None

    def wait(self, timeout=None):
        deadline = None if timeout is None else time.monotonic() + timeout
        while (status := self.poll()) is None:
            delay = 100
            if deadline is not None:
                remaining = deadline - time.monotonic()
                if remaining <= 0:
                    raise subprocess.TimeoutExpired(self.command, timeout)
                delay = min(delay, max(1, int(remaining * 1000)))
            _winapi.WaitForSingleObject(self.handle, delay)
        return status


def windows_start_in_job(job, command, cwd, env, info):
    size = SIZE_T()
    if not init_attributes(None, 2, 0, C.byref(size)):
        error = C.get_last_error()
        if error != ERROR_INSUFFICIENT_BUFFER:
            raise C.WinError(error)
    attributes = C.create_string_buffer(size.value)
    require_win(init_attributes(attributes, 2, 0, C.byref(size)))
    with ExitStack() as resources:
        resources.callback(delete_attributes, attributes)
        # Inherit only standard streams, including redirected pipes. Use NUL
        # for an absent stream so all handles in STARTUPINFO are valid.
        handles = []
        current = _winapi.GetCurrentProcess()
        for stream, mode in ((_winapi.STD_INPUT_HANDLE, os.O_RDONLY),
                             (_winapi.STD_OUTPUT_HANDLE, os.O_WRONLY),
                             (_winapi.STD_ERROR_HANDLE, os.O_WRONLY)):
            handle = _winapi.GetStdHandle(stream)
            if handle in (None, 0, -1, INVALID_HANDLE_VALUE):
                fd = os.open(os.devnull, mode)
                resources.callback(os.close, fd)
                handle = msvcrt.get_osfhandle(fd)
            duplicate = _winapi.DuplicateHandle(current, handle, current, 0, True,
                                                _winapi.DUPLICATE_SAME_ACCESS)
            resources.callback(_winapi.CloseHandle, duplicate)
            handles.append(duplicate)

        inherited = (W.HANDLE * len(handles))(*handles)
        jobs = (W.HANDLE * 1)(job)
        require_win(update_attribute(attributes, 0, PROC_THREAD_ATTRIBUTE_HANDLE_LIST,
                                     inherited, C.sizeof(inherited), None, None))
        # Attach before the first instruction runs, including when the
        # supervisor is itself a child of an existing nested job.
        require_win(update_attribute(attributes, 0, PROC_THREAD_ATTRIBUTE_JOB_LIST,
                                     jobs, C.sizeof(jobs), None, None))
        startup = StartupInfoEx()
        startup.startup.size = C.sizeof(startup)
        startup.startup.flags = _winapi.STARTF_USESTDHANDLES
        startup.startup.stdin, startup.startup.stdout, startup.startup.stderr = handles
        startup.attributes = C.addressof(attributes)
        args = C.create_unicode_buffer(subprocess.list2cmdline(command))
        environment = C.create_unicode_buffer(
            '\0'.join(f'{key}={env[key]}' for key in sorted(env, key=str.upper)) + '\0')
        flags = (EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT
                 | _winapi.CREATE_NEW_PROCESS_GROUP)
        require_win(create_process(None, args, None, None, True, flags, environment,
                                   os.fsdecode(cwd), C.byref(startup), C.byref(info)))


def windows_drain_job(job, timeout):
    accounting = JobAccounting()
    deadline = time.monotonic() + timeout
    require_win(terminate_job(job, 1))
    while True:
        require_win(query_job(job, JOB_OBJECT_BASIC_ACCOUNTING_INFORMATION,
                              C.byref(accounting), C.sizeof(accounting), None))
        if not accounting.active_processes:
            return
        if time.monotonic() >= deadline:
            raise TimeoutError('Windows Cargo job still has active processes')
        time.sleep(0.05)


@contextmanager
def windows_job(command, cwd, env, shutdown_timeout, check_interrupt):
    check_interrupt()
    job = require_win(create_job(None, None))
    try:
        limits = JobExtendedLimits()
        limits.basic.flags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
        require_win(set_job(job, JOB_OBJECT_EXTENDED_LIMIT_INFORMATION,
                            C.byref(limits), C.sizeof(limits)))
        info = ProcessInfo()
        try:
            windows_start_in_job(job, command, cwd, env, info)
            yield WindowsChild(info, command, check_interrupt)
        finally:
            if info.process:
                try:
                    # Release our references before checking active members.
                    with ExitStack() as handles:
                        handles.callback(_winapi.CloseHandle, info.process)
                        handles.callback(_winapi.CloseHandle, info.thread)
                    windows_drain_job(job, shutdown_timeout)
                except OSError as exc:
                    raise SlotCleanupError(f'Could not confirm Windows Cargo job exit: {exc}') from exc
    finally:
        try:
            _winapi.CloseHandle(job)
        except OSError as exc:
            raise SlotCleanupError(f'Could not close Windows Cargo job: {exc}') from exc


if __name__ == '__main__':
    try:
        status = run(sys.argv[1:])
        sys.exit(C.c_int32(status).value if WINDOWS else status)
    except KeyboardInterrupt:
        sys.exit(130)
    except (RuntimeError, OSError, ValueError, KeyError) as exc:
        print(f'Cargo slot failed: {exc}', file=sys.stderr)
        sys.exit(1)
