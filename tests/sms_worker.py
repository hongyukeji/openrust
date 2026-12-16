"""Exercise SMS delivery with independent Artisan processes, isolated PostgreSQL/MySQL/SQLite and Redis 8."""

import base64
import hashlib
import hmac
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
from queue import Queue
import runpy
import subprocess
import sys
import tempfile
from threading import Event, Thread
import time
from urllib.parse import parse_qs, urlsplit
from uuid import UUID, uuid4

ROOT = Path(__file__).resolve().parent.parent
MAKE_SERVER = runpy.run_path(str(ROOT / "tests/support/sms/mock.py"))["make_server"]
NUMBER = "+12025550123"
ALPHA_TOKEN = "worker-alpha-secret"
BETA_TOKEN = "worker-beta-secret"
DISPATCH_TOKEN = "dispatcher-only-secret"


def run(args, env=None, expected_error=None):
    result = subprocess.run(args, cwd=ROOT, env=env, capture_output=True, text=True, timeout=45)
    if expected_error is not None:
        assert result.returncode != 0 and expected_error in result.stderr, result.stderr
        return result.stdout
    if result.returncode:
        raise AssertionError(f"{args[-4:]} exited {result.returncode}\n{result.stdout}{result.stderr}")
    return result.stdout


def redis_payload(container, queue_name):
    keys = run(["docker", "exec", container, "redis-cli", "--raw", "--scan", "--pattern", f"*queues:{queue_name}"]).splitlines()
    assert len(keys) == 1, keys
    return run(["docker", "exec", container, "redis-cli", "--raw", "LRANGE", keys[0], "0", "-1"])


def database_container():
    if os.environ.get("TEST_SMS_SQLITE") == "1":
        return os.environ["SMS_SQLITE_PATH"]
    name = "ACCEPTANCE_POSTGRES_CONTAINER" if os.environ.get("TEST_POSTGRES_URL") else "ACCEPTANCE_MYSQL_CONTAINER"
    return os.environ[name]


def database_settings():
    postgres = os.environ.get("TEST_POSTGRES_URL")
    mysql = os.environ.get("TEST_MYSQL_URL")
    sqlite = os.environ.get("TEST_SMS_SQLITE") == "1"
    if sum(map(bool, (postgres, mysql, sqlite))) != 1:
        raise RuntimeError("Select exactly one isolated PostgreSQL/MySQL wrapper or temporary SQLite test")
    if sqlite:
        return "sqlite", None
    if postgres:
        assert os.environ.get("REQUIRE_POSTGRES") == "1"
        return "pgsql", postgres
    assert os.environ.get("REQUIRE_MYSQL") == "1"
    return "mysql", mysql


def database_rows(container, query, *, write=False):
    if os.environ.get("TEST_SMS_SQLITE") == "1":
        import sqlite3
        from contextlib import closing
        # SQLite WAL 读取可能需要在此隔离目录建立共享内存。rw 不创建缺失的库。
        with closing(sqlite3.connect(f"file:{container}?mode=rw", uri=True)) as connection:
            if not write:
                connection.execute("PRAGMA query_only=ON")
            rows = []
            for statement in query.split(";"):
                if statement.strip():
                    rows.extend("\t".join("" if value is None else str(value) for value in row)
                                for row in connection.execute(statement))
            if write:
                connection.commit()
            return "\n".join(rows)
    if os.environ.get("TEST_POSTGRES_URL"):
        return run([
            "docker", "exec", container, "sh", "-ec",
            'PGPASSWORD="$POSTGRES_PASSWORD" psql -h 127.0.0.1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -At -F "\t" -c "$1"',
            "openrust-sms-test", query,
        ]).removesuffix("\n")
    return run([
        "docker", "exec", container, "sh", "-ec",
        'MYSQL_PWD="$MYSQL_ROOT_PASSWORD" mysql -uroot --default-character-set=utf8mb4 --batch --raw --skip-column-names "$MYSQL_DATABASE" -e "$1"',
        "sh", query,
    ]).removesuffix("\n")


def queued_payloads(backend, queue_name, encrypted=False):
    if backend == "database":
        wire = database_rows(
            database_container(),
            f"SELECT payload FROM jobs WHERE queue = '{queue_name}' ORDER BY id",
        )
    else:
        wire = redis_payload(os.environ["SMS_DEMO_REDIS_CONTAINER"], queue_name)
    jobs = [json.loads(row) for row in wire.splitlines()]
    if backend == "redis":
        jobs = [json.loads(job["payload"]) for job in jobs]
    return wire, [job["data"] if encrypted else job["data"]["sms_delivery"]["job"]["payload"] for job in jobs]


def queued_ticket(backend, wire):
    envelope = json.loads(wire.splitlines()[0])
    job = json.loads(envelope["payload"]) if backend == "redis" else envelope
    return job, job["data"]["sms_delivery"]["ticket"]["id"]


def delivery_state(binary, env, delivery_id):
    return json.loads(run([binary, "artisan", "sms:test-state", f"sms:delivery:{delivery_id}"], env))


def replay_on_database(db, job, queue):
    replay = job | {"uuid": str(uuid4())}
    payload = json.dumps(replay, separators=(",", ":")).replace("'", "''")
    now = int(time.time())
    database_rows(db,
        "INSERT INTO jobs (queue, payload, attempts, available_at, created_at) "
        f"VALUES ('{queue}', '{payload}', 0, {now}, {now})",
        write=True,
    )
    return replay["uuid"]


