"""用 new_relic_app 的真实任务链验证缓存晚于队列恢复时的执行边界。"""

import json
import os
from pathlib import Path
import sqlite3
import subprocess
import sys
import tempfile
from contextlib import closing


def check(binary, root, isolated):
    db = root / "db.sqlite"
    db.touch()
    env = {key: value for key, value in os.environ.items()
           if not key.startswith(("NEW_RELIC_", "OTEL_", "DB_", "APP_", "QUEUE_", "CACHE_"))}
    env |= {
        "APP_BASE_PATH": str(root), "APP_ENV": "testing", "APP_DISABLED_RUNNERS": "queue,schedule",
        "DB_CONNECTION": "sqlite", "DB_DATABASE": str(db), "SESSION_DRIVER": "array",
        "CACHE_STORE": "file", "QUEUE_CONNECTION": "database",
        "QUEUE_DEBOUNCE_FAIL_CLOSED": "true", "NEW_RELIC_ENABLED": "false",
    }

    def artisan(*args):
        return subprocess.run([str(binary), "artisan", *args], env=env, text=True,
                              capture_output=True, check=True, timeout=25).stdout

    artisan("migrate", "--force")
    artisan("telemetry:lifecycle", "isolated-replace" if isolated else "replace")
    worker = ("queue:work", "database", "--queue=telemetry", "--once", "--tries=3", "--json")
    cache = root / "storage/framework/cache/data"
    cache.rename(root / "saved")
    for _ in range(2):
        result = json.loads(artisan(*worker).splitlines()[-1])
        assert result["status"] == "released_after_exception", result
    if cache.exists():
        cache.rename(root / "empty")
    (root / "saved").rename(cache)
    with closing(sqlite3.connect(db)) as connection:
        assert connection.execute("SELECT COUNT(*) FROM jobs").fetchone() == (2,)
    for expected in ("debounced", "deleted"):
        result = json.loads(artisan(*worker).splitlines()[-1])
        assert result["status"] == expected, result
    with closing(sqlite3.connect(db)) as connection:
        for table in ("jobs", "failed_jobs"):
            assert connection.execute(f"SELECT COUNT(*) FROM {table}").fetchone() == (0,)
    print(f"isolated={isolated}: 缓存缺失时保留两条任务，恢复后跳过旧任务并执行当前任务")


if __name__ == "__main__":
    folder = Path(__file__).resolve().parents[2] / "target/tmp"
    folder.mkdir(parents=True, exist_ok=True)
    for isolate in (False, True):
        with tempfile.TemporaryDirectory(dir=folder, prefix="debounce-recovery-") as directory:
            check(Path(sys.argv[1]).resolve(strict=True), Path(directory), isolate)
