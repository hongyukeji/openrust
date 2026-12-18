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


def verify_receive(artisan, insert, snapshot, now, scope, other_scope):
    cases = [
        ("ready", "acceptance", scope, now - 60, None, None, None, 0),
        ("retry", "acceptance", scope, now - 45, now - 1, None, None, 1),
        ("next", "acceptance", scope, now - 30, None, None, None, 0),
        ("leased", "acceptance", scope, now - 120, None, now + 3600, None, 0),
        ("completed", "acceptance", scope, now - 150, None, None, now - 1, 0),
        ("exhausted", "acceptance", scope, now - 180, now - 1, None, None, 0),
        ("other", "other", other_scope, now - 210, None, None, None, 0),
    ]
    insert("""
        insert into webhook_calls
        (id, scope, scope_key, name, revision, url, method, headers, raw_body,
         created_at, updated_at, processing_until, processed_at)
        values (?, ?, ?, 'fixture', 'v1', 'http://localhost/', 'POST', '{}', '', ?, ?, ?, ?)
        """, [(key, name, scope_key, now, now, lease, completed)
              for key, name, scope_key, _, _, lease, completed, _ in cases])
    insert("""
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

    receipt = "00000000-0000-0000-0000-000000000001"
    private_marker = "fixture-private-exception"
    insert("""
        insert into webhook_calls
        (id, scope, scope_key, name, revision, url, method, headers, raw_body, created_at, updated_at, exception)
        values (?, 'acceptance', ?, 'fixture', 'v1', 'http://localhost/', 'POST', '{}', '', ?, ?, ?)
        """, [(receipt, scope, now, now, private_marker)])
    insert("""
        insert into webhook_processing_attempts
        (id, call_id, generation, started_at, finished_at, outcome)
        values (?, ?, ?, ?, ?, ?)
        """, [
            ("inspect-first", receipt, 1, now - 30, now - 20, "expired"),
            ("inspect-second", receipt, 2, now - 10, now - 1, "failed"),
        ])
    before = snapshot()
    args = ("webhook-client:inspect", receipt)
    raw = artisan(*args, "--scope=acceptance")
    summary = json.loads(raw)
    assert summary["id"] == receipt and summary["state"] == "failed", summary
    assert summary["has_exception"] is True and private_marker not in raw, raw
    assert snapshot() == before
    for options, expected in (
        (("--scope=acceptance", "--limit=1"), dict(
            data=[dict(generation=1, started_at=now - 30, finished_at=now - 20, outcome="expired")],
            next_after=1,
        )),
        (("--scope=acceptance", "--after=1", "--limit=1"), dict(
            data=[dict(generation=2, started_at=now - 10, finished_at=now - 1, outcome="failed")],
            next_after=None,
        )),
        (("--scope=other",), dict(data=[], next_after=None)),
    ):
        page = json.loads(artisan(*args, "--attempts", *options))
        assert page == expected, page
        assert snapshot() == before
    assert json.loads(artisan(*args, "--scope=other")) is None
    assert snapshot() == before
    print("PASS 独立 Artisan 只读查询接收摘要和处理尝试。")


def verify(binary, receive=False, driver="sqlite"):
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
                   # 启动时会校验连接名。使用已声明连接和不存在的表模拟队列离线。
                   DB_CONNECTION="sqlite", DB_DATABASE=str(database), QUEUE_CONNECTION="database",
                   DB_QUEUE_TABLE="unavailable_fixture_jobs",
                   APP_KEY="base64:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=")

        if driver != "sqlite":
            backend = "POSTGRES" if driver == "pgsql" else "MYSQL"
            env.update(DB_CONNECTION=driver, DB_URL=os.environ[f"TEST_{backend}_URL"])
            container = os.environ[f"ACCEPTANCE_{backend}_CONTAINER"]
            client = {
                "pgsql": 'PGPASSWORD="$POSTGRES_PASSWORD" psql -X -qAt -v ON_ERROR_STOP=1 '
                         '-h 127.0.0.1 -U "$POSTGRES_USER" -d "$POSTGRES_DB"',
                "mysql": 'MYSQL_PWD="$MYSQL_ROOT_PASSWORD" mysql -uroot '
                         '--batch --skip-column-names "$MYSQL_DATABASE"',
            }[driver]

        def sql(statement):
            result = subprocess.run(
                ["docker", "exec", "-i", container, "sh", "-ec", client],
                input=statement, capture_output=True, encoding="utf-8", timeout=30,
            )
            assert result.returncode == 0, result.stderr
            return result.stdout

        def insert(statement, rows):
            if driver == "sqlite":
                with closing(sqlite3.connect(database)) as db, db:
                    db.executemany(statement, rows)
                return
            # 两个容器内的客户端从标准输入读取夹具 SQL。
            with closing(sqlite3.connect(":memory:")) as quoting:
                parts = statement.split("?")
                commands = []
                for row in rows:
                    assert len(parts) == len(row) + 1
                    literals = [quoting.execute("select quote(?)", (value,)).fetchone()[0] for value in row]
                    commands.append("".join(part + value for part, value in zip(parts, literals)) + parts[-1])
                sql(";\n".join(commands) + ";\n")

        def snapshot():
            if driver == "sqlite":
                with closing(sqlite3.connect(database)) as db:
                    return tuple(db.iterdump())
            tables = [
                ("webhook_deliveries", "id"),
                ("webhook_delivery_attempts", "id"),
                ("jobs", "id"),
                ("failed_jobs", "id"),
            ]
            if receive:
                tables += [
                    ("webhook_calls", "id"),
                    ("webhook_dispatch_intents", "call_id"),
                    ("webhook_processing_attempts", "id"),
                ]
            return sql("".join(f"select * from {table} order by {key};\n" for table, key in tables))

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
        insert("""
            insert into webhook_deliveries
            (id, scope_key, snapshot, digest, state, maximum_tries, timeout_seconds,
             available_at, deadline, lease_until, next_wake_at)
            values (?, ?, 'private-snapshot', 'digest', ?, 3, 10, ?, ?, ?, ?)
            """, rows)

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
            verify_receive(artisan, insert, snapshot, now, scope, other_scope)

        before_named = snapshot()
        env["DB_CONNECTION"] = "missing-default-fixture"
        try:
            named_options = (f"--database={driver}", "--scope=acceptance", "--limit=2", "--pretend")
            report = json.loads(artisan("webhook-server:recover", *named_options, "--backlog"))
            assert report == dict(candidates=2, oldest_available_at=now - 60, has_more=True), report
            assert snapshot() == before_named
            preview = artisan("webhook-server:recover", *named_options)
            payload, = [line[line.index("{"):] for line in preview.splitlines() if "{" in line]
            report = json.loads(payload)
            assert report == dict(candidates=2, queued=0, retired=0, skipped=0, failed=0), report
            assert snapshot() == before_named
            if receive:
                report = json.loads(artisan("webhook-client:recover", *named_options, "--backlog"))
                assert report == dict(ready=2, oldest_ready_at=now - 60, has_more=True), report
                assert snapshot() == before_named
                preview = artisan("webhook-client:recover", *named_options)
                assert "可派发 2 条 Webhook 接收记录" in preview, preview
                assert snapshot() == before_named
        finally:
            env["DB_CONNECTION"] = driver

        before_recovery = snapshot()
        del env["DB_QUEUE_TABLE"]
        error = artisan("webhook-server:recover", "--scope=acceptance", succeeds=False)
        assert "delivery.policy" in error, error
        assert snapshot() == before_recovery

        delivery_id = hashlib.sha256(b"transport-diagnostic-fixture").hexdigest()
        insert("""
            insert into webhook_deliveries
            (id, scope_key, snapshot, digest, state, maximum_tries, timeout_seconds, available_at, deadline)
            values (?, ?, 'private-snapshot', 'digest', 'pending', 3, 10, ?, ?)
            """, [(delivery_id, scope, now, now + 3600)])
        insert("""
            insert into webhook_delivery_attempts
            (id, delivery_id, number, outcome, started_at, finished_at, transfer_time_micros)
            values (?, ?, ?, 'unknown', ?, ?, ?)
            """, [
                ("diagnostic-measured", delivery_id, 1, now, now, 1234),
                ("diagnostic-legacy", delivery_id, 2, now, now, None),
            ])
        before_inspect = snapshot()
        for name, attempt, expected in (
            ("acceptance", 1, dict(transfer_time_micros=1234, transport_failure=None)),
            ("acceptance", 2, dict(transfer_time_micros=None, transport_failure=None)),
            ("acceptance", 3, None),
            ("other", 1, None),
        ):
            report = json.loads(artisan(
                "webhook-server:inspect", delivery_id, f"--scope={name}", f"--transport={attempt}"
            ))
            assert report == expected, report
            assert snapshot() == before_inspect
        print("PASS 独立 Artisan 从数据库只读查询出站传输诊断。")
    print("PASS 出站预演只读返回候选，实际恢复要求应用注册投递策略。")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=lambda value: Path(value).resolve(strict=True))
    parser.add_argument("--receive", action="store_true", help="验证同时启用了 webhook-client 的应用")
    parser.add_argument("--database", choices=("sqlite", "pgsql", "mysql"), default="sqlite")
    args = parser.parse_args()
    verify(args.binary, receive=args.receive, driver=args.database)
