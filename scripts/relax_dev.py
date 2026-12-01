#!/usr/bin/env python3
"""Repository-local Relax installation and live development entry points."""
from contextlib import contextmanager
import hashlib
import json
import os
from pathlib import Path
import platform
import plistlib
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]
STATE = ROOT / '.cache' / 'relax-dev'
RELAX_REPOSITORY = 'https://github.com/makepad/relax'
RELAX_COMMIT = '0e2a536309c5ee7c7a47d8806d603a9c12b9a586'
# EX_UNAVAILABLE from the shiju CLI when the development gateway cannot bind its port.
GATEWAY_PORT_CONFLICT = 69


def run(args, cwd=ROOT, env=None, capture=False):
    return subprocess.run([str(a) for a in args], cwd=cwd, env=env, check=True,
                          stdout=subprocess.PIPE if capture else None, text=True)


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def environment():
    env = os.environ.copy()
    if env.get('CARGO_TARGET_DIR'):
        env['CARGO_BUILD_BUILD_DIR'] = env['CARGO_TARGET_DIR']
    env.setdefault('CARGO_BUILD_JOBS', '4')
    return env


def relax_environment_prefix(tool):
    # The pinned runner predates the RELAX_* rename; local builds may use it.
    source = (tool / 'libs/relax/compiler/src/run.rs').read_text()
    if '"RELAX_STD"' in source:
        return 'RELAX_'
    if '"MAKEPAD_RUN_STD"' in source:
        return 'MAKEPAD_RUN_'
    raise RuntimeError(f'无法识别 Relax 环境变量接口：{tool}')


def relax_environment(tool):
    env = environment()
    prefix = relax_environment_prefix(tool)
    # Accept old shell settings, with the current RELAX_* spelling taking priority.
    for key in list(env):
        if key.startswith('MAKEPAD_RUN_'):
            env.setdefault('RELAX_' + key[len('MAKEPAD_RUN_'):], env[key])
    for key in list(env):
        if key.startswith('RELAX_'):
            value = env[key]
            legacy = 'MAKEPAD_RUN_' + key[len('RELAX_'):]
            if prefix == 'MAKEPAD_RUN_':
                env[legacy] = value
                del env[key]
            else:
                env.pop(legacy, None)
    env[prefix + 'STD'] = str(tool / 'libs/relax/compiler/std')
    return env, prefix


def prepare(desktop=False):
    if platform.system() not in ('Darwin', 'Linux'):
        raise RuntimeError('Relax 团队入口目前支持 macOS/Linux；Windows 请使用原生 Cargo。')
    for tool in ('git', 'cargo', 'rustc', 'cc'):
        if not shutil.which(tool):
            raise RuntimeError(f'缺少 {tool}，请先按项目构建文档安装 Rust 和本机 C/C++ 工具链。')
    import fcntl  # POSIX only; Windows is rejected above.
    STATE.mkdir(parents=True, exist_ok=True)
    with (STATE / 'setup.lock').open('w') as lock:
        print(f'Relax：等待初始化锁 {lock.name}', flush=True)
        fcntl.flock(lock, fcntl.LOCK_EX)
        print('Relax：检查开发工具和依赖缓存', flush=True)
        binary, tool, launch_dir = prepare_locked()
        if desktop:
            prepare_desktop_font(launch_dir)
        return binary, tool, launch_dir


def prepare_locked():
    local_config = STATE / 'local.json'
    if local_config.exists():
        config = json.loads(local_config.read_text())
        if not isinstance(config, dict) or not isinstance(config.get('binary'), str):
            raise RuntimeError(f'Relax 本地配置需要 binary 路径字符串：{local_config}')
        binary = Path(config['binary']).expanduser()
        if not binary.is_absolute() or not binary.is_file() or not os.access(binary, os.X_OK):
            raise RuntimeError(f'Relax 本地 binary 必须是可执行文件的绝对路径：{binary}')
        binary = binary.resolve()
        tool = binary.parents[2]
        if not (tool / 'libs/relax/compiler/std/std/lib.rs').is_file():
            raise RuntimeError(f'Relax 本地构建必须位于源码目录的 target/release/relax：{binary}')
        print(f'Relax 使用本地构建：{binary}', flush=True)
    else:
        binary, tool = prepare_pinned()
    return binary, tool, prepare_launch_dir()