def check_backend(binary, backend, env, requests):
    queue_name = f"sms-demo-{backend}"
    env = env | {
        "QUEUE_CONNECTION": backend,
        "DB_QUEUE": queue_name,
        "REDIS_QUEUE": queue_name,
        "SMS_ALPHA_TOKEN": ALPHA_TOKEN,
        "SMS_BETA_TOKEN": BETA_TOKEN,
    }
    if backend == "database":
        run([binary, "artisan", "migrate", "--force"], env)
        tables = {
            "sqlite": "sqlite_master",
            "pgsql": "information_schema.tables",
            "mysql": "information_schema.tables",
        }[env["DB_CONNECTION"]]
        column = "name" if env["DB_CONNECTION"] == "sqlite" else "table_name"
        assert database_rows(database_container(),
                             f"SELECT COUNT(*) FROM {tables} WHERE {column} = 'sms_deliveries'") == "0"
    artisan = [binary, "artisan"]

    run(artisan + ["sms:demo", NUMBER, "direct-default", "--now"], env | {"SMS_DRIVER": "backup"})
    run(artisan + ["sms:demo", NUMBER, "direct-explicit", "--profile", "primary", "--now"], env | {"SMS_DRIVER": "backup"})
    beta_auth = "Basic " + base64.b64encode(f"demo:{BETA_TOKEN}".encode()).decode()
    alpha_auth = f"Bearer {ALPHA_TOKEN}"
    assert requests.get(timeout=5) == ("/beta", {"recipient": NUMBER, "message": "direct-default"}, beta_auth)
    assert requests.get(timeout=5) == ("/alpha", {"to": NUMBER, "text": "direct-explicit"}, alpha_auth)
    print(f"{backend}: Sms::driver default and explicit resolution passed", flush=True)

    cases = [
        ("primary", "default-primary", [], "primary"),
        ("backup", "default-changed-to-backup", [], "backup"),
        ("primary", "explicit-backup", ["--profile", "backup"], "backup"),
        ("backup", "explicit-primary", ["--profile", "primary"], "primary"),
    ]
    for default, message, options, _profile in cases:
        producer = env | {
            "SMS_DRIVER": default,
            "SMS_ALPHA_URL": "http://127.0.0.1:1/alpha",
            "SMS_BETA_URL": "http://127.0.0.1:1/beta",
            "SMS_ALPHA_TOKEN": DISPATCH_TOKEN,
            "SMS_BETA_TOKEN": DISPATCH_TOKEN,
        }
        output = run(artisan + ["sms:demo", NUMBER, message] + options, producer)
        assert "Demo SMS dispatched." in output, output
    assert requests.empty(), "Dispatcher contacted a provider before a Worker ran"

    wire, deliveries = queued_payloads(backend, queue_name)
    assert all(token not in wire for token in (ALPHA_TOKEN, BETA_TOKEN, DISPATCH_TOKEN))
    assert "/alpha" not in wire and "/beta" not in wire
    ids = set()
    for delivery, (_, message, _, profile) in zip(deliveries, cases, strict=True):
        message_id = delivery["message"]["id"]
        assert UUID(message_id).version == 7 and message_id not in ids
        ids.add(message_id)
        assert delivery == {"profile": profile, "message": {"id": message_id, "to": NUMBER, "content": message}}
    print(f"{backend}: four queued profiles recorded, no endpoint or credentials in payloads", flush=True)

    for _default, message, _options, profile in cases:
        worker = env | {"SMS_DRIVER": "backup" if profile == "primary" else "primary"}
        run(artisan + ["queue:work", backend, "--once", "--tries=1"], worker)
        expected = (
            ("/alpha", {"to": NUMBER, "text": message}, alpha_auth)
            if profile == "primary"
            else ("/beta", {"recipient": NUMBER, "message": message}, beta_auth)
        )
        assert requests.get(timeout=5) == expected
    assert requests.empty()
    if backend == "database":
        assert database_rows(database_container(), "SELECT COUNT(*) FROM jobs; SELECT COUNT(*) FROM failed_jobs").split() == ["0", "0"]
    else:
        assert not run(["docker", "exec", os.environ["SMS_DEMO_REDIS_CONTAINER"], "redis-cli", "--raw", "--scan", "--pattern", f"*queues:{queue_name}*"]).strip()
    print(f"{backend}: all four independent Workers delivered to the dispatched profile with Worker credentials", flush=True)


ALIYUN = {
    "SendSms": ("aliyun", "2017-05-25", "cn-worker-id", "cn-worker-secret"),
    "SendMessageToGlobe": (
        "alerts_global", "2018-05-01", "intl-worker-id", "intl-worker-secret",
    ),
}


def provider_server(receipts):
    class Handler(BaseHTTPRequestHandler):
        def do_GET(self):
            url = urlsplit(self.path)
            fields = {k: v[0] for k, v in parse_qs(url.query, strict_parsing=True).items()}
            profile = {"/sms": "smsbao", "/wsms": "smsbao-global"}[url.path]
            assert set(fields) == {"u", "p", "m", "c"}
            assert fields.pop("p") in {profile + "-worker-secret", "shared-worker-secret"}
            assert fields.pop("u") in {profile + "-user", "shared-user"}
            receipts.put((profile, fields))
            if fields["c"].startswith("crash-before-receipt-"):
                self.server.release_crash_response.wait(timeout=15)
            if fields["c"] == "dropped-after-acceptance":
                self.close_connection = True
                return
            if fields["c"].startswith("rate-limited-") and fields["c"] not in getattr(self.server, "rate_limits_seen", ()):
                self.server.rate_limits_seen = (*getattr(self.server, "rate_limits_seen", ()), fields["c"])
                self.send_response(429)
                self.end_headers()
                return
            if fields["c"] == "redirect":
                self.send_response(307)
                self.send_header("Location", "/should-not-follow")
                self.end_headers()
                return
            self.send_response(200)
            self.end_headers()
            try:
                self.wfile.write(b"30" if fields["c"] == "reject" else b"0\n")
            except (BrokenPipeError, ConnectionResetError):
                if not fields["c"].startswith("crash-before-receipt-"):
                    raise

        def do_POST(self):
            url = urlsplit(self.path)
            if url.path == "/vonage":
                self.vonage()
                return
            if url.path.startswith("/v2/sms/"):
                self.yunpian(url.path)
                return
            assert url.path == "/"
            assert int(self.headers.get("Content-Length", "0")) == 0
            action = self.headers["x-acs-action"]
            profile, version, key_id, secret = ALIYUN[action]
            fields = {key: values[0] for key, values in parse_qs(url.query, strict_parsing=True).items()}
            if action == "SendMessageToGlobe" and fields["Message"] == "shared-credentials":
                _, _, key_id, secret = ALIYUN["SendSms"]
            assert self.headers["x-acs-version"] == version
            digest = hashlib.sha256(b"").hexdigest()
            assert self.headers["x-acs-content-sha256"] == digest
            scheme, signature = self.headers["Authorization"].rsplit(",Signature=", 1)
            keys = scheme.removeprefix(f"ACS3-HMAC-SHA256 Credential={key_id},SignedHeaders=")
            assert keys != scheme
            headers = "".join(f"{key}:{self.headers[key]}\n" for key in keys.split(";"))
            canonical = f"POST\n/\n{url.query}\n{headers}\n{keys}\n{digest}"
            to_sign = "ACS3-HMAC-SHA256\n" + hashlib.sha256(canonical.encode()).hexdigest()
            expected = hmac.new(secret.encode(), to_sign.encode(), hashlib.sha256).hexdigest()
            assert signature == expected
            receipts.put((profile, fields))
            if action == "SendSms":
                reply = {"Code": "OK", "BizId": "cn-fixture"}
            elif fields["Message"] == "reject":
                reply = {"ResponseCode": "DENIED", "ResponseDescription": "private upstream detail"}
            elif fields["Message"] == "missing id":
                reply = {"ResponseCode": "OK"}
            else:
                reply = {"ResponseCode": "OK", "MessageId": "intl-fixture"}
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.end_headers()
            self.wfile.write(json.dumps(reply).encode())

        def vonage(self):
            assert self.headers["Content-Type"].startswith("application/x-www-form-urlencoded")
            assert self.headers["Authorization"] == "Basic " + base64.b64encode(b"vonage-worker-key:vonage-worker-secret").decode()
            raw = self.rfile.read(int(self.headers["Content-Length"])).decode()
            fields = {k: v[0] for k, v in parse_qs(raw, strict_parsing=True).items()}
            assert fields["from"] == "FixtureBrand" and fields["to"] == NUMBER[1:]
            assert fields["client-ref"] == "fixture-reference"
            assert fields["callback"] == "https://example.test/sms-status"
            assert fields["type"] == ("unicode" if "中文" in fields["text"] else "text")
            receipts.put(("vonage", fields))
            text = fields["text"]
            if text == "redirect":
                self.send_response(307)
                self.send_header("Location", "/should-not-follow")
                self.end_headers()
                return
            if text.startswith("rate-limited-vonage-") and text not in getattr(self.server, "vonage_limits_seen", ()):
                self.server.vonage_limits_seen = (text,)
                messages = [{"status": "1", "error-text": "private throttled detail"}]
            elif text == "reject":
                messages = [{"status": "29", "error-text": "private rejected detail"}]
            elif text == "malformed":
                messages = []
            elif text == "mixed":
                messages = [{"status": "0", "message-id": "accepted-part"}, {"status": "1"}]
            elif text == "missing-id":
                messages = [{"status": "0"}]
            elif text == "invalid-status":
                messages = [{"status": "not-a-number"}]
            else:
                messages = [{"status": "0", "message-id": "vonage-fixture"}]
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.end_headers()
            self.wfile.write(json.dumps({"messages": messages}).encode())

        def yunpian(self, path):
            assert self.headers["Content-Type"].startswith("application/x-www-form-urlencoded")
            raw = self.rfile.read(int(self.headers["Content-Length"])).decode()
            fields = {k: v[0] for k, v in parse_qs(raw, strict_parsing=True, keep_blank_values=True).items()}
            profile = "yunpian-global" if fields["mobile"].startswith("+") else "yunpian"
            key = fields.pop("apikey")
            if key == "orders-cn-worker-secret":
                assert profile == "yunpian"
                profile = "orders_cn"
            else:
                assert key in {profile + "-worker-secret", "shared-worker-secret"}
            if path == "/v2/sms/tpl_single_send.json":
                assert profile == "yunpian"
                assert set(fields) == {"mobile", "tpl_id", "tpl_value"}
                fields["tpl_value"] = {k: v[0] for k, v in parse_qs(fields["tpl_value"], strict_parsing=True).items()}
            else:
                assert path == "/v2/sms/single_send.json" and set(fields) == {"mobile", "text"}
            receipts.put((profile, fields))
            if fields.get("text") == "reject":
                reply = {"code": 2, "msg": "private upstream detail"}
            elif fields.get("text") == "missing sid":
                reply = {"code": 0}
            else:
                reply = {"code": 0, "sid": 3310228978}
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.end_headers()
            self.wfile.write(json.dumps(reply).encode())

        def log_message(self, *_args):
            pass

    server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    server.release_crash_response = Event()
    return server


