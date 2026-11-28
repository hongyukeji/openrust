"""用正式应用入口验收 Webhook 独立选择、重复初始化和包发布。"""

import argparse
import base64
from contextlib import contextmanager
import hmac
import http.client
import json
import os
from pathlib import Path
import runpy
import re
import secrets
import shutil
import signal
import socket
import sqlite3
import subprocess
import tempfile
import time
import tomllib


ROOT = Path(__file__).resolve().parents[1]
parser = argparse.ArgumentParser()
parser.add_argument("--source", type=Path, required=True)
parser.add_argument("--initial", type=Path, required=True)
parser.add_argument("--profile", choices=("client", "server", "both"))
parser.add_argument("--publish-migrations", action="store_true")
parser.add_argument("--roundtrip", action="store_true")
args = parser.parse_args()
source = args.source.resolve()
assert source.is_relative_to(ROOT / "target/tmp")
assert not (source / ".env").exists()
target = Path(os.environ["CARGO_TARGET_DIR"]).resolve()
if os.name == "nt":
    # Windows 上 init 将应用重编译到独立目录，避免覆盖运行中的 exe。
    target = source / "target/artisan-rebuild"
initial = args.initial.resolve()
binary = target / "debug" / ("main.exe" if os.name == "nt" else "main")
assert initial != binary
helpers = runpy.run_path(str(ROOT / "tests/sms_worker.py"))
driver, url = helpers["database_settings"]()
assert args.profile or driver == "sqlite"
assert not args.publish_migrations or args.profile == "both"
assert not args.roundtrip or (args.profile == "both" and not args.publish_migrations)


def command(binary, *options, expected=0, environment=None, timeout=240):
    result = subprocess.run([str(binary), "artisan", *options], cwd=source,
                            env=env if environment is None else environment,
                            capture_output=True, text=True, timeout=timeout)
    assert (result.returncode == 0) == (expected == 0), (options, result.stdout, result.stderr)
    return result.stdout


def available_port():
    with socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        return listener.getsockname()[1]


@contextmanager
def live_application(binary, port, log_path, environment, *, signal_on_exit=True):
    with log_path.open("w+") as log:
        flags = subprocess.CREATE_NEW_PROCESS_GROUP if os.name == "nt" else 0
        application = subprocess.Popen([str(binary)], cwd=source, env=environment,
                                       stdout=log, stderr=log, creationflags=flags)
        try:
            deadline = time.monotonic() + 20
            while application.poll() is None and time.monotonic() < deadline:
                probe = http.client.HTTPConnection("127.0.0.1", port, timeout=3)
                try:
                    probe.request("GET", "/up")
                    response = probe.getresponse()
                    response.read()
                    assert response.status == 200
                    break
                except ConnectionRefusedError:
                    time.sleep(.05)
                finally:
                    probe.close()
            else:
                log.seek(0)
                raise AssertionError(log.read())
            shutdown_signal = signal.CTRL_BREAK_EVENT if os.name == "nt" else signal.SIGTERM
            yield application, shutdown_signal
            if signal_on_exit:
                application.send_signal(shutdown_signal)
            status = application.wait(timeout=15)
            if status != 0:
                log.seek(0)
                raise AssertionError((status, log.read()))
        finally:
            if application.poll() is None:
                application.kill()
                application.wait(timeout=5)


def live_http(binary, port, log_path):
    with live_application(binary, port, log_path, env):
        pass


def database_rows(database, query):
    if driver != "sqlite":
        result = helpers["database_rows"](helpers["database_container"](), query).strip()
        return result.splitlines()
    with sqlite3.connect(database) as connection:
        return [str(value) for value, in connection.execute(query)]


def package_tables(database):
    if driver == "sqlite":
        return set(database_rows(database, "SELECT name FROM sqlite_master WHERE type='table' AND name LIKE 'webhook_%'"))
    schema = "DATABASE()" if driver == "mysql" else "current_schema()"
    return set(database_rows(database, "SELECT table_name FROM information_schema.tables "
                                       f"WHERE table_schema={schema} AND table_name LIKE 'webhook_%'"))


