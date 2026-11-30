"""使用独立应用验收 Webhook 只读积压预览。"""

import argparse
from contextlib import closing
import hashlib
import json
import os
from pathlib import Path
import sqlite3
import subprocess
import tempfile
import time


def verify_receive(artisan, database, snapshot, now, scope, other_scope):
    cases = [
        ("ready", "acceptance", scope, now - 60, None, None, None, 0),
        ("retry", "acceptance", scope, now - 45, now - 1, None, None, 1),
        ("next", "acceptance", scope, now - 30, None, None, None, 0),
        ("leased", "acceptance", scope, now - 120, None, now + 3600, None, 0),
        ("completed", "acceptance", scope, now - 150, None, None, now - 1, 0),
        ("exhausted", "acceptance", scope, now - 180, now - 1, None, None, 0),
        ("other", "other", other_scope, now - 210, None, None, None, 0),
    ]
    with closing(sqlite3.connect(database)) as db, db:
        db.executemany("""
            insert into webhook_calls
            (id, scope, scope_key, name, revision, url, method, headers, raw_body,
             created_at, processing_until, processed_at)
            values (?, ?, ?, 'fixture', 'v1', 'http://localhost/', 'POST', '{}', '', ?, ?, ?)
            """, [(key, name, scope_key, now, lease, completed)
                  for key, name, scope_key, _, _, lease, completed, _ in cases])
        db.executemany("""
            insert into webhook_dispatch_intents
            (call_id, scope_key, route, available_at, enqueued_at, processing_requeues_left)
            values (?, ?, '{}', ?, ?, ?)
            """, [(key, scope_key, ready_at, enqueued, retry_budget)
                  for key, _, scope_key, ready_at, enqueued, _, _, retry_budget in cases])

    before = snapshot()
    for name, limit, count, oldest, has_more in (
        ("acceptance", 2, 2, now - 60, True),
        ("acceptance", 3, 3, now - 60, False),
        ("empty", 3, 0, None, False),
    ):
        args = ("webhook-client:recover", f"--scope={name}", f"--limit={limit}", "--pretend")
        report = json.loads(artisan(*args, "--backlog"))
        assert report == dict(ready=count, oldest_ready_at=oldest, has_more=has_more), report
        assert snapshot() == before
        preview = artisan(*args)
        assert f"可派发 {count} 条 Webhook 接收记录" in preview, preview
        assert snapshot() == before
    error = artisan("webhook-client:recover", "--scope=acceptance", "--backlog", succeeds=False)
    assert "--pretend" in error, error
    assert snapshot() == before
    print("PASS 接收预演按范围只读统计待补派记录。")


def verify(binary, receive=False):
    temporary = Path(__file__).resolve().parents[1] / "target/tmp"
    temporary.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=temporary, prefix="webhook-backlog-") as folder:
        database = Path(folder) / "backlog.sqlite"
        database.touch()
        env = {key: value for key, value in os.environ.items() if not key.startswith(
            ("APP_", "DB_", "CACHE_", "QUEUE_", "LOG_", "NEW_RELIC_", "OTEL_")
        )}
        env.update(APP_BASE_PATH=folder, APP_ENV="production", APP_LOCALE="en",
                   APP_FALLBACK_LOCALE="en", CACHE_STORE="array", LOG_CHANNEL="stderr",
                   DB_CONNECTION="sqlite", DB_DATABASE=str(database), QUEUE_CONNECTION="unavailable-fixture",
                   APP_KEY="base64:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=")

        def artisan(*args, succeeds=True):
            result = subprocess.run([binary, "artisan", "--no-ansi", *args], cwd=folder, env=env,
                                    capture_output=True, encoding="utf-8", timeout=60)
            assert (result.returncode == 0) == succeeds, result.stdout + result.stderr
            if not succeeds:
                return result.stderr
            return result.stdout

        artisan("migrate", "--force")
        now = int(time.time())
        scope = hashlib.sha256(b"acceptance").hexdigest()
        other_scope = hashlib.sha256(b"other").hexdigest()
        rows = [
            ("ready", scope, "pending", now - 60, now + 3600, None, None),
            ("expired", scope, "pending", now - 30, now - 1, None, now + 3600),
            ("running-expired", scope, "running", now - 45, now + 3600, now - 1, None),
            ("running-active", scope, "running", now - 120, now + 3600, now + 3600, None),
            ("wake-reserved", scope, "pending", now - 150, now + 3600, None, now + 3600),
            ("other", other_scope, "pending", now - 180, now + 3600, None, None),
        ]
        with closing(sqlite3.connect(database)) as db, db:
            db.executemany("""
                insert into webhook_deliveries
                (id, scope_key, snapshot, digest, state, maximum_tries, timeout_seconds,
                 available_at, deadline, lease_until, next_wake_at)
                values (?, ?, 'private-snapshot', 'digest', ?, 3, 10, ?, ?, ?, ?)
                """, rows)

        def snapshot():
            with closing(sqlite3.connect(database)) as db:
                return tuple(db.iterdump())

        before = snapshot()
        for name, limit, count, oldest, has_more in (
            ("acceptance", 2, 2, now - 60, True),
            ("acceptance", 3, 3, now - 60, False),
            ("empty", 3, 0, None, False),
        ):
            args = ("webhook-server:recover", f"--scope={name}", f"--limit={limit}", "--pretend")
            report = json.loads(artisan(*args, "--backlog"))
            assert report == dict(candidates=count, oldest_available_at=oldest, has_more=has_more), report
            assert snapshot() == before
            preview = artisan(*args)
            payload, = [line[line.index("{"):] for line in preview.splitlines() if "{" in line]
            report = json.loads(payload)
            assert report == dict(candidates=count, queued=0, retired=0, skipped=0, failed=0), report
            assert snapshot() == before
        error = artisan("webhook-server:recover", "--scope=acceptance", "--backlog", succeeds=False)
        assert "--pretend" in error, error
        assert snapshot() == before

        if receive:
            verify_receive(artisan, database, snapshot, now, scope, other_scope)
        before_recovery = snapshot()
        env["QUEUE_CONNECTION"] = "database"
        error = artisan("webhook-server:recover", "--scope=acceptance", succeeds=False)
        assert "delivery.policy" in error, error
        assert snapshot() == before_recovery
    print("PASS 出站预演只读返回候选，实际恢复要求应用注册投递策略。")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=lambda value: Path(value).resolve(strict=True))
    parser.add_argument("--receive", action="store_true", help="验证同时启用了 webhook-client 的应用")
    args = parser.parse_args()
    verify(args.binary, receive=args.receive)
