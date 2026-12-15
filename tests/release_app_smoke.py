"""用已链接的应用验证隔离 SQLite、命令入口和真实 HTTP。"""
import json
import os
from pathlib import Path
import shutil
import socket
import sqlite3
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request


def verify(executable, root, base):
    for folder in ("resources/views", "lang"):
        if (root / folder).is_dir():
            shutil.copytree(root / folder, base / folder)
    for folder in ("database", "storage/logs", "storage/framework/cache", "bootstrap/cache"):
        (base / folder).mkdir(parents=True, exist_ok=True)
    db = base / "database/test.sqlite"
    db.touch()
    keep = {"SYSTEMROOT", "PATH", "WINDIR", "COMSPEC", "USERPROFILE", "APPDATA", "LOCALAPPDATA"}
    env = {k: v for k, v in os.environ.items() if k.upper() in keep}
    env.update(
        APP_BASE_PATH=str(base), APP_ENV="testing", APP_KEY="k" * 32,
        DB_CONNECTION="sqlite", DB_DATABASE=str(db), SESSION_DRIVER="array",
        CACHE_STORE="database", QUEUE_CONNECTION="database",
        TMPDIR=str(base), TEMP=str(base), TMP=str(base),
    )

    def artisan(*args, status=0):
        result = subprocess.run(
            [executable, "artisan", *args], cwd=base, env=env,
            capture_output=True, timeout=30, encoding="utf-8",
        )
        if result.returncode != status:
            raise RuntimeError((args, result.returncode, result.stdout, result.stderr))
        print(*args, result.returncode)
        return result.stdout

    routes = json.loads(artisan("route:list", "--json"))
    assert any(route["name"] == "home" for route in routes)
    artisan("not:a:command", status=1)
    for _ in range(2):
        artisan("migrate", "--force")
    with sqlite3.connect(db) as connection:
        assert connection.execute("select count(*) from migrations").fetchone() == (3,)
    connection.close()
    artisan("migrate:status")
    artisan("cache:clear")
    artisan("queue:work", "database", "--stop-when-empty", "--sleep=0")
    artisan("schedule:list")
    artisan("schedule:run")
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        port = sock.getsockname()[1]
    env.update(APP_PORT=str(port), APP_HOST="127.0.0.1")
    server = subprocess.Popen([executable], cwd=base, env=env)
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
        for method, path, status in [
            ("GET", "/up", 200), ("GET", "/", 200),
            ("GET", "/api/unknown", 404), ("POST", "/api/unknown", 404),
        ]:
            request = urllib.request.Request(f"http://127.0.0.1:{port}{path}", method=method)
            try:
                response = client.open(request, timeout=5)
            except urllib.error.HTTPError as error:
                response = error
            with response:
                print(method, path, response.status)
                assert response.status == status
                if status == 404:
                    assert response.headers.get_content_type() == "application/json"
                    assert json.load(response)["code"] == "not_found"
                else:
                    assert b"<html" in response.read().lower()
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
    with tempfile.TemporaryDirectory(dir=root / "target/tmp", prefix="release-app-") as stage:
        verify(Path(sys.argv[1]).resolve(strict=True), root, Path(stage))
