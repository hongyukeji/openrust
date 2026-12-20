"""两台主机分别运行 produce / takeover；只使用本次验收独占的空数据库和私有测试桶。"""

import argparse
import hashlib
import hmac
import http.client
import json
import os
from pathlib import Path
import runpy
import subprocess
import tempfile
from urllib.parse import urlsplit
from uuid import UUID


ROOT = Path(__file__).resolve().parents[2]
topology = runpy.run_path(str(ROOT / "tests/webhooks/topology_acceptance.py"))


def check_private(env, identifier):
    endpoint = urlsplit(env["AWS_ENDPOINT"])
    bucket = env["AWS_BUCKET"]
    scope = hashlib.sha256(topology["ATTACHMENT_SCOPE"].encode()).hexdigest()
    key = f"webhook-client/{scope}/{UUID(identifier)}.multipart"
    host = endpoint.hostname
    if env["AWS_USE_PATH_STYLE_ENDPOINT"] == "true":
        key = f"{bucket}/{key}"
    else:
        host = f"{bucket}.{host}"
    client = http.client.HTTPSConnection if endpoint.scheme == "https" else http.client.HTTPConnection
    connection = client(host, endpoint.port, timeout=15)
    try:
        connection.request("GET", "/" + key)
        response = connection.getresponse()
        assert response.status == 403, f"匿名读取未明确拒绝：{response.status}"
    finally:
        connection.close()


def exercise(binary, phase, run_id, root):
    if os.environ.get("TEST_WEBHOOK_DISPOSABLE") != "1":
        raise SystemExit("需要独占且可销毁的验收环境：TEST_WEBHOOK_DISPOSABLE=1")
    env = os.environ.copy()
    for key in ("DB_URL", "DB_CONNECTION", "REDIS_URL", "APP_KEY", "AWS_ENDPOINT", "AWS_BUCKET",
                "AWS_DEFAULT_REGION", "AWS_ACCESS_KEY_ID", "AWS_SECRET_ACCESS_KEY"):
        if not env.get(key):
            raise SystemExit(f"缺少 {key}")
    endpoint = urlsplit(env["AWS_ENDPOINT"])
    if (not endpoint.hostname or endpoint.username or endpoint.password or endpoint.path not in ("", "/")
            or endpoint.query or endpoint.fragment or not (endpoint.scheme == "https" or
            (endpoint.scheme == "http" and endpoint.hostname == "127.0.0.1"))):
        raise SystemExit("对象存储须为 HTTPS 服务根地址，本地回环夹具除外")
    if env["DB_CONNECTION"] not in ("pgsql", "mysql"):
        raise SystemExit("需要独立 MySQL 或 PostgreSQL 验收库")
    port, = topology["reserve_ports"](1)
    prefix = f"peer-{run_id}:"
    secret = topology["routes"]["SECRET"]
    env |= {
        "APP_BASE_PATH": str(root), "APP_HOST": "127.0.0.1", "APP_PORT": str(port),
        "APP_URL": f"http://127.0.0.1:{port}", "APP_ENV": "testing", "APP_DEBUG": "false",
        "APP_SUPPORTED_LOCALES": "", "APP_DISABLED_RUNNERS": "queue,schedule",
        "APP_CONFIG_CACHE": str(root / "config.json"), "APP_ROUTES_CACHE": str(root / "routes.json"),
        "SESSION_DRIVER": "array", "CACHE_STORE": "redis", "CACHE_PREFIX": prefix + "cache:",
        "REDIS_PREFIX": prefix, "REDIS_CACHE_DB": "0", "QUEUE_CONNECTION": "redis",
        "FIXTURE_RECOVERY_QUEUE": "redis", "FIXTURE_SEND_QUEUE": "redis",
        "FIXTURE_SPATIE_SECRET": secret, "FIXTURE_STANDARD_SECRET": topology["routes"]["STANDARD"],
        "FIXTURE_ATTACHMENT_DISK": "s3", "FILESYSTEM_LOCAL_ROOT": str(root / "private"),
        "AWS_USE_PATH_STYLE_ENDPOINT": env.get("AWS_USE_PATH_STYLE_ENDPOINT", "true"),
    }
    body = str(run_id).encode()
    attachment = topology["ATTACHMENT"].replace(b"stored", body)

    def artisan(*args, **extra):
        result = subprocess.run([str(binary), "artisan", *args], env=env | extra,
                                capture_output=True, text=True, timeout=60)
        if result.returncode:
            raise RuntimeError(f"{args[0]} 失败，退出码 {result.returncode}")
        return result.stdout

    if phase == "produce":
        artisan("migrate", "--force")
        helpers = topology["http_helpers"]
        with (root / "http.log").open("w+") as log:
            process = helpers["serve"](binary, env | {"FIXTURE_CRASH_AFTER_DURABLE_COMMIT": "1"}, log)
            try:
                for route, content, media in [("attachment-disk", attachment, "multipart/form-data; boundary=disk"),
                                              ("recovery", body, "application/octet-stream")]:
                    connection = http.client.HTTPConnection("127.0.0.1", port, timeout=30)
                    try:
                        connection.request("POST", "/api/package/" + route, content, {
                            "Content-Type": media, "Signature": hmac.new(secret.encode(), content, hashlib.sha256).hexdigest(),
                        })
                        try:
                            response = connection.getresponse()
                        except (http.client.RemoteDisconnected, ConnectionResetError):
                            assert route == "recovery" and process.wait(timeout=10) == 80
                        else:
                            assert route == "attachment-disk" and response.status == 200
                    finally:
                        connection.close()
            finally:
                if process.poll() is None:
                    helpers["stop"](process)
        print(f"{run_id}: 私有附件已登记，接收进程在事务提交后退出。")
        return

    sweep = ("webhook-client:recover", "--scope=" + topology["RECOVERY_SCOPE"], "--limit=1")
    assert "已派发 1 条" in artisan(*sweep)
    for driver, queue, expected in [("database", "webhook-receipts", attachment), ("redis", "webhook-recovery", body)]:
        marker = root / f"{driver}.json"
        artisan("queue:work", driver, "--queue=" + queue, "--once", "--tries=1",
                WEBHOOK_TEST_RECEIPT_OUTPUT=str(marker))
        record = json.loads(marker.read_text())
        assert bytes(record["body"]) == expected
        if driver == "database":
            assert bytes(record["attachments"]["files"]["0"]["bytes"]) == b"\x00\xffsample"
            check_private(env, record["id"])
            print(f"{run_id}: 私有附件 {record['id']} 跨进程读取及匿名拒绝通过。")
    assert "可派发 0 条" in artisan(*sweep, "--pretend")
    assert not list(root.rglob("*.multipart"))
    print(f"{run_id}: Redis 恢复派发、独立 Worker 与积压复核通过。")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("phase", choices=["produce", "takeover"])
    parser.add_argument("run_id", type=UUID)
    args = parser.parse_args()
    (ROOT / "target/tmp").mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=ROOT / "target/tmp", prefix="webhook-peer-") as directory:
        exercise(args.binary.resolve(strict=True), args.phase, args.run_id, Path(directory))