def replace_fixture_source(relative_path, old, new):
    path = source / relative_path
    original = path.read_text()
    assert original.count(old) == 1, relative_path
    path.write_text(original.replace(old, new))


def install_roundtrip_fixture():
    provider = source / "app/providers/installed_webhooks.rs"
    shutil.copyfile(ROOT / "tests/support/webhooks/installed_roundtrip.rs", provider)
    with (source / "app/providers/mod.rs").open("a") as modules:
        modules.write("\npub(crate) mod installed_webhooks;\n")
    replace_fixture_source(
        "bootstrap/providers.rs", "vec![Box::new(AppServiceProvider)]",
        "vec![Box::new(AppServiceProvider), Box::new(crate::app::providers::installed_webhooks::InstalledWebhookProvider)]",
    )
    replace_fixture_source(
        "bootstrap/app.rs", ".with_middleware(|#[allow(unused_variables)] middleware| {\n            //",
        ".with_middleware(|middleware| {\n"
        "            middleware.append(std::sync::Arc::new(crate::app::providers::installed_webhooks::AwaitShutdownRelease));",
    )
    replace_fixture_source("routes/api.rs", '    Route::get("/", ApiController::index)',
                           '    Route::get("/", ApiController::index)?;\n    crate::app::providers::installed_webhooks::routes()')
    command_entry = source / "app/console/commands/installed_webhooks.rs"
    command_entry.write_text(
        "use openrust::console::{Application as Artisan, ConsoleError};\n\n"
        "pub(crate) const COMMAND: fn(&mut Artisan) -> Result<(), ConsoleError> =\n"
        "    crate::app::providers::installed_webhooks::commands;\n"
    )
    with (source / "config/webhook_client.rs").open("a") as config:
        config.write("""
pub(crate) fn installed_fixture(env: &Environment) -> Result<Value, ConfigError> {
    let mut value = load(env)?;
    let template = value["configs"][0].clone();
    value["configs"] = Value::Array(["spatie", "standard"].into_iter().map(|protocol| {
        let mut profile = template.clone();
        profile["name"] = protocol.into();
        profile["signing_secret"]["env"] = if protocol == "spatie" {
            "FIXTURE_INSTALLED_SPATIE_SECRET"
        } else {
            "FIXTURE_INSTALLED_STANDARD_SECRET"
        }.into();
        profile["signature_validator"] = if protocol == "spatie" { "default" } else { "standard" }.into();
        profile["scope"] = "installed-webhooks".into();
        profile["process_webhook_job"] = "installed-handler".into();
        profile["atomic_database_queue"] = true.into();
        profile
    }).collect());
    Ok(value)
}
""")
    replace_fixture_source(
        "config/mod.rs", "mod view;",
        "mod view;\nmod webhook_client;\nmod webhook_server;",
    )
    replace_fixture_source("config/mod.rs", '        ("app".to_owned(), app.config),',
                           '        ("app".to_owned(), app.config),\n'
                           '        ("webhook-client".to_owned(), webhook_client::installed_fixture(env)?),\n'
                           '        ("webhook-server".to_owned(), webhook_server::load(env)?),')
    formatted = [provider, source / "bootstrap/app.rs", source / "bootstrap/providers.rs", source / "routes/api.rs",
                 command_entry, source / "config/mod.rs",
                 source / "config/webhook_client.rs"]
    result = subprocess.run(["rustfmt", "--edition", "2024", "--config", "skip_children=true",
                             *map(str, formatted)], cwd=source, env=env,
                            capture_output=True, text=True, timeout=30)
    assert result.returncode == 0, result.stdout + result.stderr


