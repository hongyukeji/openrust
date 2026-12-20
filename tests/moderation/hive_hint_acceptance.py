"""真实 HTTP、Artisan、独立 Worker 验收 Hive 的无签名点播查单提示。"""

import argparse
import hashlib
from contextlib import closing
import http.server
import json
import os
from pathlib import Path
import runpy
import socket
import sqlite3
import subprocess
import tempfile
import threading
import time
from urllib.parse import urlsplit


ROOT = Path(__file__).resolve().parents[2]
INGRESS = runpy.run_path(str(ROOT / "tests/support/moderation_callback_ingress.py"))
HIVE = runpy.run_path(str(ROOT / "tests/moderation/hive_video_acceptance.py"))
DATABASE, HTTP, VIDEO = (HIVE[key] for key in ("DATABASE", "HTTP", "VIDEO"))
HINT_QUEUE = "moderation-hive-fixture"
PATH = "/api/drivers/moderation/hive-video-hint"
PRIVATE = "hint-body-confidential-canary"


def exercise(binary, driver, url, root, storage_env, storage, *, expire_after_enqueue=False,
             duplicate_after_enqueue=False, tombstone_after_enqueue=False, before_write=None):
    first, _, original, _ = VIDEO["versioned_clips"](root, storage)
    vendor = http.server.ThreadingHTTPServer(("127.0.0.1", 0), HIVE["Supplier"])
    vendor.storage = urlsplit(storage_env["AWS_ENDPOINT"])
    vendor.calls, vendor.mode, vendor.lock = [], "accepted", threading.Lock()
    vendor.summary_calls, vendor.query_mode = [], "finished"
    vendor.project, vendor.token, vendor.video_model = HIVE["PROJECT"], HIVE["TOKEN"], "CATEGORIZATION"
    vendor.expected_callback = (f"https://{INGRESS['HOST']}{PATH}"
                                if os.environ.get("TEST_MODERATION_CALLBACK_NGINX") else HIVE["CALLBACK"])
    thread = threading.Thread(target=vendor.serve_forever, daemon=True)
    thread.start()
    with socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        port = listener.getsockname()[1]
    db = root / "hints.sqlite"
    if driver == "sqlite":
        db.touch()
        os.environ["SMS_SQLITE_PATH"] = str(db)
    mount = root / "credentials"
    mount.mkdir(mode=0o700)
    descriptor = os.open(mount / "hive-video.r1.json", os.O_CREAT | os.O_EXCL | os.O_WRONLY, 0o400)
    with os.fdopen(descriptor, "w") as file:
        json.dump({"video_token": HIVE["TOKEN"]}, file)

    env = os.environ | storage_env | {
        "APP_BASE_PATH": str(root), "APP_ENV": "testing", "APP_DEBUG": "false",
        "APP_HOST": "127.0.0.1", "APP_PORT": str(port), "APP_SUPPORTED_LOCALES": "",
        "APP_KEY": "base64:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=",
        "APP_CONFIG_CACHE": str(root / "config.json"), "APP_ROUTES_CACHE": str(root / "routes.json"),
        "CACHE_STORE": "file", "SESSION_DRIVER": "array", "APP_DISABLED_RUNNERS": "queue,schedule",
        "DRIVER_HTTP": "1", "DB_CONNECTION": driver, "QUEUE_CONNECTION": "database",
        "DB_DATABASE": str(db) if driver == "sqlite" else "acceptance_fixture",
        "MODERATION_CREDENTIAL_DIRECTORY": str(mount),
        "MODERATION_FIXTURE_HIVE_VIDEO": f"http://127.0.0.1:{vendor.server_port}",
        "MODERATION_FIXTURE_HIVE_CALLBACK": vendor.expected_callback,
        "MODERATION_FIXTURE_HIVE_VIDEO_QUERY": "v1-task-summary",
        "MODERATION_FIXTURE_DURABLE_VIDEO_PROFILE": "hive-videos",
        "MODERATION_CALLBACK_FIXTURE_HIVE": "1", "MODERATION_FIXTURE_RECOVERY_QUEUE": "database",
        "AWS_TEMPORARY_URL": VIDEO["ORIGIN"], "MODERATION_FIXTURE_IMAGE_ORIGIN": VIDEO["ORIGIN"],
    }
    if url:
        env["DB_URL"] = url
    else:
        env.pop("DB_URL", None)

    def artisan(*tokens):
        result = subprocess.run([str(binary), "artisan", *tokens], env=env,
                                capture_output=True, text=True, timeout=35)
        assert all(secret not in result.stdout + result.stderr for secret in (PRIVATE, HIVE["TOKEN"]))
        assert result.returncode == 0, result.stdout + result.stderr
        return result.stdout

    def review(command, value, tenant="tenant"):
        return json.loads(artisan("drivers:moderation-review", command, "app", tenant, value))

    def sql(query):
        if driver == "sqlite":
            with closing(sqlite3.connect(db)) as connection, connection:
                return "\n".join("\t".join(map(str, row)) for row in connection.execute(query))
        return DATABASE["database_rows"](DATABASE["database_container"](), query).strip()

    def notify(*, project=HIVE["PROJECT"], task=HIVE["TASK"], signature=None,
               status=202, extra="", array=False):
        data = [task, project] if array else {
            "id": task, "project_id": project,
            "status": [{"review": "Allow", "transcript": PRIVATE + extra}],
        }
        body = json.dumps(data).encode()
        headers = {"Accept": "application/json", "Content-Type": "application/json"}
        if signature is not None:
            headers["Signature"] = signature
        connection = open_callback()
        try:
            connection.request("POST", PATH, body, headers=headers)
            response = connection.getresponse()
            actual = response.read()
            assert response.status == status, (response.status, status, actual[:220])
            assert PRIVATE.encode() not in actual
            if status == 202:
                assert json.loads(actual) == {"message": "accepted"}
        finally:
            connection.close()

    try:
        artisan("migrate", "--force")
        artisan("config:cache")
        artisan("route:cache")
        assert HIVE["TOKEN"] not in (root / "config.json").read_text()
        intent = json.loads(artisan("drivers:moderation-review", "stage", "app", "tenant", "hint-original", first))
        foreign = json.loads(artisan("drivers:moderation-review", "stage", "app", "other", "hint-foreign", first))
        expected = {"state": "Submitted", "task": HIVE["TASK"]}
        foreign_submission = review("submit", foreign["id"], tenant="other")["submission"]
        assert foreign_submission == expected, foreign_submission
        with (root / "http.log").open("w+") as log, INGRESS["callback_ingress"](root, port) as open_callback:
            app = HTTP["serve"](binary, env | {"MODERATION_FIXTURE_HIVE_VIDEO": "http://127.0.0.1:1"}, log)
            try:
                notify()
                assert sql("SELECT COUNT(*) FROM webhook_hints") == "0"
                assert vendor.summary_calls == []
                submitted = review("submit", intent["id"])
                assert submitted["submission"] == expected, submitted["submission"]
                if before_write:
                    notify()
                    gate = root / "hint-gate"
                    gate.mkdir()
                    clock = {"sqlite": "unixepoch()", "pgsql": "floor(extract(epoch from statement_timestamp()))::bigint",
                             "mysql": "unix_timestamp()"}[driver]
                    retry = before_write in ("retry-expiry", "retry-backoff")
                    if retry:
                        (gate / "pause-retry").touch()
                    if before_write in ("expiry", "retry-expiry"):
                        sql(f"UPDATE webhook_hints SET expires_at={clock}+5")
                    worker = subprocess.Popen([str(binary), "artisan", "queue:work", "database",
                                               f"--queue={HINT_QUEUE}", "--once"],
                                              env=env | {"MODERATION_HINT_WRITE_GATE": str(gate)},
                                              stdout=log, stderr=log)
                    try:
                        deadline = time.monotonic() + 15
                        while not (gate / "write-0").exists():
                            assert worker.poll() is None and time.monotonic() < deadline, "未进入提示写入"
                            time.sleep(0.02)
                        assert sql("SELECT status FROM webhook_hints") == "running"
                        if retry:
                            sql(f"UPDATE moderation_reviews SET version=version+1 WHERE id='{intent['id']}'")
                            (gate / "resume-0").touch()
                            while not (gate / "write-1").exists():
                                assert worker.poll() is None and time.monotonic() < deadline, "未进入版本重试"
                                time.sleep(0.02)
                        if before_write in ("expiry", "retry-expiry"):
                            while (remaining := int(sql(f"SELECT expires_at - {clock} FROM webhook_hints"))) > 0:
                                assert time.monotonic() < deadline
                                time.sleep(0.1)
                            assert remaining == 0, "未命中提示到期秒"
                        elif before_write == "retry-backoff":
                            backoff = int(sql(f"SELECT {clock}")) + 180
                            sql(f"UPDATE moderation_checks SET available_at={backoff},provider_retry_at={backoff} "
                                f"WHERE review_id='{intent['id']}'")
                        elif before_write == "version":
                            sql(f"UPDATE moderation_reviews SET version=version+1 WHERE id='{intent['id']}'")
                        else:
                            sql("UPDATE moderation_checks SET remote_task_id='8069a216-a581-43ab-8440-3b642a8f169d' "
                                f"WHERE review_id='{intent['id']}'")
                        (gate / ("resume-1" if retry else "resume-0")).touch()
                        assert worker.wait(timeout=15) == 0
                    finally:
                        if worker.poll() is None:
                            worker.kill()
                            worker.wait(timeout=5)
                    after = review("find", intent["id"])
                    applied = before_write in ("version", "retry-backoff")
                    assert len(list(gate.glob("write-*"))) == (2 if retry or applied else 1)
                    assert sql("SELECT status FROM webhook_hints") == ("completed" if applied else "ignored")
                    if applied:
                        assert after["lookup_hint"] == sql("SELECT id FROM webhook_hints")
                        if before_write == "retry-backoff":
                            assert after["next_query_at"] == backoff
                        else:
                            assert after["next_query_at"] < submitted["next_query_at"]
                    else:
                        assert after["lookup_hint"] is None and after["next_query_at"] == submitted["next_query_at"]
                    assert after["query_attempts"] == 0 and vendor.summary_calls == []
                    assert review("find", foreign["id"], tenant="other")["lookup_hint"] is None
                    assert sql("SELECT COUNT(*) FROM failed_jobs") == "0"
                    return
                if expire_after_enqueue or duplicate_after_enqueue:
                    notify()
                    assert sql("SELECT status FROM webhook_hints") == "pending"
                    if expire_after_enqueue:
                        sql(f"UPDATE moderation_reviews SET deadline_at = 1 WHERE id = '{intent['id']}'")
                    else:
                        duplicate = json.loads(
                            artisan("drivers:moderation-review", "stage", "app", "tenant", "hint-duplicate", first))
                        second = review("submit", duplicate["id"])
                        assert second["submission"] == expected, second["submission"]
                    artisan("queue:work", "database", f"--queue={HINT_QUEUE}", "--once")
                    assert sql("SELECT status FROM webhook_hints") == "ignored"
                    after = review("find", intent["id"])
                    assert after["lookup_hint"] is None and after["query_attempts"] == 0
                    assert after["next_query_at"] == submitted["next_query_at"]
                    if duplicate_after_enqueue:
                        other = review("find", duplicate["id"])
                        assert other["lookup_hint"] is None and other["query_attempts"] == 0
                        assert other["next_query_at"] == second["next_query_at"]
                    assert review("find", foreign["id"], tenant="other")["lookup_hint"] is None
                    assert vendor.summary_calls == []
                    assert sql("SELECT COUNT(*) FROM failed_jobs") == "0"
                    return
                notify(project=HIVE["PROJECT"] + 1)
                notify(task="8069a216-a581-43ab-8440-3b642a8f169d")
                notify(task="wrong-shape")
                notify(array=True)
                notify(signature="", status=500)
                notify(signature="fake-signature", status=500)
                notify(extra="x" * 4096, status=413)
                assert sql("SELECT COUNT(*) FROM webhook_hints") == "0"
                notify()
                notify()
                assert sql("SELECT COUNT(*) FROM webhook_hints") == "2"
                assert sql("SELECT COUNT(*) FROM webhook_calls") == "0"
                assert sql("SELECT COUNT(*) FROM webhook_hints "
                           f"WHERE task_id = '{intent['id']}' AND status = 'pending'") == "2"
                serialized = sql("SELECT payload FROM jobs ORDER BY id")
                assert PRIVATE not in serialized and HIVE["TASK"] not in serialized
                assert sql("SELECT COUNT(*) FROM webhook_verification_audits "
                           "WHERE classification = 'verified'") == "0"
                if tombstone_after_enqueue:
                    profile = submitted["profile"]
                    scope = sql(f"SELECT scope_key FROM moderation_reviews WHERE id='{intent['id']}'")
                    identity = "\n".join([scope, profile["driver"], profile["account"], HIVE["TASK"]])
                    tombstone = hashlib.sha256(identity.encode()).hexdigest()
                    sql("INSERT INTO moderation_video_tombstones (id,scope_key,expires_at) "
                        f"VALUES ('{tombstone}','{scope}',4102444800)")
                    artisan("queue:work", "database", f"--queue={HINT_QUEUE}", "--once")
                    assert sql("SELECT status FROM webhook_hints ORDER BY status").splitlines() == ["ignored", "pending"]
                    blocked = review("find", intent["id"])
                    assert blocked["lookup_hint"] is None and blocked["query_attempts"] == 0
                    assert blocked["next_query_at"] == submitted["next_query_at"] and vendor.summary_calls == []
                    sql(f"UPDATE moderation_video_tombstones SET expires_at=1 WHERE id='{tombstone}'")
                else:
                    artisan("queue:work", "database", f"--queue={HINT_QUEUE}", "--once")
                artisan("queue:work", "database", f"--queue={HINT_QUEUE}", "--once")
                after = review("find", intent["id"])
                assert after["lookup_hint"] and after["callback_receipt"] is None
                assert after["next_query_at"] < submitted["next_query_at"] and after["query_attempts"] == 0
                assert after["decision"] is None and vendor.summary_calls == []
                assert sql("SELECT status, COUNT(*) FROM webhook_hints GROUP BY status ORDER BY status") == (
                    "completed\t1\nignored\t1")
                notify()
                assert sql("SELECT COUNT(*) FROM webhook_hints") == "2"
                artisan("schedule:run")
                artisan("queue:work", "database", "--queue=moderation-recovery", "--once")
                final = review("find", intent["id"])
                assert final["lookup_hint"] == after["lookup_hint"] and final["callback_receipt"] is None
                assert final["query_attempts"] == 1 and final["query_failure"] == "incomplete_coverage"
                assert final["decision"] is None and vendor.summary_calls == [0]
                assert review("find", foreign["id"], tenant="other")["lookup_hint"] is None
                notify()
                for _ in range(6):
                    notify(task="other-shape")
                notify(status=429)
                assert sql("SELECT COUNT(*) FROM webhook_calls") == "0"
                assert sql("SELECT COUNT(*) FROM webhook_hints") == "2"
                assert vendor.summary_calls == [0]
            finally:
                HTTP["stop"](app)
            log.seek(0)
            trace = log.read()
            assert PRIVATE not in trace and HIVE["TOKEN"] not in trace
        assert vendor.calls == [(first, original)] * 2
    finally:
        vendor.shutdown()
        vendor.server_close()
        thread.join(timeout=5)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    changes = parser.add_mutually_exclusive_group()
    changes.add_argument("--before-write", choices=("expiry", "version", "replacement", "retry-expiry", "retry-backoff"),
                         help="在提示更新语句执行前制造竞争")
    changes.add_argument("--expire-after-enqueue", action="store_true", help="验证排队后审核过期的提示状态")
    changes.add_argument("--duplicate-after-enqueue", action="store_true", help="验证排队后同账号新增重号任务")
    changes.add_argument("--tombstone-after-enqueue", action="store_true", help="验证清理标记在两次提示消费之间过期")
    args = parser.parse_args()
    driver, url = DATABASE["database_settings"]()
    with tempfile.TemporaryDirectory(dir=ROOT / "target/tmp", prefix="moderation-hive-hint-") as root, \
            VIDEO["VIDEO"]["OBJECTS"]["TOPOLOGY"]["object_storage"](True) as (env, storage):
        exercise(args.binary.resolve(), driver, url, Path(root), env, storage,
                 expire_after_enqueue=args.expire_after_enqueue,
                 duplicate_after_enqueue=args.duplicate_after_enqueue,
                 tombstone_after_enqueue=args.tombstone_after_enqueue, before_write=args.before_write)
    if args.before_write:
        print(f"{driver} 的 Hive 提示写入前竞争 {args.before_write} 通过")
    elif args.expire_after_enqueue:
        print(f"{driver}: Hive 审核过期后提示由独立 Worker 忽略")
    elif args.duplicate_after_enqueue:
        print(f"{driver} 的 Hive 同账号任务重号后，独立 Worker 忽略提示并保留两条审核的原查单时间")
    elif args.tombstone_after_enqueue:
        print(f"{driver} 的 Hive 提示在清理标记有效时被忽略，过期后恢复提前查单")
    else:
        print(f"{driver}: Hive 无签名提示、限流、认证查单通过实际 HTTP、Artisan 和独立 Worker")