def check_aliyun(binary, backend, env, receipts, endpoint):
    queue_name = f"sms-aliyun-{backend}"
    env = env | {
        "QUEUE_CONNECTION": backend, "DB_QUEUE": queue_name, "REDIS_QUEUE": queue_name,
        "SMS_ALIYUN_ENDPOINT": endpoint,
        "SMS_ALIYUN_ACCESS_KEY_ID": "cn-worker-id",
        "SMS_ALIYUN_ACCESS_KEY_SECRET": "cn-worker-secret",
        "SMS_ALIYUN_SIGN_NAME": "示例 + 签名",
        "SMS_ALERTS_GLOBAL_ENDPOINT": endpoint,
        "SMS_ALERTS_GLOBAL_ACCESS_KEY_ID": "intl-worker-id",
        "SMS_ALERTS_GLOBAL_ACCESS_KEY_SECRET": "intl-worker-secret",
        "SMS_ALERTS_GLOBAL_SENDER_ID": "Fixture123",
        "SMS_ALERTS_GLOBAL_MESSAGE_TYPE": "NOTIFY",
    }
    artisan = [binary, "artisan"]
    china = env | {"SMS_DRIVER": "aliyun", "SMS_ALIYUN_MARKET": "mainland"}
    overseas = env | {"SMS_DRIVER": "alerts_global"}
    single_global_account = env | {
        "SMS_DRIVER": "aliyun",
        "SMS_ALIYUN_MARKET": "international",
        "SMS_ALIYUN_ACCESS_KEY_ID": "intl-worker-id",
        "SMS_ALIYUN_ACCESS_KEY_SECRET": "intl-worker-secret",
        "SMS_ALIYUN_SENDER_ID": "Fixture123",
        "SMS_ALIYUN_MESSAGE_TYPE": "NOTIFY",
    }
    inland = "13800138000"
    params = {"code": "A + 中文"}
    body = "Hello + 港澳台"
    places = ["+85255550123", "+85366123456", "+886912345678", NUMBER]
    def international(to, text):
        return (
            "alerts_global",
            {"To": to[1:], "From": "Fixture123", "Type": "NOTIFY", "Message": text},
        )

    template = ("aliyun", {
        "PhoneNumbers": inland, "SignName": "示例 + 签名",
        "TemplateCode": "SMS_1", "TemplateParam": '{"code":"A + 中文"}',
    })

    run(artisan + ["sms:demo", "+86" + inland, body, "--now"], overseas, "accepts international")
    run(artisan + ["sms:demo", places[0], json.dumps(params), "--template", "SMS_1", "--now"],
        china, "accepts Mainland China numbers only")
    run(artisan + ["sms:demo", places[0], json.dumps(params), "--template", "SMS_1", "--now"],
        overseas, "requires a text body")
    run(artisan + ["sms:demo", inland, body, "--now"], china, "requires an approved template")
    assert receipts.empty()
    run(artisan + ["sms:demo", places[0], body, "--now"], single_global_account)
    assert receipts.get(timeout=5) == international(places[0], body)
    for number in places:
        run(artisan + ["sms:demo", number, body, "--profile", "alerts_global", "--now"], china)
        assert receipts.get(timeout=5) == international(number, body)
    for rejected in ("reject", "missing id"):
        run(artisan + ["sms:demo", places[0], rejected, "--now"], overseas, "did not accept")
        assert receipts.get(timeout=5) == international(places[0], rejected)

    shared = env | {
        "SMS_DRIVER": "aliyun",
        "SMS_ALIYUN_SENDER_ID": "Fixture123",
        "SMS_ALIYUN_MESSAGE_TYPE": "NOTIFY",
    }
    run(artisan + ["sms:demo", places[0], "shared-credentials", "--now"], shared)
    assert receipts.get(timeout=5) == international(places[0], "shared-credentials")
    run(artisan + ["sms:demo", "+86" + inland, json.dumps(params), "--template", "login_code", "--named-template", "--now"], shared)
    assert receipts.get(timeout=5) == template

    auto = env | {"SMS_DRIVER": "aliyun", "SMS_TEST_SPLIT_MARKETS": "1"}
    run(artisan + ["sms:demo", places[0], body, "--now"], auto)
    assert receipts.get(timeout=5) == international(places[0], body)
    run(artisan + ["sms:demo", places[0], json.dumps({"code": "A1024"}), "--template", "login_code", "--named-template", "--now"], auto)
    assert receipts.get(timeout=5) == international(places[0], "Order A1024 is ready.")
    run(artisan + ["sms:demo", NUMBER.removeprefix("+"), body, "--now"], auto, "+ country calling code")
    run(artisan + ["sms:demo", "+86" + inland, json.dumps(params), "--template", "login_code", "--named-template", "--profile", "aliyun", "--now"], auto)
    assert receipts.get(timeout=5) == template
    run(artisan + ["sms:demo", "+86" + inland, json.dumps(params), "--template", "unknown", "--named-template", "--now"],
        auto, "template is not configured")
    assert receipts.empty()

    marker = "dispatcher-credential"
    producer = env | {
        "SMS_ALIYUN_ENDPOINT": "http://127.0.0.1:1",
        "SMS_ALERTS_GLOBAL_ENDPOINT": "http://127.0.0.1:1",
        "SMS_ALIYUN_ACCESS_KEY_ID": marker,
        "SMS_ALIYUN_ACCESS_KEY_SECRET": marker,
        "SMS_ALERTS_GLOBAL_ACCESS_KEY_ID": marker,
        "SMS_ALERTS_GLOBAL_ACCESS_KEY_SECRET": marker,
    }
    run(artisan + ["sms:demo", "+86" + inland, json.dumps(params), "--template", "SMS_1"],
        producer | {"SMS_DRIVER": "aliyun"})
    run(artisan + ["sms:demo", places[0], body, "--profile", "aliyun"],
        producer | {"SMS_DRIVER": "aliyun"})
    run(artisan + ["sms:demo", "+86" + inland, json.dumps(params), "--template", "login_code", "--named-template"], producer | {"SMS_DRIVER": "aliyun"})
    assert receipts.empty()
    wire, deliveries = queued_payloads(backend, queue_name)
    profile_values = (
        marker, "cn-worker-id", "intl-worker-id", "cn-worker-secret", "intl-worker-secret",
        endpoint, "http://127.0.0.1:1", "Fixture123",
    )
    assert all(value not in wire for value in profile_values)
    assert deliveries == [
        {"profile": "aliyun", "message": {"to": "+86" + inland, "content": "", "template": {"id": "SMS_1", "parameters": params}}},
        {"profile": "aliyun", "message": {"to": places[0], "content": body}},
        {"profile": "aliyun", "message": {"to": "+86" + inland, "content": "", "template_name": "login_code", "template": {"id": "login_code", "parameters": params}}},
    ], deliveries
    run(artisan + ["queue:work", backend, "--once", "--tries=1"], overseas)
    assert receipts.get(timeout=5) == template
    run(artisan + ["queue:work", backend, "--once", "--tries=1"], auto | {"SMS_DRIVER": "log"})
    assert receipts.get(timeout=5) == international(places[0], body)
    run(artisan + ["queue:work", backend, "--once", "--tries=1"], auto)
    assert receipts.get(timeout=5) == template
    assert receipts.empty()
    if backend == "database":
        assert database_rows(database_container(),
                          "SELECT COUNT(*) FROM jobs; SELECT COUNT(*) FROM failed_jobs").split() == ["0", "0"]
    else:
        assert not run(["docker", "exec", os.environ["SMS_DEMO_REDIS_CONTAINER"],
                        "redis-cli", "--raw", "--scan", "--pattern", f"*queues:{queue_name}*"]).strip()
    print(f"{backend}: Aliyun mainland and international Worker delivery, market checks and credential isolation passed", flush=True)


