"""用已链接的应用或默认独立部署归档验证隔离 SQLite、命令入口和真实 HTTP。"""
import json
from contextlib import closing
import os
from pathlib import Path
import shutil
import socket
import sqlite3
import subprocess
import sys
import tarfile
import tempfile
import time
import urllib.error
import urllib.request
import zipfile


PUBLIC_PROBE = "release-smoke-probe.txt"
PUBLIC_PROBE_CONTENT = b"OpenRust standalone static asset\n"


def export_snapshot(root, base):
    revision = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=root, text=True).strip()
    print("源码快照", revision, flush=True)
    with tempfile.TemporaryFile(dir=base) as archive:
        subprocess.run(["git", "archive", "--format=zip", revision], cwd=root, stdout=archive, check=True)
        with zipfile.ZipFile(archive) as files:
            files.extractall(base)
    features = subprocess.check_output(
        ["cargo", "+1.99.0", "tree", "--locked", "--edges", "normal", "--depth", "0", "--format", "{p} [{f}]"],
        cwd=base, text=True,
    ).strip()
    print(features)
    assert features.endswith("[]"), "默认应用不应启用可选功能"


def build_snapshot(root, base):
    target = Path(os.environ["CARGO_TARGET_DIR"]).resolve()
    if not target.is_relative_to(root / "target/tmp"):
        raise ValueError("请使用项目构建守卫")
    export_snapshot(root, base)
    subprocess.run(
        ["cargo", "+1.99.0", "build", "--locked", "--bin", "main", "--config", "profile.dev.debug=0"],
        cwd=base, check=True,
    )
    return target / "debug" / ("main.exe" if os.name == "nt" else "main")


def verify_worker_restart(executable, base, cwd, env, artisan):
    artisan("queue:pause", "database:default")
    log = base / "worker.log"

    def events():
        return [json.loads(line) for line in log.read_bytes().splitlines() if line.endswith(b"}")]

    with log.open("wb") as output:
        worker = subprocess.Popen(
            [executable, "artisan", "queue:work", "database", "--json", "--sleep=1"],
            cwd=cwd, env=env, stdout=output, stderr=subprocess.STDOUT,
        )
        try:
            deadline = time.monotonic() + 15
            while worker.poll() is None and time.monotonic() < deadline:
                if any(event.get("status") == "paused" for event in events()):
                    break
                time.sleep(0.1)
            else:
                raise AssertionError(log.read_text(encoding="utf-8"))
            artisan("queue:restart")
            assert worker.wait(timeout=15) == 0
            assert any(event.get("status") == "stopped" and event.get("reason") == "restart_signal"
                       for event in events()), events()
        finally:
            if worker.poll() is None:
                worker.kill()
                worker.wait()
    artisan("queue:resume", "database:default")


