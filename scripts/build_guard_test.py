"""使用项目内隔离目录验证停线、进程退出与锁保护；不清理真实构建缓存。"""

import sys
from pathlib import Path

import contextlib
import io
import json
import os
import signal
import subprocess
import tempfile
import time
import unittest
from unittest.mock import patch

from build_guard import (CARGO_LOCKS, COLD_SECONDS, LEAN_MARKER, MIB, Project, STOP_BYTES,
                         build_environment, launch, run, main, signal_group, lock_file)
from check_workspace_format import argument_units, cargo_targets, commands


class BuildGuardTest(unittest.TestCase):
    def setUp(self):
        self.workspace = Path(__file__).resolve().parents[1]
        base = self.workspace / 'target' / 'tmp' / 'build-guard-tests'
        base.mkdir(parents=True, exist_ok=True)
        self.temp = tempfile.TemporaryDirectory(dir=base)
        self.root = Path(self.temp.name)
        self.profile = self.root / 'target' / 'tmp' / 'workflow' / 'cargo-target' / 'debug'
        self.profile.mkdir(parents=True)
        self.lock = self.profile / '.cargo-lock'
        self.lock.touch()
        self.artifact = self.profile / 'generated.o'
        self.artifact.write_bytes(b'compiled')
        self.source = self.root / 'source.rs'
        self.source.write_text('source')
        self.project = Project(self.root, free=lambda: STOP_BYTES + 1024, active=lambda: [])
        self.env = dict(os.environ, TMPDIR=str(self.root))

    def tearDown(self):
        self.temp.cleanup()

    def test_scripts_entry_forwards_arguments_working_directory_and_exit_status(self):
        scripts = self.root / 'project with spaces' / 'scripts'
        scripts.mkdir(parents=True)
        name = 'check.bat' if os.name == 'nt' else 'check'
        entry = scripts / name
        entry.write_bytes((self.workspace / 'scripts' / name).read_bytes())
        entry.chmod(0o755)
        (scripts / 'build_guard.py').write_text(
            'import json, os, sys\nprint(json.dumps([os.getcwd(), sys.argv[1:]]))\nsys.exit(37)\n',
            encoding='utf-8')
        args = ['--workflow', 'probe', '--', 'argument with spaces']
        result = subprocess.run([str(entry), *args], cwd=self.root, text=True,
                                capture_output=True, timeout=15)
        self.assertEqual(result.returncode, 37, result.stderr)
        cwd, forwarded = json.loads(result.stdout)
        self.assertTrue(Path(cwd).samefile(scripts.parent))
        self.assertEqual(forwarded, args)

    def test_scratch_lock_excludes_another_workflow_and_survives_reuse(self):
        parent = self.profile.parent
        with self.project.test_scratch(parent) as scratch:
            marker = scratch / '.test-artifacts.lock'
            identity = marker.stat()
            with self.assertRaises(OSError), self.project.test_scratch(parent):
                self.fail('不能重复占用同一个验收目录')
        with self.project.test_scratch(parent):
            self.assertTrue(os.path.samestat(identity, marker.stat()))

    def command(self, text):
        return [sys.executable, '-B', '-c', text]

    def test_cleanup_preserves_sources_logs_downloads_and_lock_inode(self):
        inode = self.lock.stat().st_ino
        for path in ['target/tmp/run/log.txt', 'target/tmp/downloads/package.zip', 'database/data.db']:
            file = self.root / path
            file.parent.mkdir(parents=True, exist_ok=True)
            file.write_text('keep')
        docs = self.root / 'docs/.vitepress/dist'
        docs.mkdir(parents=True)
        (docs / 'index.html').write_text('compiled')
        isolated_docs = self.root / 'target/tmp/workflow/rendered'
        (isolated_docs / 'assets').mkdir(parents=True)
        for name in ('index.html', 'hashmap.json', 'docs-site.json'):
            (isolated_docs / name).touch()
        (isolated_docs / 'docs-site.json').write_bytes(b'{"site":"openrust-docs"}\n')
        versioned_docs = isolated_docs.with_name('versioned')
        for version, directory in [(None, versioned_docs), ('0.x', versioned_docs / '0.x')]:
            (directory / 'assets').mkdir(parents=True)
            for name in ('index.html', 'hashmap.json'):
                (directory / name).touch()
            (directory / 'docs-site.json').write_text(json.dumps({
                'site': 'openrust-docs', 'versions': ['main', '0.x'], 'version': version,
            }), encoding='utf-8')
        incomplete_docs = isolated_docs.with_name('source')
        incomplete_docs.mkdir()
        (incomplete_docs / 'docs-site.json').touch()
        unrelated_docs = isolated_docs.with_name('unrelated')
        (unrelated_docs / 'assets').mkdir(parents=True)
        for name in ('index.html', 'hashmap.json'):
            (unrelated_docs / name).touch()
        (unrelated_docs / 'docs-site.json').write_text(json.dumps({
            'site': 'openrust-docs', 'versions': ['main', '0.x'], 'version': '1.x',
        }), encoding='utf-8')
        temporary = self.root / 'target/tmp/workflow'
        with self.project.test_scratch(temporary) as scratch:
            (scratch / 'sqlite.db').touch()
            with self.assertRaises(BlockingIOError):
                self.project.cleanup()
            self.assertTrue(self.artifact.exists())
        event = self.project.cleanup()
        self.assertFalse(self.artifact.exists())
        self.assertFalse(docs.exists())
        self.assertFalse(isolated_docs.exists())
        self.assertFalse(versioned_docs.exists())
        self.assertTrue((incomplete_docs / 'docs-site.json').exists())
        self.assertTrue((unrelated_docs / 'docs-site.json').exists())
        self.assertFalse((scratch / 'sqlite.db').exists())
        self.assertEqual(event['test_outputs'], [str(scratch.relative_to(self.root))])
        self.assertEqual(self.lock.stat().st_ino, inode)
        self.assertTrue(event['lock_inodes_preserved'])
        self.assertEqual(self.source.read_text(), 'source')
        for path in ['target/tmp/run/log.txt', 'target/tmp/downloads/package.zip', 'database/data.db']:
            self.assertEqual((self.root / path).read_text(), 'keep')

    def test_held_cargo_lock_blocks_deletion(self):
        with self.lock.open('r+b') as held:
            lock_file(held, nonblocking=True)
            with self.assertRaises(BlockingIOError):
                self.project.cleanup()
            self.assertTrue(self.artifact.exists())

    def test_cleanup_continues_when_a_queued_directory_disappears(self):
        transient = self.profile.parent / 'transient'
        transient.mkdir()
        scan = os.scandir

        def scan_with_removed_directory(path):
            if path == transient:
                transient.rmdir()
            return scan(path)

        with patch('build_guard.os.scandir', side_effect=scan_with_removed_directory):
            self.project.cleanup()
        self.assertFalse(transient.exists())
        self.assertFalse(self.artifact.exists())
        self.assertTrue(self.lock.is_file())

    def test_cleanup_locks_split_cargo_profiles_and_preserves_their_lock_files(self):
        build = self.profile.parent.with_name('cargo-build') / 'debug'
        build.mkdir(parents=True)
        intermediate = build / 'intermediate.o'
        intermediate.touch()
        locks = [build / '.cargo-build-lock', self.profile / '.cargo-artifact-lock']
        for path in locks:
            path.touch()
        inodes = [path.stat().st_ino for path in locks]
        for path in locks:
            with self.subTest(lock=path.name), path.open('r+b') as held:
                lock_file(held, nonblocking=True)
                with self.assertRaises(BlockingIOError):
                    self.project.cleanup()
                self.assertTrue(intermediate.exists())
                self.assertTrue(self.artifact.exists())
        self.project.cleanup()
        self.assertFalse(intermediate.exists())
        self.assertFalse(self.artifact.exists())
        self.assertEqual([path.stat().st_ino for path in locks], inodes)

    def test_cleanup_does_not_follow_linked_target_directories(self):
        outside = self.root / 'other-project'
        outside_profile = outside / 'debug'
        outside_profile.mkdir(parents=True)
        (outside_profile / '.cargo-lock').touch()
        external_artifact = outside_profile / 'keep.o'
        external_artifact.write_bytes(b'outside this target')
        link = self.profile.parent / 'linked'
        if os.name == 'nt':
            import _winapi
            _winapi.CreateJunction(str(outside), str(link))
        else:
            link.symlink_to(outside, target_is_directory=True)

        event = self.project.cleanup()

        self.assertTrue(link.is_dir())
        self.assertTrue(external_artifact.is_file())
        self.assertFalse(self.artifact.exists())
        self.assertEqual(event['profiles'], [str(self.profile.relative_to(self.root))])

    def test_active_collaborator_blocks_cleanup(self):
        self.project.active = lambda: [123]
        with self.assertRaises(RuntimeError):
            self.project.cleanup()
        self.assertTrue(self.artifact.exists())

    def test_cleanup_rechecks_exiting_build_after_stop(self):
        scans = iter([[123], [], []])  # 退出前、退出后、取得 Cargo 锁后
        self.project.active = lambda: next(scans)
        with patch('build_guard.time.sleep') as sleep:
            self.project.cleanup(wait_for_exit=True)
        sleep.assert_called_once()
        self.assertFalse(self.artifact.exists())
        self.assertTrue(self.lock.exists())

    def test_cleanup_still_refuses_persistent_build_after_wait(self):
        self.project.active = lambda: [123]
        with patch('build_guard.time.monotonic', side_effect=[0, 1, 6]), patch('build_guard.time.sleep'):
            with self.assertRaisesRegex(RuntimeError, '123'):
                self.project.cleanup(wait_for_exit=True)
        self.assertTrue(self.artifact.exists())

    def test_stays_stopped_when_cleanup_cannot_restore_space(self):
        self.project.free = lambda: STOP_BYTES
        marker = self.root / 'workload-started'
        command = self.command('from pathlib import Path; Path("workload-started").touch()')
        with self.assertRaisesRegex(RuntimeError, '清理后空间仍未高于32 GB停线'):
            run(self.project, command, self.env)
        self.assertFalse(marker.exists())
        self.assertFalse(self.artifact.exists())
        self.assertTrue(self.lock.exists())
        self.assertTrue(self.source.exists())

    @unittest.skipIf(os.name == 'nt', '验证 POSIX 进程行为')
    def test_process_scan_tolerates_non_utf8_arguments(self):
        check_output = subprocess.check_output

        def process_list(command, **kwargs):
            return check_output(self.command('import sys; sys.stdout.buffer.write(b"123 python python \\xff\\n")'), **kwargs)

        with patch('build_guard.subprocess.check_output', side_effect=process_list):
            self.assertEqual(Project(self.root).active_builds(), [])

    @unittest.skipIf(os.name == 'nt', '验证 POSIX 进程行为')
    def test_process_scan_detects_macos_truncated_command(self):
        listing = '123 /Users/Home/.rus /Users/Home/.rustup/toolchains/1.99.0/bin/cargo check\n'
        cwd = subprocess.CompletedProcess([], 0, stdout=f'p123\nfcwd\nn{self.root}\n')
        with patch('build_guard.subprocess.check_output', return_value=listing), patch('build_guard.subprocess.run', return_value=cwd):
            self.assertEqual(Project(self.root).active_builds(), [123])

    def test_debug_defaults_follow_new_cache_and_respect_explicit_profiles(self):
        fresh = self.root / 'fresh'
        fresh.mkdir()
        dev, test = 'CARGO_PROFILE_DEV_DEBUG', 'CARGO_PROFILE_TEST_DEBUG'
        with patch.dict(os.environ, {}, clear=True):
            old = build_environment(self.profile.parent)
            self.assertNotIn(dev, old)
            self.assertNotIn(test, old)
            self.assertEqual(build_environment(fresh)[dev], '0')
            (fresh / 'debug').mkdir()
            self.assertEqual(build_environment(fresh)[test], '0')
            os.environ[dev] = '2'
            self.assertEqual(build_environment(fresh)[test], '2')
            os.environ[test] = '1'
            env = build_environment(fresh)
            self.assertEqual((env[dev], env[test]), ('2', '1'))
            self.assertNotIn('CARGO_INCREMENTAL', env)
            self.assertNotIn('CARGO_PROFILE_RELEASE_DEBUG', env)

    def test_disposable_copies_clean_on_success_and_failure_without_touching_neighbors(self):
        with self.project.test_scratch(self.root / 'target/tmp/workflow') as scratch:
            neighbor = scratch / 'keep.log'
            neighbor.write_text('keep')
        for code in (0, 7):
            command = self.command(
                'import os,sys; from pathlib import Path; '
                'root=Path(os.environ["TMPDIR"]); assert root.name.startswith("run-"); '
                '(root/"copy").mkdir(); (root/"copy/Cargo.toml").touch(); '
                f'raise SystemExit({code})')
            self.assertEqual(run(self.project, command, self.env, temporary=scratch.parent,
                                 disposable=True), code)
            self.assertFalse(list(scratch.glob('run-*')))
            self.assertEqual(neighbor.read_text(), 'keep')
            self.assertTrue(self.artifact.exists())

    @unittest.skipIf(os.name == 'nt', 'Windows 使用 Job Object 回收进程树')
    def test_disposable_keeps_active_copy(self):
        parent = self.root / 'target/tmp/workflow'
        with patch('build_guard.group_has_live_processes', return_value=True):
            self.assertEqual(run(self.project, self.command('pass'), self.env,
                                 temporary=parent, disposable=True), 75)
        self.assertEqual(len(list((parent / 'test-output').glob('run-*'))), 1)

    def test_disposable_refuses_nested_cargo_cache(self):
        parent = self.root / 'target/tmp/workflow'
        command = self.command('import os; from pathlib import Path; (Path(os.environ["TMPDIR"])/".cargo-lock").touch()')
        with self.assertRaisesRegex(RuntimeError, 'Cargo'):
            run(self.project, command, self.env, temporary=parent, disposable=True)
        self.assertEqual(len(list((parent / 'test-output').glob('run-*/.cargo-lock'))), 1)

    def test_disposable_disk_stop_leaves_copy_for_locked_cleanup(self):
        parent = self.root / 'target/tmp/workflow'
        ready = self.root / 'running'
        command = self.command('import os,time; from pathlib import Path; '
                               '(Path(os.environ["TMPDIR"])/"main.exe").touch(); '
                               'Path("running").touch(); time.sleep(30)')
        self.project.free = lambda: STOP_BYTES if ready.exists() and self.artifact.exists() else STOP_BYTES + 1024
        cleanup = self.project.cleanup

        def verify_cleanup(wait_for_exit=False):
            self.assertEqual(len(list((parent / 'test-output').glob('run-*/main.exe'))), 1)
            return cleanup(wait_for_exit=wait_for_exit)

        with patch.object(self.project, 'cleanup', side_effect=verify_cleanup) as checked:
            self.assertEqual(run(self.project, command, self.env, temporary=parent,
                                 disposable=True, interval=.01), 75)
        checked.assert_called_once_with(wait_for_exit=True)
        self.assertFalse(list((parent / 'test-output').glob('run-*')))
        self.assertFalse(self.artifact.exists())
        self.assertTrue(self.source.exists())

    def test_normal_and_failed_runs_preserve_reusable_cache(self):
        for code in [0, 7]:
            result = run(self.project, self.command(f'raise SystemExit({code})'), self.env, interval=.01)
            self.assertEqual(result, code)
            self.assertTrue(self.artifact.exists())

    def session(self, name, age, size=MIB):
        (self.root / 'target/tmp/.build-cleanup.lock').touch()
        for filename in CARGO_LOCKS:
            (self.profile / filename).touch()
        unit = self.profile / 'incremental' / (name + '-123456789abcd')
        session = unit / ('s-abc-def-' + '1' * 25)
        session.mkdir(parents=True)
        lock = unit / 's-abc-def.lock'
        lock.touch()
        for filename in ['query-cache.bin', 'work-products.bin', 'dep-graph.bin']:
            (session / filename).touch()
        with (session / 'dep-graph.bin').open('wb') as data:
            data.truncate(size)
        timestamp = time.time() - age
        for path in [session, *session.iterdir()]:
            os.utime(path, (timestamp, timestamp))
        return session, lock

    def test_budget_preserves_recent_sessions_and_cargo_artifacts_and_throttles_scan(self):
        old, lock = self.session('older', COLD_SECONDS + 10)
        newer, _ = self.session('newer', COLD_SECONDS + 1)
        hot, _ = self.session('hot', 0)
        inode = lock.stat().st_ino
        self.project.trim_incremental(self.profile.parent, 2)
        self.assertFalse(old.exists())
        self.assertEqual(lock.stat().st_ino, inode)
        self.assertTrue(newer.exists() and hot.exists() and self.artifact.exists())
        with patch('build_guard.incremental_sessions') as scan:
            self.project.trim_incremental(self.profile.parent, 2)
            scan.assert_not_called()

    def test_budget_ignores_legacy_disabled_and_unrecognized_entries(self):
        old, _ = self.session('demo', COLD_SECONDS + 1, 2 * MIB)
        unknown, _ = self.session('snapshot', COLD_SECONDS + 5)
        (unknown / 'source.rs').write_text('keep')
        hot, _ = self.session('recent', 0, 2 * MIB)
        with patch("build_guard.DEFAULT_INCREMENTAL_MIB", 1):
            self.project.trim_incremental(self.profile.parent, None)
        self.assertTrue(old.exists())
        (self.profile.parent / LEAN_MARKER).touch()
        self.project.trim_incremental(self.profile.parent, 0)
        self.assertTrue(old.exists())
        with patch("build_guard.DEFAULT_INCREMENTAL_MIB", 1):
            self.project.trim_incremental(self.profile.parent, None)
        self.assertFalse(old.exists())
        self.assertTrue(unknown.exists() and hot.exists())

    def test_budget_skips_busy_session_and_never_evicts_hot_entries(self):
        old, lock = self.session('busy', COLD_SECONDS + 1)
        hot, _ = self.session('hot', 0, MIB * 2)
        with lock.open('r+b') as handle:
            lock_file(handle)
            self.project.trim_incremental(self.profile.parent, 1)
        self.assertTrue(old.exists() and hot.exists())

    @unittest.skipIf(os.name == 'nt', '验证 POSIX 符号链接')
    def test_budget_skips_symlinks_and_unknown_content_even_when_cold(self):
        for name in ('linked', 'unknown'):
            session, _ = self.session(name, COLD_SECONDS + 1, 2 * MIB)
            if name == 'linked':
                (session / 'abc.o').symlink_to(self.source)
            else:
                (session / 'notes.txt').touch()
            timestamp = time.time() - COLD_SECONDS - 2
            for path in [*session.iterdir(), session]:
                if not path.is_symlink():
                    os.utime(path, (timestamp, timestamp))
        self.project.trim_incremental(self.profile.parent, 1)
        self.assertEqual(self.source.read_text(), 'source')
        self.assertEqual(len(list(self.profile.glob('incremental/*/s-*/dep-graph.bin'))), 2)

    def test_budget_requires_idle_project_and_exclusive_profile(self):
        old, _ = self.session('demo', COLD_SECONDS + 1, 2 * MIB)
        with self.lock.open('r+b') as handle:
            lock_file(handle)
            with self.assertRaises(BlockingIOError):
                self.project.trim_incremental(self.profile.parent, 1)
        self.project.active = lambda: [42]
        self.project.trim_incremental(self.profile.parent, 1)
        self.assertTrue(old.exists())

    def test_before_during_and_after_exit_threshold_checks(self):
        for timing, code in [('before', 0), ('during', 0), ('after', 0), ('after', 7)]:
            with self.subTest(timing=timing, code=code):
                marker = self.root / 'finished'
                marker.unlink(missing_ok=True)
                self.artifact.write_text('compiled')
                exited = False

                @contextlib.contextmanager
                def tracked_launch(command, env, cwd):
                    nonlocal exited
                    with launch(command, env, cwd) as child:
                        yield child
                    exited = True

                def free():
                    low = (
                        timing == 'before'
                        or (timing == 'during' and marker.exists())
                        or (timing == 'after' and exited)
                    )
                    return STOP_BYTES if self.artifact.exists() and low else STOP_BYTES + 1024

                self.project.free = free
                script = 'from pathlib import Path; Path("finished").touch();'
                if timing == 'during':
                    script = 'import signal,time; signal.signal(signal.SIGINT, lambda *_: exit(0));' + script + 'time.sleep(30)'
                else:
                    script += f'raise SystemExit({code})'
                with patch('build_guard.launch', tracked_launch):
                    result = run(self.project, self.command(script), self.env, interval=.01)
                self.assertEqual(result, 75 if timing == 'during' else code)
                self.assertFalse(self.artifact.exists())
                self.assertTrue(self.source.exists())

    def test_cancel_preserves_cache_and_reaps_own_child(self):
        marker = self.root / 'cancel'
        script = 'import signal,time; from pathlib import Path; signal.signal(signal.SIGTERM, lambda *_: exit(0)); Path("cancel").write_text("ready");time.sleep(30)'
        result = run(self.project, self.command(script), self.env,
                     cancelled=lambda: signal.SIGTERM if marker.exists() else None, interval=.01)
        self.assertEqual(result, 128 + signal.SIGTERM)
        self.assertTrue(self.artifact.exists())

    def test_cancel_removes_only_disposable_copy(self):
        parent = self.root / 'target/tmp/workflow'
        ready = self.root / 'ready'
        command = self.command('import os,time; from pathlib import Path; '
                               '(Path(os.environ["TMPDIR"])/"copy").mkdir(); '
                               'Path("ready").touch(); time.sleep(30)')
        code = run(self.project, command, self.env, temporary=parent, disposable=True,
                   cancelled=lambda: signal.SIGTERM if ready.exists() else None, interval=.01)
        self.assertEqual(code, 128 + signal.SIGTERM)
        self.assertFalse(list((parent / 'test-output').glob('run-*')))
        self.assertTrue(self.artifact.exists())

    def test_cli_sets_project_tmp_and_target_and_preserves_toolchain_selection(self):
        target = self.profile.parent
        temporary = self.root / 'target' / 'tmp' / 'cli-tmp'
        script = (
            'import os, sys; from pathlib import Path; '
            'assert os.environ.get("RUSTUP_TOOLCHAIN") == (sys.argv[1] or None); '
            'assert Path(os.environ["TMPDIR"]) == Path(sys.argv[2]) / "test-output"; '
            'assert Path(os.environ["CARGO_TARGET_DIR"]) == Path(sys.argv[3]); '
            'assert Path(os.environ["CARGO_BUILD_BUILD_DIR"]) == Path(sys.argv[3])'
        )
        for toolchain in (None, 'stable', '1.99.0'):
            with self.subTest(toolchain=toolchain):
                env = os.environ.copy()
                env['CARGO_BUILD_BUILD_DIR'] = str(self.root / 'previous-build')
                if toolchain is None:
                    env.pop('RUSTUP_TOOLCHAIN', None)
                else:
                    env['RUSTUP_TOOLCHAIN'] = toolchain
                args = [
                    'build_guard.py', '--workflow', 'build-guard-tests',
                    '--target-dir', str(target), '--tmp-dir', str(temporary),
                    '--', *self.command(script), toolchain or '', str(temporary), str(target),
                ]
                with patch('sys.argv', args), patch.dict(os.environ, env, clear=True), \
                        patch('build_guard.Project', return_value=self.project), \
                        patch('build_guard.signal.signal'):
                    self.assertEqual(main(), 0)

    def preset(self, *options, results=(0, 0)):
        source = self.root / 'target/tmp/snapshot'
        source.mkdir(exist_ok=True)
        (source / 'Cargo.toml').touch()
        argv = ['build_guard.py', '--workflow', 'workflow', '--source', str(source), *options]
        output = io.StringIO()
        with patch('sys.argv', argv), patch('build_guard.Project', return_value=self.project), \
                patch('build_guard.signal.signal'), patch('build_guard.run', side_effect=results) as execute, \
                contextlib.redirect_stderr(output):
            status = main()
        for call in execute.call_args_list:
            self.assertEqual(call.kwargs['cwd'], source)
            for key in ('CARGO_TARGET_DIR', 'CARGO_BUILD_BUILD_DIR'):
                self.assertEqual(Path(call.args[2][key]), self.profile.parent)
        return status, [call.args[1] for call in execute.call_args_list], output.getvalue()

    def test_daily_checks_share_package_features_and_keep_strict_lints(self):
        status, commands, output = self.preset(
            '--package', 'demo', '--features', 'one,two', '--no-default-features', '--test', 'http')
        self.assertEqual(status, 0)
        scope = ['--locked', '-p', 'demo', '--features', 'one,two', '--no-default-features']
        self.assertEqual(commands, [
            ['cargo', 'clippy', *scope, '--all-targets', '--', '-D', 'warnings'],
            ['cargo', 'test', *scope, '--test', 'http'],
        ])
        self.assertEqual(output.count('耗时'), 2)
        status, commands, _ = self.preset('--package', 'demo', '--all-features', results=(0, 101))
        self.assertEqual(status, 101)
        self.assertEqual(commands[1], ['cargo', 'test', '--locked', '-p', 'demo', '--all-features'])

    def test_targeted_rerun_keeps_flags_and_failure(self):
        status, commands, _ = self.preset('--package', 'demo', '--test-only', '--test', 'api',
                                          '--no-default-features', results=(101,))
        self.assertEqual(status, 101)
        self.assertEqual(commands, [['cargo', 'test', '--locked', '-p', 'demo',
                                     '--no-default-features', '--test', 'api']])
        with self.assertRaises(SystemExit):
            self.preset('--final-checks', '--test-only')

    def test_batch_runs_repeated_commands_and_stops_on_first_failure(self):
        status, commands, _ = self.preset('--batch', '--', 'demo', 'a b', '--next',
                                          'demo', 'a b', '--next', 'last', results=(0, 7))
        self.assertEqual((status, commands), (7, [['demo', 'a b'], ['demo', 'a b']]))
        self.assertEqual(self.preset('--', 'demo', '--next')[1], [['demo', '--next']])
        for args in [('--batch', '--', '--next', 'demo'), ('--batch', '--', 'demo', '--next'),
                     ('--batch', '--final-checks'), ('--incremental-budget-mib', '-1', '--', 'demo')]:
            with self.assertRaises(SystemExit):
                self.preset(*args)

    def test_final_checks_never_narrow_workspace_or_mask_failure(self):
        status, commands, _ = self.preset('--final-checks')
        self.assertEqual(status, 0)
        fmt = ['cargo', 'fmt', '--all', '--check']
        if os.name == 'nt':
            script = self.workspace / 'scripts' / 'check_workspace_format.py'
            fmt = [sys.executable, '-X', 'utf8', '-B', str(script)]
        self.assertEqual(commands, [
            fmt,
            ['cargo', 'clippy', '--workspace', '--all-targets', '--locked', '--', '-D', 'warnings'],
        ])
        for mode in [('--final-checks',), ('--package', 'demo')]:
            for code in (1, 75, 130):
                status, commands, _ = self.preset(*mode, results=(code,))
                self.assertEqual(status, code)
                self.assertEqual(len(commands), 1)

    def test_workspace_format_preserves_editions_and_external_path_dependency_targets(self):
        root = self.root / 'format project'
        for package, name, edition, config in [
            (root, 'fixture', '2024', '\n[workspace]\nexclude = ["local dependency"]\n'
             '\n[dependencies]\nlocal_dependency = { path = "local dependency" }\n'),
            (root / 'local dependency', 'local_dependency', '2021', '\n[workspace]\n'),
        ]:
            (package / 'src').mkdir(parents=True)
            (package / 'src/lib.rs').touch()
            (package / 'Cargo.toml').write_text(
                f'[package]\nname = "{name}"\nversion = "0.1.0"\nedition = "{edition}"\n{config}',
                encoding='utf-8',
            )
        self.assertEqual(cargo_targets(root), {
            '2024': {str(Path('src/lib.rs'))},
            '2021': {str(Path('local dependency/src/lib.rs'))},
        })

    def test_workspace_format_splits_quoted_utf16_arguments_without_losing_targets(self):
        paths = {f'文件 𐐀/{index}/' + 'a' * 42 + '.rs' for index in range(60)}
        with patch('check_workspace_format.WINDOWS_ARGUMENT_LIMIT', 320):
            batches = list(commands({'2024': paths}, 'custom formatter'))
        self.assertGreater(len(batches), 1)
        self.assertEqual([file for batch in batches for file in batch[4:]], sorted(paths))
        for batch in batches:
            self.assertEqual(batch[:4], ['custom formatter', '--check', '--edition', '2024'])
            self.assertLessEqual(argument_units(batch), 320)

    def test_presets_reject_conflicting_options_and_preserve_raw_commands(self):
        for options in [('--package', 'demo', '--final-checks'), ('--final-checks', '--test', 'http'),
                        ('--final-checks', '--', 'cargo', 'check'), ('--features', 'demo')]:
            with self.subTest(options=options), self.assertRaises(SystemExit) as failure:
                self.preset(*options)
            self.assertEqual(failure.exception.code, 2)
        raw = ['cargo', 'clippy', '--workspace', '--all-targets', '--locked', '--', '-D', 'warnings']
        self.assertEqual(self.preset('--', *raw)[1], [raw])

    def test_switching_sources_reuses_target_without_skipping_the_command(self):
        target = self.profile.parent
        marker = target / 'previous-source'
        for previous, current in [('', 'first'), ('first', 'second')]:
            source = self.root / 'target/tmp' / current
            source.mkdir()
            script = (
                'import os,sys; from pathlib import Path; '
                'p = Path(os.environ["CARGO_TARGET_DIR"]) / "previous-source"; '
                'assert (p.read_text() if p.exists() else "") == sys.argv[1]; '
                'p.write_text(Path.cwd().name)'
            )
            argv = ['build_guard.py', '--workflow', 'workflow', '--source', str(source),
                    '--', *self.command(script), previous]
            with patch('sys.argv', argv), patch('build_guard.Project', return_value=self.project), \
                    patch('build_guard.signal.signal'):
                self.assertEqual(main(), 0)
            self.assertEqual(marker.read_text(), current)

    def test_checks_require_an_isolated_manifest(self):
        for path in (None, self.root, self.profile):
            args = ['build_guard.py', '--workflow', 'workflow', '--final-checks']
            if path is not None:
                args.extend(['--source', str(path)])
            with self.subTest(path=path), patch('sys.argv', args), \
                    patch('build_guard.Project', return_value=self.project), patch('build_guard.run') as execute, \
                    contextlib.redirect_stderr(io.StringIO()), self.assertRaises(SystemExit) as failure:
                main()
            self.assertEqual(failure.exception.code, 2)
            execute.assert_not_called()

    def test_cli_system_error_preserves_stop_code_and_origin(self):
        args = ['build_guard.py', '--workflow', 'build-guard-tests', '--target-dir', str(self.profile.parent), '--tmp-dir', str(self.root / 'tmp'), '--', 'ignored']
        output = io.StringIO()
        with patch('sys.argv', args), patch('build_guard.signal.signal'), patch('build_guard.run', side_effect=PermissionError(1, '受控权限失败')), contextlib.redirect_stderr(output):
            self.assertEqual(main(), 75)
        self.assertIn('验收守卫停止', output.getvalue())
        self.assertIn('PermissionError', output.getvalue())
        self.assertIn('in main', output.getvalue())
        self.assertTrue(self.artifact.exists())

    def test_expected_stop_keeps_concise_diagnostic(self):
        args = ['build_guard.py', '--workflow', 'build-guard-tests', '--target-dir', str(self.profile.parent), '--tmp-dir', str(self.root / 'tmp'), '--', 'ignored']
        output = io.StringIO()
        with patch('sys.argv', args), patch('build_guard.signal.signal'), patch('build_guard.run', side_effect=RuntimeError('仍有受控构建')), contextlib.redirect_stderr(output):
            self.assertEqual(main(), 75)
        self.assertIn('仍有受控构建', output.getvalue())
        self.assertNotIn('Traceback', output.getvalue())
        self.assertTrue(self.artifact.exists())

    def test_external_or_symlinked_targets_are_rejected(self):
        with self.assertRaises(ValueError):
            self.project.local(self.root / 'outside')
        shortcut = self.root / 'target/tmp/link'
        try:
            shortcut.symlink_to(self.workspace, target_is_directory=True)
        except OSError as error:
            if getattr(error, 'winerror', None) != 1314:
                raise
            subprocess.run(['cmd', '/d', '/c', 'mklink', '/J', str(shortcut), str(self.workspace)],
                           check=True, capture_output=True)
        with self.assertRaises(ValueError):
            self.project.local(shortcut / 'cargo-target')


    def test_artisan_timeout_keeps_output_and_stops_descendants(self):
        running = self.root / 'running'
        late = self.root / 'late'
        grandchild = (
            'import time; from pathlib import Path; '
            'Path("running").touch(); time.sleep(6); Path("late").touch()'
        )
        script = (
            'import subprocess, sys, time; from pathlib import Path\n'
            f'subprocess.Popen([sys.executable, "-c", {grandchild!r}])\n'
            'while not Path("running").exists(): time.sleep(0.02)\n'
            'print("installer started", flush=True)\n'
            'time.sleep(30)'
        )
        started = time.monotonic()
        with tempfile.TemporaryFile(mode='w+b') as transcript:
            with launch(self.command(script), self.env, self.root, stdin=subprocess.DEVNULL,
                        stdout=transcript, stderr=subprocess.STDOUT) as (child, stop_tree):
                with self.assertRaises(subprocess.TimeoutExpired):
                    child.wait(timeout=4)
                stop_tree(signal.SIGTERM)
            transcript.seek(0)
            output = transcript.read().decode('utf-8')
        self.assertTrue(running.exists())
        self.assertIn('installer started', output)
        time.sleep(max(0, started + 7 - time.monotonic()))
        self.assertFalse(late.exists())

    @unittest.skipUnless(os.name == 'nt', '验证 Windows Job 的后代清理')
    def test_windows_job_stops_grandchild_before_cleanup(self):
        marker = self.root / 'running'
        late = self.root / 'late'
        grandchild = 'import time; from pathlib import Path; Path("running").touch(); time.sleep(2); Path("late").touch()'
        script = f'import subprocess,sys,time; subprocess.Popen([sys.executable,"-c",{grandchild!r}]); time.sleep(30)'
        self.project.free = lambda: STOP_BYTES if marker.exists() and self.artifact.exists() else STOP_BYTES + 1024
        self.assertEqual(run(self.project, self.command(script), self.env, interval=.01), 75)
        self.assertTrue(marker.exists())
        self.assertFalse(self.artifact.exists())
        time.sleep(2)
        self.assertFalse(late.exists())

    @unittest.skipIf(os.name == 'nt', '验证 POSIX 进程行为')
    def test_retired_group_permission_error_requires_verified_no_live_members(self):
        from types import SimpleNamespace
        for listing in ['', '123 Z\n', '123 Z+\n456 S\n']:
            with self.subTest(listing=listing), patch('build_guard.os.killpg', side_effect=PermissionError(1, '受控权限拒绝')), patch('build_guard.subprocess.check_output', return_value=listing):
                signal_group(SimpleNamespace(pid=123), signal.SIGTERM)

    @unittest.skipIf(os.name == 'nt', '验证 POSIX 进程行为')
    def test_permission_error_with_live_group_is_not_suppressed(self):
        from types import SimpleNamespace
        for listing in ['123 S\n', '123 Z\n123 S+\n']:
            with self.subTest(listing=listing), patch('build_guard.os.killpg', side_effect=PermissionError(1, '受控存活组拒绝')), patch('build_guard.subprocess.check_output', return_value=listing):
                with self.assertRaises(PermissionError):
                    signal_group(SimpleNamespace(pid=123), signal.SIGTERM)

    @unittest.skipIf(os.name == 'nt', '验证 POSIX 进程行为')
    def test_permission_error_with_failed_group_inspection_is_not_suppressed(self):
        from types import SimpleNamespace
        with patch('build_guard.os.killpg', side_effect=PermissionError(1, '受控权限拒绝')), patch('build_guard.subprocess.check_output', side_effect=OSError('受控进程表失败')):
            with self.assertRaises(PermissionError):
                signal_group(SimpleNamespace(pid=123), signal.SIGTERM)

    @unittest.skipUnless(sys.platform == 'darwin', '验证 macOS 僵尸组的真实 EPERM')
    def test_actual_macos_zombie_only_group_finishes_without_permission_failure(self):
        child = subprocess.Popen(self.command('raise SystemExit(0)'), start_new_session=True, env=self.env)
        try:
            import time
            for _ in range(100):
                listing = subprocess.check_output(['ps', '-axo', 'pid=,pgid=,stat='], text=True)
                group = [line.split() for line in listing.splitlines() if len(line.split()) == 3 and int(line.split()[1]) == child.pid]
                if group and all(row[2].startswith('Z') for row in group):
                    break
                time.sleep(.01)
            self.assertTrue(group)
            self.assertTrue(all(row[2].startswith('Z') for row in group))
            with self.assertRaises(PermissionError):
                os.killpg(child.pid, signal.SIGTERM)
            signal_group(child, signal.SIGTERM)
        finally:
            child.wait(timeout=3)

    @unittest.skipIf(os.name == 'nt', '验证 POSIX 进程行为')
    def test_completed_stop_with_retired_group_still_performs_threshold_cleanup(self):
        import build_guard
        original = build_guard.signal_group
        def signals(child, signum):
            if child.returncode is None:
                return original(child, signum)
            with patch('build_guard.os.killpg', side_effect=PermissionError(1, '受控组退出竞态')), patch('build_guard.subprocess.check_output', return_value=''):
                return original(child, signum)
        marker = self.root / 'stop-ready'
        script = 'import signal,time; from pathlib import Path; signal.signal(signal.SIGINT, lambda *_: exit(0)); Path("stop-ready").write_text("ready");time.sleep(30)'
        self.project.free = lambda: STOP_BYTES if marker.exists() and self.artifact.exists() else STOP_BYTES + 1024
        with patch('build_guard.signal_group', side_effect=signals):
            self.assertEqual(run(self.project, self.command(script), self.env, interval=.01), 75)
        self.assertFalse(self.artifact.exists())
        self.assertTrue(self.source.exists())

    @unittest.skipIf(os.name == 'nt', '验证 POSIX 进程行为')
    def test_stop_fails_if_a_member_stays_alive_after_the_recheck(self):
        from types import SimpleNamespace
        from build_guard import stop

        child = SimpleNamespace(pid=123, wait=lambda **_: 0)
        failure = PermissionError(1, '受控进程组收尾拒绝')
        with (
            patch('build_guard.signal_group', side_effect=[None, failure]) as signals,
            patch('build_guard.group_has_live_processes', return_value=True),
            patch('build_guard.time.monotonic', side_effect=[0, 2]),
        ):
            with self.assertRaises(PermissionError):
                stop(child, signal.SIGINT)
            self.assertEqual(signals.call_count, 2)

    @unittest.skipIf(os.name == 'nt', '验证 POSIX 进程行为')
    def test_stop_waits_for_exiting_members_after_retired_group_refuses_signal(self):
        import build_guard
        original = build_guard.signal_group

        def signals(child, signum):
            if child.returncode is None:
                return original(child, signum)
            raise PermissionError(1, '受控进程组收尾拒绝')

        marker = self.root / 'exit-race-ready'
        script = (
            'import signal,time; from pathlib import Path; '
            'signal.signal(signal.SIGINT, lambda *_: exit(0)); '
            'Path("exit-race-ready").touch(); time.sleep(30)'
        )
        self.project.free = lambda: STOP_BYTES if marker.exists() and self.artifact.exists() else STOP_BYTES + 1024
        with (
            patch('build_guard.signal_group', side_effect=signals),
            patch('build_guard.group_has_live_processes', side_effect=[True, False]) as inspect,
        ):
            self.assertEqual(run(self.project, self.command(script), self.env, interval=.01), 75)
            self.assertEqual(inspect.call_count, 2)
        self.assertFalse(self.artifact.exists())
        self.assertTrue(self.source.exists())


if __name__ == '__main__':
    unittest.main()