def prepare_pinned():
    key = hashlib.sha256(('unpatched-v1:' + RELAX_COMMIT +
                          run(['rustc', '-Vv'], capture=True).stdout).encode()).hexdigest()[:20]
    install = STATE / 'tools' / key
    tool = install / 'source'
    binary = install / 'target' / 'release' / 'relax'
    receipt = install / 'receipt.json'
    if receipt.exists():
        if not binary.is_file() or digest(binary) != json.loads(receipt.read_text())['sha256']:
            raise RuntimeError(f'Relax 安装损坏：请移除 {install} 后重试。')
    else:
        # Only discard incomplete, script-owned installation directories.
        if install.exists():
            shutil.rmtree(install)
        install.mkdir(parents=True)
        run(['git', 'init', tool])
        run(['git', 'remote', 'add', 'origin', RELAX_REPOSITORY], cwd=tool)
        # Reuse a previously downloaded base commit without copying working-tree changes.
        origin = 'origin'
        for candidate in sorted((STATE / 'tools').glob('*/source')):
            if candidate == tool:
                continue
            head = subprocess.run(['git', '-C', str(candidate), 'rev-parse', 'HEAD'],
                                  capture_output=True, text=True)
            if head.returncode == 0 and head.stdout.strip() == RELAX_COMMIT:
                origin = str(candidate)
                break
        run(['git', 'fetch', '--depth=1', origin, RELAX_COMMIT], cwd=tool)
        run(['git', 'checkout', '--detach', 'FETCH_HEAD'], cwd=tool)
        env = environment()
        run(['cargo', 'build', '--release', '-p', 'relax-runner', '--bin', 'relax'],
            cwd=tool, env=env)
        built = Path(env['CARGO_TARGET_DIR']) / 'release/relax'
        binary.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(built, binary)
        receipt.write_text(json.dumps({'sha256': digest(binary)}))
    return binary, tool


def prepare_launch_dir():
    # A nearby directory-source config overrides unsupported ancestor registry mirrors.
    # It changes neither tracked .cargo/config.toml nor the user's Cargo configuration.
    lock_key = digest(ROOT / 'Cargo.lock')
    vendor_key = lock_key + ':all-features-unpatched-v1'
    vendor = STATE / 'vendor'
    launch_dir = STATE / 'run'
    config_dir = launch_dir / '.cargo'
    config_dir.mkdir(parents=True, exist_ok=True)
    stamp = STATE / 'vendor-lock.sha256'
    config = config_dir / 'config.toml'
    if not stamp.exists() or stamp.read_text() != vendor_key or not config.exists() or not vendor.is_dir():
        print('Relax：Cargo.lock 或依赖缓存已变化，正在更新依赖缓存', flush=True)
        prepare_vendor(vendor)
        config.write_text('[source.crates-io]\nreplace-with = "shiju-relax-vendor"\n'
                          '[source.shiju-relax-vendor]\ndirectory = ' + json.dumps(str(vendor), ensure_ascii=False) + '\n')
        stamp.write_text(vendor_key)
    return launch_dir


def prepare_desktop_font(launch_dir):
    # The iced_aw proc macro reads font.ttf relative to Relax's working directory.
    versions = re.findall(r'^name = "iced_aw"\nversion = "([^"]+)"',
                          (ROOT / 'Cargo.lock').read_text(), re.MULTILINE)
    if len(versions) != 1:
        raise RuntimeError('Relax 桌面端需要 Cargo.lock 中唯一的 iced_aw 版本。')
    target = Path('..') / 'vendor' / f'iced_aw-{versions[0]}' / 'font.ttf'
    if not (launch_dir / target).is_file():
        raise RuntimeError(f'Relax 桌面端缺少字体：{launch_dir / target}')
    font = launch_dir / 'font.ttf'
    if font.is_symlink():
        if font.readlink() == target:
            return
        font.unlink()
    font.symlink_to(target)


