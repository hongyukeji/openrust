"""使用启用了 webhook-server 的独立应用验收只读积压预览。"""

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


def verify(binary):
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

        env["QUEUE_CONNECTION"] = "database"
        error = artisan("webhook-server:recover", "--scope=acceptance", succeeds=False)
        assert "delivery.policy" in error, error
        assert snapshot() == before
    print("PASS 出站预演只读返回候选，实际恢复要求应用注册投递策略。")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=lambda value: Path(value).resolve(strict=True))
    verify(parser.parse_args().binary)