def check_vonage(binary, backend, env, receipts, endpoint):
    queue = f"sms-vonage-{backend}"
    limited = f"rate-limited-vonage-{backend}"
    worker = env | {
        "QUEUE_CONNECTION": backend, "DB_QUEUE": queue, "REDIS_QUEUE": queue,
        "SMS_DRIVER": "vonage", "SMS_VONAGE_API_KEY": "vonage-worker-key",
        "SMS_VONAGE_API_SECRET": "vonage-worker-secret", "SMS_VONAGE_FROM": "FixtureBrand",
        "SMS_VONAGE_ENDPOINT": endpoint + "/vonage",
        "SMS_VONAGE_CLIENT_REFERENCE": "fixture-reference",
        "SMS_VONAGE_STATUS_CALLBACK": "https://example.test/sms-status",
    }
    dispatch = worker | {
        "SMS_VONAGE_API_KEY": "dispatcher-key", "SMS_VONAGE_API_SECRET": "dispatcher-secret",
        "SMS_VONAGE_ENDPOINT": "http://127.0.0.1:9/dispatch-only",
        "SMS_VONAGE_FROM": "DispatcherBrand",
    }
    artisan = [binary, "artisan"]
    def receipt(text):
        return ("vonage", {"to": NUMBER[1:], "from": "FixtureBrand", "text": text,
            "type": "unicode" if "中文" in text else "text",
            "client-ref": "fixture-reference", "callback": "https://example.test/sms-status"})
    for text in ("Price €5", "中文 + & 42"):
        run(artisan + ["sms:demo", NUMBER, text, "--now"], worker)
        assert receipts.get(timeout=5) == receipt(text)
    for text, error in (("redirect", "HTTP"), ("reject", "rejected"), ("malformed", "no message results"),
                        ("mixed", "rejected"), ("missing-id", "no message identifier"), ("invalid-status", "invalid message status")):
        run(artisan + ["sms:demo", NUMBER, text, "--now"], worker, error)
        assert receipts.get(timeout=5) == receipt(text)
    run(artisan + ["sms:demo", "not-a-number", "plain", "--now"], worker, "international phone number")
    run(artisan + ["sms:demo", NUMBER, '{}', "--template", "unused", "--now"], worker, "requires text content")
    assert receipts.empty()
    # The dispatcher's default selects the profile. The Worker uses its own credentials,
    # even though its default profile is now different.
    for text in ("queued 中文", limited, "mixed"):
        run(artisan + ["sms:demo", NUMBER, text], dispatch)
    wire, payloads = queued_payloads(backend, queue)
    assert all(payload["profile"] == "vonage" for payload in payloads), payloads
    assert all(secret not in wire for secret in ("dispatcher-secret", "vonage-worker-secret", "dispatch-only", "FixtureBrand", "sms-status")), wire
    consume = artisan + ["queue:work", backend, "--once", "--tries=2"]
    worker["SMS_DRIVER"] = "log"
    # First accepts, second is explicitly throttled and released. Consume the
    # remaining mixed result plus the allowed retry without assuming queue order.
    for _ in range(4):
        run(consume, worker)
    received = [receipts.get(timeout=5) for _ in range(4)]
    assert received.count(receipt("queued 中文")) == 1, received
    assert received.count(receipt(limited)) == 2, received
    assert received.count(receipt("mixed")) == 1, received
    assert receipts.empty()
    failed = database_rows(database_container(), f"SELECT uuid FROM failed_jobs WHERE queue = '{queue}'").splitlines()
    assert len(failed) == 1, failed
    run(artisan + ["queue:retry", failed[0]], worker)
    run(consume, worker)
    assert receipts.empty(), "Retrying mixed Vonage acceptance submitted another SMS"
    print(f"{backend}: unified Vonage direct/Worker credentials, Unicode, profile options, protocol errors, explicit throttle retry, and terminal mixed acceptance passed", flush=True)