def verify_http_drain(binary, port, environment):
    body = b'{"key":"shutdown"}'
    signature = hmac.digest(environment["FIXTURE_INSTALLED_SPATIE_SECRET"].encode(), body, "sha256").hex()
    with tempfile.TemporaryDirectory(dir=source, prefix="shutdown-") as directory:
        marker = Path(directory)
        with live_application(binary, port, source.parent / f"{driver}-installed-drain.log",
                              environment | {"FIXTURE_INSTALLED_SHUTDOWN": directory},
                              signal_on_exit=False) as (application, shutdown_signal):
            connection = http.client.HTTPConnection("127.0.0.1", port, timeout=10)
            idle = http.client.HTTPConnection("127.0.0.1", port, timeout=5)
            try:
                idle.request("GET", "/up")
                probe = idle.getresponse()
                assert probe.status == 200
                probe.read()
                assert idle.sock is not None, "健康检查连接未保持"
                connection.request("POST", "/api/installed-webhooks/spatie", body,
                                   {"Content-Type": "application/json", "Signature": signature,
                                    "X-Fixture-Shutdown": "1"})
                deadline = time.monotonic() + 5
                while not (marker / "accepted").exists():
                    assert application.poll() is None and time.monotonic() < deadline, "回调未进入排空夹具"
                    time.sleep(.02)
                application.send_signal(shutdown_signal)
                assert idle.sock.recv(1) == b"", "关停时没有结束空闲连接"
                assert application.poll() is None, "在途回调返回前应用已退出"
                (marker / "release").touch()
                response = connection.getresponse()
                assert response.status == 200 and json.loads(response.read()) == {"message": "ok"}
            finally:
                idle.close()
                connection.close()


