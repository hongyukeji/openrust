"""Run the installed package through a real HTTP listener and Artisan."""

from contextlib import closing
import json
import os
from pathlib import Path
from queue import Empty, Queue
import shutil
import sqlite3
import subprocess
import sys
import tempfile
from threading import Thread
import tomllib
from urllib.error import HTTPError
from urllib.request import urlopen


def write(root, name, text):
    path = root / name
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")


def artisan(binary, root, env, *arguments):
    return subprocess.run(
        [binary, "artisan", *arguments],
        cwd=root,
        env=env,
        capture_output=True,
        check=True,
        text=True,
        timeout=20,
    ).stdout


def response(base_url, path):
    try:
        with urlopen(base_url + path, timeout=5) as result:
            return result.status, result.read().decode()
    except HTTPError as error:
        with error:
            return error.code, error.read().decode()


def check_http(binary, root, env, installed):
    with subprocess.Popen(
        [binary], cwd=root, env=env, stdout=subprocess.PIPE, text=True
    ) as server:
        lines = Queue()
        reader = Thread(target=lambda: lines.put(server.stdout.readline()), daemon=True)
        reader.start()
        try:
            try:
                line = lines.get(timeout=10)
            except Empty as error:
                raise RuntimeError("Package host did not start") from error
            prefix = "Server running on "
            assert line.startswith(prefix), line
            base_url = line.removeprefix(prefix).strip()
            assert response(base_url, "/health") == (200, "ready")
            if installed:
                assert response(base_url, "/package") == (200, "App welcome")
                status, body = response(base_url, "/package/fallback")
                assert status == 200 and body.strip() == "Package fallback"
                status, body = response(base_url, "/package/messages")
                assert status == 200
                assert json.loads(body) == {
                    "title": "App title",
                    "fallback": "Package fallback",
                    "json_title": "App JSON title",
                    "json_fallback": "Package JSON fallback",
                }
                status, body = response(base_url, "/package/components")
                assert status == 200
                assert "Typed package component" in body and "Anonymous package component" in body
            else:
                assert response(base_url, "/package")[0] == 404
        finally:
            if server.poll() is None:
                server.terminate()
                server.wait(timeout=10)
            reader.join(timeout=10)


def check_sqlite(binary, root, env):
    database = root / "probe.sqlite"
    database.touch()
    assert "0001_create_package_probe" in artisan(binary, root, env, "migrate", "--force")
    with closing(sqlite3.connect(database)) as connection, connection:
        connection.execute("INSERT INTO package_probe DEFAULT VALUES")
        assert connection.execute("SELECT COUNT(*) FROM package_probe").fetchone() == (1,)
    assert "0001_create_package_probe" in artisan(binary, root, env, "migrate:rollback", "--force")
    with closing(sqlite3.connect(database)) as connection:
        table = connection.execute(
            "SELECT name FROM sqlite_master WHERE name = 'package_probe'"
        ).fetchone()
        assert table is None


def main():
    if len(sys.argv) < 3:
        raise SystemExit("请同时提供启用扩展和默认关闭扩展的宿主程序")
    binary = Path(sys.argv[1]).resolve()
    excluded = [Path(argument).resolve() for argument in sys.argv[2:]]
    fixture = Path(__file__).resolve().parent
    env = os.environ.copy()
    mysql_url = env.pop("PROBE_MYSQL_URL", None)
    env.pop("PROBE_RESOURCES", None)
    with tempfile.TemporaryDirectory(prefix="package-probe-") as directory:
        release = Path(directory)
        assets = release / "resources-from-package"
        shutil.copytree(fixture / "package/resources", assets)
        root = release / "app"
        write(root, "resources/views/vendor/probe/welcome.html", "App welcome")
        write(root, "lang/vendor/probe/en/messages.json", '{"title":"App title"}')
        write(root, "lang/en.json", '{"JSON common":"App JSON title"}')
        installed = dict(env, PROBE_RESOURCES=str(assets), PATH="")
        cache = root / "bootstrap/cache/packages.json"
        check_http(binary, root, installed, True)
        assert not cache.exists()
        assert "Verify the installed package" in artisan(binary, root, installed, "help", "package:probe")
        assert "App title" in artisan(binary, root, installed, "package:probe")
        published = root / "resources/probe.txt"
        assert not published.exists()
        artisan(binary, root, installed, "vendor:publish", "--tag=probe-assets")
        assert published.read_bytes() == b"package resource\n"
        published.write_bytes(b"application resource\n")
        artisan(binary, root, installed, "vendor:publish", "--tag=probe-assets")
        assert published.read_bytes() == b"application resource\n"
        artisan(binary, root, installed, "vendor:publish", "--tag=probe-assets", "--force")
        assert published.read_bytes() == b"package resource\n"
        published.unlink()
        check_sqlite(binary, root, installed)
        assert not cache.exists()
        discover = artisan(binary, root, installed, "package:discover")
        assert "Discovering packages" in discover and "package-probe" in discover
        expected = json.loads(cache.read_text())
        assert [p["name"] for p in expected] == ["package-probe"]
        assert expected[0]["library"] == "probe_extension"
        assert expected[0]["version"] == tomllib.loads((fixture / "package/Cargo.toml").read_text())["package"]["version"]
        assert expected[0]["aliases"] == [["PackageProbe", "ProbeProvider"]]
        cache.write_text("broken cache")
        check_http(binary, root, installed, True)
        assert "App title" in artisan(binary, root, installed, "package:probe")
        assert cache.read_text() == "broken cache"
        assert "rebuilt" in artisan(binary, root, installed, "package:discover")
        assert json.loads(cache.read_text()) == expected
        assert "cleared" in artisan(binary, root, installed, "clear-compiled")
        assert not cache.exists()
        check_http(binary, root, installed, True)
        assert "cleared" in artisan(binary, root, installed, "clear-compiled")
        assert not cache.exists()
        custom = dict(installed, APP_PACKAGES_CACHE="runtime/packages.json")
        custom_cache = root / "runtime/packages.json"
        assert "rebuilt" in artisan(binary, root, custom, "package:discover")
        assert json.loads(custom_cache.read_text()) == expected
        assert "cleared" in artisan(binary, root, custom, "clear-compiled")
        assert not custom_cache.exists()
        check_http(binary, root, custom, True)
        assert not custom_cache.exists() and not cache.exists()
        for excluded_binary in excluded:
            cache.write_text(json.dumps(expected))
            check_http(excluded_binary, root, installed, False)
            assert "package:probe" not in artisan(excluded_binary, root, installed, "list")
            artisan(excluded_binary, root, installed, "vendor:publish", "--tag=probe-assets")
            assert not published.exists()
            assert json.loads(cache.read_text()) == expected
            assert "rebuilt" in artisan(excluded_binary, root, installed, "package:discover")
            assert json.loads(cache.read_text()) == []
        if mysql_url:
            mysql = dict(installed, PROBE_MYSQL_URL=mysql_url)
            assert "0001_create_package_probe" in artisan(binary, root, mysql, "migrate", "--force")
            assert "0001_create_package_probe" in artisan(binary, root, mysql, "migrate:rollback", "--force")
    print("Package HTTP, overrides, discovery, resource publishing, cache commands, Artisan and SQLite passed")
    if mysql_url:
        print("Package MySQL migration and rollback passed")


if __name__ == "__main__":
    main()