def check_local_providers(binary, backend, env, receipts, endpoint):
    queue_name = f"sms-additional-{backend}"
    profiles = ("smsbao", "yunpian")
    env = env | {"QUEUE_CONNECTION": backend, "DB_QUEUE": queue_name, "REDIS_QUEUE": queue_name}
    artisan = [binary, "artisan"]
    mainland = "13800138000"
    international = "+85255550123"
    content = "〖示例签名〗中文 + & 42"
    variables = {"code": "42 + 中文 & 5"}

    def account(profile, market, dispatcher=False):
        prefix = f"SMS_{profile.upper()}"
        label = profile if market == "mainland" else profile + "-global"
        return env | {
            f"{prefix}_MARKET": market,
            f"{prefix}_ENDPOINT": "http://127.0.0.1:1" if dispatcher else endpoint,
            f"{prefix}_API_KEY": "dispatch-only-credential" if dispatcher else label + "-worker-secret",
            f"{prefix}_USERNAME": label + "-user",
        }

    def send(profile, market, phone, body, *extra, expected_error=None):
        return run(artisan + ["sms:demo", phone, body, "--profile", profile, *extra],
                   account(profile, market), expected_error)

    send("smsbao", "mainland", international, content, "--now", expected_error="Mainland China numbers only")
    send("smsbao", "international", "+86" + mainland, content, "--now", expected_error="accepts international")
    send("smsbao", "mainland", mainland, "{}", "--template", "12", "--now", expected_error="requires the rendered")
    send("yunpian", "international", international, "{}", "--template", "12", "--now", expected_error="requires the rendered")
    send("yunpian", "mainland", mainland, "{}", "--template", "invalid", "--now", expected_error="positive integer")
    send("yunpian", "EU", international, content, "--now", expected_error="market must be")
    assert receipts.empty()

    for profile, number, message, error in [
        ("smsbao", mainland, "reject", "(30)"),
        ("smsbao", mainland, "redirect", "HTTP (307)"),
        ("yunpian", mainland, "reject", "(2)"),
        ("yunpian", mainland, "missing sid", "invalid submission result"),
    ]:
        send(profile, "mainland", number, message, "--now", expected_error=error)
        assert receipts.get(timeout=5)[0] == profile
    send("yunpian", "mainland", "+86" + mainland, content, "--now")
    assert receipts.get(timeout=5) == ("yunpian", {"mobile": mainland, "text": content})

    for profile in profiles:
        prefix = f"SMS_{profile.upper()}"
        shared = account(profile, "auto") | {
            f"{prefix}_API_KEY": "shared-worker-secret",
            f"{prefix}_USERNAME": "shared-user",
        }
        for phone, label in (("+86" + mainland, profile), (international, profile + "-global")):
            run(artisan + ["sms:demo", phone, content, "--profile", profile, "--now"], shared)
            assert receipts.get(timeout=5)[0] == label

    cases = [
        ("smsbao", "mainland", "+86" + mainland, content, [], {"m": mainland, "c": content}),
        ("smsbao", "international", international, content, [], {"m": international, "c": content}),
        ("yunpian", "mainland", mainland, json.dumps(variables), ["--template", "12"],
         {"mobile": mainland, "tpl_id": "12", "tpl_value": {"#code#": variables["code"]}}),
        ("yunpian", "international", international, content, [], {"mobile": international, "text": content}),
    ]
    for profile, market, number, text, options, _ in cases:
        run(artisan + ["sms:demo", number, text, "--profile", profile, *options],
            account(profile, market, dispatcher=True))
    assert receipts.empty()
    wire, deliveries = queued_payloads(backend, queue_name)
    assert len(deliveries) == len(cases)
    assert all(f"{profile}{suffix}-worker-secret" not in wire
               for profile in profiles for suffix in ("", "-global"))
    assert "dispatch-only-credential" not in wire and endpoint not in wire and "http://127.0.0.1:1" not in wire
    for delivery, (profile, market, number, text, options, fields) in zip(deliveries, cases, strict=True):
        message = {"to": number, "content": text}
        if options:
            message = {"to": number, "content": "", "template": {"id": "12", "parameters": variables}}
        assert delivery == {"profile": profile, "message": message}
        run(artisan + ["queue:work", backend, "--once", "--tries=1"], account(profile, market))
        label = profile if market == "mainland" else profile + "-global"
        assert receipts.get(timeout=5) == (label, fields)
    assert receipts.empty()
    print(f"{backend}: SmsBao and Yunpian passed Worker and credential checks in both markets", flush=True)


def check_named_profiles(binary, backend, env, receipts, endpoint):
    queue_name = f"sms-named-{backend}"
    artisan = [binary, "artisan"]
    mobile = "+8613800138000"
    plain = "〖示例签名〗具名账户"
    default_config = env | {
        "QUEUE_CONNECTION": backend, "DB_QUEUE": queue_name, "REDIS_QUEUE": queue_name,
        "SMS_DRIVER": "yunpian",
        "SMS_YUNPIAN_ENDPOINT": endpoint,
        "SMS_YUNPIAN_API_KEY": "yunpian-worker-secret",
    }
    run(artisan + ["sms:demo", mobile, plain, "--now"], default_config)
    assert receipts.get(timeout=5) == ("yunpian", {"mobile": mobile[3:], "text": plain})

    profiles = default_config | {
        "SMS_DRIVER": "orders_cn",
        "SMS_ORDERS_CN_ENDPOINT": endpoint,
        "SMS_ORDERS_CN_API_KEY": "orders-cn-worker-secret",
    }
    run(artisan + ["sms:demo", mobile, plain, "--now"], profiles)
    assert receipts.get(timeout=5) == ("orders_cn", {"mobile": mobile[3:], "text": plain})
    run(artisan + ["sms:demo", mobile, plain, "--profile", "yunpian", "--now"], profiles)
    assert receipts.get(timeout=5) == ("yunpian", {"mobile": mobile[3:], "text": plain})

    producer = profiles | {
        "SMS_YUNPIAN_ENDPOINT": "http://127.0.0.1:1",
        "SMS_ORDERS_CN_ENDPOINT": "http://127.0.0.1:1",
        "SMS_YUNPIAN_API_KEY": "base-dispatch-key",
        "SMS_ORDERS_CN_API_KEY": "orders-dispatch-key",
    }
    run(artisan + ["sms:demo", mobile, plain], producer)
    run(artisan + ["sms:demo", mobile, plain, "--profile", "yunpian"], producer)
    wire, deliveries = queued_payloads(backend, queue_name)
    for value in ("base-dispatch-key", "orders-dispatch-key", "orders-cn-worker-secret",
                  "yunpian-worker-secret", "http://127.0.0.1:1", endpoint):
        assert value not in wire
    assert deliveries == [
        {"profile": profile, "message": {"to": mobile, "content": plain}}
        for profile in ("orders_cn", "yunpian")
    ]
    assert receipts.empty()
    for profile, default in (("orders_cn", "yunpian"), ("yunpian", "orders_cn")):
        run(artisan + ["queue:work", backend, "--once", "--tries=1"],
            profiles | {"SMS_DRIVER": default})
        assert receipts.get(timeout=5) == (profile, {"mobile": mobile[3:], "text": plain})
    assert receipts.empty()
    print(f"{backend}: named profiles share one driver and keep separate Worker credentials", flush=True)


