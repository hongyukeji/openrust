"""在项目内运行验收命令，并在磁盘停线时停止构建、持锁清理本项目产物。"""

import argparse
from contextlib import ExitStack, contextmanager, nullcontext
import json
import os
from pathlib import Path
import re
import shutil
import signal
import stat
import subprocess
import sys
import tempfile
import time
import traceback

if os.name == 'nt':
    if __package__:
        from . import build_guard_windows
    else:
        import build_guard_windows
    lock_file = build_guard_windows.lock_file
else:
    import fcntl

    def lock_file(handle, nonblocking=False):
        fcntl.flock(handle, fcntl.LOCK_EX | (fcntl.LOCK_NB if nonblocking else 0))


STOP_BYTES = 31_250_000 * 1024
TEST_LOCK = '.test-artifacts.lock'
CARGO_LOCKS = ('.cargo-lock', '.cargo-build-lock', '.cargo-artifact-lock')
MIB = 1024 * 1024
DEFAULT_INCREMENTAL_MIB = 8192
COLD_SECONDS = 30 * 60
SCAN_INTERVAL = 10 * 60
LEAN_MARKER = '.openrust-lean-debug'


@contextmanager
def cache_lock(path):
    with path.open('r+b' if os.name == 'nt' else 'rb') as handle:
        lock_file(handle, nonblocking=True)
        yield


def incremental_sessions(root):
    """仅识别已完成的 rustc 会话，不递归进入未知目录或进行中的工作区。"""
    for unit in root.iterdir():
        if not re.fullmatch(r'[\w-]+-[a-z0-9]{13}', unit.name) or not unit.is_dir() or unit.resolve() != unit:
            continue
        for session in unit.iterdir():
            match = re.fullmatch(r'(s-[a-z0-9]+-[a-z0-9]+)-[a-z0-9]{25}', session.name)
            if not match or not session.is_dir() or session.resolve() != session:
                continue
            lock = unit / (match[1] + '.lock')
            if not lock.is_file() or lock.resolve() != lock:
                continue
            size = 0
            newest = session.stat().st_mtime
            names = set()
            with os.scandir(session) as files:
                for entry in files:
                    if not entry.is_file(follow_symlinks=False) or not (
                            entry.name in {'dep-graph.bin', 'query-cache.bin', 'work-products.bin', 'metadata.rmeta'}
                            or re.fullmatch(r'[a-z0-9]+\.o', entry.name)):
                        break
                    info = entry.stat(follow_symlinks=False)
                    newest = max(newest, info.st_mtime)
                    size += info.st_size
                    names.add(entry.name)
                else:
                    if {'dep-graph.bin', 'query-cache.bin', 'work-products.bin'} <= names:
                        yield newest, session, lock, size


def target_entries(root, names):
    pending = [root]
    while pending:
        parent = pending.pop()
        try:
            entries = os.scandir(parent)
        except FileNotFoundError:
            if parent == root:
                raise
            continue
        with entries:
            for entry in entries:
                if entry.is_symlink():
                    continue
                if os.name == 'nt':
                    try:
                        attributes = entry.stat(follow_symlinks=False).st_file_attributes
                    except FileNotFoundError:
                        continue
                    if attributes & stat.FILE_ATTRIBUTE_REPARSE_POINT:
                        continue
                path = parent / entry.name
                if entry.name in names:
                    yield path
                if entry.is_dir(follow_symlinks=False):
                    pending.append(path)


def is_docs_site(marker):
    try:
        data = json.loads(marker.read_bytes())
    except (UnicodeError, ValueError):
        return False
    if data == {'site': 'openrust-docs'}:
        return True
    if not isinstance(data, dict) or data.keys() != {'site', 'versions', 'version'}:
        return False
    versions = data['versions']
    return (data['site'] == 'openrust-docs' and isinstance(versions, list) and bool(versions)
            and all(isinstance(name, str) and name for name in versions)
            and (data['version'] is None or data['version'] in versions))