def verify(executable, root, base, fresh=False, standalone=False, archive=None):
    keep = {"SYSTEMROOT", "PATH", "WINDIR", "COMSPEC", "USERPROFILE", "APPDATA", "LOCALAPPDATA"}
    env = {k: v for k, v in os.environ.items() if k.upper() in keep}
    # 复用已编译的程序时，不能让 Artisan 写入编译时的源码目录。
    env.update(APP_BASE_PATH=str(base.resolve()), TMPDIR=str(base), TEMP=str(base), TMP=str(base))
    cwd = base
    if standalone:
        cwd = base / "working-directory"
        cwd.mkdir()
        base = base / "release"
        base.mkdir()
        if archive is None:
            executable = Path(shutil.copy2(executable, base / executable.name))
            for folder in ("resources", "public"):
                shutil.copytree(root / folder, base / folder)
            shutil.copyfile(root / ".env.example", base / ".env.example")
        else:
            if archive.name.endswith(".tar.gz"):
                if not hasattr(tarfile, "data_filter"):
                    raise SystemExit("tar.gz 验收需要支持 tarfile.data_filter 的 Python")
                with tarfile.open(archive, "r:gz") as release:
                    release.extractall(base, filter=tarfile.data_filter)
            else:
                with zipfile.ZipFile(archive) as release:
                    release.extractall(base)
            executable = base / ("main.exe" if os.name == "nt" else "main")
            if os.name != "nt":
                executable.chmod(0o755)
        for folder in ("database", "storage/app/public"):
            (base / folder).mkdir(parents=True, exist_ok=True)
        with (base / ".env").open("xb") as config:
            config.write((base / ".env.example").read_bytes())
        env.pop("APP_BASE_PATH")
        env.update(APP_ENV="production", APP_DEBUG="false")
        env["PATH"] = str(Path(env["SYSTEMROOT"]) / "System32") if os.name == "nt" else "/usr/bin:/bin"
        db = base / "database/database.sqlite"
        with (base / "public" / PUBLIC_PROBE).open("xb") as probe:
            probe.write(PUBLIC_PROBE_CONTENT)
    elif fresh:
        shutil.copyfile(base / ".env.example", base / ".env")
        db = base / "database/database.sqlite"
    else:
        for folder in ("resources/views", "lang"):
            if (root / folder).is_dir():
                shutil.copytree(root / folder, base / folder)
        for folder in ("database", "storage/logs", "storage/framework/cache", "bootstrap/cache"):
            (base / folder).mkdir(parents=True, exist_ok=True)
        db = base / "database/test.sqlite"
        env.update(
            APP_BASE_PATH=str(base), APP_ENV="testing", APP_KEY="k" * 32,
            DB_CONNECTION="sqlite", DB_DATABASE=str(db), SESSION_DRIVER="array",
            CACHE_STORE="database", QUEUE_CONNECTION="database",
        )
    db.touch(exist_ok=False)

    if standalone:
        for key, value, diagnostic in (
            ("APP_LOCALE", "not_a_locale!", "APP_LOCALE"),
            ("QUEUE_CONNECTION", "release-smoke-undefined", "release-smoke-undefined"),
        ):
            for args in ((), ("artisan", "route:list", "--json")):
                result = subprocess.run(
                    [executable, *args], cwd=cwd, env={**env, key: value},
                    capture_output=True, timeout=30, encoding="utf-8",
                )
                if result.returncode != 1 or diagnostic not in result.stderr:
                    raise RuntimeError((key, args, result.returncode, result.stdout, result.stderr))
            print(f"{key} startup failure through server and Artisan PASS")

    def artisan(*args, status=0):
        result = subprocess.run(
            [executable, "artisan", *args], cwd=cwd, env=env,
            capture_output=True, timeout=30, encoding="utf-8",
        )
        if result.returncode != status:
            raise RuntimeError((args, result.returncode, result.stdout, result.stderr))
        print(*args, result.returncode)
        return result.stdout

    if fresh or standalone:
        key_args = ("--force",) if standalone else ()
        artisan("key:generate", *key_args)
        lines = (base / ".env").read_text(encoding="utf-8").splitlines()
        assert any(line.startswith("APP_KEY=base64:") for line in lines)
        artisan("inspire")
    routes = json.loads(artisan("route:list", "--json"))
    assert any(route["name"] == "home" for route in routes)
    if standalone:
        artisan("help", "migrate", "--format=md")
        artisan("migrate", "--release-smoke-unknown-option", status=2)
        artisan("cache:forget", "--no-interaction", status=2)
    artisan("not:a:command", status=1)
    migrate_args = () if fresh else ("--force",)
    for _ in range(2):
        artisan("migrate", *migrate_args)
    with sqlite3.connect(db) as connection:
        assert connection.execute("select count(*) from migrations").fetchone() == (3,)
    connection.close()
    artisan("migrate:status")
    verify_worker_restart(executable, base, cwd, env, artisan)
    with closing(sqlite3.connect(db)) as connection:
        assert connection.execute("SELECT count(*) FROM cache").fetchone()[0] > 0
        artisan("cache:clear")
        assert connection.execute("SELECT count(*) FROM cache").fetchone() == (0,)
    print("Worker restart and database cache clear PASS")
    artisan("queue:work", "database", "--stop-when-empty", "--sleep=0")
    artisan("schedule:list")
    artisan("schedule:run")
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        port = sock.getsockname()[1]
    env.update(APP_PORT=str(port), APP_HOST="127.0.0.1")
    if archive is not None:
        # 归档部署可指定对外地址，测试监听仍固定在回环地址。
        env["APP_URL"] = f"http://localhost:{port}"
    verify_http(executable, root, cwd, env, port, fresh or standalone, standalone)
    if standalone:
        relocated = base.with_name("relocated release")
        executable_name = executable.name
        base.rename(relocated)
        base = relocated
        executable = base / executable_name
        db = base / "database/database.sqlite"
        print("独立制品已迁移到带空格的目录", flush=True)
        assert json.loads(artisan("route:list", "--json")) == routes
        config_cache = base / "storage/framework/config.json"
        route_cache = base / "storage/framework/cache/routes.json"
        assert not config_cache.exists() and not route_cache.exists()
        artisan("config:cache")
        artisan("route:cache")
        assert config_cache.is_file() and route_cache.is_file()
        assert json.loads(artisan("route:list", "--json")) == routes
        verify_http(executable, root, cwd, env, port, use_localhost=True, graceful=True,
                    maintenance=True)
        config_cache.write_bytes(b"{release-smoke-invalid-cache")
        failed = subprocess.run(
            [executable, "artisan", "route:list", "--json"], cwd=cwd, env=env,
            capture_output=True, timeout=30, encoding="utf-8",
        )
        assert failed.returncode == 1 and "invalid configuration cache" in failed.stderr, failed.stderr
        assert "release-smoke-invalid-cache" not in failed.stdout + failed.stderr
        config_cache.unlink()
        artisan("config:cache")
        assert config_cache.is_file()
        assert json.loads(artisan("route:list", "--json")) == routes
        print("Configuration cache recovery PASS")
        artisan("route:clear")
        artisan("config:clear")
        assert not config_cache.exists() and not route_cache.exists()
        assert json.loads(artisan("route:list", "--json")) == routes
        env.update(CACHE_STORE="file", QUEUE_CONNECTION="database")
        # 先清理数据库缓存，再验证 Worker 控制信号只写入文件缓存。
        artisan("cache:clear", "database")
        verify_worker_restart(executable, base, cwd, env, artisan)
        file_cache = base / "storage/framework/cache/data"
        assert any(file_cache.rglob("*.record"))
        artisan("cache:clear")
        assert not any(file_cache.rglob("*.record"))
        artisan("queue:work", "database", "--stop-when-empty", "--sleep=0")
        with closing(sqlite3.connect(db)) as connection:
            assert connection.execute("SELECT count(*) FROM cache").fetchone() == (0,)
            assert connection.execute("select count(*) from migrations").fetchone() == (3,)
        print("SQLite queue with file cache PASS")
        assert not list(cwd.iterdir()), "独立制品应使用可执行文件所在目录"


