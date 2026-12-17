"""验收真正的 install:full、单机访问和两个应用副本。服务由外部夹具提供。"""
import argparse
import base64
import hmac
import html
import http.cookiejar
import json
import os
from pathlib import Path
import re
import shutil
import signal
import socket
import subprocess
import tempfile
import time
import tomllib
import urllib.error
import urllib.parse
import urllib.request
import uuid
from contextlib import ExitStack, contextmanager

from build_guard import launch


def run_artisan(command, root, env, timeout):
    # 冷构建可能超过普通 Artisan 命令的验收时限。
    with tempfile.TemporaryFile(mode="w+b") as transcript:
        with launch(command, env, root, stdin=subprocess.DEVNULL,
                    stdout=transcript, stderr=subprocess.STDOUT) as (child, stop_tree):
            try:
                code = child.wait(timeout=timeout)
            except subprocess.TimeoutExpired:
                stop_tree(signal.SIGTERM)
                code = None
        transcript.seek(0)
        return code, transcript.read().decode("utf-8", errors="replace")


def port():
    with socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        return listener.getsockname()[1]


@contextmanager
def replica(root, executable, env, bind, label):
    origin = f"http://localhost:{bind}"
    with (root.parent / f"init-full-{label}.log").open("wb") as log:
        process = subprocess.Popen([executable], cwd=root, env=env | {"APP_PORT": str(bind)}, stdout=log, stderr=log)
        try:
            for _ in range(200):
                try:
                    with urllib.request.urlopen(origin + "/up", timeout=2) as response:
                        assert response.status == 200
                    break
                except OSError:
                    assert process.poll() is None, f"{label} 提前退出"
                    time.sleep(0.05)
            else:
                raise AssertionError(f"{label} HTTP 未就绪")
            yield origin
        finally:
            if process.poll() is None:
                process.terminate()
                try:
                    # Windows terminate() 使用 TerminateProcess，退出码为 1。
                    code = process.wait(timeout=15)
                    assert code == 0 or (os.name == "nt" and code == 1), (label, code)
                except subprocess.TimeoutExpired:
                    process.kill()
                    process.wait()
                    raise


def request(client, origin, path, status, *, data=None, csrf=None, method=None, content_type="application/json"):
    headers = {"Accept": "application/json" if data is not None or method else "text/html"}
    if csrf:
        headers["X-CSRF-TOKEN"] = csrf
    if data is not None:
        headers["Content-Type"] = content_type
    payload = data if data is None or isinstance(data, bytes) else json.dumps(data).encode()
    command = urllib.request.Request(origin + path, data=payload, headers=headers, method=method)
    try:
        response = client.open(command, timeout=8)
    except urllib.error.HTTPError as error:
        response = error
    with response:
        body = response.read().decode()
        assert response.status == status, (path, response.status, status)
        return response.url, body


def verify_avatar(client, first, second, password, root, cli):
    _, profile = request(client, first, "/user/profile", 200)
    token = csrf(profile)
    photo = "/user/profile-photo"
    boundary = uuid.uuid4().hex
    png = base64.b64decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=")
    for image, status in [(b"invalid", 422), (png, 423), (png, 200)]:
        if status == 200:
            request(client, first, "/user/confirm-password", 201, data={"password": password}, csrf=token)
        payload = (f'--{boundary}\r\nContent-Disposition: form-data; name="photo"; filename="avatar.png"\r\n'
                   'Content-Type: image/png\r\n\r\n').encode() + image + f"\r\n--{boundary}--\r\n".encode()
        _, body = request(client, first, photo, status, data=payload, csrf=token,
                          content_type=f"multipart/form-data; boundary={boundary}")
    avatar = urllib.parse.urlsplit(json.loads(body)["data"]["avatar_url"]).path
    assert avatar.startswith("/storage/profile-photos/")
    assert second + avatar in html.unescape(request(client, second, "/user/profile", 200)[1])
    with client.open(second + avatar, timeout=8) as response:
        assert response.read() == png
    _, body = request(client, second, photo, 202, method="DELETE", data={}, csrf=token)
    cleanup = json.loads(body)["meta"]["cleanup"]
    assert cleanup["status"] == "pending" and cleanup["receipt"]
    assert avatar not in html.unescape(request(client, first, "/user/profile", 200)[1])
    stored = root / "storage/app/public" / avatar.removeprefix("/storage/")
    assert stored.read_bytes() == png
    cli("queue:work", "database", "--queue=user-resources", "--once")
    assert not stored.exists(), "头像清理任务未删除原文件"
    request(client, second, avatar, 404)