def verify_installed_roundtrip(binary, database, port):
    command(binary, "config:clear")
    command(binary, "route:clear")
    install_roundtrip_fixture()
    build = subprocess.run(["cargo", "build", "--locked", "--bin", "main"], cwd=source, env=env,
                           capture_output=True, text=True, timeout=300)
    assert build.returncode == 0, build.stdout + build.stderr
    receipts = source / "installed-worker-receipts.jsonl"
    env_send = env | {
        "FIXTURE_INSTALLED_PORT": str(port),
        "FIXTURE_INSTALLED_RECEIPTS": str(receipts),
        "FIXTURE_INSTALLED_SPATIE_SECRET": secrets.token_hex(24),
        "FIXTURE_INSTALLED_STANDARD_SECRET": "whsec_" + base64.b64encode(secrets.token_bytes(24)).decode(),
    }
    references = {"FIXTURE_INSTALLED_SPATIE_SECRET", "FIXTURE_INSTALLED_STANDARD_SECRET"}
    private_values = [env_send[reference] for reference in references]
    no_credentials = {name: value for name, value in env_send.items() if name not in references}
    producer = no_credentials | {"FIXTURE_INSTALLED_SPATIE_SECRET": "producer-only-not-the-signing-secret"}
    private_values.append(producer["FIXTURE_INSTALLED_SPATIE_SECRET"])
    observed = []

    def scalar(query):
        [value] = database_rows(database, query)
        return value

    def worker(queue, environment):
        command(binary, "queue:work", "database", f"--queue={queue}", "--once", environment=environment)

    for phase in ("uncached", "cached"):
        if phase == "cached":
            command(binary, "config:cache", environment=producer)
            command(binary, "route:cache", environment=producer)
            cache = Path(env["APP_CONFIG_CACHE"]).read_text()
            assert "FIXTURE_INSTALLED_SPATIE_SECRET" in cache and "FIXTURE_INSTALLED_STANDARD_SECRET" in cache
            assert all(secret not in cache for secret in private_values)
        with live_application(binary, port, source.parent / f"{driver}-installed-{phase}.log", env_send):
            connection = http.client.HTTPConnection("127.0.0.1", port, timeout=10)
            try:
                connection.request("POST", "/api/installed-webhooks/spatie", b"{}",
                                   {"Content-Type": "application/json", "Signature": "bad"})
                response = connection.getresponse()
                assert response.status == 500, response.read()
            finally:
                connection.close()
            assert int(scalar("SELECT COUNT(*) FROM webhook_calls")) == len(observed)
            for protocol in ("spatie", "standard"):
                key = f"{phase}-{protocol}"
                delivery = command(binary, "webhooks:installed-send", protocol, key, environment=producer).strip()
                assert re.fullmatch(r"[0-9a-f]{64}", delivery), delivery
                outgoing = scalar("SELECT payload FROM jobs WHERE queue='installed-send'")
                assert json.loads(outgoing)["data"] == delivery
                assert all(secret not in outgoing for secret in private_values)
                snapshot = scalar(f"SELECT snapshot FROM webhook_deliveries WHERE id='{delivery}'")
                assert json.loads(snapshot)["credential"] == protocol
                assert all(secret not in snapshot for secret in private_values)
                assert int(scalar("SELECT COUNT(*) FROM webhook_calls")) == len(observed)
                worker("installed-send", env_send)
                assert scalar(f"SELECT state FROM webhook_deliveries WHERE id='{delivery}'") == "succeeded"
                incoming = scalar("SELECT payload FROM jobs WHERE queue='installed-receive'")
                payload = json.loads(incoming)["data"]
                receipt = payload["id"]
                assert re.fullmatch(r"[0-9a-f-]{36}", receipt), receipt
                assert payload["profile"] == protocol and payload["scope"] == "installed-webhooks"
                assert all(secret not in incoming for secret in private_values)
                assert scalar(f"SELECT COUNT(*) FROM webhook_calls WHERE id='{receipt}' AND processed_at IS NULL") == "1"
                worker("installed-receive", no_credentials)
                observed.append({"id": receipt, "name": protocol, "body": list(json.dumps({"key": key}, separators=(",", ":")).encode())})
                assert [json.loads(line) for line in receipts.read_text().splitlines()] == observed
                assert scalar(f"SELECT COUNT(*) FROM webhook_calls WHERE id='{receipt}' AND processed_at IS NOT NULL") == "1"
        assert scalar("SELECT COUNT(*) FROM jobs") == "0"
        assert scalar("SELECT COUNT(*) FROM failed_jobs") == "0"
    verify_http_drain(binary, port, env_send)
    incoming = scalar("SELECT payload FROM jobs WHERE queue='installed-receive'")
    receipt = json.loads(incoming)["data"]["id"]
    assert re.fullmatch(r"[0-9a-f-]{36}", receipt), receipt
    worker("installed-receive", no_credentials)
    observed.append({"id": receipt, "name": "spatie", "body": list(b'{"key":"shutdown"}')})
    assert [json.loads(line) for line in receipts.read_text().splitlines()] == observed
    assert scalar(f"SELECT COUNT(*) FROM webhook_calls WHERE id='{receipt}' AND processed_at IS NOT NULL") == "1"
    assert scalar("SELECT COUNT(*) FROM jobs") == scalar("SELECT COUNT(*) FROM failed_jobs") == "0"
    print(f"{driver}: 在途回调在关停后返回，独立 Worker 处理持久记录通过", flush=True)
    print(f"{driver}: 正式安装应用双协议从 Artisan 发送、HTTP 接收到独立 Worker 完整通过", flush=True)