def interrupt_windows(pid):
    """从独立发送进程向被测应用的控制台发送 Ctrl+C。"""
    import ctypes

    kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    kernel.FreeConsole()
    if not kernel.AttachConsole(pid):
        raise ctypes.WinError(ctypes.get_last_error())
    try:
        if not kernel.SetConsoleCtrlHandler(None, True) or not kernel.GenerateConsoleCtrlEvent(0, 0):
            raise ctypes.WinError(ctypes.get_last_error())
    finally:
        kernel.FreeConsole()


def verify_http(executable, root, cwd, env, port, use_localhost, graceful, *, maintenance=False):
    flags = 0
    if graceful and os.name == "nt":
        from ctypes import WinDLL
        if not WinDLL("kernel32", use_last_error=True).SetConsoleCtrlHandler(None, False):
            raise OSError("无法恢复控制台 Ctrl+C 处理")
        flags = subprocess.CREATE_NEW_CONSOLE
    server = subprocess.Popen([executable], cwd=cwd, env=env, creationflags=flags)
    try:
        for _ in range(100):
            if server.poll() is not None:
                raise RuntimeError("应用启动失败")
            try:
                socket.create_connection(("127.0.0.1", port), timeout=0.3).close()
                break
            except OSError:
                time.sleep(0.1)
        else:
            raise TimeoutError("应用启动超时")
        client = urllib.request.build_opener(urllib.request.ProxyHandler({}))
        requests = [
            ("GET", "/up", 200), ("GET", "/", 200),
            ("GET", "/api/unknown", 404), ("POST", "/api/unknown", 404),
        ]
        if graceful:
            requests.append(("GET", f"/{PUBLIC_PROBE}", 200))
        def open_request(method, path):
            request = urllib.request.Request(f"http://127.0.0.1:{port}{path}", method=method)
            if use_localhost:
                request.add_header("Host", f"localhost:{port}")
            try:
                return client.open(request, timeout=5)
            except urllib.error.HTTPError as error:
                return error

        for method, path, status in requests:
            with open_request(method, path) as response:
                print(method, path, response.status)
                assert response.status == status, (method, path, status, response.status)
                if status == 404:
                    assert response.headers.get_content_type() == "application/json"
                    assert json.load(response)["code"] == "not_found"
                elif path == f"/{PUBLIC_PROBE}":
                    assert response.read() == PUBLIC_PROBE_CONTENT
                else:
                    assert b"<html" in response.read().lower()
        if maintenance:
            command = [executable, "artisan"]
            subprocess.run([*command, "down", "--retry=60"], cwd=cwd, env=env, check=True, timeout=30)
            try:
                with open_request("GET", "/") as response:
                    assert response.status == 503 and response.headers["Retry-After"] == "60"
                with open_request("GET", "/up") as response:
                    assert response.status == 200 and response.headers.get("Retry-After") is None
            finally:
                subprocess.run([*command, "up"], cwd=cwd, env=env, check=True, timeout=30)
            with open_request("GET", "/") as response:
                assert response.status == 200 and b"<html" in response.read().lower()
            assert server.poll() is None
            print("Live maintenance mode and recovery PASS")
        if graceful:
            if os.name == "nt":
                sender = "import runpy,sys; runpy.run_path(sys.argv[1])['interrupt_windows'](int(sys.argv[2]))"
                subprocess.run([sys.executable, "-B", "-c", sender,
                                str(Path(__file__).resolve()), str(server.pid)],
                               check=True, timeout=15)
            else:
                server.terminate()
            assert server.wait(timeout=20) == 0
            print("HTTP server graceful shutdown PASS")
    finally:
        if server.poll() is None:
            server.terminate()
        try:
            server.wait(timeout=10)
        except subprocess.TimeoutExpired:
            server.kill()
            server.wait()
            raise

if __name__ == "__main__":
    root = Path(__file__).resolve().parents[1]
    project_tmp = root / "target/tmp"
    scratch = Path(os.environ.get("TMPDIR", project_tmp)).resolve()
    if not scratch.is_relative_to(project_tmp.resolve()):
        scratch = project_tmp
        scratch.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=scratch, prefix="release-app-") as stage:
        fresh = sys.argv[1] == "--fresh"
        archive = Path(sys.argv[-1]).resolve(strict=True) if sys.argv[1] in ("--zip", "--tar.gz") else None
        standalone = sys.argv[1] == "--standalone" or archive is not None
        executable = None
        if fresh:
            executable = build_snapshot(root, Path(stage))
        elif archive is None:
            executable = Path(sys.argv[-1]).resolve(strict=True)
        verify(executable, root, Path(stage), fresh, standalone, archive)