def check_log_default(binary, backend, env):
    queue_name = f"sms-log-{backend}"
    env = env | {
        "QUEUE_CONNECTION": backend, "DB_QUEUE": queue_name, "REDIS_QUEUE": queue_name,
        "LOG_CHANNEL": "single", "LOG_LEVEL": "info",
    }
    env.pop("SMS_DRIVER", None)
    artisan = [binary, "artisan"]
    log = Path(env["APP_BASE_PATH"]) / "storage/logs/app.log"
    before = log.stat().st_size if log.exists() else 0
    run(artisan + ["sms:demo", NUMBER, "private-debug-body", "--now"], env)
    run(artisan + ["sms:demo", NUMBER, '{"otp":"private-debug-otp"}',
                   "--template", "private-template", "--named-template"], env)
    _, deliveries = queued_payloads(backend, queue_name)
    assert len(deliveries) == 1 and deliveries[0]["profile"] == "log", deliveries
    run(artisan + ["queue:work", backend, "--once", "--tries=1"],
        env | {"SMS_DRIVER": "aliyun"})
    with log.open("rb") as stream:
        stream.seek(before)
        lines = stream.read().decode().splitlines()
    entries = [line for line in lines if "SMS recorded by log driver." in line]
    assert len(entries) == 2 and all("0123" in line for line in entries), entries
    assert "text" in entries[0] and "template" in entries[1], entries
    assert all(value not in "\n".join(entries)
               for value in (NUMBER, "private-debug-body", "private-debug-otp", "private-template"))
    print(f"{backend}: default log driver recorded direct and queued SMS without private fields", flush=True)


def check_hardened_worker(binary, backend, env, receipts, endpoint):
    queue = f"sms-hardened-{backend}"
    env = env | {
        "QUEUE_CONNECTION": backend, "DB_QUEUE": queue, "REDIS_QUEUE": queue,
        "QUEUE_FAILED_DRIVER": "database-uuids",
        "APP_KEY": "base64:" + base64.b64encode(b"x" * 32).decode(),
        "SMS_DRIVER": "smsbao", "SMS_SMSBAO_ENDPOINT": endpoint,
        "SMS_SMSBAO_USERNAME": "shared-user", "SMS_SMSBAO_API_KEY": "shared-worker-secret",
        "SMS_TEST_ENCRYPT": "1", "LOG_CHANNEL": "single", "LOG_LEVEL": "info",
    }
    artisan = [binary, "artisan"]
    number = "+8613800138000"
    messages = ("delivered-private-content", "dropped-after-acceptance", f"rate-limited-{backend}")
    run(artisan + ["sms:demo", number, json.dumps({"message": messages[0]}),
                   "--template", "security_notice", "--named-template"], env)
    for message in messages[1:]:
        run(artisan + ["sms:demo", number, message], env)
    wire, jobs = queued_payloads(backend, queue, encrypted=True)
    assert len(jobs) == 3 and all(job.get("encrypted_sms_delivery") for job in jobs)
    assert all(value not in wire for value in (number, *messages, "shared-worker-secret"))
    worker = env | {"SMS_TEST_LISTENER_FAIL": "1"}
    log = Path(env["APP_BASE_PATH"]) / "storage/logs/app.log"
    before = log.stat().st_size if log.exists() else 0
    run(artisan + ["queue:work", backend, "--stop-when-empty", "--tries=3"], worker)
    with log.open("rb") as stream:
        stream.seek(before)
        lines = stream.read().decode().splitlines()
    events = [line for line in lines if "The SMS " in line and ("accepted the submission" in line or "listener failed" in line)]
    assert ["accepted the submission" in line for line in events] == [True, False], events
    assert all(value not in "\n".join(events) for value in (number, *messages, "shared-worker-secret"))
    accepted = [receipts.get(timeout=5)[1]["c"] for _ in messages]
    assert accepted == list(messages), accepted
    assert receipts.empty()
    failure = database_rows(database_container(),
        f"SELECT payload FROM failed_jobs WHERE queue = '{queue}'")
    assert failure.count("encrypted_sms_delivery") == 2 and all(value not in failure for value in (number, *messages))
    print(f"{backend}: encrypted payloads, redacted HTTP event, response loss and unproven HTTP 429 stop without retry", flush=True)