def prepare_vendor(vendor):
    # cargo vendor rejects a registry and git package with the same name/version
    # (this workspace has crossterm). Keep git packages in Cargo's git cache and
    # vendor only registry packages from Cargo's verified resolution.
    metadata = json.loads(run(['cargo', 'metadata', '--locked', '--all-features', '--format-version', '1'],
                              env=environment(), capture=True).stdout)
    checksums = {}
    for block in (ROOT / 'Cargo.lock').read_text().split('[[package]]')[1:]:
        fields = dict(re.findall(r'^([a-z]+) = "([^"\n]+)"$', block, re.M))
        if fields.get('source', '').startswith('registry+'):
            checksums[(fields['name'], fields['version'])] = fields['checksum']
    vendor.mkdir(parents=True, exist_ok=True)
    seen = set()
    print('Relax：正在复制和校验依赖', flush=True)
    next_notice = time.monotonic() + 15
    for package in metadata['packages']:
        if not (package.get('source') or '').startswith('registry+'):
            continue
        name = package['name'] + '-' + package['version']
        if name in seen:
            raise RuntimeError(f'同名同版本的多个 registry 来源不支持：{name}')
        seen.add(name)
        if time.monotonic() >= next_notice:
            print(f'Relax：正在处理第 {len(seen)} 个依赖（{name}）', flush=True)
            next_notice = time.monotonic() + 15
        source = Path(package['manifest_path']).parent
        dest = vendor / name
        if dest.exists():
            shutil.rmtree(dest)
        shutil.copytree(source, dest)
        files = {str(p.relative_to(dest)): digest(p) for p in dest.rglob('*')
                 if p.is_file() and p.name != '.cargo-checksum.json'}
        (dest / '.cargo-checksum.json').write_text(json.dumps({
            'files': files, 'package': checksums[(package['name'], package['version'])]}))


def desktop_bundle(binary):
    """Give macOS a real app identity while retaining the invoking terminal's env."""
    app = STATE / 'ShiJu Relax Dev.app'
    contents = app / 'Contents'
    macos = contents / 'MacOS'
    macos.mkdir(parents=True, exist_ok=True)
    executable = macos / 'shi-ju'
    if not executable.exists() or digest(executable) != digest(binary):
        temporary = macos / 'shi-ju.new'
        shutil.copy2(binary, temporary)
        os.replace(temporary, executable)
    identity = hashlib.sha256(str(ROOT).encode()).hexdigest()[:12]
    info = {
        'CFBundleIdentifier': 'cloud.shiju.relax-dev.' + identity,
        'CFBundleName': 'ShiJu Relax Dev',
        'CFBundleDisplayName': 'ShiJu Relax Dev',
        'CFBundleExecutable': 'shi-ju',
        'CFBundlePackageType': 'APPL',
        'CFBundleVersion': '1',
        'NSHighResolutionCapable': True,
    }
    (contents / 'Info.plist').write_bytes(plistlib.dumps(info))
    return executable


def restart_inputs():
    # Once Relax asks for a restart, watch the workspace inputs even if its
    # patcher has stopped handling edits (for example after a manifest change).
    paths = subprocess.check_output(
        ['git', 'ls-files', '-z', '--cached', '--others', '--exclude-standard', '--',
         'crates', 'assets', '.cargo', 'Cargo.toml', 'Cargo.lock',
         'rust-toolchain', 'rust-toolchain.toml'], cwd=ROOT)
    stamps = {}
    for name in set(paths.split(b'\0')) - {b''}:
        try:
            entry = (ROOT / os.fsdecode(name)).stat()
        except (FileNotFoundError, NotADirectoryError):
            continue
        stamps[name] = (entry.st_ino, entry.st_size, entry.st_mtime_ns, entry.st_ctime_ns)
    return stamps


def restart_requests(log):
    source_restart = False
    runner_rebuild = False
    while True:
        start = log.tell()
        line = log.readline()
        if not line.endswith(b'\n'):
            log.seek(start)
            return source_restart, runner_rebuild
        try:
            event = json.loads(line)
        except ValueError:
            continue
        if isinstance(event, dict) and (
                event.get('event') == 'restart_offered' or event.get('restart_required') is True):
            # The current and pinned runners report this reason in text, while
            # application changes use the same restart event types.
            reason = event.get('why', event.get('message'))
            if isinstance(reason, str) and (
                    reason.endswith(("Relax's own sources changed", "makepad run's own sources changed"))
                    or 'needs a JIT rebuild' in reason):
                runner_rebuild = True
            else:
                source_restart = True


