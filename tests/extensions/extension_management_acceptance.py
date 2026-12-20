"""在构建守卫提供的隔离源码中验证一个官方扩展的安装、停用和重装。"""
import argparse
from contextlib import contextmanager
import hashlib
import json
import os
from pathlib import Path
import shutil
import socket
import sqlite3
import subprocess
import tempfile
import time
import tomllib
import urllib.error
import urllib.request


MODULES = {"blog":"blog-articles", "cms":"cms-sections", "forum":"forum-topics"}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    selection = parser.add_mutually_exclusive_group(required=True)
    selection.add_argument("--feature", action="append")
    selection.add_argument("--all", action="store_true")
    args = parser.parse_args()
    root = Path(__file__).resolve().parents[2]
    assert root.parent.parent.parent.name == "target" and root.parent.parent.name == "tmp"
    assert not (root / ".env").exists(), "验收需要隔离的干净源码"
    declared = tomllib.loads((root / "Cargo.toml").read_text())["features"]
    supported = set(declared) - {"default", "standalone"}
    features = sorted(supported) if args.all else args.feature
    assert set(features) <= supported
    failures = []
    for feature in features:
        try:
            with restore_source(root):
                check_extension(root, feature)
        except (AssertionError, OSError, subprocess.TimeoutExpired) as error:
            failures.append(feature)
            print(f"FAIL {feature}: {error}", flush=True)
    if failures:
        raise SystemExit(f"有 {len(failures)} 项扩展尚未通过：{', '.join(failures)}")


@contextmanager
def restore_source(root):
    names = [
        ".env", "Cargo.toml", "bootstrap/app.rs", "routes/mod.rs", "routes/grpc.rs",
        "routes/web.rs", "config/extension_acceptance.txt", "public/extension_acceptance.txt",
    ]
    originals = {name: (root / name).read_bytes() if (root / name).is_file() else None for name in names}
    try:
        yield
    finally:
        for name, original in originals.items():
            path = root / name
            if original is None:
                path.unlink(missing_ok=True)
            elif not path.is_file() or path.read_bytes() != original:
                path.write_bytes(original)