class Project:
    def __init__(self, root, free=None, active=None):
        self.root = Path(root).resolve()
        self.free = free or (lambda: shutil.disk_usage(self.root).free)
        self.active = active or self.active_builds

    def local(self, path):
        path = Path(path).resolve()
        if not path.is_relative_to(self.root / 'target' / 'tmp') or path == self.root / 'target' / 'tmp':
            raise ValueError('临时目录和构建目录必须位于项目 target/tmp/ 内')
        return path

    def active_builds(self):
        if os.name == 'nt':
            return build_guard_windows.active_builds()
        output = subprocess.check_output(['ps', '-axo', 'pid=,comm=,args='], text=True, errors='replace')
        builds = []
        for line in output.splitlines():
            parts = line.strip().split(None, 2)
            if len(parts) < 3:
                continue
            pid, command, args = parts
            # macOS 的 comm 列可能截断完整路径；同时核对未截断的启动参数。
            name = Path(args.split(None, 1)[0]).name
            rust = name in {'cargo', 'rustc', 'rustdoc', 'cargo-clippy', 'clippy-driver'}
            docs = name in {'node', 'npm'} and bool(re.search(r'vitepress.*build|npm.*run.*build', args))
            if not (rust or docs):
                continue
            proc = Path('/proc') / pid / 'cwd'
            try:
                if proc.exists():
                    cwd = proc.resolve()
                else:
                    result = subprocess.run(['lsof', '-a', '-p', pid, '-d', 'cwd', '-Fn'], capture_output=True, text=True, errors='replace')
                    locations = [line[1:] for line in result.stdout.splitlines() if line.startswith('n')]
                    if not locations:
                        if subprocess.run(['ps', '-p', pid], stdout=subprocess.DEVNULL).returncode:
                            continue
                        raise RuntimeError(f'无法确认构建进程 {pid} 的归属')
                    cwd = Path(locations[0]).resolve()
                if cwd.is_relative_to(self.root):
                    builds.append(int(pid))
            except FileNotFoundError as error:
                raise RuntimeError('无法检查构建进程归属') from error
        return builds

    @contextmanager
    def test_scratch(self, parent):
        scratch = self.local(parent / 'test-output')
        coordination = self.root / 'target' / 'tmp' / '.build-cleanup.lock'
        handle = None
        try:
            with coordination.open('a+b') as guard:
                lock_file(guard)
                scratch.mkdir(exist_ok=True)
                marker = scratch / TEST_LOCK
                if not marker.exists() and any(scratch.iterdir()):
                    raise RuntimeError('验收临时目录已有未登记的数据')
                if marker.is_symlink():
                    raise RuntimeError('验收临时目录锁不能是符号链接')
                handle = marker.open('a+b')
                lock_file(handle, nonblocking=True)
            yield scratch
        finally:
            if handle is not None:
                handle.close()

    def trim_incremental(self, target, budget_mib):
        """在命令组结束后按最近写入时间回收冷会话，不动 Cargo 指纹、制品和锁。"""
        if budget_mib is None:
            if not (target / LEAN_MARKER).is_file():
                return
            budget_mib = DEFAULT_INCREMENTAL_MIB
        if self.local(target) != target:
            return
        profile = target / 'debug'
        root = profile / 'incremental'
        if not budget_mib or not root.is_dir() or root.resolve() != root:
            return
        stamp = profile / '.openrust-incremental-scan'
        now = time.time()
        if stamp.is_symlink() or (stamp.exists() and now - stamp.stat().st_mtime < SCAN_INTERVAL):
            return
        with ExitStack() as locks:
            locks.enter_context(cache_lock(self.root / 'target/tmp/.build-cleanup.lock'))
            for name in CARGO_LOCKS:
                path = profile / name
                if path.resolve() != path or not path.is_file():
                    return
                locks.enter_context(cache_lock(path))
            # 不将扫描标记写入符号链接指向的文件。
            if stamp.is_symlink() or stamp.resolve() != stamp:
                return
            if stamp.exists():
                if not stamp.is_file() or stamp.stat().st_size or now - stamp.stat().st_mtime < SCAN_INTERVAL:
                    return
            stamp.touch()
            sessions = sorted(incremental_sessions(root))
            excess = sum(item[3] for item in sessions) - budget_mib * MIB
            if excess <= 0 or not sessions or sessions[0][0] > now - COLD_SECONDS or self.active():
                return
            removed = 0
            before = self.free()
            for newest, session, lock, size in sessions:
                if excess <= 0 or newest > now - COLD_SECONDS:
                    break
                try:
                    with cache_lock(lock):
                        if session.resolve() != session or session.stat().st_mtime > newest:
                            continue
                        shutil.rmtree(session)
                except BlockingIOError:
                    continue
                excess -= size
                removed += 1
            if removed:
                print(f'已回收 {removed} 个冷增量会话，磁盘可用空间变化 {self.free() - before} 字节',
                      file=sys.stderr)

    def cleanup(self, *, wait_for_exit=False):
        guard = self.root / 'target' / 'tmp' / '.build-cleanup.lock'
        guard.parent.mkdir(parents=True, exist_ok=True)
        with guard.open('a+b') as coordination:
            lock_file(coordination)
            active = self.active()
            # 停线后进程列表可能仍能看到正在退出的编译器。只等待，不终止其他构建。
            if active and wait_for_exit:
                deadline = time.monotonic() + 5
                while active and time.monotonic() < deadline:
                    time.sleep(.25)
                    active = self.active()
            if active:
                raise RuntimeError(f'仍有项目构建进程，等待其安全退出后重试：{active}')
            # 旧产物仍需参与锁定和清理。
            profile_names = {'debug', 'release', 'vanity-release', 'evm-wallet-vanity-release'}
            entries = tuple(target_entries(
                self.root / 'target', {*CARGO_LOCKS, '.vitepress', TEST_LOCK, 'docs-site.json'},
            ))
            profiles = sorted({
                path.parent for path in entries
                if path.name in CARGO_LOCKS and path.is_file() and path.parent.name in profile_names
            })
            handles = []
            inodes = {}
            try:
                test_outputs = sorted({
                    path.parent for path in entries
                    if path.name == TEST_LOCK and path.is_file() and path.parent.name == 'test-output'
                    and path.parent.is_relative_to(self.root / 'target' / 'tmp')
                })
                for path in test_outputs:
                    if any(profile.is_relative_to(path) for profile in profiles):
                        raise RuntimeError('验收临时目录内存在 Cargo 锁，请将构建目录放在测试输出之外')
                    handle = (path / TEST_LOCK).open('a+b')
                    handles.append(handle)
                    lock_file(handle, nonblocking=True)
                for profile in profiles:
                    if profile.is_symlink() or not profile.resolve().is_relative_to(self.root / 'target'):
                        raise RuntimeError('构建目录归属检查失败')
                    for name in CARGO_LOCKS:
                        path = profile / name
                        if path.exists():
                            handle = path.open('r+b' if os.name == 'nt' else 'rb')
                            handles.append(handle)
                            lock_file(handle, nonblocking=True)
                            inodes[path] = path.stat().st_ino
                # 获取所有锁后再次检查，防止扫描期间启动了协作构建。
                if self.active():
                    raise RuntimeError('持锁后发现新的项目构建进程，请安全退出后重试')
                before = self.free()
                for output in test_outputs:
                    for path in output.iterdir():
                        if path.name != TEST_LOCK:
                            self.remove(path)
                for profile in profiles:
                    for path in profile.iterdir():
                        if path.name in CARGO_LOCKS:
                            continue
                        self.remove(path)
                    for name in ['.rustc_info.json', '.future-incompat-report.json']:
                        path = profile.parent / name
                        if path.is_file():
                            path.unlink()
                docs = []
                for base in [self.root / 'docs' / '.vitepress', *(path for path in entries if path.name == '.vitepress' and path.is_dir())]:
                    for name in ['dist', 'cache']:
                        path = base / name
                        if path.is_dir():
                            if path.is_symlink() or not path.resolve().is_relative_to(self.root):
                                raise RuntimeError('文档产物目录归属检查失败')
                            self.remove(path)
                            docs.append(str(path.relative_to(self.root)))
                for entry in entries:
                    path = entry.parent
                    if (entry.name == 'docs-site.json' and entry.is_file()
                            and path != guard.parent and path.is_relative_to(guard.parent)
                            and is_docs_site(entry)
                            and all((path / name).is_file() for name in ('index.html', 'hashmap.json'))
                            and (path / 'assets').is_dir()
                            and not any(profile.is_relative_to(path) for profile in profiles)):
                        self.remove(path)
                        docs.append(str(path.relative_to(self.root)))
                if any(path.stat().st_ino != inode for path, inode in inodes.items()):
                    raise RuntimeError('Cargo 锁文件 inode 发生变化')
                after = self.free()
                event = {'before_free_bytes': before, 'after_free_bytes': after, 'released_bytes': after - before,
                         'profiles': [str(path.relative_to(self.root)) for path in profiles], 'docs': docs,
                         'test_outputs': [str(path.relative_to(self.root)) for path in test_outputs],
                         'lock_inodes_preserved': True}
                with (guard.parent / 'build-guard-events.jsonl').open('a') as log:
                    log.write(json.dumps(event, ensure_ascii=False) + '\n')
                print(f'已持锁清理本项目产物，释放 {after - before} 字节，可用 {after} 字节', flush=True)
                if after <= STOP_BYTES:
                    raise RuntimeError('清理后空间仍未高于32 GB停线，请先释放非项目构建产物以外的空间')
                return event
            finally:
                for handle in reversed(handles):
                    handle.close()

    @staticmethod
    def remove(path):
        if path.is_dir() and not path.is_symlink():
            shutil.rmtree(path)
        else:
            path.unlink()