def verify_migration_publication(binary, database, port):
    application_dir = source / "database/migrations"
    published = {}
    for package in ("webhook-client", "webhook-server"):
        command(binary, "vendor:publish", f"--tag={package}-migrations")
        vendor_dir = source / "vendor" / f"openrust-{package}" / "database/migrations"
        originals = sorted(vendor_dir.glob("*.rs"))
        assert originals, package
        for original in originals:
            destination = application_dir / original.name
            data = original.read_bytes() + b"\npub(crate) use self::MIGRATION as Definition;\n"
            assert destination not in published, destination.name
            assert destination.read_bytes() == data, destination.name
            published[destination] = data
        if package == "webhook-client":
            server_dir = source / "vendor/openrust-webhook-server/database/migrations"
            assert all(not (application_dir / original.name).exists() for original in server_dir.glob("*.rs"))
    timestamp = application_dir / "2026_11_25_000001_extend_webhook_calls_for_update_time.rs"
    assert timestamp in published
    custom = application_dir / "2026_11_25_000001_create_webhook_calls_table.rs"
    marker = b'                    table.string("name", 128);'
    assert published[custom].count(marker) == 1
    published[custom] = published[custom].replace(
        marker, marker + b'\n                    table.string("fixture_override", 32).nullable();',
    )
    custom.write_bytes(published[custom])
    for package in ("webhook-client", "webhook-server"):
        command(binary, "vendor:publish", f"--tag={package}-migrations")
    assert all(path.read_bytes() == contents for path, contents in published.items())

    def ledger():
        return database_rows(database, "SELECT migration FROM migrations ORDER BY migration")

    def columns():
        if driver == "sqlite":
            return database_rows(database, "SELECT name FROM pragma_table_info('webhook_calls')")
        schema = "DATABASE()" if driver == "mysql" else "current_schema()"
        return database_rows(database, "SELECT column_name FROM information_schema.columns "
                                       f"WHERE table_schema={schema} AND table_name='webhook_calls'")

    before = ledger()
    assert {path.stem for path in published} <= set(before)
    assert "updated_at" in columns() and "fixture_override" not in columns()
    command(binary, "migrate", "--force")
    assert ledger() == before
    build = subprocess.run(["cargo", "build", "--locked", "--bin", "main"], cwd=source, env=env,
                           capture_output=True, text=True, timeout=240)
    assert build.returncode == 0, build.stdout + build.stderr
    command(binary, "migrate", "--force")
    assert ledger() == before and "fixture_override" not in columns()

    for package in ("webhook-server", "webhook-client"):
        command(binary, "migrate:rollback", f"--path=vendor/openrust-{package}/database/migrations", "--force")
    assert not package_tables(database)
    assert not ({path.stem for path in published} & set(ledger()))
    command(binary, "migrate", "--path=database/migrations", "--force")
    assert ledger() == before and "fixture_override" in columns()
    command(binary, "config:cache")
    command(binary, "route:cache")
    live_http(binary, port, source.parent / f"{driver}-published-http.log")
    print(f"{driver}: 发布 {len(published)} 条可编译迁移、保留定制、原账本不重跑、包路径回滚及应用迁移重建通过", flush=True)


manifest = source / "Cargo.toml"
base_manifest = manifest.read_bytes()
base_features = tomllib.loads(base_manifest.decode())["features"].get("default", [])
assert not any(feature.startswith("webhook-") for feature in base_features)
user_file = source / "app/models/user.rs"
custom_model = user_file.read_bytes() + b"\n// existing application model customization\n"
user_file.write_bytes(custom_model)
custom_stub = source / "stubs/webhook_fixture.stub"
custom_stub.parent.mkdir(exist_ok=True)
custom_stub.write_text("existing application stub\n")
base_routes = (source / "routes/web.rs").read_bytes()
configs = {kind: source / "config" / f"webhook_{kind}.rs" for kind in ("client", "server")}
assert all(not path.exists() for path in configs.values())
env = os.environ | {"CARGO_TARGET_DIR": str(target),
                    "APP_BASE_PATH": str(source), "APP_DISABLED_RUNNERS": "queue,schedule,reverb,grpc",
                    "APP_CONFIG_CACHE": str(source / f"fixture-{driver}-initial-config.json"),
                    "APP_ROUTES_CACHE": str(source / f"fixture-{driver}-initial-routes.json")}
for key in ("APP_ENV", "DB_URL", "DB_DATABASE"):
    env.pop(key, None)

for kind in ("client", "server"):
    command(initial, "config:show", f"webhook-{kind}", expected=1)