def totp(secret, step):
    key = base64.b32decode(secret + "=" * (-len(secret) % 8))
    digest = hmac.digest(key, step.to_bytes(8, "big"), "sha1")
    offset = digest[-1] & 15
    number = int.from_bytes(digest[offset:offset + 4], "big") & 0x7fffffff
    return f"{number % 1000000:06d}"


def verify_two_factor(client, first, second, account):
    password = account["password"]
    _, profile = request(client, first, "/user/profile", 200)
    token = csrf(profile)
    two_factor = "/user/two-factor-authentication"
    codes = "/user/two-factor-recovery-codes"
    request(client, first, "/user/confirm-password", 201, data={"password": password}, csrf=token)
    request(client, first, two_factor, 200, data={}, csrf=token)
    request(client, second, codes, 423, method="GET")
    request(client, second, "/user/confirm-password", 201, data={"password": password}, csrf=token)
    _, body = request(client, second, codes, 200, method="GET")
    recovery = json.loads(body)["data"]["recovery_codes"]
    assert len(recovery) == len(set(recovery)) == 8
    _, body = request(client, second, "/user/two-factor-secret-key", 200, method="GET")
    secret = json.loads(body)["data"]["secretKey"]
    step = int(time.time()) // 30
    request(client, first, "/user/confirmed-two-factor-authentication", 200,
            data={"code": totp(secret, step)}, csrf=token)

    guest = urllib.request.build_opener(urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))
    _, login = request(guest, first, "/login", 200)
    _, body = request(guest, first, "/login", 200, csrf=csrf(login),
                      data={"email": account["email"], "password": password})
    assert json.loads(body)["data"]["two_factor"] is True
    challenge = "/two-factor-challenge"
    _, form = request(guest, second, challenge, 200)
    request(guest, second, challenge, 422, data={"code": "invalid"}, csrf=csrf(form))
    request(guest, first, "/user/profile", 401, method="GET")
    # 绑定时的口令已使用，等待下一个时间窗口。
    time.sleep(max(0, (step + 1) * 30 + 1 - time.time()))
    request(guest, second, challenge, 200, data={"code": totp(secret, int(time.time()) // 30)}, csrf=csrf(form))
    assert request(guest, first, "/user/profile", 200)[0] == first + "/user/profile"
    request(client, second, "/user/confirm-password", 201, data={"password": password}, csrf=token)
    request(client, second, two_factor, 200, method="DELETE", data={}, csrf=token)
    request(client, first, "/user/confirm-password", 201, data={"password": password}, csrf=token)
    _, body = request(client, first, codes, 200, method="GET")
    assert json.loads(body)["data"] == []


def csrf(body):
    matched = re.search(r'name="_token"\s+value="([^"]+)"', body)
    assert matched, "页面缺少 CSRF 字段"
    return html.unescape(matched.group(1))


def wait_for_artifact(path, process):
    for _ in range(200):
        if path.is_file():
            return
        assert process.poll() is None, f"进程在生成 {path.name} 前退出"
        time.sleep(0.025)
    raise AssertionError(f"等待 {path.name} 超时")


def verify_coordination(root, executable, env, cli):
    artifacts = Path(env["INIT_TEST_ARTIFACTS"])
    with (artifacts / "coordination.log").open("w") as log:
        # Windows 不允许 Cargo 在持锁进程运行期间替换同一个可执行文件。
        lock_binary = executable
        if os.name == "nt":
            lock_binary = artifacts / "migration-lock.exe"
            shutil.copyfile(executable, lock_binary)
        lock = subprocess.Popen([lock_binary, "artisan", "init-full-test:migration-lock"], cwd=root, env=env, stdout=log, stderr=log)
        try:
            wait_for_artifact(artifacts / "migration-ready", lock)
            assert "already running" in cli("migrate", "--isolated=12", "--no-interaction", status=12)
            interrupted = cli("install:full", status=None)
            assert "already running" in interrupted and "完整初始化通过" not in interrupted
        finally:
            (artifacts / "migration-release").touch()
            assert lock.wait(timeout=18) == 0
        cli("migrate", "--isolated=12", "--no-interaction")

        cli("init-full-test:enqueue")
        environment = (root / ".env").read_text()
        environment, replacements = re.subn(r"^APP_NAME=.*$", "APP_NAME=WorkerAcceptance", environment, flags=re.M)
        assert replacements == 1
        (root / ".env.worker-acceptance").write_text(environment)
        worker = [executable, "artisan", "queue:work", "redis", "--queue=init-full-recovery", "--once", "--tries=2", "--env=worker-acceptance"]
        first = subprocess.Popen(worker, cwd=root, env=env | {"INIT_TEST_PAUSE_WORKER": "1"}, stdout=log, stderr=log)
        try:
            wait_for_artifact(artifacts / "worker-ready", first)
        finally:
            if first.poll() is None:
                first.kill()
            first.wait(timeout=10)
        assert not (artifacts / "worker-finished").exists()
        time.sleep(3)
        cli(*worker[2:])
        assert (artifacts / "worker-finished").is_file()

        second = int(time.time()) % 60
        if second > 54:
            time.sleep(61 - second)
        cli("schedule:run")
        cli("schedule:run")
        assert (artifacts / "scheduler").read_text() == "tick\n"


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--preflight-only", action="store_true", help="仅验证预检与失败时的源码隔离")
    parser.add_argument("--install-timeout", type=int, default=3600,
                        help="完整安装及重编译的最长秒数")
    options = parser.parse_args()
    if options.install_timeout <= 0:
        parser.error("--install-timeout 必须大于零")
    root = Path(__file__).resolve().parents[1]
    assert root.parent.parent.parent.name == "target", "请从项目 target/tmp 的隔离源码运行"
    target = Path(os.environ["CARGO_TARGET_DIR"])
    executable = target / "debug" / ("main.exe" if os.name == "nt" else "main")
    env_file = root / ".env"
    event_log = root.parent / "init-full-commands.log"
    assert not env_file.exists(), "验收需要干净的应用源码"
    console = root / "bootstrap/app.rs"
    original_console = console.read_text(encoding="utf-8")
    fixture_include = 'include!("../tests/support/init_full_console.rs");'
    assert fixture_include not in original_console, "上次验收已修改启动入口，请从干净源码快照重跑"
    web_port = port()
    signature = "initfull" + uuid.uuid4().hex[:10]
    database_url = os.environ["TEST_MYSQL_URL"]
    assert os.environ.get("REQUIRE_MYSQL") == "1"
    env = dict(os.environ, APP_BASE_PATH=str(root), APP_ENV="local", APP_DEBUG="false",
               APP_HOST="127.0.0.1", APP_URL=f"http://localhost:{web_port}", DB_URL=database_url,
               DB_PREFIX="if_", REDIS_HOST=os.environ["TEST_REDIS_HOST"],
               REDIS_PORT=os.environ["TEST_REDIS_PORT"], REDIS_PREFIX=signature + ":",
               CACHE_PREFIX=signature + ":cache:", USER_EMAIL_VERIFICATION="false", MAIL_MAILER="log",
               SMS_DRIVER="log", APP_DISABLED_RUNNERS="queue,schedule,reverb,grpc", REVERB_ENABLED="false",
               BCRYPT_ROUNDS="4")
    for key in ["APP_KEY", "APP_CONFIG_CACHE", "APP_PACKAGES_CACHE", "APP_ROUTES_CACHE", "APP_EVENTS_CACHE", "DATABASE_URL", "DB_CONNECTION", "CACHE_STORE", "SESSION_DRIVER", "QUEUE_CONNECTION", "REDIS_URL"]:
        env.pop(key, None)

    env.pop("TRANSLATE_DRIVER", None)
    env.pop("APP_NAME", None)

    artifacts = root.parent / ("coordination-" + signature)
    artifacts.mkdir()
    env.update(INIT_TEST_ARTIFACTS=str(artifacts), REDIS_QUEUE_RETRY_AFTER="2")
    anchor = "    Application::configure()"
    assert original_console.count(anchor) == 1
    if not options.preflight_only:
        console.write_text(original_console.replace(
            anchor, anchor + "\n        .with_routing(|routing, _| { routing.commands(init_full_acceptance_commands); })", 1
        ) + '\nuse openrust::{console::ConsoleError, support::facades::Artisan};\n'
            + fixture_include + '\n', encoding="utf-8")

    # 安装器及其子进程遇到任何 Docker/Compose 调用都失败，夹具自身从进程外准备服务。
    if os.name != "nt":
        traps = root.parent / "no-compose"
        traps.mkdir(exist_ok=True)
        marker = traps / "invoked"
        for name in ["docker", "docker-compose"]:
            flag = traps / name
            flag.write_text('#!/bin/sh\nprintf invoked > "$INIT_COMPOSE_MARKER"\nexit 89\n')
            flag.chmod(0o755)
        env["INIT_COMPOSE_MARKER"] = str(marker)
        env["PATH"] = str(traps) + os.pathsep + env["PATH"]

    def cli(*args, status=0, changes=None, source_entry=False):
        if source_entry and os.name != "nt":
            prefix = [str(root / "artisan")]
        else:
            prefix = [str(executable), "artisan"]
        command = [*prefix, *args]
        timeout = options.install_timeout if args[0] == "install:full" else 900
        code, output = run_artisan(command, root, env | (changes or {}), timeout)
        combined = output.replace(database_url, "<数据库凭据>")
        with event_log.open("a") as log:
            result = f"超时（{timeout} 秒）" if code is None else f"退出码 {code}"
            log.write(f"{args[0]} {result}\n{combined}\n")
        assert database_url not in output, "输出泄露 DB_URL"
        assert code is not None, f"{args[0]} 超时，命令输出见 {event_log}"
        assert (code == status if status is not None else code != 0), combined
        return combined

    manifest = root / "Cargo.toml"
    before = manifest.read_bytes()
    protected = [root / "bootstrap/app.rs", *sorted((root / "routes").glob("*.rs"))]
    originals = {path: path.read_bytes() for path in protected}
    assert "install:full" in cli("list")
    assert "--dry-run" in cli("install:full", "--help")
    plan = cli("install:full", "--dry-run")
    assert "user-web" in plan and "webhook-server" in plan and "database=mysql" in plan
    assert "localization-database" in plan and "translate" in plan and "inertia" in plan
    assert "dry run" in plan.lower() and not env_file.exists() and before == manifest.read_bytes()
    assert all(path.read_bytes() == content for path, content in originals.items())

    def reject(changes, expected):
        result = cli("install:full", status=1, changes=changes)
        assert expected in result, result
        assert not env_file.exists() and before == manifest.read_bytes()
        assert all(path.read_bytes() == content for path, content in originals.items())

    reject({"DB_CONNECTION": "pgsql"}, "DB_CONNECTION 应为 mysql")
    reject({"APP_ENV": "production"}, "production migrations require confirmation")
    reject({"DB_URL": "", "DB_DATABASE": "", "DB_USERNAME": ""}, "请提供现有 MySQL 库")
    with socket.socket() as unavailable:
        unavailable.bind(("127.0.0.1", 0))
        refused = str(unavailable.getsockname()[1])
        url = urllib.parse.urlsplit(database_url)
        reject({"DB_URL": f"{url.scheme}://fixture@127.0.0.1:{refused}/fixture"},
               "数据库连接预检失败")
        reject({"REDIS_HOST": "127.0.0.1", "REDIS_PORT": refused},
               "Redis 连接预检失败")
    if options.preflight_only:
        assert console.read_text() == original_console
        print("PASS: install:full 预检及失败隔离")
        return

    assert "完整初始化通过" in cli("install:full", source_entry=True)
    for directory in ("app", "bootstrap", "config", "routes", "database"):
        for path in (root / directory).rglob("*.rs"):
            for line in path.read_text().splitlines():
                code = "".join(line.split())
                assert not ("feature=" in code and ("#[cfg" in code or "cfg!(" in code)), path
    if os.name == "nt":
        executable = root / "target" / "artisan-rebuild" / "debug" / "main.exe"
        assert executable.is_file(), executable
    completed = env_file.read_bytes()
    assert database_url.encode() not in completed
    for config in [b"DB_CONNECTION=mysql", b"CACHE_STORE=redis", b"SESSION_DRIVER=redis", b"QUEUE_CONNECTION=redis"]:
        assert config in completed, config
    assert re.search(rb"^APP_KEY=.+$", completed, re.M)
    installed = manifest.read_bytes()
    manifest_data = tomllib.loads(before.decode())
    preset_features = {
        "sms", "search",
        "redis",
        "s3",
        "sqs",
        "sesv2",
        "ses",
        "dynamodb",
        "image", "avif", "bedrock", "ai", "ai-gateway", "chat", "content-moderation", "evm-wallet-vanity",
        "minijinja", "opentelemetry", "tinker", "web3",
        "activitylog", "cashier", "fortify", "grpc", "horizon", "inertia", "localization-database",
        "new-relic", "oidc", "pail", "passport", "pay", "pennant", "pulse",
        "reverb", "sanctum", "scout", "settings", "socialite", "telescope",
        "translate", "webhook-client", "webhook-server",
    }
    # 每个官方可选包必须被完整预设实际启用，新增依赖不能静默遗漏。
    optional = {name for name, dep in manifest_data["dependencies"].items()
                if isinstance(dep, dict) and dep.get("optional") and name.startswith("openrust-")}
    enabled_deps = {item[4:] for feature in preset_features for item in manifest_data["features"][feature]
                    if item.startswith("dep:")}
    assert optional <= enabled_deps, optional - enabled_deps
    original_features = set(manifest_data["features"].get("default", []))
    enabled_features = set(tomllib.loads(installed.decode())["features"]["default"])
    assert enabled_features == original_features | preset_features, (
        enabled_features ^ (original_features | preset_features)
    )
    assert "translate" in enabled_features and b"TRANSLATE_DRIVER=" not in completed
    cli("init-full-test:translate")
    migration_files = sorted((root / "database/migrations").glob("*.rs"))

    opener = urllib.request.build_opener(urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))
    with ExitStack() as stack:
        first = stack.enter_context(replica(root, executable, env, web_port, "single"))
        request(opener, first, "/", 200)
        _, form = request(opener, first, "/register", 200)
        account = {"name": "Init Acceptance", "email": "init@example.test", "password": "init-password-123"}
        request(opener, first, "/register", 201, data=account | {"password_confirmation": account["password"]}, csrf=csrf(form))
        url, profile = request(opener, first, "/user/profile", 200)
        assert url.endswith("/user/profile"), url

        second = stack.enter_context(replica(root, executable, env, port(), "replica"))
        url, _ = request(opener, second, "/user/profile", 200)
        assert url == second + "/user/profile", url
        url, devices = request(opener, second, "/user/sessions", 200)
        assert url == second + "/user/sessions" and 'class="device-meta"' in devices
        request(opener, second, "/logout", 204, data={}, csrf=csrf(profile))
        url, login = request(opener, first, "/login", 200)
        assert url.endswith("/login"), url
        request(opener, first, "/login", 200, data={"email": account["email"], "password": account["password"]}, csrf=csrf(login))
        url, _ = request(opener, second, "/user/profile", 200)
        assert url == second + "/user/profile", url

        # 与应用相同配置的独立进程跨进程派发并消费指定的 Redis 队列。
        token = "01" + uuid.uuid4().hex[:24].upper()
        cli("install:verify", "enqueue", token, changes={"APP_PORT": str(web_port)})
        cli("queue:work", "redis", f"--queue=openrust:init:{token}", "--once", changes={"APP_PORT": second.rsplit(":", 1)[1]})
        cli("install:verify", "check", token)
        verify_avatar(opener, first, second, account["password"], root, cli)
        _, profile = request(opener, first, "/user/profile", 200)
        request(opener, first, "/user/two-factor-authentication", 404, data={}, csrf=csrf(profile))

    enabled = env | {"USER_TWO_FACTOR": "true"}
    with replica(root, executable, enabled, port(), "factor-first") as first, \
            replica(root, executable, enabled, port(), "factor-second") as second:
        verify_two_factor(opener, first, second, account)

    # 不存在的 Cargo 模拟构建工具失败。已安装的文件与用户定制仍可复用。
    extra = "\n// Preserve existing application customization.\n"
    web_routes = root / "routes/web.rs"
    customized = web_routes.read_text() + extra
    web_routes.write_text(customized)
    interrupted = cli("install:full", status=None, changes={"CARGO": str(artifacts / "missing-cargo")})
    assert "Could not rebuild and run pending migrations" in interrupted, interrupted
    assert "完整初始化通过" not in interrupted
    assert env_file.read_bytes() == completed and web_routes.read_text() == customized

    verify_coordination(root, executable, env, cli)
    assert "完整初始化通过" in cli("install:full")
    assert web_routes.read_text() == customized
    assert env_file.read_bytes() == completed and manifest.read_bytes() == installed
    assert sorted((root / "database/migrations").glob("*.rs")) == migration_files
    if os.name != "nt":
        assert not marker.exists()
    # 确认安装器生成的模块、路由和配置可在关闭所有默认功能时独立编译。
    subprocess.run([env.get("CARGO", "cargo"), "check", "--locked", "-p", "openrust",
                    "--no-default-features"], cwd=root, env=env, check=True, timeout=900)
    print("PASS: 干净应用一键安装、单机注册登录、两个副本共享 Redis 会话、Worker 强杀恢复、迁移互斥、调度去重和幂等重跑")


if __name__ == "__main__":
    main()