def group_has_live_processes(group):
    listing = subprocess.check_output(['ps', '-axo', 'pgid=,stat='], text=True, errors='replace')
    for line in listing.splitlines():
        if not line.strip():
            continue
        fields = line.split()
        if len(fields) != 2:
            raise RuntimeError('无法确认验收进程组的退出状态')
        if int(fields[0]) == group and not fields[1].startswith('Z'):
            return True
    return False


def signal_group(child, signum):
    try:
        os.killpg(child.pid, signum)
    except ProcessLookupError:
        pass
    except PermissionError as failure:
        # macOS 仍保留仅含僵尸的进程组时可返回 EPERM；先核对，不屏蔽存活进程的权限错误。
        try:
            alive = group_has_live_processes(child.pid)
        except (OSError, RuntimeError, ValueError, subprocess.CalledProcessError) as inspection:
            raise failure from inspection
        if alive:
            raise


def stop(child, signum):
    signal_group(child, signum)
    try:
        child.wait(timeout=30)
    except subprocess.TimeoutExpired:
        signal_group(child, signal.SIGTERM)
        try:
            child.wait(timeout=10)
        except subprocess.TimeoutExpired:
            signal_group(child, signal.SIGKILL)
            child.wait()
    # 收尾仍存活的同组子进程；不向其他协作者发信号。
    try:
        signal_group(child, signal.SIGTERM)
    except PermissionError:
        # 在 macOS 上，主进程已回收时，刚收到中断的同组子进程可能仍在退出。
        # 只等待并核对，不重发信号，仍存活则禁止清理。
        deadline = time.monotonic() + 1
        while group_has_live_processes(child.pid):
            if time.monotonic() >= deadline:
                raise
            time.sleep(.05)