@contextmanager
def live_process(args, cwd, env):
    from cargo_slot import foreground_process

    if env.get('SHIJU_RELAX_GATEWAY') != '1':
        with foreground_process(args, cwd, env, shutdown_timeout=3) as child:
            yield child
        return

    # Relax can crash in the guest's signal-hook handler. Request graceful
    # shutdown before the process-group cleanup sends any signals.
    with tempfile.TemporaryDirectory(prefix='shiju-relax-gateway-') as folder:
        shutdown = Path(folder) / 'shutdown'
        gateway_env = dict(env, SHIJU_RELAX_GATEWAY_SHUTDOWN=str(shutdown))
        with foreground_process(args, cwd, gateway_env, shutdown_timeout=3) as child:
            try:
                yield child
            finally:
                if child.poll() is None:
                    shutdown.touch()
                    try:
                        child.wait(timeout=5)
                    except subprocess.TimeoutExpired:
                        pass


def run_with_source_restart(args, cwd, env, log_key):
    from cargo_slot import run_foreground

    check = [*args[:2], '--check', '--no-live', *args[2:]]
    check_env = env.copy()
    log_path = Path(check_env.pop(log_key))
    # Read only events written during this launch. A successful fallback ends
    # the whole old group before the next process can bind the port or app lock.
    with log_path.open('a+b') as log, live_process(args, cwd, env) as child:
        pending = False
        attempted = None
        runner_rebuild_reported = False
        while child.poll() is None:
            source_restart, runner_rebuild = restart_requests(log)
            if runner_rebuild and not runner_rebuild_reported:
                print('Relax：运行器需要重编，保留当前应用。重编 Relax 后重新运行开发命令。',
                      file=sys.stderr, flush=True)
                runner_rebuild_reported = True
            pending |= source_restart
            if pending:
                before = restart_inputs()
                if before != attempted:
                    attempted = before
                    print('Relax：修改需要完整重启，正在检查新版。', flush=True)
                    status = run_foreground(check, cwd, check_env, shutdown_timeout=3)
                    if child.poll() is not None:
                        break
                    if status == 0:
                        if restart_inputs() == before:
                            print('Relax：检查通过，正在切换到新版。', flush=True)
                            return None
                        print('Relax：检查期间有新修改，正在等待重新检查。', flush=True)
                    else:
                        print('Relax：新版检查失败，保留当前进程。保存后自动重试。',
                              file=sys.stderr, flush=True)
            try:
                return child.wait(timeout=1 if pending else 0.25)
            except subprocess.TimeoutExpired:
                pass
        return child.returncode


def run_live(args, cwd, env, *, restart_on_error=True):
    for prefix in ('RELAX_', 'MAKEPAD_RUN_'):
        if env.get(prefix + 'AUTO_RESTART') == '1':
            with tempfile.TemporaryDirectory(prefix='shiju-relax-') as folder:
                live_env = env.copy()
                log_key = prefix + 'LIVE_LOG'
                live_env[log_key] = str(cwd / (live_env.get(log_key) or Path(folder) / 'live.jsonl'))
                # The launcher owns source restarts for both Relax interfaces.
                live_env[prefix + 'AUTO_RESTART'] = '0'
                return supervise_live(args, cwd, live_env, restart_on_error, log_key)
    return supervise_live(args, cwd, env, restart_on_error)


def supervise_live(args, cwd, env, restart_on_error, log_key=None):
    from cargo_slot import run_foreground

    restart_delay = 3
    while True:
        if 'SHIJU_RELAX_WEBVIEW_HELPER' in env:
            # The helper runs as a native child and cannot receive Relax patches.
            print('Relax：更新 WebView 辅助程序', flush=True)
            run(['cargo', 'build', '--locked', '-p', 'vw-webview', '--bin', 'vw-webview'],
                cwd=ROOT, env=env)
        if log_key is not None:
            status = run_with_source_restart(args, cwd, env, log_key)
            if status is None:
                continue
        elif env.get('SHIJU_RELAX_GATEWAY') == '1':
            with live_process(args, cwd, env) as child:
                status = child.wait()
        else:
            status = run_foreground(args, cwd, env, shutdown_timeout=3)
        if status == 0:
            return 0
        if status in (-signal.SIGINT, -signal.SIGTERM):
            return 128 - status
        if env.get('SHIJU_RELAX_GATEWAY') == '1' and status == GATEWAY_PORT_CONFLICT:
            print('Relax：网关端口已占用。可停止现有监听进程，或使用 cargo dev-gateway --port 0。',
                  file=sys.stderr, flush=True)
            return status
        if not restart_on_error:
            return 128 - status if status < 0 else status
        reason = f'信号 {-status}' if status < 0 else f'退出码 {status}'
        print(f'Relax 异常退出（{reason}），{restart_delay} 秒后自动重启。', file=sys.stderr, flush=True)
        time.sleep(restart_delay)