def check_extension(root, feature):
    target = Path(os.environ["CARGO_TARGET_DIR"])
    binary = target / "debug" / ("main.exe" if os.name == "nt" else "main")
    cargo = os.environ.get("CARGO", "cargo")
    manifest = root / "Cargo.toml"
    baseline = manifest.read_bytes()
    declarations = tomllib.loads(baseline.decode())
    with tempfile.TemporaryDirectory(prefix="extension-management-", dir=os.environ["TMPDIR"]) as work:
        work = Path(work)
        database = work / "application.sqlite"
        with sqlite3.connect(database) as db:
            db.execute("CREATE TABLE acceptance (data TEXT)")
            db.execute("INSERT INTO acceptance VALUES ('keep')")
        (root / ".env").write_text(
            "APP_NAME=ExtensionAcceptance\nAPP_ENV=local\n"
            "APP_KEY=base64:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=\n"
            "QUEUE_CONNECTION=database\nQUEUE_FAILED_DRIVER=database-uuids\n"
            "CACHE_STORE=array\nSESSION_DRIVER=array\n"
            f"DB_CONNECTION=sqlite\nDB_DATABASE=\"{database}\"\n"
        )
        web = root / "routes/web.rs"
        web.write_bytes(web.read_bytes() + b"\n// Existing application customization.\n")
        customized = ["config/extension_acceptance.txt", "public/extension_acceptance.txt"]
        for name in customized:
            (root / name).write_text("Existing application customization.\n")
        protected = {
            name: (root / name).read_bytes()
            for name in [
                ".env", "bootstrap/app.rs", "routes/web.rs", "Cargo.lock", "config/queue.rs", *customized,
            ]
        }
        protected.update({
            str(path.relative_to(root)): path.read_bytes()
            for path in (root / "database/migrations").glob("*.rs")
        })
        original_bootstrap = None
        if feature == "grpc":
            original_bootstrap = protected.pop("bootstrap/app.rs").splitlines()
            grpc = root / "routes/grpc.rs"
            grpc.write_text((root / "vendor/openrust-framework/src/foundation/console/stubs/grpc-routes.stub").read_text()
                            + "\n// 已有应用的自定义说明。\n")
            protected["routes/grpc.rs"] = grpc.read_bytes()
        if feature == "sms":
            bootstrap = root / "bootstrap/app.rs"
            source = bootstrap.read_text()
            start = "        .with_middleware("
            assert source.count(start) == 1
            bootstrap.write_text(source.replace(
                start, "        .with_routing(|routing, _| { routing.commands(extension_management_commands); })\n" + start, 1
            ) + '\nuse openrust::{console::ConsoleError, support::facades::Artisan};\n'
              + 'include!("../tests/support/extension_management_console.rs");\n')
            protected["bootstrap/app.rs"] = bootstrap.read_bytes()
        # 保留构建环境，应用配置只从本用例生成的环境文件和进程变量读取。
        inherited = {
            "PATH", "HOME", "TMPDIR", "TEMP", "TMP", "SYSTEMROOT", "WINDIR", "USERPROFILE",
            "LOCALAPPDATA", "APPDATA", "HTTP_PROXY", "HTTPS_PROXY", "NO_PROXY",
            "CC", "CXX", "SDKROOT", "CARGO", "RUSTFLAGS", "RUSTC", "RUSTDOC",
        }
        environment = {
            key: value for key, value in os.environ.items()
            if key in inherited or key.startswith(("CARGO_", "RUSTUP_"))
        }
        environment["APP_BASE_PATH"] = str(root)
        environment["EXTENSION_ACCEPTANCE_MARKERS"] = str(work)
        public = work / "public"
        (public / "build").mkdir(parents=True)
        vite = b'{"resources/js/app.tsx":{"file":"assets/app.js","isEntry":true}}'
        (public / "build/manifest.json").write_bytes(vite)
        log = root.parent / f"extension-management-{feature}.log"
        log.write_text("")

        def execute(program, *args, expected=0, changes=None):
            result = subprocess.run(
                [program, *args], cwd=root, env=environment | (changes or {}),
                text=True, capture_output=True, stdin=subprocess.DEVNULL, timeout=1200,
            )
            with log.open("a") as handle:
                handle.write(f"{Path(program).name} {' '.join(args)} -> {result.returncode}\n")
                handle.write(result.stdout + result.stderr)
            assert result.returncode == expected, (args, result.returncode, result.stderr[-6000:])
            return result.stdout + result.stderr

        def build():
            execute(cargo, "build", "--locked", "--bin", "main")

        def artisan(executable, *args, expected=0):
            return execute(executable, "artisan", *args, "--no-interaction", expected=expected)

        def http(compiled):
            with socket.socket() as sock:
                sock.bind(("127.0.0.1", 0))
                port = sock.getsockname()[1]
            server_env = environment | {
                "APP_HOST": "127.0.0.1", "APP_PORT": str(port),
                "APP_DISABLED_RUNNERS": "queue,schedule,grpc,reverb",
                "APP_PUBLIC_PATH": str(public), "INERTIA_HOME": "true",
            }
            grpc_port = None
            if feature == "grpc":
                with socket.socket() as grpc:
                    grpc.bind(("127.0.0.1", 0))
                    grpc_port = grpc.getsockname()[1]
                server_env.update(GRPC_HOST="127.0.0.1", GRPC_PORT=str(grpc_port),
                                  APP_DISABLED_RUNNERS="queue,schedule,reverb")
            with log.open("a") as handle, subprocess.Popen(
                [binary], cwd=root, env=server_env, stdout=handle, stderr=handle,
            ) as server:
                try:
                    deadline = time.monotonic() + 15
                    while True:
                        try:
                            with urllib.request.urlopen(f"http://127.0.0.1:{port}/up", timeout=1) as response:
                                assert response.status == 200
                                break
                        except OSError:
                            assert server.poll() is None and time.monotonic() < deadline
                            time.sleep(.1)
                    if grpc_port is not None:
                        if compiled:
                            while True:
                                try:
                                    with socket.create_connection(("127.0.0.1", grpc_port), timeout=1):
                                        break
                                except OSError:
                                    assert server.poll() is None and time.monotonic() < deadline
                                    time.sleep(.1)
                        else:
                            with socket.socket() as grpc:
                                assert grpc.connect_ex(("127.0.0.1", grpc_port)) != 0
                    if feature in MODULES:
                        for module, resource in MODULES.items():
                            url = f"http://127.0.0.1:{port}/api/admin/v1/{resource}"
                            req = urllib.request.Request(url, headers={"Accept": "application/json"})
                            try:
                                with urllib.request.urlopen(req, timeout=5) as response:
                                    raise AssertionError((resource, response.status))
                            except urllib.error.HTTPError as error:
                                with error:
                                    expected = 401 if compiled and module == feature else 404
                                    assert error.code == expected, (resource, error.code, expected)
                    if feature in {"admin", "admin-api"}:
                        ui = compiled and feature == "admin"
                        base = f"http://127.0.0.1:{port}"
                        for path, enabled in [("/admin/roles", ui), ("/vendor/admin/admin.js", ui),
                                              ("/vendor/admin/app.css", ui), ("/api/admin/v1/session", compiled)]:
                            try:
                                result = urllib.request.urlopen(base + path, timeout=5)
                            except urllib.error.HTTPError as error:
                                result = error
                            with result:
                                assert result.status == (200 if enabled else 404), (path, result.status)
                                if enabled and path.endswith("/session"):
                                    assert json.load(result)["data"]["csrf_token"]
                                elif enabled and path == "/admin/roles":
                                    page = result.read().decode()
                                    assert "no-store" in result.headers["Cache-Control"]
                                elif enabled:
                                    content = result.read()
                                    version = hashlib.sha256(content).hexdigest()[:16]
                                    assert content and f"{path}?id={version}" in page
                                    assert result.headers["ETag"] == f'"{version}"'
                                    with urllib.request.urlopen(f"{base}{path}?id={version}", timeout=5) as fresh:
                                        assert "immutable" in fresh.headers["Cache-Control"]
                                        assert fresh.read() == content
                                    with urllib.request.urlopen(f"{base}{path}?id=old", timeout=5) as stale:
                                        assert stale.headers["Cache-Control"] == "no-cache"
                                        assert stale.read() == content
                    if feature == "inertia":
                        page = urllib.request.Request(
                            f"http://127.0.0.1:{port}/",
                            headers={
                                "X-Inertia": "true",
                                "X-Inertia-Version": hashlib.md5(vite).hexdigest(),
                            },
                        )
                        with urllib.request.urlopen(page, timeout=5) as response:
                            assert response.status == 200
                            if compiled:
                                assert response.headers["X-Inertia"] == "true"
                                assert json.load(response)["component"] == "Welcome"
                            else:
                                assert response.headers.get("X-Inertia") is None
                                assert "text/html" in response.headers["Content-Type"]
                finally:
                    server.terminate()
                    server.wait(timeout=15)

        build()
        old = work / binary.name
        shutil.copy2(binary, old)
        artisan(old, "migrate", "--force")
        with sqlite3.connect(database) as db:
            migrations = db.execute("SELECT * FROM migrations ORDER BY id").fetchall()
            assert migrations
        assert f"{feature}: 未启用" in artisan(old, "install:list")
        install = ["install:admin", "--api-only"] if feature == "admin-api" else [f"install:{feature}"]
        artisan(old, *install, "--dry-run")
        assert manifest.read_bytes() == baseline
        artisan(old, *install)
        installed = manifest.read_bytes()
        if feature in MODULES:
            artisan(old, "module:install", feature)
            assert installed == manifest.read_bytes()
        assert installed != baseline
        artisan(old, f"install:{feature}")
        assert installed == manifest.read_bytes()
        if feature == "admin":
            assert "完整后台已启用" in artisan(old, "install:admin", "--api-only", expected=1)
            assert installed == manifest.read_bytes()
        if feature == "admin" or feature in MODULES:
            # 管理 API 仍由界面或业务模块启用。预览和实际停用都应给出依赖路径。
            for arguments in [
                ("uninstall:admin", "--api-only", "--dry-run"),
                ("uninstall:admin-api", "--offline"),
            ]:
                denial = artisan(old, *arguments, expected=1)
                assert f"default → {feature} → admin-api" in denial, denial
                assert manifest.read_bytes() == installed
        assert f"{feature}: 已启用，待重编译" in artisan(old, "install:list")

        build()
        # 安装器只改清单。检查未触碰原账本后，再按新二进制的实际功能显式迁移。
        with sqlite3.connect(database) as db:
            assert migrations == db.execute("SELECT * FROM migrations ORDER BY id").fetchall()
        admin_host = feature in {"admin", "admin-api"} or feature in MODULES
        if admin_host:
            artisan(binary, "migrate", "--force")
            with sqlite3.connect(database) as db:
                installed_migrations = db.execute("SELECT * FROM migrations ORDER BY id").fetchall()
                assert installed_migrations[:len(migrations)] == migrations
                assert len(installed_migrations) > len(migrations)
                migrations = installed_migrations
                tables = {r[0] for r in db.execute("SELECT name FROM sqlite_master WHERE type='table'")}
                assert "admin_roles" in tables
                for module, resource in MODULES.items():
                    assert (resource.replace("-","_") in tables) == (feature == module)
                db.execute("INSERT INTO users(name,email,password) VALUES ('Fixture','admin@example.test',"
                           "'$2y$04$NiFeH4RpBAK.Tren4LgyiuuCBTXFHvWablgIKzxOLkEgC11QG0rO2')")
            artisan(binary, "admin:user", "1")
            with sqlite3.connect(database) as db:
                assigned = db.execute("SELECT * FROM admin_role_users ORDER BY role_id").fetchall()
                assert assigned
                if feature == "cms":
                    db.execute("INSERT INTO cms_sections(owner_id,title) VALUES (1,'retained-section')")
        http(compiled=True)
        assert f"{feature}: 已启用，当前二进制已编译" in artisan(binary, "install:list")
        package_name = None
        for dependency in declarations["features"][feature]:
            if dependency.startswith("dep:openrust-"):
                name = dependency.removeprefix("dep:")
                package_manifest = tomllib.loads((root / declarations["dependencies"][name]["path"] / "Cargo.toml").read_text())
                discovery = package_manifest["package"].get("metadata", {}).get("openrust", {}).get("discovery")
                if discovery is not None:
                    package_name = package_manifest["package"]["name"]
        if package_name:
            assert package_name in artisan(binary, "package:discover").split()
        if feature == "ai-gateway":
            conflict = artisan(binary, "uninstall:ai", "--dry-run", expected=1)
            assert "default → ai-gateway → ai" in conflict
            assert manifest.read_bytes() == installed
            artisan(binary, "install:ai")
            installed = manifest.read_bytes()
            assert "ai" in tomllib.loads(installed.decode())["features"]["default"]

        dependency_flags = ["--offline"]
        if package_name in {"openrust-sms", "openrust-ai-gateway"}:
            business = root / "lib.rs"
            original = business.read_bytes()
            business.write_bytes(original + f"\nuse {package_name.replace('-', '_')} as _;\n".encode())
            try:
                conflict = artisan(binary, f"uninstall:{feature}", *dependency_flags, expected=1)
                assert "隔离编译失败" in conflict
                assert package_name.replace("-", "_") in conflict
                assert manifest.read_bytes() == installed
            finally:
                business.write_bytes(original)
        if feature == "sms":
            artisan(binary, "extension-test:enqueue")
            def queued():
                with sqlite3.connect(database) as db:
                    return db.execute("SELECT id, payload, reserved_at FROM jobs").fetchall()

            [(job_id, payload, reservation)] = queued()
            assert reservation is None
            with log.open("a") as handle:
                handle.write(f"Worker fixture job ID {job_id}, awaiting reservation\n")
            pending = artisan(binary, "uninstall:sms", "--offline", expected=1)
            assert "队列连接 database" in pending
            assert manifest.read_bytes() == installed
            assert queued() == [(job_id, payload, None)]
            with log.open("a") as handle, subprocess.Popen(
                [binary, "artisan", "queue:work", "database", "--queue=extension-acceptance", "--once"],
                cwd=root, env=environment, stdout=handle, stderr=handle,
            ) as worker:
                try:
                    deadline = time.monotonic() + 15
                    while not (work / "ready").exists():
                        assert worker.poll() is None and time.monotonic() < deadline
                        time.sleep(.05)
                    [(reserved_id, reserved_payload, reserved_at)] = queued()
                    assert (reserved_id, reserved_payload) == (job_id, payload)
                    assert reserved_at is not None
                    with log.open("a") as state:
                        state.write(f"Worker fixture job ID {job_id} reserved at {reserved_at}\n")
                    active = artisan(binary, "uninstall:sms", "--offline", expected=1)
                    assert "队列连接 database" in active
                    assert manifest.read_bytes() == installed
                    assert queued() == [(job_id, payload, reserved_at)]
                    (work / "release").touch()
                    assert worker.wait(timeout=20) == 0
                    assert (work / "finished").read_bytes() == b"completed\n"
                finally:
                    if worker.poll() is None:
                        worker.terminate()
                        worker.wait(timeout=15)
        if admin_host:
            command = ("uninstall:admin", "--api-only") if feature == "admin-api" else (f"uninstall:{feature}",)
            artisan(binary, *command, "--dry-run")
            assert installed == manifest.read_bytes()
            artisan(binary, *command, *dependency_flags)
        else:
            artisan(binary, f"uninstall:{feature}", *dependency_flags)
        disabled = manifest.read_bytes()
        if feature in MODULES:
            artisan(binary, "module:disable", feature, *dependency_flags)
            assert disabled == manifest.read_bytes()
        assert f"{feature}: 未在默认特性启用，当前二进制仍包含" in artisan(binary, "install:list")
        artisan(binary, f"uninstall:{feature}", *dependency_flags)
        assert disabled == manifest.read_bytes()

        build()
        http(compiled=False)
        if admin_host:
            with sqlite3.connect(database) as db:
                if feature == "cms":
                    assert db.execute("SELECT title FROM cms_sections").fetchall() == [('retained-section',)]
                assert assigned == db.execute("SELECT * FROM admin_role_users ORDER BY role_id").fetchall()
                assert migrations == db.execute("SELECT * FROM migrations ORDER BY id").fetchall()
        assert f"{feature}: 未启用" in artisan(binary, "install:list")
        if package_name:
            assert package_name not in artisan(binary, "package:discover").split()
        if feature == "ai-gateway":
            assert "ai: 已启用，当前二进制已编译" in artisan(binary, "install:list")
            assert "openrust-ai" in artisan(binary, "package:discover").split()
        if feature in MODULES:
            artisan(binary, "module:enable", feature)
        else:
            artisan(binary, f"install:{feature}")
        build()
        if admin_host:
            artisan(binary, "migrate", "--force")
            with sqlite3.connect(database) as db:
                if feature == "cms":
                    assert db.execute("SELECT title FROM cms_sections").fetchall() == [('retained-section',)]
                assert assigned == db.execute("SELECT * FROM admin_role_users ORDER BY role_id").fetchall()
        http(compiled=True)
        assert f"{feature}: 已启用，当前二进制已编译" in artisan(binary, "install:list")
        if package_name:
            assert package_name in artisan(binary, "package:discover").split()
        if feature == "sms":
            artisan(binary, "queue:work", "database", "--queue=extension-acceptance", "--once")
            assert (work / "finished").read_bytes() == b"completed\n"
        assert all((root / name).read_bytes() == content for name, content in protected.items())
        if original_bootstrap:
            remaining = iter((root / "bootstrap/app.rs").read_bytes().splitlines())
            assert all(line in remaining for line in original_bootstrap)
        with sqlite3.connect(database) as db:
            assert db.execute("SELECT data FROM acceptance").fetchall() == [("keep",)]
            assert migrations == db.execute("SELECT * FROM migrations ORDER BY id").fetchall()
            if feature == "sms":
                assert db.execute("SELECT COUNT(*) FROM jobs").fetchone() == (0,)
        print(f"PASS {feature}: 追加安装、重编译、停用、重装及 HTTP，已有配置和数据保留", flush=True)


if __name__ == "__main__":
    main()