@contextmanager
def launch(command, env, cwd, **stdio):
    if os.name == 'nt':
        with build_guard_windows.launch(command, env, cwd, **stdio) as (child, stop_tree):
            yield child, lambda _signum: stop_tree()
        return
    with subprocess.Popen(command, env=env, cwd=cwd, start_new_session=True, **stdio) as child:
        yield child, lambda signum: stop(child, signum)


def build_environment(target):
    env = dict(os.environ, CARGO_TARGET_DIR=str(target), CARGO_BUILD_BUILD_DIR=str(target))
    # 仅新缓存默认精简符号。已有工作流中途切换 profile 会重编整个依赖树。
    marker = target / LEAN_MARKER
    if not any(target.iterdir()):
        marker.touch(exist_ok=True)
    if marker.is_file():
        env.setdefault('CARGO_PROFILE_DEV_DEBUG', '0')
        env.setdefault('CARGO_PROFILE_TEST_DEBUG', env['CARGO_PROFILE_DEV_DEBUG'])
    return env


def run(project, command, env, cancelled=lambda: None, interval=0.5, *, temporary=None, cwd=None,
        disposable=False):
    if project.free() <= STOP_BYTES:
        project.cleanup()
    triggered = False
    scratch_context = nullcontext() if temporary is None else project.test_scratch(temporary)
    with scratch_context as scratch:
        if disposable:
            if scratch is None:
                raise ValueError('一次性副本必须使用带锁的验收临时目录')
            scratch = Path(tempfile.mkdtemp(dir=scratch, prefix='run-'))
            identity = scratch.stat()
        if scratch is not None:
            env = dict(env, TMPDIR=str(scratch))
            if os.name == 'nt':
                env.update(TMP=str(scratch), TEMP=str(scratch))
        with launch(command, env, cwd or project.root) as (child, stop_child):
            while child.poll() is None:
                if cancelled():
                    stop_child(cancelled())
                    break
                if project.free() <= STOP_BYTES:
                    triggered = True
                    print('磁盘触及32 GB停线，正在安全停止当前验收构建', flush=True)
                    stop_child(signal.SIGINT)
                    break
                # 短命令退出即返回，长命令仍按原间隔检查停线与取消。
                try:
                    child.wait(timeout=interval)
                except subprocess.TimeoutExpired:
                    pass
            code = child.wait()
        cleanup_pending = triggered or project.free() <= STOP_BYTES
        # 仅回收本次创建的临时树，不能按目录时间推测其他验收是否结束。
        if disposable:
            if os.name != 'nt' and group_has_live_processes(child.pid):
                print(f'仍有子进程，保留临时目录 {scratch}', file=sys.stderr)
                if not code:
                    code = 75
            elif scratch.exists():
                if (scratch.resolve() != scratch or not os.path.samestat(identity, scratch.stat())
                        or next(target_entries(scratch, CARGO_LOCKS), None) is not None):
                    raise RuntimeError(f'临时目录归属变化或包含 Cargo 锁，保留 {scratch}')
                # 触及停线时由项目清理在释放本次临时目录锁后统一回收。
                if not cleanup_pending:
                    shutil.rmtree(scratch)
    # Windows Job 中的后代须先退出，之后才能核对构建占用和获取锁。
    if cleanup_pending or project.free() <= STOP_BYTES:
        project.cleanup(wait_for_exit=triggered)
    if cancelled():
        return 128 + cancelled()
    return 75 if triggered else (code if code >= 0 else 128 - code)