profiles = {"client": ("client",), "server": ("server",), "both": ("client", "server")}
for selected in (profiles[args.profile],) if args.profile else profiles.values():
    label = "-".join(selected)
    env.update(APP_CONFIG_CACHE=str(source / f"fixture-{driver}-{label}-config.json"),
               APP_ROUTES_CACHE=str(source / f"fixture-{driver}-{label}-routes.json"))
    manifest.write_bytes(base_manifest)
    for path in configs.values():
        path.unlink(missing_ok=True)
    port = available_port()
    database = source / f"{label}.sqlite" if driver == "sqlite" else "openrust_acceptance"
    if driver == "sqlite":
        database.touch()
    env_path = source / ".env"
    database_value = database.as_posix() if isinstance(database, Path) else database
    env_path.write_text(
        f"APP_ENV=testing\nAPP_KEY=\nAPP_HOST=127.0.0.1\nAPP_PORT={port}\nAPP_URL=http://localhost:{port}\n"
        f'DB_CONNECTION={driver}\nDB_DATABASE="{database_value}"\nCACHE_STORE=file\nSESSION_DRIVER=array\n'
        + (f'DB_URL="{url}"\n' if url else "") +
        "QUEUE_CONNECTION=database\nLOG_CHANNEL=stderr\nLOG_LEVEL=error\n"
    )
    env_path.chmod(0o600)
    output = command(initial, "init", "--extensions=all", "--dry-run", "--no-interaction")
    assert "Selected extensions:" in output and "Webhook 接收" not in output and "Webhook 发送" not in output
    selected_features = [f"webhook-{kind}" for kind in selected]
    selector = "--extensions=" + ",".join(selected_features)
    before = env_path.read_bytes()
    output = command(initial, "init", selector, "--dry-run", "--no-interaction")
    assert f"Selected extensions: {','.join(selected_features)}." in output
    assert manifest.read_bytes() == base_manifest and env_path.read_bytes() == before
    assert not package_tables(database)

    command(initial, "init", selector, "--no-interaction", timeout=900)
    defaults = tomllib.loads(manifest.read_text())["features"]["default"]
    assert sorted(defaults) == sorted(base_features + selected_features), defaults
    key = [line for line in env_path.read_text().splitlines() if line.startswith("APP_KEY=")]
    assert len(key) == 1 and "base64:" in key[0]
    tables = package_tables(database)
    assert ("webhook_calls" in tables) == ("client" in selected)
    assert ("webhook_deliveries" in tables) == ("server" in selected)
    command(binary, "package:discover")
    customized = {}
    for kind in ("client", "server"):
        enabled = kind in selected
        command(binary, "config:show", f"webhook-{kind}", expected=0 if enabled else 1)
        if enabled:
            command(binary, "vendor:publish", f"--tag=webhook-{kind}-config")
            config = configs[kind]
            reference = source / "vendor" / f"openrust-webhook-{kind}" / "config" / config.name
            assert config.read_bytes() == reference.read_bytes()
            customized[config] = reference.read_bytes() + b"\n// existing application configuration\n"
            config.write_bytes(customized[config])
            command(binary, "vendor:publish", f"--tag=webhook-{kind}-config")
    command(binary, "config:cache")
    command(binary, "route:cache")
    live_http(binary, port, source.parent / f"{label}-http.log")
    migration_count = database_rows(database, "SELECT COUNT(*) FROM migrations")

    command(binary, "init", selector, "--no-interaction", timeout=900)
    assert package_tables(database) == tables
    assert key == [line for line in env_path.read_text().splitlines() if line.startswith("APP_KEY=")]
    assert user_file.read_bytes() == custom_model and custom_stub.read_text() == "existing application stub\n"
    assert (source / "routes/web.rs").read_bytes() == base_routes
    assert all(config.read_bytes() == value for config, value in customized.items())
    assert database_rows(database, "SELECT COUNT(*) FROM migrations") == migration_count
    print(f"{driver}/{label}: 原生 init、独立启用、真实 HTTP、Artisan 及重复安装通过", flush=True)
    if args.publish_migrations:
        verify_migration_publication(binary, database, port)
    if args.roundtrip:
        verify_installed_roundtrip(binary, database, port)