def check_crash_recovery(binary, backend, env, receipts, provider, endpoint):
    db = database_container()
    artisan = [binary, "artisan"]
    checkpoints = (
        ("before-request", "submitting"),
        ("before-receipt", "submitting"),
        ("after-receipt", "accepted"),
    )
    for checkpoint, expected_status in checkpoints:
        queue = f"sms-crash-{checkpoint}-{backend}"
        content = f"crash-{checkpoint}-{backend}"
        marker = Path(env["APP_BASE_PATH"]) / queue
        provider.release_crash_response.clear()
        options = env | {
            "QUEUE_CONNECTION": backend, "DB_QUEUE": queue, "REDIS_QUEUE": queue,
            "DB_QUEUE_RETRY_AFTER": "2", "REDIS_QUEUE_RETRY_AFTER": "2",
            "QUEUE_FAILED_DRIVER": "database-uuids",
            "SMS_DRIVER": "smsbao", "SMS_SMSBAO_ENDPOINT": endpoint,
            "SMS_SMSBAO_USERNAME": "shared-user", "SMS_SMSBAO_API_KEY": "shared-worker-secret",
        }
        run(artisan + ["sms:demo", "+8613800138000", content], options)
        wire, _ = queued_payloads(backend, queue)
        job, delivery_id = queued_ticket(backend, wire)
        job_id = job["uuid"]
        assert delivery_state(binary, env, job_id) is None
        assert delivery_state(binary, env, delivery_id)["status"] == "ready"
        worker = artisan + ["queue:work", backend, "--once", "--timeout=0", "--tries=3"]
        crashing = options.copy()
        if checkpoint == "before-request":
            crashing["SMS_TEST_BEFORE_REQUEST"] = str(marker)
        elif checkpoint == "after-receipt":
            crashing["SMS_TEST_CRASH_READY"] = str(marker)
        with tempfile.TemporaryFile(mode="w+t") as output:
            process = subprocess.Popen(worker, env=crashing, cwd=ROOT, stdout=output, stderr=output)
            try:
                if checkpoint != "before-request":
                    assert receipts.get(timeout=12)[1]["c"] == content
                if checkpoint != "before-receipt":
                    deadline = time.monotonic() + 12
                    while not marker.exists():
                        assert process.poll() is None and time.monotonic() < deadline
                        time.sleep(0.02)
                saved = delivery_state(binary, env, delivery_id)
                assert saved["status"] == expected_status, saved
                assert not any(private in json.dumps(saved) for private in ("shared-worker-secret", content, "13800138000"))
                if checkpoint == "after-receipt":
                    assert saved["submission"]["provider"] == "smsbao"
                if checkpoint == "before-receipt":
                    replay_queue = f"sms-concurrent-{backend}"
                    replay_uuid = replay_on_database(db, job, replay_queue)
                    run(artisan + ["queue:work", "database", "--once", "--tries=3"],
                        options | {"DB_QUEUE": replay_queue})
                    failure = database_rows(db, f"SELECT payload FROM failed_jobs WHERE uuid = '{replay_uuid}'")
                    assert json.loads(failure)["data"]["sms_delivery"]["ticket"]["id"] == delivery_id
                    assert receipts.empty(), "Concurrent replay submitted the SMS again"
                process.kill()
                assert process.wait(timeout=5) == -9
            finally:
                if process.poll() is None:
                    process.kill()
                    process.wait(timeout=5)
                provider.release_crash_response.set()
        time.sleep(3)
        run(worker, options)
        assert receipts.empty(), "The replacement worker submitted the SMS again"
        failed = database_rows(db, f"SELECT COUNT(*) FROM failed_jobs WHERE queue = '{queue}'").strip()
        assert failed == ("0" if checkpoint == "after-receipt" else "1"), failed
        if checkpoint != "after-receipt":
            failed_id = database_rows(db, f"SELECT uuid FROM failed_jobs WHERE queue = '{queue}'").strip()
            assert failed_id == job_id
            run(artisan + ["queue:retry", failed_id], options)
            run(worker, options)
            assert receipts.empty(), "Retrying an unresolved job submitted the SMS again"
            assert database_rows(db, f"SELECT COUNT(*) FROM failed_jobs WHERE queue = '{queue}'").strip() == "1"
        assert delivery_state(binary, env, delivery_id)["status"] == expected_status
        assert delivery_state(binary, env, job_id) is None
        if backend == "database":
            assert database_rows(db, f"SELECT COUNT(*) FROM jobs WHERE queue = '{queue}'").strip() == "0"
        else:
            assert not run(["docker", "exec", os.environ["SMS_DEMO_REDIS_CONTAINER"],
                            "redis-cli", "--raw", "--scan", "--pattern", f"*queues:{queue}*"]).strip()
    print(f"{backend}: SIGKILL before and after saving acceptance, replacement Worker made zero duplicate provider calls", flush=True)


def check_missing_delivery(binary, backend, env, receipts):
    queue = f"sms-missing-{backend}"
    options = env | {
        "QUEUE_CONNECTION": backend, "DB_QUEUE": queue, "REDIS_QUEUE": queue,
        "QUEUE_FAILED_DRIVER": "database-uuids", "SMS_DRIVER": "primary",
        "SMS_ALPHA_TOKEN": ALPHA_TOKEN,
    }
    db = database_container()
    artisan = [binary, "artisan"]
    run(artisan + ["sms:demo", NUMBER, "missing-durable-delivery"], options)
    wire, _ = queued_payloads(backend, queue)
    job, delivery_id = queued_ticket(backend, wire)
    store = options.get("SMS_DELIVERY_STORE") or options["CACHE_STORE"]
    run(artisan + ["cache:forget", f"sms:delivery:{delivery_id}", store], options)
    worker = artisan + ["queue:work", backend, "--once", "--tries=3"]
    run(worker, options)
    run(artisan + ["queue:retry", job["uuid"]], options)
    run(worker, options)
    assert receipts.empty()
    assert delivery_state(binary, env, delivery_id) is None
    failure = database_rows(db, f"SELECT payload FROM failed_jobs WHERE uuid = '{job['uuid']}'")
    assert json.loads(failure)["data"]["sms_delivery"]["ticket"]["id"] == delivery_id
    print(f"{backend}: missing durable cache record blocked original job and manual replay", flush=True)


def check_unsupported_cache(binary, env, receipts):
    queue = "sms-unsupported-cache"
    options = env | {"QUEUE_CONNECTION": "database", "DB_QUEUE": queue, "SMS_DELIVERY_STORE": "array",
                     "SMS_DRIVER": "primary", "SMS_ALPHA_TOKEN": ALPHA_TOKEN}
    result = subprocess.run([binary, "artisan", "sms:demo", NUMBER, "unsupported-cache"],
                            cwd=ROOT, env=options, capture_output=True, text=True, timeout=45)
    assert result.returncode != 0 and "不支持所需的原子更新" in result.stderr, result.stderr
    assert database_rows(database_container(), f"SELECT COUNT(*) FROM jobs WHERE queue = '{queue}'") == "0"
    assert receipts.empty()
    print("array: admission failed before enqueue or provider request", flush=True)