def checks(parser, args):
    if args.test_only and not args.package:
        parser.error('--test-only 仅用于开发中的 --package 测试')
    command = args.command[1:] if args.command[:1] == ['--'] else args.command
    if args.command and (args.package or args.final_checks):
        parser.error('自定义命令不能与预设检查混用')
    if not args.package and (args.features or args.all_features or args.no_default_features or args.test):
        parser.error('功能和测试筛选仅用于 --package')
    if args.batch:
        if not command:
            parser.error('--batch 只用于一组自定义命令')
        stages = []
        start = 0
        for index, part in enumerate([*command, '--next']):
            if part == '--next':
                if index == start:
                    parser.error('--batch 不允许空命令')
                stages.append((f'command-{len(stages) + 1}', command[start:index]))
                start = index + 1
        return stages
    if command:
        return [('command', command)]
    if not args.package and not args.final_checks:
        parser.error('请选择 --package、--final-checks 或在 -- 后提供验收命令')
    if not args.source:
        parser.error('预设检查须用 --source 指定项目 target/tmp/ 内的隔离源码')
    if args.final_checks:
        fmt = ['cargo', 'fmt', '--all', '--check']
        if os.name == 'nt':
            script = Path(__file__).with_name('check_workspace_format.py').resolve()
            fmt = [sys.executable, '-X', 'utf8', '-B', str(script)]
        return [
            ('fmt', fmt),
            ('clippy', ['cargo', 'clippy', '--workspace', '--all-targets', '--locked', '--', '-D', 'warnings']),
        ]
    scope = ['--locked', '-p', args.package]
    if args.features:
        scope.extend(['--features', args.features])
    if args.all_features:
        scope.append('--all-features')
    if args.no_default_features:
        scope.append('--no-default-features')
    tests = ['--test', args.test] if args.test else []
    test = ('test', ['cargo', 'test', *scope, *tests])
    if args.test_only:
        return [test]
    return [('clippy', ['cargo', 'clippy', *scope, '--all-targets', '--', '-D', 'warnings']), test]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--workflow', required=True)
    parser.add_argument('--target-dir')
    parser.add_argument('--tmp-dir')
    parser.add_argument('--batch', action='store_true', help='在 -- 后用 --next 分隔多条命令，逐条守卫并遇错停止')
    parser.add_argument('--incremental-budget-mib', type=int, help='当前 debug 增量缓存软预算，0 关闭冷回收，保留磁盘停线')
    parser.add_argument('--disposable', action='store_true', help='每阶段使用独立 TMPDIR，进程退出后回收其中的一次性副本')
    parser.add_argument('--test-only', action='store_true', help='开发中只重跑包测试，交付前仍须严格检查')
    parser.add_argument('--source', help='隔离源码目录，切换快照仍复用同一工作流缓存')
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument('--package', help='日常检查指定包的严格 Clippy 和测试')
    mode.add_argument('--final-checks', action='store_true', help='交付前全仓格式及严格 Clippy，另跑相关测试')
    features = parser.add_mutually_exclusive_group()
    features.add_argument('--features')
    features.add_argument('--all-features', action='store_true')
    parser.add_argument('--no-default-features', action='store_true')
    parser.add_argument('--test', help='仅筛选包测试目标，Clippy 仍检查整个包')
    parser.add_argument('command', nargs=argparse.REMAINDER)
    args = parser.parse_args()
    if args.incremental_budget_mib is not None and args.incremental_budget_mib < 0:
        parser.error('增量预算不能为负数')
    if not re.fullmatch(r'[a-z0-9][a-z0-9_-]*', args.workflow):
        parser.error('工作流名称只允许小写字母、数字、横线和下划线')
    stages = checks(parser, args)
    project = Project(Path(__file__).resolve().parents[1])
    try:
        cwd = project.local(args.source) if args.source else project.root
    except ValueError as error:
        parser.error(str(error))
    if not cwd.is_dir() or ((args.package or args.final_checks) and not (cwd / 'Cargo.toml').is_file()):
        parser.error('找不到隔离源码目录或 Cargo.toml')
    base = project.root / 'target' / 'tmp' / args.workflow
    target = project.local(args.target_dir or base / 'cargo-target')
    temporary = project.local(args.tmp_dir or base / 'tmp')
    target.mkdir(parents=True, exist_ok=True)
    temporary.mkdir(parents=True, exist_ok=True)
    env = build_environment(target)
    received = None

    def cancel(signum, _frame):
        nonlocal received
        received = received or signum

    for signum in [signal.SIGINT, signal.SIGTERM, getattr(signal, 'SIGHUP', None), getattr(signal, 'SIGBREAK', None)]:
        if signum is None:
            continue
        signal.signal(signum, cancel)
    try:
        for stage, command in stages:
            if received:
                return 128 + received
            started = time.monotonic()
            if args.source or args.batch:
                print(f'[{args.workflow}] {stage} 开始，缓存目录 {target}', file=sys.stderr, flush=True)
            code = run(project, command, env, lambda: received, temporary=temporary, cwd=cwd,
                       disposable=args.disposable)
            if args.source or args.batch:
                print(f'[{args.workflow}] {stage} 耗时 {time.monotonic() - started:.2f}s，退出码 {code}',
                      file=sys.stderr, flush=True)
            if code:
                return code
        try:
            project.trim_incremental(target, args.incremental_budget_mib)
        except BlockingIOError:
            pass  # 已有构建或清理持锁，不等待也不干扰它。
        except (OSError, ValueError, RuntimeError, subprocess.CalledProcessError) as error:
            print(f'跳过冷缓存维护：{error}', file=sys.stderr)
        return 128 + received if received else 0
    except (OSError, ValueError, RuntimeError) as error:
        print(f'验收守卫停止：{error}', file=sys.stderr)
        # 保留系统错误发生位置；不放宽停止、归属或锁检查。
        if isinstance(error, OSError) and not isinstance(error, BlockingIOError):
            traceback.print_exc()
        return 75


if __name__ == '__main__':
    sys.exit(main())
