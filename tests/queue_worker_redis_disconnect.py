"""验收已启动的 Worker 读取重启信号时的 Redis 断连策略。

通过 vendor/openrust-horizon/tests/redis_acceptance.py 启动独占 Redis 夹具。
"""

import argparse
import json
import os
from pathlib import Path
import subprocess
import tempfile
import time
from urllib.parse import urlsplit


ROOT = Path(__file__).resolve().parents[1]


def verify(binary, stop_on_loss):
    url = os.environ["HORIZON_TEST_REDIS_URL"]
    container = os.environ["HORIZON_ACCEPTANCE_REDIS_CONTAINER"]
    password = urlsplit(url).password
    label = subprocess.check_output(
        ["docker", "inspect", "--format",
         '{{index .Config.Labels "org.openrust.horizon.acceptance.run"}}', container],
        text=True, timeout=10,
    ).strip()
    assert label and container == f"openrust-horizon-{label}", container

    def redis(*arguments):
        return subprocess.check_output(
            ["docker", "exec", "-e", f"REDISCLI_AUTH={password}", container,
             "redis-cli", "--raw", *arguments], text=True, timeout=10,
        ).strip()

    temporary = ROOT / "target/tmp"
    temporary.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=temporary, prefix="worker-redis-") as directory:
        directory = Path(directory)
        env = {key: value for key, value in os.environ.items() if not key.startswith(
            ("APP_", "CACHE_", "DB_", "LOG_", "NEW_RELIC_", "OTEL_", "QUEUE_", "REDIS_", "REVERB_")
        )}
        env.update(APP_BASE_PATH=str(directory), APP_ENV="local", APP_LOCALE="en",
                   APP_FALLBACK_LOCALE="en", CACHE_STORE="redis", LOG_CHANNEL="stderr",
                   REDIS_URL=url, QUEUE_WORKER_STOP_ON_LOST_CONNECTION=str(stop_on_loss).lower())

        def artisan(*arguments):
            result = subprocess.run([binary, "artisan", *arguments], cwd=directory, env=env,
                                    capture_output=True, text=True, encoding="utf-8", timeout=20)
            assert result.returncode == 0, result.stdout + result.stderr

        artisan("queue:pause", "redis:disconnect")
        path = directory / "worker.log"
        with path.open("wb") as output:
            worker = subprocess.Popen(
                [binary, "artisan", "queue:work", "redis", "--queue=disconnect", "--json", "--sleep=1"],
                cwd=directory, env=env, stdout=output, stderr=subprocess.STDOUT,
            )
            try:
                deadline = time.monotonic() + 20
                while '"status":"paused"' not in path.read_text(encoding="utf-8", errors="replace"):
                    assert worker.poll() is None and time.monotonic() < deadline
                    time.sleep(0.05)
                assert int(redis("CLIENT", "KILL", "TYPE", "normal", "SKIPME", "yes")) >= 1
                if not stop_on_loss:
                    while "queue storage operation failed" not in path.read_text(encoding="utf-8", errors="replace"):
                        assert worker.poll() is None and time.monotonic() < deadline
                        time.sleep(0.05)
                    artisan("queue:restart")
                code = worker.wait(timeout=20)
                log = path.read_text(encoding="utf-8")
                assert code == 0, log
                events = [json.loads(line) for line in log.splitlines() if line.startswith("{")]
                stopped, = [event for event in events if event["status"] == "stopped"]
                assert stopped["reason"] == ("lost_connection" if stop_on_loss else "restart_signal"), log
                assert stopped["jobs_processed"] == 0, log
            finally:
                if worker.poll() is None:
                    worker.kill()
                    worker.wait(timeout=10)
        print(f"PASS stop_on_lost_connection={stop_on_loss} reason={stopped['reason']}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=lambda value: Path(value).resolve(strict=True))
    args = parser.parse_args()
    for stop in (True, False):
        verify(args.binary, stop)