def check_redis_promotion(binary, env, receipts, provider, endpoint):
    queue = "sms-redis-promotion"
    master = os.environ["SMS_DEMO_REDIS_CONTAINER"]
    ip = run(["docker", "inspect", "--format", "{{range .NetworkSettings.Networks}}{{.IPAddress}}{{end}}", master]).strip()
    fixture = run([
        "docker", "run", "--pull", "never", "--rm", "-d", "--tmpfs", "/data:rw,size=64m",
        "-p", "127.0.0.1::6379", "--label", "org.openrust.acceptance.purpose=sms-redis-promotion",
        "redis:8", "redis-server", "--replicaof", ip, "6379",
    ]).strip()
    provider.release_crash_response.clear()
    artisan = [binary, "artisan"]
    options = env | {
        "QUEUE_CONNECTION": "redis", "REDIS_QUEUE": queue, "QUEUE_FAILED_DRIVER": "database-uuids",
        "SMS_DRIVER": "smsbao", "SMS_SMSBAO_ENDPOINT": endpoint,
        "SMS_SMSBAO_USERNAME": "shared-user", "SMS_SMSBAO_API_KEY": "shared-worker-secret",
    }
    worker = artisan + ["queue:work", "redis", "--once", "--timeout=0"]
    try:
        deadline = time.monotonic() + 20
        while "master_link_status:up" not in run(["docker", "exec", fixture, "redis-cli", "INFO", "replication"]):
            assert time.monotonic() < deadline, "Redis replica failed to synchronize"
            time.sleep(0.2)
        content = "crash-before-receipt-redis-promotion"
        run(artisan + ["sms:demo", "+8613800138000", content], options)
        wire, _ = queued_payloads("redis", queue)
        job, delivery_id = queued_ticket("redis", wire)
        deadline = time.monotonic() + 10
        while True:
            try:
                if redis_payload(fixture, queue) == wire:
                    break
            except AssertionError:
                pass
            assert time.monotonic() < deadline, "Replica never received the original job"
            time.sleep(0.05)
        # 将副本与旧主隔离，保留领取前的队列快照。
        run(["docker", "exec", fixture, "redis-cli", "REPLICAOF", ip, "1"])
        with tempfile.TemporaryFile(mode="w+t") as output:
            old = subprocess.Popen(worker, env=options, cwd=ROOT, stdout=output, stderr=output)
            try:
                assert receipts.get(timeout=10)[1]["c"] == content
                assert delivery_state(binary, env, delivery_id)["status"] == "submitting"
                run(["docker", "exec", fixture, "redis-cli", "REPLICAOF", "NO", "ONE"])
                assert redis_payload(fixture, queue) == wire
                key = run(["docker", "exec", fixture, "redis-cli", "--raw",
                           "--scan", "--pattern", f"*queues:{queue}"]).strip()
                address = run(["docker", "port", fixture, "6379/tcp"]).strip()
                promoted = options | {"REDIS_PORT": address.rsplit(":", 1)[-1]}
                run(worker, promoted)
                run(artisan + ["queue:retry", job["uuid"]], promoted)
                run(worker, promoted)
                assert old.poll() is None and receipts.empty()
                provider.release_crash_response.set()
                assert old.wait(timeout=12) == 0
                assert delivery_state(binary, env, delivery_id)["status"] == "accepted"
                run(artisan + ["queue:retry", job["uuid"]], promoted)
                run(worker, promoted)
                assert receipts.empty()
                # 模拟迁移未保留 Redis 数据，只恢复导出的原始任务。
                redis = ["docker", "exec", fixture, "redis-cli", "--raw"]
                assert run(redis + ["FLUSHDB", "SYNC"]).strip() == "OK"
                assert run(redis + ["DBSIZE"]).strip() == "0"
                assert run(redis + ["RPUSH", key, wire.strip()]).strip() == "1"
                run(worker, promoted)
                assert receipts.empty()
                assert run(redis + ["LLEN", key]).strip() == "0"
            finally:
                provider.release_crash_response.set()
                if old.poll() is None:
                    old.kill()
                    old.wait(timeout=5)
        print("redis: stale replica promotion and replay into empty Redis sent zero duplicate provider requests", flush=True)
    finally:
        run(["docker", "stop", fixture])


def main():
    driver, database_url = database_settings()
    binary = str(Path(sys.argv[1]).resolve())
    requests = Queue()
    with tempfile.TemporaryDirectory(prefix="openrust-sms-app-") as root:
        if driver == "sqlite":
            os.environ["SMS_SQLITE_PATH"] = str(Path(root) / "database.sqlite")
        aliyun_receipts = Queue()
        with MAKE_SERVER(0, lambda *receipt: requests.put(receipt)) as server, provider_server(aliyun_receipts) as aliyun:
            thread = Thread(target=server.serve_forever)
            thread.start()
            aliyun_thread = Thread(target=aliyun.serve_forever)
            aliyun_thread.start()
            origin = f"http://127.0.0.1:{server.server_port}"
            aliyun_endpoint = f"http://127.0.0.1:{aliyun.server_port}"
            env = dict(os.environ) | {
                "APP_BASE_PATH": root,
                "APP_STORAGE_PATH": str(Path(root) / "storage"),
                "APP_ENV": "local",
                "CACHE_STORE": os.environ.get("CACHE_STORE", "file"),
                "DB_CONNECTION": driver,
                "DB_URL": database_url or "",
                "DB_DATABASE": os.environ.get("SMS_SQLITE_PATH", "acceptance_fixture"),
                "REDIS_HOST": "127.0.0.1",
                "REDIS_PORT": os.environ.get("SMS_DEMO_REDIS_PORT", "1"),
                "REDIS_DB": "0",
                "SMS_ALPHA_URL": f"{origin}/alpha",
                "SMS_BETA_URL": f"{origin}/beta",
            }
            print(f"SMS Worker database={driver} cache={env.get('CACHE_STORE')}", flush=True)
            env.pop("REDIS_URL", None)
            if driver == "sqlite":
                env.pop("DB_URL", None)
            try:
                if os.environ.get("TEST_SMS_DATABASE_ONLY") == "1":
                    env["REDIS_PORT"] = "1"
                    check_backend(binary, "database", env, requests)
                    check_unsupported_cache(binary, env, requests)
                    check_hardened_worker(binary, "database", env, aliyun_receipts, aliyun_endpoint)
                    check_crash_recovery(binary, "database", env, aliyun_receipts, aliyun, aliyun_endpoint)
                    check_missing_delivery(binary, "database", env, requests)
                    check_vonage(binary, "database", env, aliyun_receipts, aliyun_endpoint)
                    assert not (Path(env["APP_STORAGE_PATH"]) / "framework" / "sms-deliveries").exists()
                    return
                check_backend(binary, "database", env, requests)
                check_backend(binary, "redis", env, requests)
                check_unsupported_cache(binary, env, requests)
                for backend in ("database", "redis"):
                    check_aliyun(binary, backend, env, aliyun_receipts, aliyun_endpoint)
                    check_local_providers(binary, backend, env, aliyun_receipts, aliyun_endpoint)
                    check_named_profiles(binary, backend, env, aliyun_receipts, aliyun_endpoint)
                    check_log_default(binary, backend, env)
                for backend in ("database", "redis"):
                    check_hardened_worker(binary, backend, env, aliyun_receipts, aliyun_endpoint)
                    check_crash_recovery(binary, backend, env, aliyun_receipts, aliyun, aliyun_endpoint)
                for backend in ("database", "redis"):
                    check_vonage(binary, backend, env, aliyun_receipts, aliyun_endpoint)
                    check_missing_delivery(binary, backend, env, requests)
                if (env.get("SMS_DELIVERY_STORE") or env["CACHE_STORE"]) != "redis":
                    check_redis_promotion(binary, env, aliyun_receipts, aliyun, aliyun_endpoint)
                assert not (Path(env["APP_STORAGE_PATH"]) / "framework" / "sms-deliveries").exists()
                if driver == "sqlite":
                    header = Path(env["DB_DATABASE"]).read_bytes()[:100]
                    version = int.from_bytes(header[96:100], "big")
                    assert version >= 3_054_001, version
                    print(f"SQLite last writer {version // 1_000_000}.{version // 1_000 % 1_000}.{version % 1_000}", flush=True)
            finally:
                aliyun.shutdown()
                aliyun_thread.join()
                server.shutdown()
                thread.join()


if __name__ == "__main__":
    main()