def main(argv):
    if not argv or argv[0] not in ('setup', 'desktop', 'gateway', 'test'):
        print('用法: python3 scripts/relax_dev.py {setup|desktop|gateway} [程序参数...]\n'
              '      python3 scripts/relax_dev.py test <workspace-package> <test-filter>')
        return 2
    if argv[0] == 'test' and (len(argv) != 3
            or not re.fullmatch(r'[a-z0-9][a-z0-9_-]*', argv[1])
            or not argv[2].strip() or argv[2].startswith('-')):
        print('常驻测试需要明确的 workspace 包名与非空过滤条件；例如 cargo dev-test vw-desktop voice_task_11_', file=sys.stderr)
        return 2
    target = ROOT / 'target' / f'relax-dev-{argv[0]}'
    if target.is_symlink() or target.parent.is_symlink():
        raise RuntimeError(f'Refusing Relax development cache through a symlink: {target}')
    os.environ.update(CARGO_TARGET_DIR=str(target), CARGO_BUILD_BUILD_DIR=str(target))
    print(f'Relax：构建目录 {target}', flush=True)
    binary, tool, cwd = prepare(desktop=argv[0] == 'desktop')
    if argv[0] == 'setup':
        print('Relax 已就绪：cargo dev-desktop / cargo dev-gateway；保存函数体即可热更新。')
        return 0
    if argv[0] == 'test':
        package = argv[1]
        args = [str(binary), 'test', '--live', '--allow-c', '--cfg', 'debug_assertions',
                package, '--lib', '--', argv[2], '--nocapture', '--test-threads=1']
    else:
        if argv[0] == 'desktop' and platform.system() == 'Darwin':
            binary = desktop_bundle(binary)
        package, name = ('vw-desktop', 'shi-ju') if argv[0] == 'desktop' else ('vw-cli', 'shiju')
        args = [str(binary), 'run', '--verbose', '--allow-c', '--cfg', 'debug_assertions',
                package, '--bin', name]
        if argv[0] == 'gateway' or len(argv) > 1:
            args += ['--'] + (['gateway'] if argv[0] == 'gateway' else []) + argv[1:]
    env, prefix = relax_environment(tool)
    env.pop('SHIJU_RELAX_WEBVIEW_HELPER', None)
    if argv[0] == 'desktop':
        env['SHIJU_RELAX_WEBVIEW_HELPER'] = str(target / 'debug' / 'vw-webview')
    if argv[0] in ('desktop', 'gateway'):
        auto_restart = env.setdefault(prefix + 'AUTO_RESTART', '1')
        print(f'Relax：源码重启设置 RELAX_AUTO_RESTART={auto_restart}', flush=True)
    if argv[0] == 'desktop' and platform.system() == 'Darwin':
        env['SHIJU_RELAX_DESKTOP'] = '1'
    if argv[0] == 'gateway':
        env['SHIJU_RELAX_GATEWAY'] = '1'
    if argv[0] == 'test':
        # Focused assertions need reached code first, not speculative callees.
        env.setdefault(prefix + 'AHEAD', 'minimal')
    # Each package uses its own default Relax cache, not one shared override.
    if argv[0] == 'test':
        print(f'Relax 常驻测试：{package} filter={argv[2]} ahead={env[prefix + "AHEAD"]}；源码 {ROOT}', flush=True)
        os.chdir(cwd)
        os.execve(binary, args, env)
        return
    print(f'Relax 常驻开发：{package}；源码 {ROOT}', flush=True)
    if argv[0] == 'desktop':
        return run_live(args, cwd, env, restart_on_error=False)
    return run_live(args, cwd, env)


if __name__ == '__main__':
    try:
        sys.exit(main(sys.argv[1:]))
    except KeyboardInterrupt:
        sys.exit(130)
    except (RuntimeError, OSError, json.JSONDecodeError, subprocess.CalledProcessError) as exc:
        print(f'Relax 启动失败：{exc}', file=sys.stderr)
        sys.exit(1)
